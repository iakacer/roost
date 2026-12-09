//! Terminals: one pseudo-terminal per running conversation (or shell).
//!
//! Output goes to the page over a channel as raw bytes. On the way it is scanned for OSC 7501,
//! the status protocol Claude Code speaks: Claude asks `ESC ] 7501 ; ?` and, once answered,
//! reports records such as `state=working`. Those become `term-status` events.

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

const OSC_7501: &[u8] = b"\x1b]7501;";
const REPLY_7501: &[u8] = b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

pub struct Term {
    writer: Mutex<Box<dyn Write + Send>>,
    /// None once the program has exited and the pseudo-terminal is closed.
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// The last output, where the exit line (`claude --resume <id>`) is.
    tail: Mutex<Vec<u8>>,
}

#[derive(Default)]
pub struct Terms(Mutex<HashMap<String, Arc<Term>>>);

impl Terms {
    pub fn kill_all(&self) {
        for t in self.0.lock().unwrap().values() {
            let _ = t.killer.lock().unwrap().kill();
        }
    }

    /// End every terminal and forget it at once, without an exit event (nothing shows it).
    pub fn reset(&self) {
        for (_, t) in self.0.lock().unwrap().drain() {
            let _ = t.killer.lock().unwrap().kill();
        }
    }
}

#[derive(Serialize, Clone)]
struct StatusEvent {
    key: String,
    /// The record's fields (state, kind, msg, app, ...), as the program wrote them.
    fields: HashMap<String, String>,
}

#[derive(Serialize, Clone)]
struct ExitEvent {
    key: String,
    /// The conversation the program said to resume (`claude --resume <id>`), if it said one.
    resume: Option<String>,
}

/// Finds `ESC ] 7501 ; payload (BEL | ESC \)` records in a stream split into chunks.
#[derive(Default)]
pub(crate) struct OscScanner {
    carry: Vec<u8>,
}

impl OscScanner {
    pub(crate) fn feed(&mut self, chunk: &[u8]) -> Vec<String> {
        self.carry.extend_from_slice(chunk);
        let mut found = Vec::new();
        let mut keep_from = None;
        let mut i = 0;
        while let Some(pos) = find(&self.carry[i..], OSC_7501) {
            let start = i + pos + OSC_7501.len();
            let rest = &self.carry[start..];
            let end = rest.iter().enumerate().find_map(|(j, &b)| match b {
                0x07 => Some((j, 1)),
                0x1b if rest.get(j + 1) == Some(&b'\\') => Some((j, 2)),
                _ => None,
            });
            match end {
                Some((j, term_len)) => {
                    found.push(String::from_utf8_lossy(&rest[..j]).into_owned());
                    i = start + j + term_len;
                }
                None => {
                    keep_from = Some(i + pos);
                    break;
                }
            }
        }
        match keep_from {
            // An unfinished record: keep it for the next chunk (records are short).
            Some(k) if self.carry.len() - k < 8192 => self.carry.drain(..k).for_each(drop),
            // Keep a few bytes in case the next chunk completes `ESC ] 7501 ;`.
            _ => {
                let cut = self.carry.len().saturating_sub(OSC_7501.len() - 1);
                self.carry.drain(..cut);
            }
        }
        found
    }
}

pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// `state=blocked:kind=permission:app=claude-code` (fields are colon-separated).
pub(crate) fn parse_fields(payload: &str) -> HashMap<String, String> {
    payload
        .split(':')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The last `--resume <uuid>` in what the program printed (Claude and grok print it on exit).
pub(crate) fn resume_id(tail: &str) -> Option<String> {
    let at = tail.rfind("--resume ")?;
    let id: String = tail[at + 9..].chars().take_while(|c| c.is_ascii_hexdigit() || *c == '-').collect();
    (id.len() == 36).then_some(id)
}

/// Resolves a program on PATH the way a shell would (`claude` -> claude.exe).
fn command(argv: &[String]) -> Result<CommandBuilder, String> {
    let prog = argv.first().ok_or("empty command")?;
    let path = which::which(prog).map_err(|e| format!("{prog}: {e}"))?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut cmd = if ext == "cmd" || ext == "bat" {
        let mut c = CommandBuilder::new("cmd.exe");
        c.args(["/c", &path.to_string_lossy()]);
        c
    } else {
        CommandBuilder::new(path)
    };
    cmd.args(&argv[1..]);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    Ok(cmd)
}

#[tauri::command]
pub fn term_start(
    app: AppHandle,
    terms: State<'_, Terms>,
    key: String,
    cwd: String,
    argv: Vec<String>,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    if terms.0.lock().unwrap().contains_key(&key) {
        return Err("already running".into());
    }
    let pair = native_pty_system()
        .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| e.to_string())?;
    let mut cmd = command(&argv)?;
    cmd.cwd(&cwd);
    let mut child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let term = Arc::new(Term {
        writer: Mutex::new(writer),
        master: Mutex::new(Some(pair.master)),
        killer: Mutex::new(child.clone_killer()),
        tail: Mutex::new(Vec::new()),
    });
    terms.0.lock().unwrap().insert(key.clone(), term.clone());

    // Exit: wait for the program itself. On Windows the output pipe stays open after the
    // program ends, until the pseudo-console is closed, so the reader alone never notices.
    let (exit_term, exit_app, exit_key) = (term.clone(), app.clone(), key.clone());
    std::thread::spawn(move || {
        let _ = child.wait();
        std::thread::sleep(Duration::from_millis(400)); // let the last output (the resume line) arrive
        let resume = resume_id(&String::from_utf8_lossy(&exit_term.tail.lock().unwrap()));
        exit_term.master.lock().unwrap().take(); // closes the pseudo-terminal: the reader ends
        // Only while it is still this terminal under its key (a reset forgets it; the page may
        // start another one under the same key).
        let mine = {
            let terms = exit_app.state::<Terms>();
            let mut all = terms.0.lock().unwrap();
            let same = all.get(&exit_key).is_some_and(|t| Arc::ptr_eq(t, &exit_term));
            same && all.remove(&exit_key).is_some()
        };
        if mine {
            let _ = exit_app.emit("term-exit", ExitEvent { key: exit_key, resume });
        }
    });

    std::thread::spawn(move || {
        let mut buf = vec![0u8; 64 * 1024];
        let mut scanner = OscScanner::default();
        // ROOST_DEBUG=1: keep the first 64 KB of raw output, to see what the program asks the terminal.
        let mut debug = std::env::var_os("ROOST_DEBUG").map(|_| Vec::<u8>::new());
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let chunk = &buf[..n];
            if let Some(d) = debug.as_mut() {
                if d.len() < 65536 {
                    d.extend_from_slice(chunk);
                    let _ = std::fs::write(std::env::temp_dir().join(format!("roost-{key}.raw")), &d);
                }
            }
            for payload in scanner.feed(chunk) {
                if payload.starts_with('?') {
                    let _ = term.writer.lock().unwrap().write_all(REPLY_7501);
                } else {
                    let _ = app.emit("term-status", StatusEvent { key: key.clone(), fields: parse_fields(&payload) });
                }
            }
            {
                let mut tail = term.tail.lock().unwrap();
                tail.extend_from_slice(chunk);
                if tail.len() > 16384 {
                    let cut = tail.len() - 8192;
                    tail.drain(..cut);
                }
            }
            if on_data.send(InvokeResponseBody::Raw(chunk.to_vec())).is_err() {
                break;
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn term_write(terms: State<'_, Terms>, key: String, data: String) {
    if let Some(t) = terms.0.lock().unwrap().get(&key) {
        let _ = t.writer.lock().unwrap().write_all(data.as_bytes());
    }
}

#[tauri::command]
pub fn term_resize(terms: State<'_, Terms>, key: String, cols: u16, rows: u16) {
    if let Some(t) = terms.0.lock().unwrap().get(&key) {
        if let Some(m) = t.master.lock().unwrap().as_ref() {
            let _ = m.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
    }
}

#[tauri::command]
pub fn term_kill(terms: State<'_, Terms>, key: String) {
    if let Some(t) = terms.0.lock().unwrap().get(&key) {
        let _ = t.killer.lock().unwrap().kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_records_across_chunks() {
        let mut s = OscScanner::default();
        assert!(s.feed(b"hello \x1b]75").is_empty());
        assert!(s.feed(b"01;state=work").is_empty());
        assert_eq!(s.feed(b"ing\x07 more \x1b]7501;?\x1b\\"), vec!["state=working", "?"]);
        let f = parse_fields("state=blocked:kind=permission:app=claude-code");
        assert_eq!((f["state"].as_str(), f["kind"].as_str()), ("blocked", "permission"));
    }

    #[test]
    fn reads_resume_line() {
        let t = "Resume this session with:\r\nclaude --resume 26a7bc71-6ae5-453d-9f85-9d4f79ec7d67\r\n";
        assert_eq!(resume_id(t).as_deref(), Some("26a7bc71-6ae5-453d-9f85-9d4f79ec7d67"));
    }
}
