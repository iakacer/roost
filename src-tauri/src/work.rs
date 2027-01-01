//! Work handed out in "Your turn" (src/lib/work.svelte.ts): a new conversation that starts by
//! itself on what was written there, on this computer or on another Rex host.
//!
//! The text goes by way of a file named after the conversation, never through a command line of
//! a shell, so nothing in it can be taken for a command. Each piece of work has its conversation's
//! id from the start, and Claude refuses an id that is in use: trying again can't do it twice.

use crate::files::git_text;
use crate::hold::first_file;
use crate::plugin::{copy, Temp};
use crate::rex::{remote_window, Opened};
use serde::Serialize;
use std::path::Path;

/// Keep the first message of a conversation about to start here in Rex, for its holder (hold.rs),
/// or forget it (`None`: it has arrived).
#[tauri::command]
pub fn work_text(id: String, text: Option<String>) -> Result<(), String> {
    let file = first_file(&id).ok_or("not a conversation id")?;
    if let Some(text) = text {
        std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
        return std::fs::write(&file, text).map_err(|e| e.to_string());
    }
    match std::fs::remove_file(&file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// What the tab on the other host runs (`$1`: the conversation, `$2`: an option for Claude or
/// nothing, `$3`: `--session-id` for a new one, `--resume` for an answer): Claude on the text, once; the conversation again if Rex runs this a second time (after
/// a restart). Then a shell, so the tab stays when Claude quits. The places Claude's own installers
/// use come after the PATH of the shell there.
const RUN: &str = concat!(
    r#"PATH="$PATH:$HOME/.local/bin:$HOME/.claude/local"; f="$HOME/.claude/roost/first/$1"; "#,
    r#"if [ -f "$f" ]; then p="$(cat "$f")"; rm -f "$f"; claude "$3" "$1" $2 -- "$p"; "#,
    r#"else claude --resume "$1" $2; fi; exec "${SHELL:-/bin/sh}" -l"#,
);

/// Start work on another Rex host: a tab of its own, behind the one shown there, in `session_id`.
/// `resume`: the conversation is there already, and the text is an answer to it.
#[tauri::command]
pub async fn work_remote(endpoint: String, session_id: String, label: String, cwd: String, id: String, text: String, bypass: bool, resume: bool) -> Result<Opened, String> {
    tauri::async_runtime::spawn_blocking(move || {
        first_file(&id).ok_or("not a conversation id")?;
        let temp = Temp::new()?;
        let dir = temp.0.join("roost"); // merged into the folder there, if there is one
        std::fs::create_dir_all(dir.join("first")).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("first").join(&id), &text).map_err(|e| e.to_string())?;
        if !copy(&endpoint, &dir.to_string_lossy(), ":~/.claude/")? {
            return Err("no ~/.claude there".into());
        }
        let option = if bypass { "--dangerously-skip-permissions" } else { "" };
        remote_window(&endpoint, &session_id, &label, &cwd, &["sh", "-c", RUN, "roost", &id, option, if resume { "--resume" } else { "--session-id" }])
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Where a project's repository stands.
#[derive(Serialize, Debug, PartialEq)]
pub struct Git {
    head: String,
    /// Changed or new and not committed.
    dirty: Vec<String>,
    /// Commits since `since` that no remote has; none without a remote.
    unpushed: Vec<String>,
}

fn git_state(dir: &Path, since: Option<&str>) -> Option<Git> {
    // Takes no lock: Claude may be committing there right now.
    let status = git_text(dir, &["--no-optional-locks", "status", "--porcelain=v1", "-z", "--no-renames"]).unwrap_or_default();
    // git_text trims, which can take the first letter's place (" M file").
    let dirty = status.split('\0').filter_map(|l| l.trim_start().split_once(' ')).map(|(_, f)| f.trim_start().to_string()).take(500).collect();
    let unpushed = since.filter(|s| s.chars().all(|c| c.is_ascii_hexdigit()) && git_text(dir, &["remote"]).is_some());
    let unpushed = unpushed.and_then(|s| git_text(dir, &["rev-list", "--max-count=500", "HEAD", "--not", s, "--remotes"])).unwrap_or_default();
    Some(Git { head: git_text(dir, &["rev-parse", "HEAD"])?, dirty, unpushed: unpushed.lines().map(str::to_string).collect() })
}

/// `None`: no repository, or none with a commit.
#[tauri::command]
pub async fn work_git(cwd: String, since: Option<String>) -> Option<Git> {
    tauri::async_runtime::spawn_blocking(move || git_state(Path::new(&cwd), since.as_deref())).await.ok()?
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Verdict {
    ok: bool,
    /// One sentence for the person.
    say: String,
    /// What the working Claude has to put right.
    tell: String,
    /// What the check cost.
    tokens: u64,
}

const SHAPE: &str = r#"{"type":"object","properties":{"ok":{"type":"boolean"},"say":{"type":"string"},"tell":{"type":"string"}},"required":["ok","say","tell"]}"#;

/// Another Claude compares finished work with what was asked for. It starts small (no settings,
/// plugins or MCP servers), reads files and git, and can change nothing: what isn't read-only is
/// refused by Claude Code itself (`dontAsk`).
#[tauri::command]
pub async fn work_check(id: String, cwd: String, request: String, since: Option<String>, files: Vec<String>, language: String) -> Result<Verdict, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let report = crate::sessions::said_in(&id).map(|s| s.text).unwrap_or_default();
        let prompt = check_prompt(&request, &report, since.as_deref(), &files, &language);
        let args = [
            "--model", "sonnet", "--effort", "medium", "--max-turns", "30", "--tools", "Read,Grep,Glob,Bash", "--permission-mode", "dontAsk",
            "--system-prompt", "You check finished work in a project. You only read, you change nothing.", "--output-format", "json", "--json-schema", SHAPE,
        ];
        let said = crate::turn::ask_claude(&args, Path::new(&cwd), &prompt, std::time::Duration::from_secs(600))?;
        verdict(&said).ok_or_else(|| said.trim().chars().take(200).collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn check_prompt(request: &str, report: &str, since: Option<&str>, files: &[String], language: &str) -> String {
    let git = match since {
        Some(s) => format!("Before it began, git HEAD was {s}; `git log {s}..HEAD` shows the commits since. Not committed since then: {}.", if files.is_empty() { "nothing".into() } else { files.iter().take(60).cloned().collect::<Vec<_>>().join(", ") }),
        None => "The folder is not a git repository.".into(),
    };
    format!(
        r#"Another Claude was given this request in this folder:
<request>
{}
</request>
It says it has finished. Its last words:
<report>
{}
</report>
{git}
Other conversations may work in this folder too: look only at what belongs to the request.
Check whether the request is met. Look at the real files and the diff, don't trust the report, and open only what you need. Don't judge taste or what nobody asked for: "ok" is false only if something asked for is missing, wrong or broken. What can't be seen by reading (a website, a program that has to run) doesn't make it false.
"say": one short sentence in {language} for the user, in plain words: what is right, or what is missing. "tell": if not ok, what the other Claude has to put right, concrete, in the language of the request; else ""."#,
        crate::sessions::middle_out(request, 12_000, 4_000),
        if report.is_empty() { "(unknown)" } else { report },
    )
}

fn verdict(said: &str) -> Option<Verdict> {
    let v: serde_json::Value = serde_json::from_str(said.trim()).ok()?;
    // With `--verbose` in someone's setup it is a list, the result last.
    let r = v.as_array().and_then(|a| a.last()).unwrap_or(&v);
    let (o, u) = (&r["structured_output"], &r["usage"]);
    let text = |k: &str| o[k].as_str().unwrap_or("").trim().chars().take(4_000).collect::<String>();
    let tokens = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"].iter().filter_map(|k| u[k].as_u64()).sum();
    Some(Verdict { ok: o["ok"].as_bool()?, say: text("say"), tell: text("tell"), tokens })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_verdict() {
        let v = verdict(r#"{"type":"result","structured_output":{"ok":false,"say":"No test","tell":"Add the test"},"usage":{"input_tokens":4,"cache_read_input_tokens":6,"output_tokens":10}}"#).unwrap();
        assert_eq!((v.ok, v.say.as_str(), v.tell.as_str(), v.tokens), (false, "No test", "Add the test", 20));
        assert_eq!(verdict(r#"{"type":"result","subtype":"error_max_turns"}"#), None);
        assert_eq!(verdict("Not logged in"), None);
    }

    #[test]
    fn sees_what_was_left() {
        let temp = Temp::new().unwrap();
        let (dir, far) = (temp.0.join("shop"), temp.0.join("far"));
        let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir).args(["-c", "user.name=x", "-c", "user.email=x@example.com"]).args(args).output().unwrap().status.success(), "{args:?}");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(git_state(&dir, None), None);
        git(&["init", "-q"]);
        std::fs::write(dir.join("a b.txt"), "1").unwrap();
        git(&["add", "a b.txt"]);
        git(&["commit", "-qm", "one"]);
        let start = git_state(&dir, None).unwrap();
        assert!(start.dirty.is_empty() && start.unpushed.is_empty());
        git(&["init", "-q", "--bare", &far.to_string_lossy()]);
        git(&["remote", "add", "origin", &far.to_string_lossy()]);
        git(&["push", "-q", "origin", "HEAD"]);
        std::fs::write(dir.join("a b.txt"), "2").unwrap();
        git(&["commit", "-qam", "two"]);
        std::fs::write(dir.join("a b.txt"), "3").unwrap();
        std::fs::write(dir.join("new.txt"), "").unwrap();
        let now = git_state(&dir, Some(&start.head)).unwrap();
        assert_eq!(now.dirty, ["a b.txt", "new.txt"]);
        assert_eq!(now.unpushed, [now.head.clone()]);
        git(&["push", "-q", "origin", "HEAD"]);
        assert!(git_state(&dir, Some(&start.head)).unwrap().unpushed.is_empty());
    }
}
