//! Rex, Superlogical's terminal multiplexer: when it is installed, a conversation's terminal
//! can run in Rex instead of Roost (it keeps running when Roost closes, and the Rex app and its
//! iPhone app show it). Everything goes through the `rex` command line: a small Lua script
//! (`rex.lua`) reads every terminal block, its Claude status and foreground pid in one call;
//! the pid tells which conversation it is (see `running.rs`). See ai/rex.md.

use crate::running;
use serde::{Deserialize, Deserializer, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const SCRIPT: &str = include_str!("rex.lua");

/// Where the owner told Roost `rex` is (Rex bar), kept across runs.
fn chosen_file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("roost").join("rex-path.txt"))
}

/// Where `rex` is: ROOST_REX, the place chosen in the Rex bar, PATH, then where its installers
/// put it. Apps started from the Finder or Start menu don't get a shell's PATH, hence the known places.
fn locate() -> Option<PathBuf> {
    if std::env::var_os("ROOST_REX").is_some_and(|v| v == "none") {
        return None; // testing: as if Rex weren't installed
    }
    if let Some(p) = std::env::var_os("ROOST_REX").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Some(p) = chosen_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|s| PathBuf::from(s.trim())) {
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(p) = which::which("rex") {
        return Some(p);
    }
    let mut places: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            let winget = local.join("Microsoft").join("WinGet").join("Packages");
            if let Ok(dirs) = std::fs::read_dir(&winget) {
                for d in dirs.flatten() {
                    if d.file_name().to_string_lossy().starts_with("Superlogical.Rex") {
                        places.push(d.path().join("rex.exe"));
                    }
                }
            }
        }
        if let Some(pf) = std::env::var_os("ProgramFiles").map(PathBuf::from) {
            places.push(pf.join("Rex Server").join("rex.exe"));
            places.push(pf.join("Rex").join("rex.exe"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        places.push("/opt/homebrew/bin/rex".into());
        places.extend(dirs::home_dir().map(|h| h.join(".local/bin/rex")));
        places.push("/usr/local/bin/rex".into());
        for app in ["/Applications/Rex.app", "~/Applications/Rex.app"] {
            let app = PathBuf::from(app.replace('~', &dirs::home_dir().unwrap_or_default().to_string_lossy()));
            places.push(app.join("Contents/MacOS/rex"));
            places.push(app.join("Contents/Resources/bin/rex"));
        }
    }
    places.into_iter().find(|p| p.is_file())
}

/// Run `rex` with `args` (and `input` on stdin); its output, or what it said went wrong. It never
/// starts a server by the way: that is `start_server`'s.
pub(crate) fn rex(args: &[&str], input: Option<&str>) -> Result<String, String> {
    rex_on(None, args, input)
}

/// Rex's own Windows service (`rex server install`) starts by itself, but some two minutes after
/// the boot. A server started before that takes its place: the service then fails, and with it what
/// it was set up with (Tailscale, so the phone).
#[cfg(windows)]
mod service {
    use std::process::Command;
    use std::sync::OnceLock;

    fn ask(program: &str, args: &[&str]) -> Option<String> {
        use std::os::windows::process::CommandExt;
        let path = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join(program);
        let out = Command::new(path).args(args).creation_flags(0x0800_0000).output().ok()?; // CREATE_NO_WINDOW
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The service of whoever runs Roost, if it starts by itself.
    pub fn name() -> Option<&'static str> {
        static NAME: OnceLock<Option<String>> = OnceLock::new();
        NAME.get_or_init(|| {
            let user = ask("whoami.exe", &["/user", "/fo", "csv", "/nh"])?;
            let name = format!("RexServer-{}", user.trim().rsplit(',').next()?.trim_matches('"'));
            (number(&ask("sc.exe", &["qc", &name])?, "START_TYPE") == Some(2)).then_some(name)
        })
        .as_deref()
    }

    /// `        STATE              : 1  STOPPED`
    pub fn number(text: &str, key: &str) -> Option<u32> {
        let line = text.lines().find(|l| l.trim_start().starts_with(key))?;
        line.split_once(':')?.1.split_whitespace().next()?.parse().ok()
    }

    /// It hasn't had its turn since the boot (1077), or is just starting.
    pub fn coming() -> bool {
        let Some(said) = name().and_then(|n| ask("sc.exe", &["query", n])) else { return false };
        number(&said, "WIN32_EXIT_CODE") == Some(1077) || matches!(number(&said, "STATE"), Some(2 | 4))
    }
}
#[cfg(not(windows))]
mod service {
    pub fn coming() -> bool {
        false
    }
}

/// Start Rex's server here, unless one runs; the Windows service that is about to do that is waited for.
fn start_server() -> Result<(), String> {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 240 && service::coming() {
        std::thread::sleep(std::time::Duration::from_secs(2));
        if inner_snapshot().running {
            return Ok(());
        }
    }
    rex(&["server", "start"], None).map(|_| ())
}

/// The same, against another Rex host (`-S <address>`).
pub(crate) fn rex_on(server: Option<&str>, args: &[&str], input: Option<&str>) -> Result<String, String> {
    let path = locate().ok_or("Rex not found")?;
    let mut cmd = Command::new(path);
    if let Some(s) = server {
        cmd.args(["-S", s]);
    }
    if args.first() != Some(&"--autostart=false") {
        cmd.arg("--autostart=false");
    }
    cmd.args(args).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    // A server Rex starts from here inherits this environment: started from a Claude
    // terminal, these would make every Claude in it think it is nested.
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
    let mut child = cmd.spawn().map_err(|e| format!("rex: {e}"))?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("rex: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("rex failed").to_string())
    }
}

/// Lua's JSON writes an empty list as `{}`: read either as a list.
fn list<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(items) => items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        _ => Vec::new(),
    })
}

#[derive(Deserialize)]
struct Snap {
    #[serde(default, deserialize_with = "list")]
    sessions: Vec<SnapSession>,
    #[serde(default, deserialize_with = "list")]
    apps: Vec<String>,
}

#[derive(Deserialize)]
struct SnapSession {
    session_id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default, deserialize_with = "list")]
    blocks: Vec<SnapBlock>,
    #[serde(default, deserialize_with = "list")]
    splits: Vec<Split>,
}

/// A tab split into panes, as Rex lays it out: a tree of `split` (direction, ratio, before,
/// after) down to `block_id`s, passed on as Rex gives it. `focused` is the pane last active.
#[derive(Deserialize, Serialize, Clone)]
pub struct Split {
    window_id: String,
    #[serde(default)]
    focused: Option<String>,
    layout: serde_json::Value,
}

#[derive(Deserialize)]
struct SnapBlock {
    block_id: String,
    #[serde(default)]
    window_id: Option<String>,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default, deserialize_with = "list")]
    status: Vec<StatusRecord>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    program: Option<String>,
    #[serde(default)]
    child_pid: Option<u32>,
    #[serde(default)]
    child_name: Option<String>,
    /// Its window's label: the tab's name.
    #[serde(default)]
    label: Option<String>,
    /// A lazy agent tab's command (rex.lua).
    #[serde(default)]
    tab: Option<Vec<String>>,
    /// The block's own name (a pane's; Rex's default is "shell").
    #[serde(default)]
    block_label: Option<String>,
}

#[derive(Deserialize)]
struct StatusRecord {
    state: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
}

#[derive(Serialize, Default)]
pub struct RexState {
    /// `rex` is installed.
    found: bool,
    /// Where (empty when not found).
    path: String,
    /// Its server is running.
    running: bool,
    /// Not yet: its Windows service starts soon.
    coming: bool,
    /// Rex apps connected that can show a session (Rex for Mac, for Windows, for iPhone).
    apps: usize,
    /// Conversations running in Rex.
    convs: Vec<RexConv>,
    sessions: Vec<RexSession>,
    error: Option<String>,
    /// Tabs that only run an idle shell. After a restart Rex gives each tab back with its name
    /// and folder but runs a plain shell in it: a sleeping conversation's tab comes back like this.
    #[serde(skip)]
    idle: Vec<IdleTab>,
}

struct IdleTab {
    session_id: String,
    block_id: String,
    label: String,
    cwd: String,
}

/// A shell's program name, as Rex reports it (`pwsh.exe`, `zsh`).
fn is_shell(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    matches!(n, "pwsh" | "powershell" | "cmd" | "bash" | "zsh" | "sh" | "fish" | "nu")
}

#[derive(Serialize, Clone)]
pub struct RexConv {
    id: String,
    session_id: String,
    window_id: String,
    block_id: String,
    /// Claude's own word (OSC 7501): idle, working, blocked, done, error.
    state: Option<String>,
    kind: Option<String>,
    /// Roost's holder runs it (see hold.rs): the tab stays while Claude sleeps.
    held: bool,
    /// Held, and Claude isn't running: the tab waits for Enter.
    asleep: bool,
    /// Asleep, and its holder's pid (to check nothing runs under it before swapping it).
    #[serde(skip)]
    holder_pid: Option<u32>,
    /// Held by an earlier Roost's holder: once waiting, the tab can get this Roost's.
    old: bool,
    /// The tab's name.
    label: String,
    cwd: String,
}

#[derive(Serialize)]
pub struct RexSession {
    session_id: String,
    label: String,
    splits: Vec<Split>,
}

fn snapshot() -> RexState {
    let Some(path) = locate() else { return RexState::default() };
    let path = path.to_string_lossy().into_owned();
    let s = inner_snapshot();
    RexState { path, ..s }
}

fn inner_snapshot() -> RexState {
    let raw = match rex(&["--autostart=false", "--timeout", "5s", "do", "-", "op=snapshot"], Some(SCRIPT)) {
        Ok(raw) => raw,
        Err(e) => {
            let running = !(e.contains("not running") || e.contains("no Rex server") || e.contains("cannot find") || e.contains("connecting"));
            return RexState { found: true, running, coming: !running && service::coming(), error: running.then_some(e), ..Default::default() };
        }
    };
    let snap: Snap = match serde_json::from_str(raw.trim()) {
        Ok(s) => s,
        Err(e) => return RexState { found: true, running: true, error: Some(format!("rex: {e}")), ..Default::default() },
    };
    let procs = running::by_pid();
    // Roost's holders say which conversation they hold on their command line.
    let holders: Vec<u32> = snap
        .sessions
        .iter()
        .flat_map(|s| &s.blocks)
        .filter(|b| b.child_name.as_deref().is_some_and(|n| n.starts_with("roost-hold")))
        .filter_map(|b| b.child_pid)
        .collect();
    let held = running::cmdlines(&holders);
    let current = hold_name();
    let stem = |n: &str| n.strip_suffix(".exe").unwrap_or(n).to_ascii_lowercase();
    let mut convs = Vec::new();
    let mut idle = Vec::new();
    for s in &snap.sessions {
        for b in &s.blocks {
            if let (Some(child), Some(fg)) = (&b.child_name, &b.program) {
                if is_shell(child) && child == fg {
                    idle.push(IdleTab {
                        session_id: s.session_id.clone(),
                        block_id: b.block_id.clone(),
                        label: b.label.clone().unwrap_or_default(),
                        cwd: b.cwd.clone().unwrap_or_default(),
                    });
                }
            }
            let status = b.status.first();
            let holder = b.child_pid.and_then(|p| held.get(&p)).and_then(|a| a.get(1)).cloned();
            let id = match b.pid.and_then(|p| procs.get(&p)) {
                Some(conv) => conv.id.clone(),
                None => match &holder {
                    Some(id) => id.clone(),
                    None => continue,
                },
            };
            convs.push(RexConv {
                id,
                session_id: s.session_id.clone(),
                window_id: b.window_id.clone().unwrap_or_default(),
                block_id: b.block_id.clone(),
                state: status.map(|r| r.state.clone()),
                kind: status.and_then(|r| r.kind.clone()),
                held: holder.is_some(),
                asleep: holder.is_some() && status.is_none(),
                holder_pid: holder.as_ref().and(b.child_pid),
                old: holder.is_some() && current.as_ref().is_some_and(|c| b.child_name.as_deref().is_some_and(|n| stem(n) != stem(c))),
                label: b.label.clone().unwrap_or_default(),
                cwd: b.cwd.clone().unwrap_or_default(),
            });
        }
    }
    let sessions = snap
        .sessions
        .into_iter()
        .map(|s| RexSession { session_id: s.session_id, label: s.label.unwrap_or_default(), splits: s.splits })
        .collect();
    RexState { found: true, running: true, apps: snap.apps.len(), convs, sessions, error: None, idle, ..Default::default() }
}

#[tauri::command]
pub async fn rex_state() -> RexState {
    tauri::async_runtime::spawn_blocking(snapshot).await.unwrap_or_default()
}

/// Use the `rex` at `path` (the file, or the folder it is in) from now on; what
/// `rex version` says. An empty path forgets the choice.
fn use_path(path: &str) -> Result<String, String> {
    let file = chosen_file().ok_or("No config folder")?;
    let path = path.trim().trim_matches('"');
    if path.is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(String::new());
    }
    let mut p = PathBuf::from(path);
    if p.is_dir() {
        p = p.join(if cfg!(windows) { "rex.exe" } else { "rex" });
    }
    if !p.is_file() {
        return Err(format!("No such file: {}", p.display()));
    }
    let mut cmd = Command::new(&p);
    cmd.arg("version").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("Can't run it: {e}"))?;
    let version = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").trim().to_string();
    if !out.status.success() || !version.starts_with("rex ") {
        return Err(format!("This doesn't look like rex: {}", p.display()));
    }
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&file, p.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    Ok(version)
}

#[tauri::command]
pub async fn rex_use(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || use_path(&path)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rex_start() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(start_server).await.map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct Opened {
    /// How many Rex apps were asked to show it (0: it runs, but nothing shows it yet).
    shown: usize,
    started: bool,
    session_id: String,
    window_id: String,
    block_id: String,
}

fn select(session_id: &str, window_id: &str, block_id: &str) -> usize {
    let args = [
        "--timeout", "5s", "do", "-", "op=select",
        &format!("session_id={session_id}"), &format!("window_id={window_id}"), &format!("block_id={block_id}"),
    ];
    let shown = rex(&args, Some(SCRIPT))
        .ok()
        .and_then(|o| serde_json::from_str::<serde_json::Value>(o.trim()).ok())
        .and_then(|v| v["shown"].as_u64())
        .unwrap_or(0) as usize;
    #[cfg(target_os = "macos")]
    if shown > 0 {
        let _ = Command::new("open").args(["-a", "Rex"]).spawn(); // bring it to the front
    }
    shown
}

/// This Roost's holder copy's file name (Windows; elsewhere the holder isn't copied). Named by
/// its contents, so a Roost update that leaves the holder as it was leaves the tabs alone too.
fn hold_name() -> Option<String> {
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        use sha2::Digest;
        let src = std::env::current_exe().ok()?.with_file_name("roost-hold.exe");
        let hash = sha2::Sha256::digest(std::fs::read(src).ok()?);
        let short: String = hash.iter().take(6).map(|b| format!("{b:02x}")).collect();
        cfg!(windows).then(|| format!("roost-hold-{short}.exe"))
    })
    .clone()
}

/// The holder Rex terminals run (see hold.rs). Windows keeps a running program's file locked, so
/// a sleeping terminal's holder would stop an update from replacing it: run a copy per version.
fn hold_exe() -> Result<String, String> {
    let name = if cfg!(windows) { "roost-hold.exe" } else { "roost-hold" };
    let src = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(name);
    if !src.is_file() {
        return Err(format!("{name} is missing; try reinstalling Roost"));
    }
    if cfg!(windows) {
        let dir = dirs::data_local_dir().ok_or("No local data folder")?.join("Roost").join("hold");
        let dst = dir.join(hold_name().ok_or("roost-hold.exe is missing")?);
        if !dst.is_file() {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
        }
        // Earlier versions' copies: gone once no Rex tab runs them (a running one can't be deleted).
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if f.path() != dst && f.file_name().to_string_lossy().starts_with("roost-hold-") {
                let _ = std::fs::remove_file(f.path());
            }
        }
        return Ok(dst.to_string_lossy().into_owned());
    }
    Ok(src.to_string_lossy().into_owned())
}

/// Run a conversation in Rex: its block if it already runs there, else a new window in the
/// Rex session named after the workspace (made if missing) running `claude`. With `apps`, every
/// connected Rex app is asked to show it too.
fn open(id: &str, cwd: &str, title: &str, workspace: &str, fresh: bool, apps: bool) -> Result<Opened, String> {
    let mut state = snapshot();
    if !state.found {
        return Err("Rex not found".into());
    }
    if !state.running {
        start_server()?;
        state = snapshot();
    }
    let title = if title.trim().is_empty() { "Claude" } else { title };
    let opened = match state.convs.iter().find(|c| c.id == id) {
        Some(c) => {
            let shown = if apps { select(&c.session_id, &c.window_id, &c.block_id) } else { 0 };
            let (session_id, window_id, block_id) = (c.session_id.clone(), c.window_id.clone(), c.block_id.clone());
            Opened { shown, started: false, session_id, window_id, block_id }
        }
        None => {
            let hold = hold_exe()?;
            let mode = if fresh { "new" } else { "run" };
            new_window(&state, cwd, title, workspace, &[&hold, id, mode], apps)?
        }
    };
    close_leftovers(&state, &opened, cwd, title);
    Ok(opened)
}

/// Close the tabs Rex gave back as a plain shell after a restart for this conversation (same
/// session, name and folder, nothing running in the shell), so it is not there twice. Only
/// after its own tab is open: a session left with no tab would go away.
fn close_leftovers(state: &RexState, opened: &Opened, cwd: &str, title: &str) {
    let same = |a: &str, b: &str| a.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim_end_matches(['\\', '/']));
    for t in &state.idle {
        if t.session_id == opened.session_id && t.block_id != opened.block_id && t.label == title && same(&t.cwd, cwd) {
            let _ = rex(&["block", "close", "-s", &t.session_id, &t.block_id], None);
        }
    }
}

/// A new Rex tab running `cmd` in `cwd`, in the workspace's Rex session (made if missing).
fn new_window(state: &RexState, cwd: &str, title: &str, workspace: &str, cmd: &[&str], apps: bool) -> Result<Opened, String> {
    let mut args: Vec<&str> = match state.sessions.iter().find(|s| s.label == workspace) {
        Some(s) => vec!["window", "new", "-s", &s.session_id, title, "--cwd", cwd, "--json", "--"],
        None => vec!["new", workspace, "--cwd", cwd, "--window", title, "--json", "--"],
    };
    args.extend_from_slice(cmd);
    let out = rex(&args, None)?;
    let v: serde_json::Value = serde_json::from_str(out.trim()).map_err(|e| format!("rex: {e}"))?;
    // `rex new` answers with initial_windows; `rex window new` with the window itself.
    let win = if v["initial_windows"].is_array() { &v["initial_windows"][0] } else { &v };
    let session_id = v["session_id"].as_str().or(win["session_id"].as_str()).unwrap_or_else(|| {
        state.sessions.iter().find(|s| s.label == workspace).map(|s| s.session_id.as_str()).unwrap_or("")
    });
    let window_id = win["window_id"].as_str().unwrap_or("");
    let block_id = win["block_ids"][0].as_str().unwrap_or("");
    let shown = if apps { select(session_id, window_id, block_id) } else { 0 };
    let (session_id, window_id, block_id) = (session_id.to_string(), window_id.to_string(), block_id.to_string());
    Ok(Opened { shown, started: true, session_id, window_id, block_id })
}

/// A plain shell (`argv`) in a new Rex tab.
#[tauri::command]
pub async fn rex_shell(cwd: String, title: String, workspace: String, argv: Vec<String>, apps: bool) -> Result<Opened, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut state = snapshot();
        if !state.found {
            return Err("Rex not found".into());
        }
        if !state.running {
            start_server()?;
            state = snapshot();
        }
        let cmd: Vec<&str> = argv.iter().map(String::as_str).collect();
        new_window(&state, &cwd, &title, &workspace, &cmd, apps)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rex_open(id: String, cwd: String, title: String, workspace: String, fresh: bool, apps: bool) -> Result<Opened, String> {
    tauri::async_runtime::spawn_blocking(move || open(&id, &cwd, &title, &workspace, fresh, apps))
        .await
        .map_err(|e| e.to_string())?
}

/// A waiting tab held by an earlier Roost's holder gets this Roost's: a new tab with the same
/// name, folder and session, waiting the same way, then the old one closes (Rex can't swap the
/// program inside a tab). Nothing runs in it, so nothing is lost; the tab moves to the end.
#[tauri::command]
pub async fn rex_rehold(id: String) -> Result<(), String> {
    // A test copy of Roost (ROOST_INSTANCE) leaves the real Roost's tabs alone: its own holder
    // differs, and the two would swap the tabs back and forth.
    if std::env::var_os("ROOST_INSTANCE").is_some() {
        return Err("a test instance doesn't swap tabs".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = snapshot();
        // On Windows Rex names the holder as the program in front even while Claude (or the shell
        // `q` opens) runs under it: only a holder with nothing under it is just waiting.
        let c = state.convs.iter().find(|c| c.id == id && c.asleep && c.old).ok_or("not an earlier holder asleep")?;
        if c.holder_pid.is_none_or(running::has_children) {
            return Err("something runs in this tab".into());
        }
        let workspace = state.sessions.iter().find(|s| s.session_id == c.session_id).map(|s| s.label.clone()).ok_or("no session")?;
        // Already done once, but the old tab didn't close: only close it now.
        if !state.convs.iter().any(|x| x.id == id && x.held && !x.old) {
            let hold = hold_exe()?;
            new_window(&state, &c.cwd, &c.label, &workspace, &[&hold, &id, "wait"], false)?;
        }
        rex(&["block", "close", "-s", &c.session_id, &c.block_id], None).map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Before hibernating a conversation (closing its Rex tab): it is asleep there and only the
/// waiting screen runs in the tab (not Claude, not the shell `q` opens). Gives the tab.
#[tauri::command]
pub async fn rex_only_waiting(id: String) -> Result<(String, String), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = snapshot();
        let c = state.convs.iter().find(|c| c.id == id && c.asleep).ok_or("not asleep in Rex")?;
        if c.holder_pid.is_none_or(running::has_children) {
            return Err("something runs in this tab".into());
        }
        Ok((c.session_id.clone(), c.block_id.clone()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What a terminal on another Rex host shows, as text.
pub(crate) fn capture(endpoint: &str, block: &str) -> Result<String, String> {
    rex_on(Some(endpoint), &["--timeout", "8s", "capture", "-b", block, "--trim", "--unwrap"], None)
}

/// Another Rex host this machine's Rex knows (`rex hosts`), such as the Mac's server.
#[derive(Serialize)]
pub struct Host {
    label: String,
    endpoint: String,
}

#[tauri::command]
pub async fn rex_hosts() -> Vec<Host> {
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(out) = rex(&["--autostart=false", "hosts", "list", "--json"], None) else { return Vec::new() };
        let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap_or_default();
        v["hosts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|h| {
                let label = h["host"]["label"].as_str()?.to_string();
                let endpoint = h["host"]["endpoints"][0].as_str()?.to_string();
                Some(Host { label, endpoint })
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

#[derive(Serialize)]
pub struct RemoteTerm {
    block_id: String,
    window_id: String,
    title: String,
    /// The tab's name.
    label: String,
    cwd: String,
    program: String,
    state: Option<String>,
    kind: Option<String>,
    /// When Claude reported that state.
    since: Option<String>,
    /// A lazy agent tab (such as claude-tab): the command that starts it again. With no
    /// state, it waits for Enter (asleep).
    tab: Option<Vec<String>>,
    /// The pane's own name (Rex's default is "shell"), which Roost gives a pane it splits in.
    block_label: String,
}

#[derive(Serialize)]
pub struct RemoteSession {
    session_id: String,
    label: String,
    terms: Vec<RemoteTerm>,
    splits: Vec<Split>,
}

#[derive(Serialize)]
pub struct Remote {
    online: bool,
    sessions: Vec<RemoteSession>,
    error: Option<String>,
}

/// The terminals on another Rex host. Roost can't see that machine's conversations, so it shows
/// the terminals themselves: title, folder, program, Claude's state.
#[tauri::command]
pub async fn rex_remote(endpoint: String) -> Remote {
    tauri::async_runtime::spawn_blocking(move || {
        let args = ["--timeout", "6s", "do", "-", "op=snapshot"];
        let raw = match rex_on(Some(&endpoint), &args, Some(SCRIPT)) {
            Ok(raw) => raw,
            Err(e) => return Remote { online: false, sessions: Vec::new(), error: Some(e) },
        };
        let snap: Snap = match serde_json::from_str(raw.trim()) {
            Ok(s) => s,
            Err(e) => return Remote { online: true, sessions: Vec::new(), error: Some(format!("rex: {e}")) },
        };
        let sessions = snap
            .sessions
            .into_iter()
            .map(|s| RemoteSession {
                session_id: s.session_id,
                label: s.label.unwrap_or_default(),
                terms: s
                    .blocks
                    .into_iter()
                    .map(|b| {
                        let status = b.status.first();
                        RemoteTerm {
                            block_id: b.block_id,
                            window_id: b.window_id.unwrap_or_default(),
                            title: b.title.unwrap_or_default(),
                            label: b.label.unwrap_or_default(),
                            cwd: b.cwd.unwrap_or_default(),
                            program: b.program.unwrap_or_default(),
                            state: status.map(|r| r.state.clone()),
                            kind: status.and_then(|r| r.kind.clone()),
                            since: status.and_then(|r| r.updated_at.clone()),
                            tab: b.tab,
                            block_label: b.block_label.unwrap_or_default(),
                        }
                    })
                    .collect(),
                splits: s.splits,
            })
            .collect();
        Remote { online: true, sessions, error: None }
    })
    .await
    .unwrap_or(Remote { online: false, sessions: Vec::new(), error: None })
}

/// A new tab in a session on another Rex host, running `argv` in `cwd` (or that host's shell).
/// It opens behind the tab shown there, so that machine's screen stays as it is.
#[tauri::command]
pub async fn rex_remote_window(endpoint: String, session_id: String, label: String, cwd: String, argv: Vec<String>) -> Result<Opened, String> {
    tauri::async_runtime::spawn_blocking(move || {
        remote_window(&endpoint, &session_id, &label, &cwd, &argv.iter().map(String::as_str).collect::<Vec<_>>())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn remote_window(endpoint: &str, session_id: &str, label: &str, cwd: &str, argv: &[&str]) -> Result<Opened, String> {
    let mut args = vec!["--timeout", "8s", "window", "new", "-s", session_id];
    if !label.is_empty() {
        args.push(label);
    }
    args.extend(["--focus=false", "--json"]);
    if !cwd.is_empty() {
        args.extend(["--cwd", cwd]);
    }
    if !argv.is_empty() {
        // Its shell's startup files too, as in a tab opened there by hand (PATH and the like).
        args.extend(["--interactive", "--"]);
        args.extend(argv);
    }
    let out = rex_on(Some(endpoint), &args, None)?;
    let v: serde_json::Value = serde_json::from_str(out.trim()).map_err(|e| format!("rex: {e}"))?;
    let window_id = v["window_id"].as_str().unwrap_or("").to_string();
    let block_id = v["block_ids"][0].as_str().unwrap_or("").to_string();
    if block_id.is_empty() {
        return Err("rex: no new tab".into());
    }
    Ok(Opened { shown: 0, started: true, session_id: session_id.into(), window_id, block_id })
}

const ACTION_START: &str = "-- >>> roost";
const ACTION_END: &str = "-- <<< roost";
const ACTION: &str = r#"-- >>> roost (added by Roost: "Open in Roost" in the command palette; delete this block to remove it)
rex.action{
  name = "roost_open",
  title = "Open in Roost",
  description = "Show this Claude conversation in Roost",
  keywords = "roost claude chat files diff",
  run = function(ctx)
    if not (ctx.session_id and ctx.block_id) then return end
    rex.call("session.attach", { session_id = ctx.session_id })
    local p = rex.call("block.method", { session_id = ctx.session_id, block_id = ctx.block_id, method = "process", args = {} })
    local pid = p and p.foreground and p.foreground.pid
    if not pid then return end
    local url = "roost://open?pid=" .. pid
    if package.config:sub(1, 1) == "\\" then
      rex.exec({ "cmd", "/c", "start", "", url })
    else
      rex.exec({ "open", url })
    end
  end,
}
-- <<< roost
"#;

/// Rex's configuration file: REX_CONFIG, else rex/init.lua in the config directory.
fn config_file() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("REX_CONFIG") {
        return Some(PathBuf::from(p));
    }
    #[cfg(windows)]
    let dir = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".config")));
    dir.map(|d| d.join("rex").join("init.lua"))
}

/// Whether Rex's command palette has "Open in Roost".
#[tauri::command]
pub fn rex_action_installed() -> bool {
    config_file().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|s| s.contains(ACTION_START))
}

/// Add "Open in Roost" to Rex's command palette: a marked block at the end of init.lua (the
/// rest of the file is left as it is), then a config reload.
#[tauri::command]
pub async fn rex_install_action() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let path = config_file().ok_or("Rex's config folder not found")?;
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let new = match (old.find(ACTION_START), old.find(ACTION_END)) {
            (Some(a), Some(b)) if b > a => format!("{}{}{}", &old[..a], ACTION.trim_end(), &old[b + ACTION_END.len()..]),
            _ => format!("{}{}{}", old, if old.is_empty() || old.ends_with('\n') { "\n" } else { "\n\n" }, ACTION),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, new).map_err(|e| e.to_string())?;
        let _ = rex(&["--autostart=false", "config", "reload"], None);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn reads_a_service() {
        let said = "\r\nSERVICE_NAME: RexServer-S-1 \r\n        TYPE               : 10  WIN32_OWN_PROCESS  \r\n        STATE              : 1  STOPPED \r\n        WIN32_EXIT_CODE    : 1077  (0x435)\r\n        SERVICE_EXIT_CODE  : 0  (0x0)\r\n";
        assert_eq!((service::number(said, "STATE"), service::number(said, "WIN32_EXIT_CODE"), service::number(said, "PID")), (Some(1), Some(1077), None));
    }

    /// This computer's own service: `cargo test --lib this_service -- --ignored --nocapture`.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn this_service() {
        println!("{:?} coming: {}", service::name(), service::coming());
    }

    #[test]
    fn empty_lists_from_lua() {
        let s: Snap = serde_json::from_str(r#"{"sessions":[{"session_id":"s","blocks":{}}],"apps":{}}"#).unwrap();
        assert_eq!(s.sessions.len(), 1);
        assert!(s.sessions[0].blocks.is_empty() && s.apps.is_empty());
    }

    #[test]
    #[ignore] // needs a Rex server (ROOST_REX=path\to\rex.exe)
    fn print_state() {
        println!("{}", serde_json::to_string_pretty(&snapshot()).unwrap());
    }
}
