//! Work handed out in "Your turn" (src/lib/work.svelte.ts): a new conversation that starts by
//! itself on what was written there, on this computer or on another Rex host.
//!
//! The text goes by way of a file named after the conversation, never through a command line of
//! a shell, so nothing in it can be taken for a command. Each piece of work has its conversation's
//! id from the start, and Claude refuses an id that is in use: trying again can't do it twice.

use crate::hold::first_file;
use crate::plugin::{copy, Temp};
use crate::rex::{remote_window, Opened};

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
/// nothing): Claude on the text, once; the conversation again if Rex runs this a second time (after
/// a restart). Then a shell, so the tab stays when Claude quits. The places Claude's own installers
/// use come after the PATH of the shell there.
const RUN: &str = concat!(
    r#"PATH="$PATH:$HOME/.local/bin:$HOME/.claude/local"; f="$HOME/.claude/roost/first/$1"; "#,
    r#"if [ -f "$f" ]; then p="$(cat "$f")"; rm -f "$f"; claude --session-id "$1" $2 -- "$p"; "#,
    r#"else claude --resume "$1" $2; fi; exec "${SHELL:-/bin/sh}" -l"#,
);

/// Start work on another Rex host: a tab of its own, behind the one shown there, in `session_id`.
#[tauri::command]
pub async fn work_remote(endpoint: String, session_id: String, label: String, cwd: String, id: String, text: String, bypass: bool) -> Result<Opened, String> {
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
        remote_window(&endpoint, &session_id, &label, &cwd, &["sh", "-c", RUN, "roost", &id, option])
    })
    .await
    .map_err(|e| e.to_string())?
}
