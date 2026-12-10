//! Mods: folders in Roost's mods folder, each with a `mod.json` that adds themes, sounds, menu
//! commands or panels. No code of a mod runs inside Roost's page: a command is a program and its
//! arguments, run without a shell and only as its mod.json declares it; a panel is the mod's own
//! page, served from `roostmod://` (`serve`) into a sandboxed frame that talks to Roost by
//! messages only (ModPanel.svelte). Format: docs/mods.md.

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

#[derive(Deserialize, Serialize, Clone)]
pub struct Panel {
    id: String,
    title: String,
    /// Its page, in the mod's folder.
    entry: String,
}

/// Run one of the mod's commands when a conversation finishes ("done") or needs an answer ("input").
#[derive(Deserialize, Serialize, Clone)]
pub struct Hook {
    on: Vec<String>,
    command: String,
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
    #[serde(default)]
    panels: Vec<Panel>,
    #[serde(default)]
    hooks: Vec<Hook>,
    /// What its panels may ask Roost for beyond the basics ("conversations"); others are ignored.
    #[serde(default)]
    permissions: Vec<String>,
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
    panels: Vec<Panel>,
    hooks: Vec<Hook>,
    permissions: Vec<String>,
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
    for h in &m.hooks {
        if h.on.is_empty() || h.on.iter().any(|e| e != "done" && e != "input") || !m.commands.iter().any(|c| c.id == h.command) {
            return Err(format!("hook for \"{}\": \"on\" takes \"done\" and \"input\", and the command must be in \"commands\"", h.command));
        }
    }
    for p in &m.panels {
        if p.id.is_empty() || p.title.is_empty() || !p.entry.ends_with(".html") || inside(dir, &p.entry).is_none() {
            return Err(format!("panel \"{}\": needs an id, a title and an .html page in the mod's folder", p.title));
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
        panels: if ok { m.panels } else { Vec::new() },
        hooks: if ok { m.hooks } else { Vec::new() },
        permissions: if ok { m.permissions.into_iter().filter(|p| PERMISSIONS.contains(&p.as_str())).collect() } else { Vec::new() },
    }
}

/// The permissions this Roost knows (docs/mods.md).
const PERMISSIONS: [&str; 1] = ["conversations"];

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

/// Run one of a mod's commands, as its mod.json has it, with `{cwd}`, `{id}`, `{title}`, `{name}`
/// and `{event}` filled in. Started and left alone: Roost doesn't wait for it.
#[tauri::command]
pub fn mod_run(id: String, command: String, vars: HashMap<String, String>) -> Result<(), String> {
    let dir = mod_dir(&id)?;
    let m: Manifest = serde_json::from_str(std::fs::read_to_string(dir.join("mod.json")).map_err(|e| e.to_string())?.trim_start_matches('\u{feff}'))
        .map_err(|e| e.to_string())?;
    check(&dir, &m)?;
    let c = m.commands.iter().find(|c| c.id == command).ok_or("no such command")?;
    // The ones that don't apply in that menu ({name} for a conversation …) are empty.
    let fill = |s: &str| {
        ["cwd", "id", "title", "name", "event"].iter().fold(s.to_string(), |s, k| s.replace(&format!("{{{k}}}"), vars.get(*k).map_or("", |v| v)))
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

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `roostmod://localhost/<mod>/<file>` (on Windows `http://roostmod.localhost/…`): a file of a
/// mod, for its panel. The page may load only its own mod's files and reach nothing else: no
/// network, not Roost (its frame is sandboxed too).
pub fn serve(request: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    let respond = |status: u16, kind: &str, body: Vec<u8>, csp: Option<String>| {
        let mut r = tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", kind)
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store")
            .header("Access-Control-Allow-Origin", "*");
        if let Some(csp) = csp {
            r = r.header("Content-Security-Policy", csp);
        }
        r.body(body).unwrap_or_default()
    };
    let path = unescape(request.uri().path());
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    let (id, file) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let Some(full) = mod_dir(id).ok().and_then(|d| inside(&d, file)) else {
        return respond(404, "text/plain", b"not found".to_vec(), None);
    };
    let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let kind = match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    };
    // Its own folder only, by address: the frame has no origin of its own ('self' means nothing there).
    // The address as the page sees it: on Windows the webview shows roostmod:// as http://roostmod.localhost.
    let own = if cfg!(windows) { format!("http://roostmod.localhost/{id}/") } else { format!("roostmod://localhost/{id}/") };
    let csp = format!(
        "default-src 'none'; script-src {own} 'unsafe-inline'; style-src {own} 'unsafe-inline'; img-src {own} data: blob:; \
         font-src {own} data:; media-src {own} data: blob:; connect-src {own}; base-uri 'none'; form-action 'none'"
    );
    match std::fs::read(&full) {
        Ok(body) => respond(200, kind, body, Some(csp)),
        Err(_) => respond(404, "text/plain", b"not found".to_vec(), None),
    }
}
