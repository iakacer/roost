//! Mods: folders in Roost's mods folder, each with a `mod.json` that adds themes, sounds or menu
//! commands. Data only: no code of a mod runs inside Roost. A command is a program and its
//! arguments, run without a shell, and only as its mod.json declares it. Format: docs/mods.md.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The mods API this Roost speaks. A change that would break a mod gets a new number.
const API: u32 = 1;

/// `%APPDATA%\Roost\mods` (a test instance: `ROOST_MODS`).
fn mods_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("ROOST_MODS") {
        return Some(PathBuf::from(d));
    }
    dirs::config_dir().map(|d| d.join("Roost").join("mods"))
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Theme {
    id: String,
    name: String,
    bg: String,
    panel: String,
    raised: String,
    line: String,
    line2: String,
    fg: String,
    fg2: String,
    fg3: String,
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Sounds {
    done: Option<String>,
    input: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct ModCommand {
    id: String,
    label: String,
    /// "conversation" and/or "workspace": the menus it shows in.
    #[serde(rename = "in")]
    menus: Vec<String>,
    run: Vec<String>,
}

#[derive(Deserialize)]
struct Manifest {
    api: u32,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    /// The oldest Roost it works with: ">=0.15.0".
    #[serde(default)]
    roost: String,
    #[serde(default)]
    themes: Vec<Theme>,
    #[serde(default)]
    sounds: Sounds,
    #[serde(default)]
    commands: Vec<ModCommand>,
}

#[derive(Serialize, Default)]
pub struct Mod {
    id: String,
    name: String,
    version: String,
    description: String,
    author: String,
    /// Why it can't be used (then nothing of it is).
    error: Option<String>,
    themes: Vec<Theme>,
    sounds: Sounds,
    commands: Vec<ModCommand>,
}

#[derive(Serialize)]
pub struct ModList {
    dir: String,
    mods: Vec<Mod>,
}

fn version(v: &str) -> Vec<u64> {
    v.trim().split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// A file the mod names: inside its folder, and there.
fn inside(dir: &Path, file: &str) -> Option<PathBuf> {
    let p = Path::new(file);
    if p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    let full = dir.join(p);
    full.is_file().then_some(full)
}

fn is_colour(c: &str) -> bool {
    let h = c.strip_prefix('#').unwrap_or("");
    matches!(h.len(), 3 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit())
}

fn check(dir: &Path, m: &Manifest) -> Result<(), String> {
    if m.api != API {
        return Err(format!("made for mods API {}; this Roost has API {API}", m.api));
    }
    if let Some(min) = m.roost.trim().strip_prefix(">=") {
        if version(env!("CARGO_PKG_VERSION")) < version(min) {
            return Err(format!("needs Roost {} or newer", min.trim()));
        }
    }
    for t in &m.themes {
        let colours = [&t.bg, &t.panel, &t.raised, &t.line, &t.line2, &t.fg, &t.fg2, &t.fg3];
        if t.id.is_empty() || colours.iter().any(|c| !is_colour(c)) {
            return Err(format!("theme \"{}\": every colour must look like #1a1b1c", t.name));
        }
    }
    for f in [&m.sounds.done, &m.sounds.input].into_iter().flatten() {
        if inside(dir, f).is_none() {
            return Err(format!("sound \"{f}\" isn't in the mod's folder"));
        }
    }
    for c in &m.commands {
        if c.id.is_empty() || c.label.is_empty() || c.run.first().is_none_or(|p| p.trim().is_empty()) {
            return Err("every command needs an id, a label and something to run".into());
        }
    }
    Ok(())
}

fn read(dir: &Path) -> Mod {
    let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let text = match std::fs::read_to_string(dir.join("mod.json")) {
        Ok(t) => t,
        Err(_) => return Mod { name: id.clone(), id, error: Some("no mod.json".into()), ..Default::default() },
    };
    let m: Manifest = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(m) => m,
        Err(e) => return Mod { name: id.clone(), id, error: Some(format!("mod.json: {e}")), ..Default::default() },
    };
    let error = check(dir, &m).err();
    let ok = error.is_none();
    Mod {
        id,
        name: m.name,
        version: m.version,
        description: m.description,
        author: m.author,
        error,
        themes: if ok { m.themes } else { Vec::new() },
        sounds: if ok { m.sounds } else { Sounds::default() },
        commands: if ok { m.commands } else { Vec::new() },
    }
}

/// Every mod in the folder, sorted by folder name; the folder itself.
#[tauri::command]
pub fn mods_list() -> ModList {
    let Some(dir) = mods_dir() else { return ModList { dir: String::new(), mods: Vec::new() } };
    let mut mods: Vec<Mod> = std::fs::read_dir(&dir)
        .map(|r| r.flatten().filter(|e| e.path().is_dir()).map(|e| read(&e.path())).collect())
        .unwrap_or_default();
    mods.sort_by(|a, b| a.id.to_lowercase().cmp(&b.id.to_lowercase()));
    ModList { dir: dir.to_string_lossy().into_owned(), mods }
}

fn mod_dir(id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.contains(['/', '\\']) || id.starts_with('.') {
        return Err("bad mod id".into());
    }
    let dir = mods_dir().ok_or("no mods folder")?.join(id);
    if dir.is_dir() { Ok(dir) } else { Err("mod not found".into()) }
}

/// One of a mod's files (a sound), as bytes: at most 10 MB.
#[tauri::command]
pub fn mod_file(id: String, file: String) -> Result<tauri::ipc::Response, String> {
    let path = inside(&mod_dir(&id)?, &file).ok_or("file not in the mod's folder")?;
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 10 << 20 {
        return Err("file over 10 MB".into());
    }
    std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

/// Run one of a mod's commands, as its mod.json has it, with `{cwd}`, `{id}`, `{title}` and
/// `{name}` filled in. Started and left alone: Roost doesn't wait for it.
#[tauri::command]
pub fn mod_run(id: String, command: String, vars: HashMap<String, String>) -> Result<(), String> {
    let dir = mod_dir(&id)?;
    let m: Manifest = serde_json::from_str(std::fs::read_to_string(dir.join("mod.json")).map_err(|e| e.to_string())?.trim_start_matches('\u{feff}'))
        .map_err(|e| e.to_string())?;
    check(&dir, &m)?;
    let c = m.commands.iter().find(|c| c.id == command).ok_or("no such command")?;
    // The ones that don't apply in that menu ({name} for a conversation …) are empty.
    let fill = |s: &str| {
        ["cwd", "id", "title", "name"].iter().fold(s.to_string(), |s, k| s.replace(&format!("{{{k}}}"), vars.get(*k).map_or("", |v| v)))
    };
    let program = fill(&c.run[0]);
    // A bare name is looked for on PATH (with .exe, .cmd …); a path is used as it is.
    let found = which::which(&program).unwrap_or_else(|_| PathBuf::from(&program));
    let mut cmd = Command::new(found);
    cmd.args(c.run[1..].iter().map(|a| fill(a)));
    if let Some(cwd) = vars.get("cwd").filter(|d| Path::new(d).is_dir()) {
        cmd.current_dir(cwd);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashing up; a program's own windows still show
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("{program}: {e}"))
}

/// Open the mods folder (made first if it isn't there yet).
#[tauri::command]
pub fn mods_open_folder(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = mods_dir().ok_or("no mods folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}
