//! Claude Code's background sessions (`claude --bg`, or ← while Claude is busy, which carries the
//! conversation on as a copy): they run under `claude daemon`, not in a terminal. `claude agents
//! --json --all` lists them (a stopped one stays listed, without a process), `claude attach`
//! shows one in a terminal (starting it again if stopped), `claude stop` ends its process and
//! keeps the conversation, `claude rm` takes it off the list.

use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct Agent {
    /// The short id `claude attach` takes.
    id: Option<String>,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    name: String,
    /// busy or idle; none once stopped.
    status: Option<String>,
    /// working, blocked or done.
    state: Option<String>,
    /// None once stopped.
    pid: Option<u32>,
}

fn claude(args: &[&str]) -> Result<String, String> {
    claude_in(None, args)
}

/// Run Claude Code's command line, in a folder, and take what it prints.
pub(crate) fn claude_in(dir: Option<&std::path::Path>, args: &[&str]) -> Result<String, String> {
    let path = which::which("claude").map_err(|e| format!("claude: {e}"))?;
    let mut cmd = Command::new(path);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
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
    let out = cmd.output().map_err(|e| format!("claude: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The background sessions, running or stopped.
#[tauri::command]
pub async fn claude_agents() -> Vec<Agent> {
    tauri::async_runtime::spawn_blocking(|| {
        let Ok(out) = claude(&["agents", "--json", "--all"]) else { return Vec::new() };
        let list: Vec<Agent> = serde_json::from_str(out.trim()).unwrap_or_default();
        list.into_iter().filter(|a| a.kind == "background" && a.id.is_some()).collect()
    })
    .await
    .unwrap_or_default()
}

/// `claude stop <id>` (its process ends, the conversation stays) or `claude rm <id>`.
#[tauri::command]
pub async fn claude_agent(cmd: String, id: String) -> Result<(), String> {
    if cmd != "stop" && cmd != "rm" {
        return Err("not a background-session command".into());
    }
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("not a background-session id".into());
    }
    tauri::async_runtime::spawn_blocking(move || claude(&[&cmd, &id]).map(|_| ()))
        .await
        .map_err(|e| e.to_string())?
}
