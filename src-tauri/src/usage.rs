//! What Roost's own work uses on this machine: Roost (with its web view and terminals), the Rex
//! server (with its shells), and Claude Code (with what it starts: MCP servers, commands).
//! Nothing else is looked at. Measured every 5 s while it is on; the last two hours are kept
//! for the chart in Settings.
//!
//! Light on purpose: each round lists the processes once (names and parents only), then reads
//! memory and CPU for the few that belong to these three.

use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const EVERY: Duration = Duration::from_secs(5);
const KEEP: usize = 2 * 60 * 60 / 5;

#[derive(Serialize, Clone, Copy, Default)]
pub struct Group {
    /// Resident memory, in bytes (shared pages count in each process, as in Task Manager's sum).
    mem: u64,
    /// Percent of the whole machine (all cores together).
    cpu: f32,
    /// Processes; for Claude, its conversations.
    n: u32,
}

#[derive(Serialize, Clone)]
pub struct Sample {
    /// Milliseconds since 1970.
    t: u64,
    roost: Group,
    rex: Group,
    claude: Group,
    /// The machine's memory in use and in all, in bytes.
    used: u64,
    total: u64,
}

static ON: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

fn history() -> &'static Mutex<VecDeque<Sample>> {
    static H: OnceLock<Mutex<VecDeque<Sample>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Measure or stop measuring (the setting). The first call starts the measuring thread.
#[tauri::command]
pub fn usage_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if on && !STARTED.swap(true, Ordering::Relaxed) {
        std::thread::spawn(run);
    }
}

/// The samples newer than `since` (ms since 1970; 0 for all that are kept).
#[tauri::command]
pub fn usage(since: u64) -> Vec<Sample> {
    history().lock().map(|h| h.iter().filter(|s| s.t > since).cloned().collect()).unwrap_or_default()
}

fn run() {
    let Ok(mut sys) = System::new() else { return };
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
    loop {
        if ON.load(Ordering::Relaxed) {
            let s = sample(&mut sys, cores);
            if let Ok(mut h) = history().lock() {
                h.push_back(s);
                while h.len() > KEEP {
                    h.pop_front();
                }
            }
        }
        std::thread::sleep(EVERY);
    }
}

fn sample(sys: &mut System, cores: f32) -> Sample {
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut kids: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, p) in sys.processes() {
        if let Some(parent) = p.parent() {
            kids.entry(parent).or_default().push(*pid);
        }
    }
    let named = |want: &[&str]| -> Vec<Pid> {
        sys.processes()
            .iter()
            .filter(|(_, p)| want.contains(&p.name().to_string_lossy().to_lowercase().as_str()))
            .map(|(pid, _)| *pid)
            .collect()
    };
    // Claude: the processes Claude Code lists in ~/.claude/sessions (an npm install runs as node),
    // and any claude program.
    let mut claude: Vec<Pid> = crate::running::session_pids().into_iter().map(Pid::from_u32).filter(|p| sys.process(*p).is_some()).collect();
    for p in named(&["claude.exe", "claude"]) {
        if !claude.contains(&p) {
            claude.push(p);
        }
    }
    // A claude started by another claude (a subagent's shell, say) is the same conversation's.
    let conversations = claude.iter().filter(|p| !claude.contains(&sys.process(**p).and_then(|x| x.parent()).unwrap_or(Pid::from_u32(0)))).count();
    let rex = named(&["rex.exe", "rex"]);
    let roost = [Pid::from_u32(std::process::id())];

    // Each process belongs to the first of Claude, Rex, Roost found above it.
    let mut group: HashMap<Pid, usize> = HashMap::new();
    for (g, roots) in [(2, &claude[..]), (1, &rex[..]), (0, &roost[..])] {
        let mut stack = roots.to_vec();
        while let Some(p) = stack.pop() {
            if group.contains_key(&p) {
                continue;
            }
            group.insert(p, g);
            if let Some(k) = kids.get(&p) {
                stack.extend(k);
            }
        }
    }
    let pids: Vec<Pid> = group.keys().copied().collect();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), false, ProcessRefreshKind::nothing().with_memory().with_cpu());
    let mut sums = [Group::default(); 3];
    for (pid, g) in &group {
        if let Some(p) = sys.process(*pid) {
            sums[*g].mem += p.memory();
            sums[*g].cpu += p.cpu_usage() / cores;
            sums[*g].n += 1;
        }
    }
    sums[2].n = conversations as u32;
    sys.refresh_memory();
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    Sample { t, roost: sums[0], rex: sums[1], claude: sums[2], used: sys.used_memory(), total: sys.total_memory() }
}
