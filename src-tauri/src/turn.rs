//! "Your turn": what waits for the person, over every conversation on every computer.
//!
//! Nothing here depends on the window. The page decides which conversations nobody has answered
//! (src/lib/turn.svelte.ts); this reads a remote terminal's screen and has Claude Haiku sort the
//! last words of each: who has to act, one sentence, and a date. It runs `claude -p`, so it uses
//! the person's own Claude login like everything else in Roost.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What Claude said last on a remote terminal's screen, and a stamp that stays the same however
/// often (and however wide) that screen is drawn.
#[derive(Serialize, Debug, PartialEq)]
pub struct Screen {
    text: String,
    stamp: String,
    /// Claude's own recap is on the screen too (it comes a few minutes later).
    recap: bool,
}

/// Read a terminal on another Rex host (only reads). `asking`: Claude waits for an answer there,
/// so its question is what counts, not the text above it. None: nothing of Claude's to answer.
#[tauri::command]
pub async fn turn_read(endpoint: String, block: String, asking: bool) -> Result<Option<Screen>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out = crate::rex::capture(&endpoint, &block)?;
        let words = if asking { Some((tail_lines(&out, 40), None)) } else { last_words(&out) };
        Ok(words.filter(|(t, _)| !t.is_empty()).map(|(t, recap)| Screen {
            stamp: stamp(&t),
            recap: recap.is_some(),
            text: with_recap(crate::sessions::middle_out(&t, 700, 1800), recap.as_deref()),
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn with_recap(text: String, recap: Option<&str>) -> String {
    match recap {
        Some(r) => format!("{text}\n\n[Claude's own recap of the whole conversation: {r}]"),
        None => text,
    }
}

fn tail_lines(screen: &str, n: usize) -> String {
    let lines: Vec<&str> = screen.trim_end().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n").trim().to_string()
}

/// Claude's last message on its screen. Its text starts with a dot (⏺, on Windows ●) and ends at
/// the line that says how long it took, a note, or the box the person types in. With its recap.
fn last_words(screen: &str) -> Option<(String, Option<String>)> {
    let rule = |l: &str| l.trim_start().starts_with("──────");
    let dot = |l: &str| l.starts_with('⏺') || l.starts_with('●');
    let mut lines: Vec<&str> = screen.trim_end().lines().collect();
    // The box: between the last two rules.
    let rules: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| rule(l)).map(|(i, _)| i).collect();
    if let [.., top, _] = rules[..] {
        lines.truncate(top);
    }
    // A tool call starts with a dot too; its result hangs under it. No dot: a message longer than
    // the screen, if the line that says how long it took is there.
    let from = match (0..lines.len()).rev().find(|&i| dot(lines[i]) && !lines.get(i + 1).is_some_and(|n| n.trim_start().starts_with('⎿'))) {
        Some(i) => i,
        None if lines.iter().any(|l| l.starts_with('✻') && l.contains(" · done ")) => 0,
        None => return None,
    };
    let took = |l: &str| l.starts_with(['✻', '✶', '✳', '✢', '✽', '·', '※', '∷', '❯', '›', '⏺', '●']) || l.trim_start().starts_with('⎿');
    let to = (from + 1..lines.len()).find(|&i| took(lines[i])).unwrap_or(lines.len());
    // Something the person typed since (not a slash command): answered.
    if lines[to..].iter().any(|l| l.strip_prefix('❯').is_some_and(|x| !x.trim().is_empty() && !x.trim().starts_with('/'))) {
        return None;
    }
    let text = lines[from..to].join("\n");
    let recap = (to..lines.len()).find(|&i| lines[i].starts_with("※ recap:")).map(|i| {
        let end = (i + 1..lines.len()).find(|&j| took(lines[j]) || lines[j].trim().is_empty()).unwrap_or(lines.len());
        lines[i..end].join("\n").replace("※ recap:", "").trim().to_string()
    });
    Some((text.trim_start_matches(['⏺', '●']).trim().to_string(), recap))
}

/// A stamp of the end of the text (its start may be off the screen), of the letters alone: spaces
/// and the lines of tables move with the window's width.
fn stamp(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325; // FNV-1a
    for c in text.chars().rev().filter(|c| c.is_alphanumeric()).take(200) {
        h = (h ^ c as u64).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[derive(Deserialize)]
pub struct Item {
    /// A conversation on this computer: its text is read here.
    id: Option<String>,
    /// Else the text itself (from `turn_read`).
    text: Option<String>,
    /// The day it was written, if known: "in 3 days" counts from there.
    written: Option<String>,
}

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct Sorted {
    /// Its last paragraph, for when there is no sentence.
    tail: String,
    /// N: needs the person. D: later, on a day or after something. O: done, worth a look.
    /// F: done, nothing to do. None: not sorted.
    group: Option<String>,
    /// One sentence: what it is about and what to do.
    say: String,
    /// YYYY-MM-DD: the deadline, or the day to come back.
    date: Option<String>,
}

#[derive(Serialize)]
pub struct Sorting {
    items: Vec<Sorted>,
    error: Option<String>,
}

/// Sort these. `language`: the sentences' language, by its own name. `ask` off: only the last
/// paragraphs, no call to Claude.
#[tauri::command]
pub async fn turn_sort(items: Vec<Item>, today: String, language: String, ask: bool) -> Sorting {
    tauri::async_runtime::spawn_blocking(move || {
        let texts: Vec<(String, String)> = items
            .into_iter()
            .map(|i| {
                let text = i.text.or_else(|| crate::sessions::said_in(&i.id?).map(|s| with_recap(s.text, s.recap.as_deref()))).unwrap_or_default();
                (text, i.written.unwrap_or_default())
            })
            .collect();
        let mut out: Vec<Sorted> = texts.iter().map(|(t, _)| Sorted { tail: last_paragraph(t), ..Default::default() }).collect();
        if !ask || texts.iter().all(|(t, _)| t.is_empty()) {
            return Sorting { items: out, error: None };
        }
        let error = match haiku(&prompt(&texts, &today, &language)) {
            Ok(said) => (take(&said, &mut out) == 0).then(|| said.trim().chars().take(200).collect()),
            Err(e) => Some(e),
        };
        Sorting { items: out, error }
    })
    .await
    .unwrap_or_else(|e| Sorting { items: Vec::new(), error: Some(e.to_string()) })
}

fn prompt(texts: &[(String, String)], today: &str, language: &str) -> String {
    let mut p = format!(
        r#"Each item below is the last thing an AI coding assistant said in one conversation (some are a terminal screen: ignore frames, status lines and the input box). The user has not replied yet. Today is {today}. Write one line of JSON per item and nothing else:
{{"i": number, "g": "N|D|O|F", "s": "one sentence", "d": "YYYY-MM-DD or null"}}
g: N = waits for the user: without the user's answer, choice, go-ahead or action, this matter stands still. D = nothing to do now, come back on some day or after something has happened. O = finished, the user only needs to take a look or try it. F = finished, nothing left to do.
s: in {language}, plain words, short: at most 14 words, or 26 characters in Chinese, Japanese or Korean. Say which matter it is and what the user has to do or choose. If there are options, name them. A command alone is not understandable, say what it is for. Speak to the user directly: do not write "the user" or "the assistant", no polite phrases.
d: the deadline of this matter, or the day to come back to it. For words like "9 days left", count from the day the item was written; if that day is unknown, only a date the text spells out counts. null if there is none.
"#
    );
    for (i, (text, written)) in texts.iter().enumerate().filter(|(_, (t, _))| !t.is_empty()) {
        let day = if written.is_empty() { " (written on an unknown day)".to_string() } else { format!(" (written {written})") };
        p.push_str(&format!("\n=== [{i}]{day}\n{text}\n"));
    }
    p
}

/// Fill in what the model said, by item number; how many it sorted.
fn take(said: &str, out: &mut [Sorted]) -> usize {
    #[derive(Deserialize)]
    struct Line {
        i: usize,
        g: String,
        #[serde(default)]
        s: Option<String>,
        #[serde(default)]
        d: Option<String>,
    }
    let mut n = 0;
    for l in said.lines() {
        let (Some(a), Some(b)) = (l.find('{'), l.rfind('}')) else { continue };
        let Some(Ok(l)) = l.get(a..=b).map(serde_json::from_str::<Line>) else { continue };
        let Some(o) = out.get_mut(l.i) else { continue };
        if !["N", "D", "O", "F"].contains(&l.g.as_str()) {
            continue;
        }
        o.group = Some(l.g);
        o.say = l.s.unwrap_or_default().trim().chars().take(200).collect();
        o.date = l.d.filter(|d| d.len() == 10 && d.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() }));
        n += 1;
    }
    n
}

/// The last paragraph with words in it, without Markdown's marks.
pub(crate) fn last_paragraph(text: &str) -> String {
    let own = |p: &&str| p.chars().any(char::is_alphanumeric) && !p.starts_with("[Claude's own recap");
    let p = text.split("\n\n").filter(own).last().unwrap_or("");
    let p = p.replace(['*', '`', '|'], "");
    p.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
}

/// One answer from Claude Haiku: no tools.
fn haiku(prompt: &str) -> Result<String, String> {
    let args = ["--model", "haiku", "--tools", "", "--system-prompt", "You label text. Output only JSON lines."];
    ask_claude(&args, &std::env::temp_dir(), prompt, Duration::from_secs(120)) // no project's instructions
}

/// What a Claude of Roost's own answers in `dir`: without settings, plugins or MCP servers (each
/// costs tokens), and without a saved conversation.
pub(crate) fn ask_claude(args: &[&str], dir: &std::path::Path, prompt: &str, limit: Duration) -> Result<String, String> {
    let path = which::which("claude").map_err(|e| format!("claude: {e}"))?;
    let mut cmd = Command::new(path);
    cmd.args(["-p", "--no-session-persistence", "--setting-sources", "", "--strict-mcp-config"])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, _) in std::env::vars() {
        if k == "CLAUDECODE" || k.starts_with("CLAUDE_CODE_") {
            cmd.env_remove(k);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("claude: {e}"))?;
    // Read while it runs: a long answer doesn't fit a pipe.
    fn reader(r: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            r.map(|mut r| r.read_to_end(&mut b));
            String::from_utf8_lossy(&b).into_owned()
        })
    }
    let (out, err) = (reader(child.stdout.take()), reader(child.stderr.take()));
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes());
    }
    let start = Instant::now();
    let ok = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(s) => break s.success(),
            None if start.elapsed() > limit => {
                crate::chat::end(&mut child);
                return Err("claude: no answer".into());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if ok {
        return Ok(out);
    }
    Err(if err.trim().is_empty() { out } else { err }.trim().chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: &str = "❯ add a menu\n\n⏺ Bash(npm test)\n  ⎿  ok\n\n⏺ The menu is on main.\n\n  Show \"Anna +1\" or \"+2\"?\n\n✻ Worked for 5s · done 9:45 am\n\n※ recap: something\n────────────────────── title ─\n❯ typed, not sent\n──────────────────────────────\n  auto mode on\n";

    #[test]
    fn reads_a_screen() {
        let (words, recap) = last_words(SCREEN).unwrap();
        assert_eq!(recap.as_deref(), Some("something"));
        assert_eq!(words, "The menu is on main.\n\n  Show \"Anna +1\" or \"+2\"?");
        // The same words on a narrower screen.
        assert_eq!(stamp(&words), stamp("The menu is\n  on main.\n\n  Show \"Anna +1\"\n  or \"+2\"?"));
        // A slash command isn't an answer, a message is.
        let with = |line: &str| last_words(&SCREEN.replace("※ recap: something", line));
        assert!(with("❯ /model").is_some());
        assert_eq!(with("❯ the first one"), None);
        // Its start scrolled off.
        assert!(last_words("  the end of it\n\n✻ Worked for 5s · done 9:45 am\n").unwrap().0.ends_with("the end of it"));
        assert_eq!(last_words("  Avocado (claude)\n\n  Press Enter to resume\n"), None);
    }

    #[test]
    fn takes_the_answer() {
        let mut out = vec![Sorted::default(); 3];
        let said = "```json\n{\"i\": 0, \"g\": \"N\", \"s\": \"Pick A or B\", \"d\": \"2027-01-01\"}\n{\"i\": 2, \"g\": \"O\", \"s\": \"Try it\", \"d\": \"soon\"}\n{\"i\": 9, \"g\": \"N\"}\n{\"i\": 1, \"g\": \"X\"}\n```";
        assert_eq!(take(said, &mut out), 2);
        assert_eq!((out[0].group.as_deref(), out[0].date.as_deref()), (Some("N"), Some("2027-01-01")));
        assert_eq!(out[1], Sorted::default());
        assert_eq!((out[2].say.as_str(), &out[2].date), ("Try it", &None));
        assert_eq!(last_paragraph("One.\n\n**Next:** run `npm test`\nthen look\n\n---"), "Next: run npm test then look");
    }

    #[test]
    #[ignore] // asks Claude, with this computer's login
    fn asks_haiku() {
        let t = ("The site is live on the preview address. Which one do you want as the title: A \"Acme\" or B \"Acme Web\"? The offer ends in 3 days.".to_string(), "2026-12-29".to_string());
        let mut out = vec![Sorted::default()];
        let said = haiku(&prompt(&[t], "2026-12-30", "English")).unwrap();
        println!("{said}");
        assert_eq!(take(&said, &mut out), 1);
        assert_eq!((out[0].group.as_deref(), out[0].date.as_deref()), (Some("N"), Some("2027-01-01")));
    }
}
