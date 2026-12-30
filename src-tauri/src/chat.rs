//! Chat mode: Claude Code headless (`claude -p`) speaking stream-json both ways.
//!
//! Each line Claude prints is one JSON event (messages, partial text, permission requests,
//! results); it goes to the page as-is. The page writes lines back (user messages, permission
//! answers, interrupts). Uses the person's own Claude login, the same as the terminal.

use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Chat {
    stdin: Mutex<ChildStdin>,
    child: Mutex<Child>,
}

#[derive(Default)]
pub struct Chats(Mutex<HashMap<String, Arc<Chat>>>);

/// Ends Claude and everything it started (MCP servers, shells). Killing only the process leaves
/// those running; with Claude installed by npm it is only the `cmd.exe` in front of node.
pub(crate) fn end(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status();
    }
    let _ = child.kill();
}

impl Chats {
    pub fn kill_all(&self) {
        for c in self.0.lock().unwrap().values() {
            end(&mut c.child.lock().unwrap());
        }
    }

    /// End every chat process and forget it at once, without an exit event (nothing shows it).
    pub fn reset(&self) {
        for (_, c) in self.0.lock().unwrap().drain() {
            end(&mut c.child.lock().unwrap());
        }
    }
}

#[derive(Serialize, Clone)]
struct ChatExit {
    key: String,
    /// What Claude printed on stderr, when it ended with an error.
    error: Option<String>,
}

/// Where a conversation's file is: `~/.claude/projects/<any folder>/<id>.jsonl`.
fn conversation_file(id: &str) -> Option<PathBuf> {
    let root = crate::sessions::home()?.join(".claude").join("projects");
    std::fs::read_dir(root).ok()?.flatten().map(|d| d.path().join(format!("{id}.jsonl"))).find(|p| p.is_file())
}

#[derive(Serialize)]
pub struct History {
    lines: Vec<String>,
    /// Byte offset of the oldest line returned: pass it as `before` for earlier messages.
    /// 0 when the start of the conversation is reached.
    start: u64,
}

/// A window of messages of a conversation, as the raw JSON lines Claude saved (the page parses
/// them with the same code as live events): the newest ones, or those before byte `before`.
/// Reads only that part of big files.
#[tauri::command]
pub async fn chat_history(id: String, before: Option<u64>) -> History {
    tauri::async_runtime::spawn_blocking(move || {
        let empty = History { lines: vec![], start: 0 };
        let Some(path) = conversation_file(&id) else { return empty };
        let Ok(mut f) = File::open(&path) else { return empty };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        read_window(&mut f, before.unwrap_or(len).min(len), 4 * 1024 * 1024)
    })
    .await
    .unwrap_or(History { lines: vec![], start: 0 })
}

fn read_window(f: &mut File, end: u64, window: u64) -> History {
    const KEEP: usize = 600;
    let start = end.saturating_sub(window);
    let mut bytes = vec![0; (end - start) as usize];
    if f.seek(SeekFrom::Start(start)).is_err() || f.read_exact(&mut bytes).is_err() {
        return History { lines: vec![], start: 0 };
    }
    // (offset, line) of each whole line; the first one is cut in the middle unless at 0.
    let mut at = start;
    let mut all: Vec<(u64, &[u8])> = Vec::new();
    for l in bytes.split_inclusive(|&b| b == b'\n') {
        all.push((at, l));
        at += l.len() as u64;
    }
    if start > 0 && !all.is_empty() {
        all.remove(0);
    }
    // A line longer than the window leaves nothing whole: skip past it rather than stall.
    let mut first = all.first().map(|x| x.0).unwrap_or(start);
    let mut msgs: Vec<(u64, String)> = all
        .into_iter()
        .map(|(o, l)| (o, String::from_utf8_lossy(l).trim_end().to_string()))
        .filter(|(_, l)| l.contains("\"type\":\"user\"") || l.contains("\"type\":\"assistant\""))
        .collect();
    if msgs.len() > KEEP {
        msgs.drain(..msgs.len() - KEEP);
        first = msgs[0].0;
    }
    History { lines: msgs.into_iter().map(|x| x.1).collect(), start: first }
}

/// When the conversation's file last changed (ms), to notice another program adding to it.
#[tauri::command]
pub async fn chat_stamp(id: String) -> u64 {
    tauri::async_runtime::spawn_blocking(move || {
        conversation_file(&id)
            .and_then(|p| std::fs::metadata(p).ok()?.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    })
    .await
    .unwrap_or(0)
}

#[tauri::command]
pub fn chat_start(
    app: AppHandle,
    chats: State<'_, Chats>,
    key: String,
    cwd: String,
    resume: bool,
    model: Option<String>,
    effort: Option<String>,
    bypass: bool,
    on_event: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    if chats.0.lock().unwrap().contains_key(&key) {
        return Ok(());
    }
    // An npm install is `claude.cmd`, which goes through cmd.exe: only plain names get through.
    let plain = |s: &str| !s.is_empty() && s.len() < 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-._[]".contains(c));
    let claude = which::which("claude").map_err(|e| format!("claude: {e}"))?;
    let mut cmd = Command::new(claude);
    cmd.args([
        "-p",
        "--input-format", "stream-json",
        "--output-format", "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool", "stdio",
    ]);
    cmd.args([if resume { "--resume" } else { "--session-id" }, &key]);
    if bypass {
        cmd.arg("--dangerously-skip-permissions");
    }
    for (flag, v) in [("--model", model), ("--effort", effort)] {
        match v.filter(|v| !v.is_empty()) {
            Some(v) if plain(&v) => {
                cmd.args([flag, &v]);
            }
            Some(v) => return Err(format!("{flag}: not a name: {v}")),
            None => {}
        }
    }
    cmd.current_dir(&cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Started from inside a Claude terminal, these would make it think it is a nested session.
    for (k, _) in std::env::vars() {
        if k == "CLAUDECODE" || k.starts_with("CLAUDE_CODE_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("ROOST", "chat"); // for the plugin's hooks: a person talks here
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let stdin = child.stdin.take().unwrap();
    let chat = Arc::new(Chat { stdin: Mutex::new(stdin), child: Mutex::new(child) });
    chats.0.lock().unwrap().insert(key.clone(), chat.clone());

    let err_buf = Arc::new(Mutex::new(String::new()));
    let err_sink = err_buf.clone();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        *err_sink.lock().unwrap() = s;
    });
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            if on_event.send(InvokeResponseBody::Json(line)).is_err() {
                break;
            }
        }
        // Only while it is still this chat under its key (a reset forgets it).
        let mine = {
            let chats = app.state::<Chats>();
            let mut all = chats.0.lock().unwrap();
            let same = all.get(&key).is_some_and(|c| Arc::ptr_eq(c, &chat));
            same && all.remove(&key).is_some()
        };
        if !mine {
            return;
        }
        let ok = chat.child.lock().unwrap().wait().map(|s| s.success()).unwrap_or(true);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let error = (!ok).then(|| err_buf.lock().unwrap().trim().to_string()).filter(|e| !e.is_empty());
        let _ = app.emit("chat-exit", ChatExit { key, error });
    });
    Ok(())
}

/// Writes one JSON line to Claude (a user message, a permission answer, an interrupt).
#[tauri::command]
pub fn chat_send(chats: State<'_, Chats>, key: String, line: String) -> Result<(), String> {
    let chat = chats.0.lock().unwrap().get(&key).cloned().ok_or("not running")?;
    let mut stdin = chat.stdin.lock().unwrap();
    stdin.write_all(line.as_bytes()).and_then(|_| stdin.write_all(b"\n")).and_then(|_| stdin.flush()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn chat_stop(chats: State<'_, Chats>, key: String) {
    if let Some(c) = chats.0.lock().unwrap().get(&key) {
        end(&mut c.child.lock().unwrap());
    }
}

/// An image to send with a message, as a data URL. Only from a file the person picked.
#[tauri::command]
pub async fn attach_image(path: String) -> Result<String, String> {
    use base64::Engine;
    let ext = std::path::Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => return Err("not an image".into()),
    };
    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 30 << 20 {
        return Err("larger than 30 MB".into());
    }
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(path)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// An image pasted into a terminal, saved so its path can be typed there (Claude Code takes an
/// image by its path). In the temp folder under roost-paste; ones older than a day go.
#[tauri::command]
pub async fn paste_image(data: String) -> Result<String, String> {
    use base64::Engine;
    let (head, b64) = data.split_once(',').ok_or("not a data URL")?;
    let ext = match head {
        "data:image/png;base64" => "png",
        "data:image/jpeg;base64" => "jpg",
        "data:image/gif;base64" => "gif",
        "data:image/webp;base64" => "webp",
        "data:image/bmp;base64" => "bmp",
        _ => return Err("not an image".into()),
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let dir = std::env::temp_dir().join("roost-paste");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let day = std::time::Duration::from_secs(86_400);
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > day) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let path = dir.join(format!("pasted-{ms}.{ext}"));
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn ends_the_whole_tree() {
        // cmd.exe in front of the real program, as with Claude installed by npm.
        let mut child = Command::new("cmd").args(["/c", "ping -n 30 127.0.0.1 >nul"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(800));
        let pid = sysinfo::Pid::from_u32(child.id());
        let kids = |sys: &sysinfo::System| sys.processes().values().filter(|p| p.parent() == Some(pid)).count();
        let mut sys = sysinfo::System::new_all().unwrap();
        assert_eq!(kids(&sys), 1, "ping runs under cmd");
        end(&mut child);
        std::thread::sleep(std::time::Duration::from_millis(500));
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        assert_eq!(kids(&sys), 0, "ping ended with cmd");
    }

    #[test]
    fn windows_walk_back_to_the_start() {
        let path = std::env::temp_dir().join(format!("roost-history-{}.jsonl", std::process::id()));
        let mut text = String::new();
        for i in 0..50 {
            text += &format!("{{\"type\":\"user\",\"n\":{i}}}\n{{\"type\":\"other\"}}\n");
        }
        std::fs::write(&path, &text).unwrap();
        let mut f = File::open(&path).unwrap();
        let mut end = text.len() as u64;
        let mut seen = Vec::new();
        loop {
            let h = read_window(&mut f, end, 200);
            let mut ns: Vec<usize> = h.lines.iter().map(|l| l.split(':').last().unwrap().trim_end_matches('}').parse().unwrap()).collect();
            ns.extend(seen);
            seen = ns;
            assert!(h.start < end, "moves back every time");
            if h.start == 0 {
                break;
            }
            end = h.start;
        }
        std::fs::remove_file(&path).unwrap();
        assert_eq!(seen, (0..50).collect::<Vec<_>>(), "every message once, in order");
    }
}
