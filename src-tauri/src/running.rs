//! Claude Code processes running anywhere on this machine (Roost, Rex, VS Code, a plain
//! terminal), from the file each one keeps in `~/.claude/sessions/<pid>.json` while it runs.
//! The format is Claude Code's own and undocumented: anything unexpected is skipped.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Serialize, Clone, Debug)]
pub struct Running {
    /// The conversation's id.
    pub id: String,
    pub pid: u32,
    /// Claude's word: idle or busy (others possible).
    pub status: String,
    pub cwd: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionFile {
    pid: u32,
    session_id: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    cwd: String,
}

fn session_files() -> Vec<SessionFile> {
    let Some(dir) = crate::sessions::home().map(|h| h.join(".claude").join("sessions")) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect()
}

/// The pids Claude Code lists as running (some may have ended without tidying up).
pub fn session_pids() -> Vec<u32> {
    session_files().into_iter().map(|f| f.pid).collect()
}

/// Every live Claude process with its conversation, by pid.
pub fn by_pid() -> HashMap<u32, Running> {
    let files = session_files();
    if files.is_empty() {
        return HashMap::new();
    }
    // A file can outlive its process (a crash): keep only pids alive and still Claude.
    let pids: Vec<Pid> = files.iter().map(|f| Pid::from_u32(f.pid)).collect();
    let Ok(mut sys) = System::new() else { return HashMap::new() };
    sys.refresh_processes(ProcessesToUpdate::Some(&pids), true);
    files
        .into_iter()
        .filter(|f| {
            sys.process(Pid::from_u32(f.pid))
                .is_some_and(|p| p.name().to_string_lossy().to_lowercase().contains("claude") || p.name().to_string_lossy().to_lowercase().starts_with("node"))
        })
        .map(|f| (f.pid, Running { id: f.session_id, pid: f.pid, status: f.status, cwd: f.cwd }))
        .collect()
}

/// The command lines of these processes (pid -> arguments), for the ones still running.
pub fn cmdlines(pids: &[u32]) -> HashMap<u32, Vec<String>> {
    let Ok(mut sys) = System::new() else { return HashMap::new() };
    let list: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&list),
        true,
        sysinfo::ProcessRefreshKind::nothing().with_cmd(sysinfo::UpdateKind::Always),
    );
    pids.iter()
        .filter_map(|p| {
            let proc = sys.process(Pid::from_u32(*p))?;
            Some((*p, proc.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect()))
        })
        .collect()
}

/// Whether any process runs under `pid` (a holder with nothing under it is only its waiting screen).
pub fn has_children(pid: u32) -> bool {
    let Ok(mut sys) = System::new() else { return true };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
    sys.processes().values().any(|p| p.parent() == Some(Pid::from_u32(pid)))
}

/// Claude conversations running on this machine right now.
#[tauri::command]
pub async fn claude_running() -> Vec<Running> {
    tauri::async_runtime::spawn_blocking(|| by_pid().into_values().collect()).await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore] // reads this computer's real processes
    fn print_running() {
        for r in super::by_pid().values() {
            println!("{r:?}");
        }
    }
}
