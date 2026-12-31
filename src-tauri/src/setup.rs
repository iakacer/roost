//! What each new conversation starts with: Claude Code's plugins, MCP servers and skills, and the
//! switches for them, for one project or for all.
//!
//! Claude Code keeps these itself. A project's own switches are in its
//! `.claude/settings.local.json`, the ones for every project in `~/.claude/settings.json`. Only
//! three keys in there are Roost's to change: `enabledPlugins`, `skillOverrides` and
//! `deniedMcpServers`. An MCP server turned off with `/mcp` is in `~/.claude.json` instead.

use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCAL: &str = ".claude/settings.local.json";
const CHROME: &str = "claude-in-chrome";
const SYNCED: &str = "anthropic-skills:";

#[derive(Serialize, Default, Debug)]
pub struct Item {
    /// plugin, mcp or skill.
    kind: &'static str,
    name: String,
    /// What Claude Code calls it: several when one switch stands for all of them (a service that
    /// comes as a connector and with a plugin, the skills of a claude.ai account).
    ids: Vec<String>,
    about: String,
    /// Where it comes from: claude.ai, project, own (the person added it), or a plugin's name.
    from: Vec<String>,
    /// What a plugin brings: how many skills, agents and commands, and whether hooks and MCP servers.
    holds: (usize, usize, usize, bool, bool),
    on: bool,
    /// Without the project's own switch.
    default: bool,
    /// The file that turns it off and that Roost leaves alone.
    locked: Option<&'static str>,
    /// When one of its skills was last used on this computer (ms); 0: never. None: it has no skills.
    used: Option<u64>,
}

fn read(p: &Path) -> Value {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null)
}

/// Change a JSON file and keep the rest of it as it is. A file that can't be read isn't touched.
fn edit(p: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    // A linked file (dotfiles) stays a link.
    let p = &std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut v = match std::fs::read_to_string(p) {
        Ok(t) if t.trim().is_empty() => json!({}),
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", p.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    let before = v.clone();
    change(v.as_object_mut().ok_or_else(|| format!("{}: not an object", p.display()))?);
    if v == before {
        return Ok(());
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    let new = p.with_extension(format!("roost-{}", std::process::id()));
    std::fs::write(&new, text).and_then(|_| std::fs::rename(&new, p)).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("{}: {e}", p.display())
    })
}

/// Claude Code's own lock on a file it writes often (a folder next to it).
struct Lock(PathBuf);
impl Lock {
    fn on(file: &Path) -> Result<Lock, String> {
        let dir = file.with_extension("json.lock");
        for _ in 0..60 {
            if std::fs::create_dir(&dir).is_ok() {
                return Ok(Lock(dir));
            }
            // Left behind: a held one is touched every few seconds.
            let age = std::fs::metadata(&dir).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a > Duration::from_secs(15)) {
                let _ = std::fs::remove_dir(&dir);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(format!("{} is in use, try again", file.display()))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// `key.id` in the first of the files that has it.
fn first<'a>(files: &[&'a Value], key: &str, id: &str) -> Option<&'a Value> {
    files.iter().find_map(|f| f[key].get(id))
}

fn denied(file: &Value) -> impl Iterator<Item = &str> {
    file["deniedMcpServers"].as_array().into_iter().flatten().filter_map(|d| d["serverName"].as_str())
}

fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// The project's part of `~/.claude.json`: Claude writes a drive letter both ways.
fn same(a: &str, b: &str) -> bool {
    let key = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_string();
    let (a, b) = (key(a), key(b));
    if cfg!(windows) { a.eq_ignore_ascii_case(&b) } else { a == b }
}

/// The folders with a SKILL.md in `dir`.
fn skills_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("SKILL.md").is_file()).collect();
    out.sort();
    out
}

/// A skill's description, from the top of its SKILL.md.
fn describe(skill: &Path) -> String {
    let text = std::fs::read_to_string(skill.join("SKILL.md")).unwrap_or_default();
    let mut lines = text.lines().skip(1).take_while(|l| l.trim_end() != "---").skip_while(|l| !l.starts_with("description:"));
    let first = lines.next().unwrap_or_default().trim_start_matches("description:").trim();
    let more = lines.take_while(|l| l.starts_with([' ', '\t'])).map(str::trim);
    let first = if matches!(first, ">" | "|" | ">-" | "|-") { "" } else { first };
    std::iter::once(first).chain(more).collect::<Vec<_>>().join(" ").trim().trim_matches(['"', '\'']).to_string()
}

/// A plugin's name, description, what it brings and its MCP servers.
fn plugin(dir: &Path) -> (String, String, (usize, usize, usize, bool, bool), Vec<String>) {
    let m = read(&dir.join(".claude-plugin/plugin.json"));
    let md = |sub: &str| {
        m[sub].as_array().map(Vec::len).unwrap_or_else(|| {
            std::fs::read_dir(dir.join(sub)).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "md")).count()
        })
    };
    let servers = match &m["mcpServers"] {
        Value::String(file) => read(&dir.join(file)),
        Value::Null => read(&dir.join(".mcp.json")),
        own => own.clone(),
    };
    let servers = servers.get("mcpServers").unwrap_or(&servers).as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let hooks = !m["hooks"].is_null() || dir.join("hooks/hooks.json").is_file();
    let holds = (skills_in(&dir.join("skills")).len(), md("agents"), md("commands"), hooks, !servers.is_empty());
    (m["name"].as_str().unwrap_or_default().into(), m["description"].as_str().unwrap_or_default().into(), holds, servers)
}

fn items(home: &Path, cwd: Option<&Path>) -> Vec<Item> {
    let claude = home.join(".claude");
    let user = read(&claude.join("settings.json"));
    let (shared, local) = cwd.map(|c| (read(&c.join(".claude/settings.json")), read(&c.join(LOCAL)))).unwrap_or_default();
    let state = read(&home.join(".claude.json"));
    let mut out = Vec::new();

    // Plugins, and the MCP servers they bring: (id, plugin, on).
    let mut brought = Vec::new();
    let installed = read(&claude.join("plugins/installed_plugins.json"));
    for (id, at) in installed["plugins"].as_object().into_iter().flatten() {
        let here = |p: &&Value| p["scope"] == "user" || cwd.is_some_and(|c| p["projectPath"].as_str().is_some_and(|q| same(q, &c.to_string_lossy())));
        let Some(dir) = at.as_array().into_iter().flatten().find(here).and_then(|p| p["installPath"].as_str()) else { continue };
        let (name, about, holds, servers) = plugin(Path::new(dir));
        let name = if name.is_empty() { id.split('@').next().unwrap().to_string() } else { name };
        let is = |files: &[&Value]| first(files, "enabledPlugins", id).is_some_and(|v| v != &Value::Bool(false));
        let on = is(&[&local, &shared, &user]);
        brought.extend(servers.iter().map(|s| (format!("plugin:{name}:{s}"), name.clone(), on)));
        out.push(Item { kind: "plugin", ids: vec![id.clone()], about, holds, on, default: is(&[&shared, &user]), name, ..Default::default() });
    }

    // By skill name; a plugin's are `plugin:skill`.
    let used = |of: &dyn Fn(&str) -> bool| Some(state["skillUsage"].as_object().into_iter().flatten().filter(|(k, _)| of(k)).filter_map(|(_, v)| v["lastUsedAt"].as_u64()).max().unwrap_or(0));
    for p in &mut out {
        p.used = if p.holds.0 > 0 { used(&|k| k.split_once(':').is_some_and(|(n, _)| n == p.name)) } else { None };
    }

    if let Some(cwd) = cwd {
        let mine: Vec<&Value> = state["projects"].as_object().into_iter().flatten().filter(|(p, _)| same(p, &cwd.to_string_lossy())).map(|(_, v)| v).collect();
        let off: BTreeSet<&str> = [&local, &shared, &user].into_iter().flat_map(denied).chain(mine.iter().flat_map(|p| strings(&p["disabledMcpServers"]))).collect();
        // (id, where from, there at all), then one switch for the same service from several places.
        let mut servers: Vec<(String, String, bool)> = Vec::new();
        let keys = |v: &Value| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
        servers.extend(strings(&state["claudeAiMcpEverConnected"]).map(|s| (s.to_string(), "claude.ai".into(), true)));
        servers.extend(keys(&state["mcpServers"]).into_iter().chain(mine.iter().flat_map(|p| keys(&p["mcpServers"]))).map(|s| (s, "own".into(), true)));
        servers.extend(keys(&read(&cwd.join(".mcp.json"))["mcpServers"]).into_iter().map(|s| (s, "project".into(), true)));
        if state["claudeInChromeDefaultEnabled"] == true {
            servers.push((CHROME.into(), String::new(), true));
        }
        servers.extend(brought);
        let from = out.len();
        for (id, origin, there) in servers {
            let name = if id == CHROME { "Claude in Chrome" } else { id.strip_prefix("claude.ai ").or(id.rsplit(':').next()).unwrap() }.to_string();
            let i = out[from..].iter().position(|m| m.name.eq_ignore_ascii_case(&name)).map(|i| i + from).unwrap_or_else(|| {
                out.push(Item { kind: "mcp", name, default: true, ..Default::default() });
                out.len() - 1
            });
            let m = &mut out[i];
            if m.ids.contains(&id) {
                continue;
            }
            m.on |= there && !off.contains(id.as_str());
            if there {
                m.locked = m.locked.or(if denied(&shared).any(|d| d == id) { Some(".claude/settings.json") } else if denied(&user).any(|d| d == id) { Some("~/.claude/settings.json") } else { None });
                if !origin.is_empty() {
                    m.from.push(origin);
                }
                m.about = "there".into();
            }
            m.ids.push(id);
        }
        // Only from plugins that are off: nothing to turn off.
        out.retain_mut(|m| m.kind != "mcp" || !std::mem::take(&mut m.about).is_empty());
    }

    let mut skill = |name: String, ids: Vec<String>, about: String, from: &str| {
        let is = |files: &[&Value]| ids.iter().any(|id| first(files, "skillOverrides", id).is_none_or(|v| v != "off"));
        let (on, default) = (is(&[&local, &shared, &user]), is(&[&shared, &user]));
        let from = if from.is_empty() { vec![] } else { vec![from.to_string()] };
        let used = used(&|k| ids.iter().any(|id| id == k));
        out.push(Item { kind: "skill", name, ids, about, from, on, default, used, ..Default::default() });
    };
    let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    // A folder with a plugin.json is a plugin of its own (Roost's: Settings, General).
    let own = |p: &PathBuf| !p.join(".claude-plugin").exists();
    for p in skills_in(&claude.join("skills")).into_iter().filter(own) {
        skill(name(&p), vec![name(&p)], describe(&p), "");
    }
    for p in cwd.map(|c| skills_in(&c.join(".claude/skills"))).unwrap_or_default().into_iter().filter(own) {
        skill(name(&p), vec![name(&p)], describe(&p), "project");
    }
    let synced: BTreeSet<String> = std::fs::read_dir(claude.join("skills/synced")).into_iter().flatten().flatten().flat_map(|a| skills_in(&a.path())).map(|p| name(&p)).collect();
    if !synced.is_empty() {
        let about = synced.iter().cloned().collect::<Vec<_>>().join(", ");
        skill("claude.ai".into(), synced.iter().map(|s| format!("{SYNCED}{s}")).collect(), about, "");
    }
    out
}

/// Turn something on or off, in the project or (without one) everywhere.
fn set(home: &Path, cwd: Option<&Path>, kind: &str, ids: &[String], on: bool) -> Result<(), String> {
    let user = home.join(".claude/settings.json");
    let (file, below) = match cwd {
        Some(c) => (c.join(LOCAL), vec![read(&c.join(".claude/settings.json")), read(&user)]),
        None => (user, vec![]),
    };
    let fresh = cwd.is_some() && !file.exists();
    let below: Vec<&Value> = below.iter().collect();
    // Only what differs from the files below is written, so the default still reaches the project.
    let put = |f: &mut Map<String, Value>, key: &str, id: &str, v: Value, same: bool| {
        let all = f.entry(key).or_insert_with(|| json!({}));
        if let Some(all) = all.as_object_mut() {
            if same { all.shift_remove(id) } else { all.insert(id.into(), v) };
        }
        if all.as_object().is_some_and(Map::is_empty) {
            f.shift_remove(key);
        }
    };
    match kind {
        "plugin" => edit(&file, |f| {
            for id in ids {
                let was = first(&below, "enabledPlugins", id).is_some_and(|v| v != &Value::Bool(false));
                put(f, "enabledPlugins", id, on.into(), cwd.is_some() && was == on);
            }
        })?,
        "skill" => edit(&file, |f| {
            for id in ids {
                let was = first(&below, "skillOverrides", id).is_none_or(|v| v != "off");
                put(f, "skillOverrides", id, if on { "on" } else { "off" }.into(), was == on);
            }
        })?,
        "mcp" => {
            let cwd = cwd.ok_or("no project")?;
            edit(&file, |f| {
                let list = f.entry("deniedMcpServers").or_insert_with(|| json!([]));
                if let Some(list) = list.as_array_mut() {
                    list.retain(|d| !ids.iter().any(|id| d["serverName"] == id.as_str()));
                    if !on {
                        list.extend(ids.iter().map(|id| json!({ "serverName": id })));
                    }
                }
                if list.as_array().is_some_and(Vec::is_empty) {
                    f.shift_remove("deniedMcpServers");
                }
            })?;
            // Turned off with /mcp: that has to go too.
            let state = home.join(".claude.json");
            let listed = |p: &Value| strings(&p["disabledMcpServers"]).any(|d| ids.iter().any(|id| id == d));
            let here = |p: &str| same(p, &cwd.to_string_lossy());
            if on && read(&state)["projects"].as_object().into_iter().flatten().any(|(p, v)| here(p) && listed(v)) {
                let _lock = Lock::on(&state)?;
                edit(&state, |f| {
                    for (_, v) in f.get_mut("projects").and_then(Value::as_object_mut).into_iter().flatten().filter(|(p, _)| here(p)) {
                        if let Some(list) = v.get_mut("disabledMcpServers").and_then(Value::as_array_mut) {
                            list.retain(|d| !ids.iter().any(|id| d == id.as_str()));
                        }
                    }
                })?;
            }
        }
        _ => return Err("bad kind".into()),
    }
    if fresh && file.exists() {
        crate::files::git_exclude(cwd.unwrap(), LOCAL);
    }
    Ok(())
}

/// A new worktree starts with the switches of the folder it was made from: their file isn't in git.
pub fn inherit(from: &Path, to: &Path) {
    let old = read(&from.join(LOCAL));
    let keep: Vec<_> = ["enabledPlugins", "skillOverrides", "deniedMcpServers"].into_iter().filter(|k| !old[k].is_null()).collect();
    if !keep.is_empty() && !to.join(LOCAL).exists() && edit(&to.join(LOCAL), |f| f.extend(keep.iter().map(|k| (k.to_string(), old[k].clone())))).is_ok() {
        crate::files::git_exclude(to, LOCAL);
    }
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Measure {
    /// Tokens a new conversation starts with.
    total: u32,
    /// Tokens of each item that is on, by its first id.
    each: std::collections::HashMap<String, u32>,
}

/// `~260`, `< 20`, `1.1k`.
fn tokens(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.starts_with('<') {
        return Some(10);
    }
    let s = s.trim_start_matches('~');
    let (n, by) = match s.strip_suffix(['k', 'm']) {
        Some(n) => (n, if s.ends_with('k') { 1e3 } else { 1e6 }),
        None => (s, 1.0),
    };
    n.trim().parse::<f64>().ok().map(|n| (n * by).round() as u32)
}

/// Read what `/context all` prints: a table of skills, agents and MCP tools with their tokens.
fn weigh(text: &str, items: &[Item]) -> Option<Measure> {
    let total = text.lines().find_map(|l| l.strip_prefix("**Tokens:**")).and_then(|l| tokens(l.split('/').next()?))?;
    let deferred = text.contains("| MCP tools (deferred) |");
    // (table, name, where from, tokens)
    let mut rows = Vec::new();
    let mut table = "";
    for l in text.lines() {
        if let Some(h) = l.strip_prefix("### ") {
            table = h.trim();
        } else if let [_, name, from, n, _] = l.split('|').map(str::trim).collect::<Vec<_>>()[..] {
            // Tools that are looked up on demand only cost their name, about two characters a token.
            let n = if table == "MCP Tools" && deferred { Some((name.len() as f64 * 0.55).round() as u32) } else { tokens(n) };
            rows.extend(n.map(|n| (table, name, from, n)));
        }
    }
    let plain = |s: &str| s.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let each = items.iter().filter(|i| i.on).filter_map(|i| {
        let of = |(table, name, from, _): &&(&str, &str, &str, u32)| match i.kind {
            "plugin" => matches!(*table, "Skills" | "Custom Agents") && name.split_once(':').is_some_and(|(p, _)| p == i.name),
            "mcp" => *table == "MCP Tools" && i.ids.iter().any(|id| plain(id) == plain(from)),
            _ => *table == "Skills" && !from.starts_with("Plugin") && i.ids.iter().any(|id| id.trim_start_matches(SYNCED) == *name && id.starts_with(SYNCED) == (*from == "claude.ai sync")),
        };
        let n: u32 = rows.iter().filter(of).map(|r| r.3).sum();
        (n > 0).then(|| (i.ids[0].clone(), n))
    });
    Some(Measure { total, each: each.collect() })
}

/// What a new conversation there would start with, as Claude Code counts it itself (`/context`):
/// no model is asked, so it uses none of the person's plan.
#[tauri::command]
pub async fn setup_measure(cwd: Option<String>) -> Option<Measure> {
    static ASKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    tauri::async_runtime::spawn_blocking(move || {
        use std::sync::atomic::Ordering::Relaxed;
        if ASKS.load(Relaxed) {
            return None;
        }
        let nowhere = std::env::temp_dir().join("roost-every-project");
        let dir = cwd.map(PathBuf::from).unwrap_or(nowhere);
        if !dir.is_dir() {
            std::fs::create_dir_all(&dir).ok()?;
        }
        let out = crate::agents::claude_in(Some(&dir), &["-p", "/context all", "--output-format", "json", "--no-session-persistence"]).ok()?;
        let out: Value = serde_json::from_str(out.trim()).ok()?;
        let result = out.as_array().and_then(|a| a.last()).unwrap_or(&out);
        // A Claude Code that doesn't know the command here hands it to the model: never again.
        if result["duration_api_ms"].as_u64() != Some(0) {
            ASKS.store(true, Relaxed);
            return None;
        }
        weigh(result["result"].as_str()?, &items(&crate::sessions::home()?, Some(&dir)))
    })
    .await
    .ok()?
}

#[tauri::command]
pub async fn setup_read(cwd: Option<String>) -> Vec<Item> {
    tauri::async_runtime::spawn_blocking(move || crate::sessions::home().map(|h| items(&h, cwd.as_deref().map(Path::new))).unwrap_or_default()).await.unwrap_or_default()
}

#[tauri::command]
pub async fn setup_set(cwd: Option<String>, kind: String, ids: Vec<String>, on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::sessions::home().ok_or("no home folder")?;
        let cwd = cwd.as_deref().map(Path::new);
        if cwd.is_some_and(|c| !c.is_dir()) {
            return Err("the folder is gone".into());
        }
        set(&home, cwd, &kind, &ids, on)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: PathBuf, v: Value) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v.to_string()).unwrap();
    }

    #[test]
    fn switches() {
        let temp = crate::plugin::Temp::new().unwrap();
        let (home, cwd) = (temp.0.join("home"), temp.0.join("shop"));
        let at = home.join("p/maps");
        write(at.join(".claude-plugin/plugin.json"), json!({ "name": "maps", "agents": ["a.md", "b.md"] }));
        write(at.join(".mcp.json"), json!({ "mcpServers": { "maps": {} } }));
        write(at.join("skills/route/SKILL.md"), json!(""));
        write(home.join(".claude/plugins/installed_plugins.json"), json!({ "plugins": { "maps@x": [{ "scope": "user", "installPath": at }] } }));
        write(home.join(".claude/settings.json"), json!({ "model": "opus", "enabledPlugins": { "maps@x": true } }));
        write(home.join(".claude.json"), json!({ "cost": 0.1234567890123456, "mcpServers": { "ads": {} }, "claudeAiMcpEverConnected": ["claude.ai Maps"],
            "projects": { cwd.to_string_lossy().replace('\\', "/"): { "disabledMcpServers": ["ads", "other"] } } }));
        std::fs::create_dir_all(home.join(".claude/skills/tidy")).unwrap();
        std::fs::write(home.join(".claude/skills/tidy/SKILL.md"), "---\nname: tidy\ndescription: >\n  Tidies\n  up.\n---\nText").unwrap();
        write(cwd.join(LOCAL), json!({ "permissions": { "allow": ["Bash(ls)"] } }));

        let see = |name: &str, kind: &str| {
            let all = items(&home, Some(&cwd));
            let i = all.into_iter().find(|i| i.name == name && i.kind == kind).unwrap_or_else(|| panic!("no {name}"));
            (i.on, i.default, i.ids, i.about, i.holds)
        };
        let turn = |kind: &str, ids: &[&str], on: bool| set(&home, Some(&cwd), kind, &ids.iter().map(|s| s.to_string()).collect::<Vec<_>>(), on).unwrap();
        assert_eq!(see("maps", "plugin").4, (1, 2, 0, false, true));
        assert_eq!(see("tidy", "skill").3, "Tidies up.");

        // One switch for the connector and the plugin's server; off with /mcp counts.
        let maps = ["claude.ai Maps", "plugin:maps:maps"];
        assert_eq!((see("Maps", "mcp").0, see("Maps", "mcp").2), (true, maps.map(String::from).to_vec()));
        assert!(!see("ads", "mcp").0);
        turn("mcp", &["ads"], true);
        assert!(see("ads", "mcp").0);
        let state = std::fs::read_to_string(home.join(".claude.json")).unwrap();
        assert!(state.contains("0.1234567890123456") && state.contains("\"other\"") && !home.join(".claude.json.lock").exists());
        turn("mcp", &maps, false);
        assert!(!see("Maps", "mcp").0);

        // Off here only; back to the default leaves nothing behind; the rest of the file stays.
        turn("plugin", &["maps@x"], false);
        turn("skill", &["tidy"], false);
        assert_eq!((see("maps", "plugin").0, see("maps", "plugin").1, see("tidy", "skill").0), (false, true, false));
        assert_eq!(read(&home.join(".claude/settings.json"))["enabledPlugins"]["maps@x"], true);
        turn("plugin", &["maps@x"], true);
        turn("skill", &["tidy"], true);
        turn("mcp", &maps, true);
        assert_eq!(read(&cwd.join(LOCAL)), json!({ "permissions": { "allow": ["Bash(ls)"] } }));

        // Off everywhere, on here.
        set(&home, None, "plugin", &["maps@x".into()], false).unwrap();
        set(&home, None, "skill", &["tidy".into()], false).unwrap();
        assert_eq!(read(&home.join(".claude/settings.json"))["model"], "opus");
        turn("plugin", &["maps@x"], true);
        turn("skill", &["tidy"], true);
        assert_eq!((see("maps", "plugin").0, see("maps", "plugin").1), (true, false));
        assert_eq!((see("tidy", "skill").0, see("tidy", "skill").1), (true, false));

        // A broken file is left alone.
        std::fs::write(cwd.join(LOCAL), "{ broken").unwrap();
        assert!(set(&home, Some(&cwd), "skill", &["tidy".into()], false).is_err());
        assert_eq!(std::fs::read_to_string(cwd.join(LOCAL)).unwrap(), "{ broken");
    }
    #[test]
    fn weighs() {
        let item = |kind, name: &str, ids: &[&str]| Item { kind, name: name.into(), ids: ids.iter().map(|s| s.to_string()).collect(), on: true, ..Default::default() };
        let all = [item("plugin", "maps", &["maps@x"]), item("mcp", "Maps", &["claude.ai Big Maps", "plugin:maps:maps"]), item("skill", "pdf", &["pdf"]), item("skill", "claude.ai", &["anthropic-skills:pdf"])];
        let text = "## Context Usage\n\n**Tokens:** 53.8k / 1m (5%)\n\n| MCP tools (deferred) | 41k | 4% |\n### MCP Tools\n\n| Tool | Server | Tokens |\n|--|--|--|\n| mcp__claude_ai_Big_Maps__find_a_place | claude_ai_Big_Maps | 1.1k |\n### Custom Agents\n| maps:guide | Plugin | 93 |\n| maps | User | 50 |\n### Skills\n| maps:route | Plugin (maps) | ~260 |\n| maps:walk | Plugin (maps) | < 20 |\n| pdf | User | ~40 |\n| pdf | claude.ai sync | ~300 |\n";
        let m = weigh(text, &all).unwrap();
        assert_eq!((m.total, m.each["maps@x"], m.each["claude.ai Big Maps"], m.each["pdf"], m.each["anthropic-skills:pdf"]), (53800, 363, 20, 40, 300));
        assert_eq!(weigh("Type /context", &all), None);
    }

    #[test]
    fn stays_out_of_git() {
        let temp = crate::plugin::Temp::new().unwrap();
        let (home, cwd) = (temp.0.join("home"), temp.0.join("shop"));
        std::fs::create_dir_all(&cwd).unwrap();
        let git = |args: &[&str]| String::from_utf8(std::process::Command::new("git").arg("-C").arg(&cwd).args(args).output().unwrap().stdout).unwrap();
        git(&["init", "-q"]);
        git(&["config", "core.excludesFile", "none"]);
        set(&home, Some(&cwd), "skill", &["tidy".into()], false).unwrap();
        assert!(cwd.join(LOCAL).is_file());
        assert_eq!(git(&["status", "--porcelain", "-uall"]), "");
        // A worktree made from it has the same switches, and nothing else of the file.
        edit(&cwd.join(LOCAL), |f| drop(f.insert("model".into(), "opus".into()))).unwrap();
        inherit(&cwd, &temp.0.join("shop-2"));
        assert_eq!(read(&temp.0.join("shop-2").join(LOCAL)), json!({ "skillOverrides": { "tidy": "off" } }));
    }
}
