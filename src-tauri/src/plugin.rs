//! The Claude Code plugin Roost brings (`plugin/` in the repo): with it, Claude itself says what
//! waits for the person, in a small file per conversation under `~/.claude/roost/turns`
//! (format: plugin/hooks/hook.sh). Here: put the plugin where Claude finds it, on this computer or
//! on another Rex host, and read those files.
//!
//! A folder with a `plugin.json` in `~/.claude/skills` is a plugin Claude loads by itself: no
//! marketplace, no settings, and it reaches every conversation, also those started by hand.

use serde::Serialize;
use std::path::{Path, PathBuf};

const FILES: [(&str, &str); 5] = [
    (".claude-plugin/plugin.json", include_str!("../../plugin/.claude-plugin/plugin.json")),
    ("hooks/hooks.json", include_str!("../../plugin/hooks/hooks.json")),
    ("hooks/hook.sh", include_str!("../../plugin/hooks/hook.sh")),
    ("hooks/start.md", include_str!("../../plugin/hooks/start.md")),
    ("bin/roost", include_str!("../../plugin/bin/roost")),
];
/// Turned off on another host: Rex copies files there but deletes none, so its hooks go.
const NO_HOOKS: &str = "{ \"hooks\": {} }\n";

/// An own folder for one copy from or to another host, gone afterwards.
pub(crate) struct Temp(pub(crate) PathBuf);
impl Temp {
    pub(crate) fn new() -> Result<Temp, String> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("roost-copy-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Temp(dir))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `rex cp` with a host. False: nothing there to copy.
pub(crate) fn copy(endpoint: &str, from: &str, to: &str) -> Result<bool, String> {
    match crate::rex::rex_on(Some(endpoint), &["--timeout", "8s", "cp", "-r", from, to], None) {
        Ok(_) => Ok(true),
        Err(e) if e.contains("not found") => Ok(false),
        Err(e) => Err(e),
    }
}

fn version(json: &str) -> Option<Vec<u32>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if v["name"] != "roost" {
        return None;
    }
    v["version"].as_str()?.split('.').map(|n| n.parse().ok()).collect()
}

/// What `dir` holds. none; on; old: an earlier one than this Roost's; off; other: not ours.
fn state_of(dir: &Path) -> &'static str {
    if !dir.exists() {
        return "none";
    }
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
    match version(&read(FILES[0].0)) {
        None => "other",
        Some(_) if read(FILES[1].0) == NO_HOOKS => "off",
        Some(v) if Some(&v) < version(FILES[0].1).as_ref() => "old",
        Some(_) => "on",
    }
}

fn write_to(dir: &Path, on: bool) -> std::io::Result<()> {
    for (name, text) in FILES {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(&file, if !on && name == FILES[1].0 { NO_HOOKS } else { text })?;
        #[cfg(unix)]
        if name.starts_with("bin/") {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}

fn local() -> Result<PathBuf, String> {
    Ok(crate::sessions::home().ok_or("no home folder")?.join(".claude").join("skills").join("roost"))
}

fn state(endpoint: Option<&str>) -> Result<&'static str, String> {
    let Some(endpoint) = endpoint else { return Ok(state_of(&local()?)) };
    let temp = Temp::new()?;
    copy(endpoint, ":~/.claude/skills/roost", &temp.0.to_string_lossy())?;
    Ok(state_of(&temp.0.join("roost")))
}

/// Is the plugin on this computer, or on another Rex host (only reads)?
#[tauri::command]
pub async fn plugin_state(endpoint: Option<String>) -> Result<&'static str, String> {
    tauri::async_runtime::spawn_blocking(move || state(endpoint.as_deref())).await.map_err(|e| e.to_string())?
}

/// Put the plugin there, or take it away. Conversations have it from their next start.
#[tauri::command]
pub async fn plugin_set(endpoint: Option<String>, on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if state(endpoint.as_deref())? == "other" {
            return Err("~/.claude/skills/roost is something else".to_string());
        }
        let Some(endpoint) = endpoint else {
            let dir = local()?;
            return match on {
                true => write_to(&dir, true).map_err(|e| e.to_string()),
                false if dir.exists() => std::fs::remove_dir_all(&dir).map_err(|e| e.to_string()),
                false => Ok(()),
            };
        };
        let temp = Temp::new()?;
        let skills = temp.0.join("skills"); // the whole folder: it may not be there yet
        write_to(&skills.join("roost"), on).map_err(|e| e.to_string())?;
        if copy(&endpoint, &skills.to_string_lossy(), ":~/.claude/")? { Ok(()) } else { Err("no ~/.claude there".into()) }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Matter {
    name: String,
    /// To be looked at again on `by`; else it waits for the person now.
    later: bool,
    /// YYYY-MM-DD.
    by: Option<String>,
    at: String,
    say: String,
    /// Answers Claude offers, the one it recommends first.
    pick: Vec<String>,
}

/// What one conversation's file says. The times are that computer's.
#[derive(Serialize, Debug, PartialEq, Default)]
pub struct Report {
    id: String,
    cwd: String,
    /// The Rex terminal it runs in, or "".
    block: String,
    started: String,
    /// The person's last message.
    asked: String,
    /// The end of Claude's last turn, and the last paragraph it wrote.
    said: String,
    tail: String,
    /// It waits for work that goes on in the background.
    busy: bool,
    /// What its last piece of work came to, and when it said so.
    ok: String,
    ok_at: String,
    items: Vec<Matter>,
}

fn parse(id: &str, text: &str) -> Report {
    let mut r = Report { id: id.into(), ..Default::default() };
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let own = |i: usize| f.get(i).copied().unwrap_or("").to_string();
        match f[0] {
            "start" => (r.started, r.cwd, r.block) = (own(1), own(2), own(3)),
            "asked" => r.asked = own(1),
            "said" => {
                (r.said, r.busy) = (own(1), f.get(2) == Some(&"1"));
                let raw = own(3);
                r.tail = crate::turn::last_paragraph(&serde_json::from_str::<String>(&format!("\"{raw}\"")).unwrap_or(raw));
            }
            "ok" => (r.ok_at, r.ok) = (own(1), own(2).chars().take(300).collect()),
            kind @ ("need" | "later") if f.len() >= 5 => r.items.push(Matter {
                name: own(1),
                later: kind == "later",
                by: Some(own(2)).filter(|d| !d.is_empty()),
                at: own(3),
                say: f[4].chars().take(300).collect(),
                pick: own(5).split('|').map(|a| a.trim().chars().take(120).collect::<String>()).filter(|a| !a.is_empty()).take(4).collect(),
            }),
            _ => {}
        }
    }
    r
}

fn read_all(dir: &Path) -> Vec<Report> {
    let Ok(files) = std::fs::read_dir(dir) else { return Vec::new() };
    files
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            // `<id>.<pid>` is one being written.
            let text = (!name.contains('.')).then(|| std::fs::read(f.path()).ok())??;
            Some(parse(&name, &String::from_utf8_lossy(&text)))
        })
        .collect()
}

/// Where the conversations' files are on this computer.
pub(crate) fn turns_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("ROOST_TURNS").map(PathBuf::from);
    dir.or_else(|| Some(crate::sessions::home()?.join(".claude").join("roost").join("turns")))
}

#[derive(Serialize)]
pub struct Told {
    turns: Vec<Report>,
    /// What is to be done some day (todo.rs).
    todos: Vec<crate::todo::Todo>,
}

/// What Claude reported on this computer, or on another Rex host (only reads).
#[tauri::command]
pub async fn turn_reports(endpoint: Option<String>) -> Result<Told, String> {
    let read = |turns: &Path| Told { turns: read_all(turns), todos: crate::todo::read_all(&turns.with_file_name("todo")) };
    tauri::async_runtime::spawn_blocking(move || {
        let Some(endpoint) = endpoint else {
            return Ok(read(&turns_dir().ok_or("no home folder")?));
        };
        let temp = Temp::new()?;
        copy(&endpoint, ":~/.claude/roost", &temp.0.to_string_lossy())?;
        Ok(read(&temp.0.join("roost").join("turns")))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_report() {
        let r = parse("a-1", "said\t2026-01-02T03:04:05Z\t1\tFine.\\n\\nPick \\\"A\\\" or **B**?\nstart\t2026-01-02T03:00:00Z\tC:\\x y\tblock:7\nneed\ttitle\t\t2026-01-02T03:04:00Z\tPick A or B\tA, as now | B|\nok\t2026-01-02T03:04:02Z\tThe build works\nlater\tcache\t2026-01-09\t2026-01-02T03:04:01Z\tDid it help?\nneed\tbroken\n");
        assert_eq!((r.block.as_str(), r.cwd.as_str(), r.busy), ("block:7", "C:\\x y", true));
        assert_eq!(r.tail, "Pick \"A\" or B?");
        assert_eq!(r.items.len(), 2);
        assert_eq!((r.items[0].later, r.items[0].by.as_deref()), (false, None));
        assert_eq!((r.items[0].say.as_str(), &r.items[0].pick[..]), ("Pick A or B", &["A, as now".to_string(), "B".into()][..]));
        assert_eq!((r.ok.as_str(), r.ok_at.as_str(), r.items[1].pick.len()), ("The build works", "2026-01-02T03:04:02Z", 0));
        assert_eq!((r.items[1].later, r.items[1].by.as_deref()), (true, Some("2026-01-09")));
    }

    #[test]
    fn knows_its_own_folder() {
        let temp = Temp::new().unwrap();
        let dir = temp.0.join("roost");
        assert_eq!(state_of(&dir), "none");
        write_to(&dir, true).unwrap();
        assert_eq!(state_of(&dir), "on");
        std::fs::write(dir.join(FILES[0].0), r#"{"name":"roost","version":"0.9.9"}"#).unwrap();
        assert_eq!(state_of(&dir), "old");
        write_to(&dir, false).unwrap();
        assert_eq!(state_of(&dir), "off");
        std::fs::write(dir.join(FILES[0].0), r#"{"name":"mine"}"#).unwrap();
        assert_eq!(state_of(&dir), "other");
    }
}
