//! Workspaces and their Claude conversations, read from disk.
//!
//! Workspaces come from VS Code Project Manager's list plus every folder that has Claude
//! conversations. Conversations are the `~/.claude/projects/<encoded folder>/<id>.jsonl` files;
//! each file records the folder it ran in (`cwd`), so the encoded folder name is never decoded.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Clone)]
pub struct Session {
    pub id: String,
    pub title: String,
    /// Last change, ms since the epoch.
    pub modified: u64,
    /// When Claude said the last thing (its timestamp), if nobody has replied since.
    pub said: Option<String>,
    /// Claude has since summed the conversation up (its recap, while the person is away).
    pub recap: bool,
}

/// The last thing Claude said in a conversation, with nothing from the person after it.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Said {
    pub at: String,
    pub text: String,
    /// Claude's own summary of the conversation, written once the person had been away: it names
    /// what is still open from before the last message.
    pub recap: Option<String>,
}

#[derive(Serialize)]
pub struct Workspace {
    pub name: String,
    pub path: String,
    /// In VS Code Project Manager's list.
    pub saved: bool,
    pub sessions: Vec<Session>,
}

/// What one conversation file says, kept until the file changes (some are hundreds of MB).
#[derive(Clone)]
struct FileInfo {
    modified: SystemTime,
    len: u64,
    cwd: Option<String>,
    title: Option<String>,
    /// Carried on in another conversation (Claude moved it to the background as a copy).
    continued_in: Option<String>,
    said: Option<Said>,
}

/// The home folder Claude's files are under. `ROOST_HOME` replaces it, for testing and for
/// screenshots with made-up projects.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("ROOST_HOME").map(PathBuf::from).or_else(dirs::home_dir)
}

fn cache() -> &'static Mutex<HashMap<PathBuf, FileInfo>> {
    static C: OnceLock<Mutex<HashMap<PathBuf, FileInfo>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

const HEAD: u64 = 256 * 1024;
const TAIL: u64 = 512 * 1024;

/// Reads the start and the end of a conversation file: the folder and first message are at the
/// start, the newest title near the end, whether it carried on in another conversation (a
/// `continued-in` record with nothing said after it), and what Claude said last.
fn read_file(path: &Path, len: u64) -> (Option<String>, Option<String>, Option<String>, Option<Said>) {
    let Ok(mut f) = File::open(path) else { return (None, None, None, None) };
    let mut head = Vec::new();
    let _ = (&mut f).take(HEAD).read_to_end(&mut head);
    let mut tail = Vec::new();
    if len > HEAD {
        let start = len.saturating_sub(TAIL).max(HEAD);
        if f.seek(SeekFrom::Start(start)).is_ok() {
            let _ = f.read_to_end(&mut tail);
        }
    }
    let (mut cwd, mut first, mut custom, mut ai, mut summary) = (None, None, None, None, None);
    let mut continued: Option<String> = None;
    let mut last = LastWords::default();
    let mut scan = |bytes: &[u8], skip_first: bool| {
        let text = String::from_utf8_lossy(bytes);
        for (i, line) in text.lines().enumerate() {
            if skip_first && i == 0 {
                continue; // cut in the middle
            }
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
            last.read(&v);
            if cwd.is_none() {
                if let Some(c) = v.get("cwd").and_then(Value::as_str) {
                    cwd = Some(c.to_string());
                }
            }
            match v.get("type").and_then(Value::as_str) {
                Some("custom-title") => custom = v.get("customTitle").and_then(Value::as_str).map(str::to_string),
                Some("ai-title") => ai = v.get("aiTitle").and_then(Value::as_str).map(str::to_string),
                Some("summary") => summary = v.get("summary").and_then(Value::as_str).map(str::to_string),
                Some("user") if first.is_none() && v.get("isMeta").is_none() => first = user_text(&v),
                _ => {}
            }
            match v.get("type").and_then(Value::as_str) {
                Some("continued-in") => continued = v.get("continuedInSessionId").and_then(Value::as_str).map(str::to_string),
                Some("user" | "assistant") => continued = None,
                _ => {}
            }
        }
    };
    scan(&head, false);
    scan(&tail, true);
    let title = custom.or(ai).or(summary).or(first).filter(|t| !t.trim().is_empty());
    (cwd, title, continued, last.said())
}

/// Follows a conversation line by line to the last thing Claude said that nobody answered.
#[derive(Default)]
struct LastWords {
    said: Said,
    /// Something came in between: the next text starts over.
    over: bool,
    /// A tool Claude asked for that has no result yet: a question to the person, or a
    /// permission they haven't given.
    pending: Option<String>,
}

impl LastWords {
    fn read(&mut self, v: &Value) {
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        if flag("isSidechain") {
            return;
        }
        let content = &v["message"]["content"];
        match v.get("type").and_then(Value::as_str) {
            Some("user") => {
                self.over = true;
                let parts = content.as_array().map(Vec::as_slice).unwrap_or_default();
                if parts.iter().any(|x| x["type"] == "tool_result") {
                    self.pending = None;
                    return;
                }
                let text = content.as_str().or_else(|| parts.iter().find_map(|x| x["text"].as_str())).unwrap_or("").trim_start();
                // Claude Code's own notes (a slash command, a finished task) are in tags.
                let own = text.starts_with('<') && !text.starts_with("<pasted_content");
                let image = parts.iter().any(|x| x["type"] == "image");
                if !flag("isMeta") && !flag("isCompactSummary") && !own && (image || !text.is_empty()) {
                    *self = Self::default();
                }
            }
            Some("assistant") => {
                for x in content.as_array().into_iter().flatten() {
                    match x["type"].as_str() {
                        Some("text") => {
                            let text = x["text"].as_str().unwrap_or("").trim();
                            if text.is_empty() || text == "No response requested." {
                                continue;
                            }
                            if std::mem::take(&mut self.over) {
                                self.said.text.clear();
                            }
                            if !self.said.text.is_empty() {
                                self.said.text.push_str("\n\n");
                            }
                            self.said.text.push_str(text);
                        }
                        Some("tool_use") => self.pending = Some(asked(x)),
                        _ => continue,
                    }
                    self.said.at = v["timestamp"].as_str().unwrap_or("").to_string();
                    self.said.recap = None;
                }
            }
            Some("system") if v["subtype"] == "away_summary" => self.said.recap = v["content"].as_str().map(str::to_string),
            _ => {}
        }
    }

    fn said(mut self) -> Option<Said> {
        if let Some(p) = self.pending {
            self.said.text = format!("{}\n\n{p}", self.said.text).trim().to_string();
        }
        self.said.text = middle_out(&self.said.text, 700, 1800);
        (!self.said.at.is_empty() && !self.said.text.is_empty()).then_some(self.said)
    }
}

/// What a tool call without a result asks of the person, in words.
fn asked(x: &Value) -> String {
    let (name, input) = (x["name"].as_str().unwrap_or(""), &x["input"]);
    if name == "AskUserQuestion" {
        let list = |v: &Value, k: &str| v.as_array().into_iter().flatten().filter_map(|o| o[k].as_str().map(str::to_string)).collect::<Vec<_>>();
        return input["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|q| format!("[Question to the user: {} Options: {}]", q["question"].as_str().unwrap_or(""), list(&q["options"], "label").join(" / ")))
            .collect::<Vec<_>>()
            .join("\n");
    }
    let what = ["command", "file_path", "url", "plan", "description"].iter().find_map(|k| input[*k].as_str()).unwrap_or("");
    format!("[Not finished: the tool {name} was asked for and has no result yet. {}]", what.chars().take(300).collect::<String>())
}

/// The start and the end of a long text: what it is about, and what it asks for.
pub fn middle_out(text: &str, head: usize, tail: usize) -> String {
    let n = text.chars().count();
    if n <= head + tail {
        return text.to_string();
    }
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(n - tail).collect();
    format!("{start}\n[…]\n{end}")
}

/// What Claude said last in a listed conversation (read by `workspaces`), if nobody replied.
pub fn said_in(id: &str) -> Option<Said> {
    cache().lock().unwrap().iter().find(|(p, _)| p.file_stem().is_some_and(|s| s == id)).and_then(|(_, i)| i.said.clone())
}

fn user_text(v: &Value) -> Option<String> {
    let content = v.get("message")?.get("content")?;
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|x| x.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() || text.starts_with('<') {
        return None;
    }
    Some(text.chars().take(80).collect::<String>().replace('\n', " "))
}

fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Folder key that ignores case and slash style (Windows paths differ in both).
fn key(path: &str) -> String {
    let p = path.replace('/', "\\");
    p.trim_end_matches('\\').to_lowercase()
}

fn display_name(path: &str) -> String {
    if let Some(home) = home() {
        if key(path) == key(&home.to_string_lossy()) {
            return "~".into();
        }
    }
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

#[derive(serde::Deserialize)]
struct PmProject {
    name: String,
    #[serde(rename = "rootPath")]
    root_path: String,
    #[serde(default = "yes")]
    enabled: bool,
}
fn yes() -> bool {
    true
}

fn project_manager() -> Vec<PmProject> {
    let p = match std::env::var_os("ROOST_HOME") {
        Some(h) => PathBuf::from(h).join("project-manager.json"),
        None => match dirs::config_dir() {
            Some(cfg) => cfg.join("Code/User/globalStorage/alefragnani.project-manager/projects.json"),
            None => return vec![],
        },
    };
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<PmProject>>(&s).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.enabled)
        .collect()
}

/// A conversation's title, `None` while it has none (nothing sent yet) or isn't saved.
pub fn title_of(id: &str) -> Option<String> {
    let root = home()?.join(".claude").join("projects");
    for dir in fs::read_dir(&root).ok()?.flatten() {
        let path = dir.path().join(format!("{id}.jsonl"));
        if let Ok(meta) = fs::metadata(&path) {
            return read_file(&path, meta.len()).1;
        }
    }
    None
}

pub fn workspaces() -> Vec<Workspace> {
    let mut by_folder: HashMap<String, (String, Vec<Session>)> = HashMap::new();
    let root = home().unwrap_or_default().join(".claude").join("projects");
    let mut seen = Vec::new();
    for dir in fs::read_dir(&root).into_iter().flatten().flatten() {
        if !dir.path().is_dir() {
            continue;
        }
        for f in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let path = f.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Ok(meta) = f.metadata() else { continue };
            let (modified, len) = (meta.modified().unwrap_or(UNIX_EPOCH), meta.len());
            seen.push(path.clone());
            let info = {
                let c = cache().lock().unwrap();
                c.get(&path).filter(|i| i.modified == modified && i.len == len).cloned()
            };
            let info = info.unwrap_or_else(|| {
                let (cwd, title, continued_in, said) = read_file(&path, len);
                let i = FileInfo { modified, len, cwd, title, continued_in, said };
                cache().lock().unwrap().insert(path.clone(), i.clone());
                i
            });
            // No title means no message was ever sent: nothing to come back to.
            let (Some(cwd), Some(title)) = (info.cwd, info.title) else { continue };
            if cwd.to_lowercase().contains("\\appdata\\local\\temp\\") {
                continue; // agents' own scratch folders
            }
            let id = path.file_stem().unwrap().to_string_lossy().into_owned();
            by_folder
                .entry(key(&cwd))
                .or_insert_with(|| (cwd.clone(), vec![]))
                .1
                .push(Session { id, title, modified: ms(modified), recap: info.said.as_ref().is_some_and(|s| s.recap.is_some()), said: info.said.map(|s| s.at) });
        }
    }
    cache().lock().unwrap().retain(|p, _| seen.contains(p));
    // One that carried on in another conversation is that one now: only the newer is listed.
    let ids: std::collections::HashSet<String> = by_folder.values().flat_map(|(_, s)| s.iter().map(|x| x.id.clone())).collect();
    let gone: Vec<String> = seen
        .iter()
        .filter_map(|p| {
            let i = cache().lock().unwrap().get(p).cloned()?;
            i.continued_in.filter(|n| ids.contains(n)).map(|_| p.file_stem().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    for (_, list) in by_folder.values_mut() {
        list.retain(|s| !gone.contains(&s.id));
    }

    let mut out = Vec::new();
    for p in project_manager() {
        let sessions = by_folder.remove(&key(&p.root_path)).map(|(_, s)| s).unwrap_or_default();
        out.push(Workspace { name: p.name, path: p.root_path, saved: true, sessions });
    }
    for (_, (path, sessions)) in by_folder {
        out.push(Workspace { name: display_name(&path), path, saved: false, sessions });
    }
    for w in &mut out {
        w.sessions.sort_by(|a, b| b.modified.cmp(&a.modified));
    }
    // Most recent work first; folders with no conversations after, by name.
    let last = |w: &Workspace| w.sessions.first().map(|s| s.modified).unwrap_or(0);
    out.sort_by(|a, b| last(b).cmp(&last(a)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[cfg(test)]
mod tests {
    use super::{LastWords, Said};

    fn last(lines: &[&str]) -> Option<Said> {
        let mut l = LastWords::default();
        for x in lines {
            l.read(&serde_json::from_str(x).unwrap());
        }
        l.said()
    }
    const ASK: &str = r#"{"type":"user","message":{"content":"Add dark mode"}}"#;
    const TOOL: &str = r#"{"type":"assistant","timestamp":"1","message":{"content":[{"type":"text","text":"Let me look."},{"type":"tool_use","name":"Bash","input":{"command":"ls"}}]}}"#;
    const RESULT: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"x"}]}}"#;
    const SAY: &str = r#"{"type":"assistant","timestamp":"2","message":{"content":[{"type":"text","text":"Done. Which blue?"}]}}"#;

    #[test]
    fn last_words() {
        let said = |at: &str, text: &str| Some(Said { at: at.into(), text: text.into(), recap: None });
        assert_eq!(last(&[ASK]), None);
        assert_eq!(last(&[ASK, TOOL, RESULT, SAY]), said("2", "Done. Which blue?"));
        // Answered.
        assert_eq!(last(&[ASK, TOOL, RESULT, SAY, ASK]), None);
        // A slash command's own note, a compaction and a meta line aren't an answer.
        for own in [
            r#"{"type":"user","message":{"content":"<command-name>/model</command-name>"}}"#,
            r#"{"type":"user","isCompactSummary":true,"message":{"content":"Summary"}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"Caveat"}}"#,
            r#"{"type":"user","isSidechain":true,"message":{"content":"Go"}}"#,
        ] {
            assert_eq!(last(&[ASK, SAY, own]), said("2", "Done. Which blue?"));
        }
        // Claude's recap goes with the message it follows.
        let recap = r#"{"type":"system","subtype":"away_summary","content":"Blue is still open."}"#;
        assert_eq!(last(&[ASK, SAY, recap]).unwrap().recap.as_deref(), Some("Blue is still open."));
        assert_eq!(last(&[ASK, SAY, recap, SAY]).unwrap().recap, None);
        assert_eq!(last(&[ASK, SAY, recap, ASK]), None);
        // Waiting for a permission.
        assert!(last(&[ASK, TOOL]).unwrap().text.ends_with("the tool Bash was asked for and has no result yet. ls]"));
    }

    #[test]
    #[ignore] // reads this computer's real conversations
    fn print_workspaces() {
        let t = std::time::Instant::now();
        let ws = super::workspaces();
        let cold = t.elapsed();
        let t = std::time::Instant::now();
        let _ = super::workspaces();
        println!("cold {:?}, cached {:?}", cold, t.elapsed());
        for w in ws {
            println!("{:<34} {:>3} {} | {}", w.name, w.sessions.len(), if w.saved { "PM" } else { "  " },
                w.sessions.first().map(|s| s.title.as_str()).unwrap_or(""));
        }
    }
}

/// A sub-agent a conversation started (Claude's Task tool). Its transcript is
/// `<project>/<conversation>/subagents/agent-<id>.jsonl`, with a `.meta.json` beside it.
/// It can be read, not resumed.
#[derive(Serialize)]
pub struct SubAgent {
    pub id: String,
    pub description: String,
    pub finished: bool,
    /// Last change of its transcript, ms since the epoch.
    pub modified: u64,
}

/// The sub-agents of each of these conversations, newest first.
pub fn subagents(ids: &[String]) -> HashMap<String, Vec<SubAgent>> {
    let root = home().unwrap_or_default().join(".claude").join("projects");
    let projects: Vec<PathBuf> = fs::read_dir(&root).into_iter().flatten().flatten().map(|d| d.path()).collect();
    let mut out = HashMap::new();
    for id in ids {
        let Some(dir) = projects.iter().map(|p| p.join(id).join("subagents")).find(|d| d.is_dir()) else { continue };
        let mut subs: Vec<SubAgent> = fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().to_string_lossy().into_owned();
                let aid = name.strip_prefix("agent-")?.strip_suffix(".meta.json")?.to_string();
                let meta: Value = serde_json::from_str(&fs::read_to_string(f.path()).ok()?).ok()?;
                let log = fs::metadata(dir.join(format!("agent-{aid}.jsonl"))).ok()?;
                Some(SubAgent {
                    description: meta["description"].as_str().unwrap_or("Subagent").to_string(),
                    finished: meta["finished"].as_bool().unwrap_or(false),
                    modified: ms(log.modified().unwrap_or(UNIX_EPOCH)),
                    id: aid,
                })
            })
            .collect();
        subs.sort_by(|a, b| b.modified.cmp(&a.modified));
        out.insert(id.clone(), subs);
    }
    out
}

/// Move a conversation to the Recycle Bin (the trash): its file and its folder (sub-agents,
/// tool output).
pub fn delete(id: &str) -> Result<(), String> {
    let root = home().ok_or("no home folder")?.join(".claude").join("projects");
    let file = fs::read_dir(&root)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|d| d.path().join(format!("{id}.jsonl")))
        .find(|p| p.is_file())
        .ok_or("Can't find this conversation's file")?;
    let dir = file.with_extension("");
    let mut items = vec![file];
    if dir.is_dir() {
        items.push(dir);
    }
    trash::delete_all(&items).map_err(|e| e.to_string())
}
