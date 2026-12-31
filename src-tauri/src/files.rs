//! Files of a conversation's folder, for the file panel: list a folder, read and save a file,
//! and what git says changed (status, and a file's last committed text for the diff).

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

/// Bigger files are not opened in the editor.
const MAX_OPEN: u64 = 5 * 1024 * 1024;
/// More changed files than this are cut off (an un-ignored build folder, say).
const MAX_CHANGES: usize = 2000;

#[derive(Serialize)]
pub struct Entry {
    name: String,
    path: String,
    dir: bool,
}

#[derive(Serialize)]
pub struct Opened {
    text: String,
    mtime: u64,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Change {
    path: String,
    /// M modified, A added, D deleted, R renamed, U untracked, C conflict.
    status: char,
}

fn mtime(p: &Path) -> Result<u64, String> {
    let m = std::fs::metadata(p).map_err(|e| e.to_string())?.modified().map_err(|e| e.to_string())?;
    Ok(m.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
}

/// One folder's entries, folders first, `.git` left out.
#[tauri::command]
pub async fn fs_list(dir: String) -> Result<Vec<Entry>, String> {
    let mut out: Vec<Entry> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                return None;
            }
            let path = e.path();
            let dir = std::fs::metadata(&path).map(|m| m.is_dir()).unwrap_or(false);
            Some(Entry { name, path: path.to_string_lossy().into_owned(), dir })
        })
        .collect();
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

#[tauri::command]
pub async fn fs_read(path: String) -> Result<Opened, String> {
    let p = Path::new(&path);
    let size = std::fs::metadata(p)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => format!("The file is gone (deleted or moved): {path}"),
            _ => e.to_string(),
        })?
        .len();
    if size > MAX_OPEN {
        return Err(format!("The file is too big ({} MB) to open in the editor", size / 1024 / 1024));
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return Err("A binary file can't be opened in the editor".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "Not UTF-8 text, so it can't be opened in the editor".to_string())?;
    Ok(Opened { text, mtime: mtime(p)? })
}

/// Modification times (ms) of open files, `None` when a file is gone.
#[tauri::command]
pub async fn fs_stat(paths: Vec<String>) -> Vec<Option<u64>> {
    paths.iter().map(|p| mtime(Path::new(p)).ok()).collect()
}

/// Types a click opens in their app. Anything else is shown in its folder instead: the path comes
/// from what a program printed, and opening a script (.bat, .js, .py) or a shortcut runs it.
const OPENS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "svg", "pdf", "txt", "md", "log", "csv", "json", "html", "htm",
    "mp4", "webm", "mov", "mp3", "wav", "docx", "xlsx", "pptx",
];

fn opens(p: &Path) -> bool {
    p.extension().is_some_and(|e| OPENS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// On a disk of this computer. A network path (`\\host\share`) would sign in to that host.
fn local(p: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        matches!(p.components().next(), Some(Component::Prefix(x)) if matches!(x.kind(), Prefix::Disk(_))) && p.is_absolute()
    }
    #[cfg(not(windows))]
    p.is_absolute()
}

/// A file or folder clicked in a terminal: opened in its app, or shown in its folder (`reveal`).
#[tauri::command]
pub async fn open_file(app: tauri::AppHandle, path: String, reveal: bool) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = Path::new(&path);
    if !local(p) {
        return Err(format!("not a file on this computer: {path}"));
    }
    if !p.exists() {
        return Err(format!("no longer there: {path}"));
    }
    if !reveal && (p.is_dir() || opens(p)) {
        app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
    } else {
        app.opener().reveal_item_in_dir(p).map_err(|e| e.to_string())
    }
}

/// Save a file. With `expected`, refuse if the file changed on disk since it was read.
#[tauri::command]
pub async fn fs_write(path: String, text: String, expected: Option<u64>) -> Result<u64, String> {
    let p = Path::new(&path);
    if let Some(t) = expected {
        if mtime(p).map(|m| m != t).unwrap_or(false) {
            return Err("changed".into());
        }
    }
    std::fs::write(p, text).map_err(|e| e.to_string())?;
    mtime(p)
}

fn git(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    git_run(dir, args).ok()
}

/// git's output, or what it said went wrong.
fn git_run(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub(crate) fn git_text(dir: &Path, args: &[&str]) -> Option<String> {
    git(dir, args).map(|o| String::from_utf8_lossy(&o).trim().to_string()).filter(|s| !s.is_empty())
}

/// Keep a file Roost makes in someone's repository out of its commits, without touching a file of
/// theirs: `.git/info/exclude` is this clone's own.
pub fn git_exclude(dir: &Path, file: &str) {
    if git_text(dir, &["rev-parse", "--is-inside-work-tree"]).as_deref() != Some("true") || git_run(dir, &["check-ignore", "-q", file]).is_ok() {
        return;
    }
    let Some(list) = git_text(dir, &["rev-parse", "--git-path", "info/exclude"]).map(|p| dir.join(p)) else { return };
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    let gap = if old.is_empty() || old.ends_with('\n') { "" } else { "\n" };
    let _ = std::fs::create_dir_all(list.parent().unwrap());
    let _ = std::fs::write(&list, format!("{old}{gap}**/{file}\n"));
}

#[derive(Serialize)]
pub struct Worktree {
    path: String,
    /// None when its HEAD is detached.
    branch: Option<String>,
    /// The folder the panel shows.
    current: bool,
}

#[derive(Serialize)]
pub struct Commit {
    hash: String,
    subject: String,
    /// Seconds since 1970: the page writes it like every other time.
    when: i64,
}

#[derive(Serialize)]
pub struct GitInfo {
    root: String,
    /// None when HEAD is detached.
    branch: Option<String>,
    upstream: Option<String>,
    ahead: u32,
    behind: u32,
    worktrees: Vec<Worktree>,
    log: Vec<Commit>,
}

/// `git worktree list --porcelain`: a block of lines per worktree.
fn parse_worktrees(out: &str, root: &str) -> Vec<Worktree> {
    out.split("\n\n")
        .filter_map(|block| {
            let mut path = None;
            let mut branch = None;
            for l in block.lines() {
                if let Some(p) = l.strip_prefix("worktree ") {
                    path = Some(if cfg!(windows) { p.replace('/', "\\") } else { p.to_string() });
                } else if let Some(b) = l.strip_prefix("branch ") {
                    branch = Some(b.trim_start_matches("refs/heads/").to_string());
                }
            }
            let path = path?;
            Some(Worktree { current: key(&path) == key(root), path, branch })
        })
        .collect()
}

/// The repo `cwd` is in: branch, how far from its upstream, its worktrees and latest commits.
#[tauri::command]
pub async fn git_info(cwd: String) -> Option<GitInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(&cwd);
        let mut root = git_text(&dir, &["rev-parse", "--show-toplevel"])?;
        if cfg!(windows) {
            root = root.replace('/', "\\");
        }
        let upstream = git_text(&dir, &["rev-parse", "--abbrev-ref", "@{u}"]);
        let (mut behind, mut ahead) = (0, 0);
        if upstream.is_some() {
            if let Some(c) = git_text(&dir, &["rev-list", "--left-right", "--count", "@{u}...HEAD"]) {
                let mut n = c.split_whitespace().map(|x| x.parse().unwrap_or(0));
                (behind, ahead) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
            }
        }
        let worktrees = parse_worktrees(&git_text(&dir, &["worktree", "list", "--porcelain"]).unwrap_or_default(), &root);
        let log = git_text(&dir, &["log", "-15", "--format=%h%x1f%s%x1f%ct"])
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\x1f');
                Some(Commit { hash: f.next()?.into(), subject: f.next()?.into(), when: f.next()?.parse().ok()? })
            })
            .collect();
        let branch = git_text(&dir, &["symbolic-ref", "--short", "-q", "HEAD"]);
        Some(GitInfo { root, branch, upstream, ahead, behind, worktrees, log })
    })
    .await
    .ok()
    .flatten()
}

/// Remove a worktree (not the repository's own folder). Without `force`, git refuses when it has
/// changes not committed: the error is then "dirty", so the page can ask again.
#[tauri::command]
pub async fn git_worktree_remove(cwd: String, path: String, force: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(&cwd);
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&path);
        git_run(&dir, &args).map(|_| ()).map_err(|e| if e.contains("modified or untracked files") { "dirty".into() } else { e })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct WorktreeOf {
    /// The repository's own folder.
    main: String,
    /// None when its HEAD is detached.
    branch: Option<String>,
}

/// For each folder that is a linked worktree (its `.git` is a file pointing into another repo's
/// `.git/worktrees/`): that repo's folder and the worktree's branch. Read from the files: no
/// git process per folder.
#[tauri::command]
pub fn worktree_of(paths: Vec<String>) -> Vec<Option<WorktreeOf>> {
    paths
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(Path::new(p).join(".git")).ok()?;
            let gitdir = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
            // <main>/.git/worktrees/<name>
            if gitdir.parent()?.file_name()? != "worktrees" {
                return None;
            }
            let main = gitdir.parent()?.parent()?.parent()?;
            let head = std::fs::read_to_string(gitdir.join("HEAD")).unwrap_or_default();
            let branch = head.trim().strip_prefix("ref: refs/heads/").map(str::to_string);
            let mut main = main.to_string_lossy().into_owned();
            if cfg!(windows) {
                main = main.replace('/', "\\");
            }
            Some(WorktreeOf { main, branch })
        })
        .collect()
}

/// A new worktree for `branch` (made from HEAD if it doesn't exist), next to the repo:
/// `<repo>-<branch>`. Returns its folder.
#[tauri::command]
pub async fn git_worktree_add(cwd: String, branch: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(&cwd);
        let mut root = git_text(&dir, &["rev-parse", "--show-toplevel"]).ok_or("Not a git repository")?;
        if cfg!(windows) {
            root = root.replace('/', "\\"); // git answers with forward slashes
        }
        let root = PathBuf::from(root);
        let branch = branch.trim();
        let safe: String = branch.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect();
        let name = format!("{}-{safe}", root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let path = root.parent().ok_or("The repository has no parent folder")?.join(name);
        let p = path.to_string_lossy().into_owned();
        let exists = git(&dir, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_some();
        if exists {
            git_run(&dir, &["worktree", "add", &p, branch])?;
        } else {
            git_run(&dir, &["worktree", "add", "-b", branch, &p])?;
        }
        crate::setup::inherit(&dir, &path);
        Ok(p)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Same folder, whatever the case or slash style.
fn key(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// `git status --porcelain=v1 -z` output: paths relative to the repo root.
fn parse_status(out: &[u8]) -> Vec<(char, String)> {
    let mut items = out.split(|&b| b == 0).filter(|s| s.len() > 3);
    let mut res = Vec::new();
    while let Some(item) = items.next() {
        let (x, y) = (item[0] as char, item[1] as char);
        let path = String::from_utf8_lossy(&item[3..]).into_owned();
        if x == 'R' || x == 'C' {
            items.next(); // the old name
        }
        let status = match (x, y) {
            ('?', _) => 'U',
            ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D') => 'C',
            ('A', _) | ('R', _) => x,
            ('C', _) => 'A', // copied: a new file
            (_, ' ') => x,
            _ => y,
        };
        res.push((status, path));
    }
    res
}

/// Changed files under `cwd`, by absolute path; `None` when `cwd` is not in a git repo.
#[tauri::command]
pub async fn git_status(cwd: String) -> Option<Vec<Change>> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(&cwd);
        let root = String::from_utf8(git(&dir, &["rev-parse", "--show-toplevel"])?).ok()?;
        let root = PathBuf::from(root.trim());
        let out = git(&dir, &["status", "--porcelain=v1", "-z", "--untracked-files=all"])?;
        let under = key(&cwd) + "\\";
        let changes = parse_status(&out)
            .into_iter()
            .filter_map(|(status, rel)| {
                let path = root.join(&rel).to_string_lossy().into_owned();
                #[cfg(windows)]
                let path = path.replace('/', "\\"); // git answers with forward slashes
                (key(&path) + "\\").starts_with(&under).then_some(Change { path, status })
            })
            .take(MAX_CHANGES)
            .collect();
        Some(changes)
    })
    .await
    .ok()
    .flatten()
}

/// The file's text in the last commit, `None` when it is not in it.
#[tauri::command]
pub async fn git_head(path: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&path);
        let name = p.file_name()?.to_string_lossy().into_owned();
        let out = git(p.parent()?, &["show", &format!("HEAD:./{name}")])?;
        String::from_utf8(out).ok()
    })
    .await
    .ok()
    .flatten()
}

/// One commit: who, when, its message, then its patch (`git show`). `hash` must be a hash.
#[tauri::command]
pub async fn git_show(cwd: String, hash: String) -> Result<String, String> {
    if hash.is_empty() || hash.len() > 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("not a commit hash".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let out = git_run(Path::new(&cwd), &["show", "--no-color", "--format=%H%n%an%n%aI%n%B%x00", "--patch", "--find-renames", &hash])?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Folders a search never goes into (outside git, which has its own ignore list).
const SKIP: &[&str] = &[".git", "node_modules", "target", "build", "dist", ".svelte-kit", ".next", "__pycache__", ".venv"];
const MAX_FILES: usize = 50_000;

/// Every file under `dir`, relative to it: git's list in a repo (tracked and untracked, not
/// ignored), else a walk that skips the usual build folders.
fn all_files(dir: &Path) -> Vec<String> {
    if let Some(out) = git(dir, &["ls-files", "-co", "--exclude-standard", "-z"]) {
        return out.split(|&b| b == 0).filter(|p| !p.is_empty()).take(MAX_FILES).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
    }
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                if !SKIP.contains(&e.file_name().to_string_lossy().as_ref()) {
                    stack.push(path);
                }
            } else if let Ok(rel) = path.strip_prefix(dir) {
                out.push(rel.to_string_lossy().into_owned());
                if out.len() >= MAX_FILES {
                    return out;
                }
            }
        }
    }
    out
}

/// The file list of each folder searched, kept a few seconds (a search runs on each keystroke).
fn listed(dir: &Path) -> Vec<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (Instant, Vec<String>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some((at, files)) = cache.lock().unwrap().get(dir) {
        if at.elapsed() < Duration::from_secs(5) {
            return files.clone();
        }
    }
    let files = all_files(dir);
    cache.lock().unwrap().insert(dir.to_path_buf(), (Instant::now(), files.clone()));
    files
}

/// Files under `dir` whose relative path holds every word of `query` (any case), best first:
/// those whose name has it, then shorter paths. Absolute paths, at most 200.
fn find(dir: &Path, files: &[String], query: &str) -> Vec<String> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(bool, usize, &String)> = files
        .iter()
        .filter_map(|f| {
            let l = f.to_lowercase();
            if !words.iter().all(|w| l.contains(w)) {
                return None;
            }
            let name = l.rsplit(['/', '\\']).next().unwrap_or(&l);
            Some((!name.contains(words[0]), f.len(), f))
        })
        .collect();
    hits.sort();
    hits.into_iter()
        .take(200)
        .map(|(_, _, f)| {
            let p = dir.join(f).to_string_lossy().into_owned();
            if cfg!(windows) { p.replace('/', "\\") } else { p }
        })
        .collect()
}

#[tauri::command]
pub async fn fs_find(dir: String, query: String) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = PathBuf::from(dir);
        find(&dir, &listed(&dir), &query)
    })
    .await
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicked_files() {
        assert!(opens(Path::new("a/shot.PNG")) && opens(Path::new("notes.md")));
        for f in ["run.bat", "x.js", "x.py", "x.exe", "x.lnk", "x.png.cmd", "x.bat.", "noext"] {
            assert!(!opens(Path::new(f)), "{f}");
        }
        assert!(!local(Path::new("shot.png")));
        #[cfg(windows)]
        {
            assert!(local(Path::new(r"C:\a\shot.png")) && local(Path::new("C:/a/shot.png")));
            assert!(!local(Path::new(r"\\host\share\shot.png")) && !local(Path::new("//host/share/a.png")));
        }
    }

    #[test]
    fn status_lines() {
        let out = b" M src/a.ts\0?? new.txt\0R  b2.rs\0b.rs\0D  gone.md\0MM both.rs\0A  added.rs\0UU fight.rs\0";
        assert_eq!(
            parse_status(out),
            vec![
                ('M', "src/a.ts".into()),
                ('U', "new.txt".into()),
                ('R', "b2.rs".into()),
                ('D', "gone.md".into()),
                ('M', "both.rs".into()),
                ('A', "added.rs".into()),
                ('C', "fight.rs".into()),
            ]
        );
    }

    #[test]
    fn finds_by_words() {
        let files: Vec<String> = ["src/lib/api.ts", "src/routes/+page.svelte", "README.md", "src/lib/api_old/readme.txt"].map(String::from).to_vec();
        let hits = find(Path::new("r"), &files, "api");
        assert_eq!(hits.len(), 2);
        assert!(hits[0].ends_with("api.ts"));
        assert_eq!(find(Path::new("r"), &files, "lib read").len(), 1);
        assert!(find(Path::new("r"), &files, "  ").is_empty());
    }

    #[test]
    fn worktree_of() {
        let tmp = std::env::temp_dir().join(format!("roost-wt-{}", std::process::id()));
        let gitdir = tmp.join("repo").join(".git").join("worktrees").join("repo-x");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/feature/x\n").unwrap();
        let wt = tmp.join("repo-x");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", gitdir.to_string_lossy().replace('\\', "/"))).unwrap();
        let plain = tmp.join("repo");
        let r = super::worktree_of(vec![wt.to_string_lossy().into_owned(), plain.to_string_lossy().into_owned()]);
        let w = r[0].as_ref().expect("a worktree");
        assert_eq!(w.main.to_lowercase(), plain.to_string_lossy().to_lowercase());
        assert_eq!(w.branch.as_deref(), Some("feature/x"));
        assert!(r[1].is_none(), "the repo's own folder isn't a linked worktree");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn worktrees() {
        let out = "worktree C:/r\nHEAD 1\nbranch refs/heads/main\n\nworktree C:/r-x\nHEAD 2\ndetached\n";
        let w = parse_worktrees(out, "C:\\r");
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].branch.as_deref(), Some("main"));
        assert!(w[0].current && !w[1].current && w[1].branch.is_none());
    }

    #[test]
    fn this_repo() {
        let here = env!("CARGO_MANIFEST_DIR").to_string();
        let changes = tauri::async_runtime::block_on(git_status(here.clone()));
        assert!(changes.is_some(), "src-tauri is inside the roost repo");
        let head = tauri::async_runtime::block_on(git_head(format!("{here}\\Cargo.toml")));
        assert!(head.unwrap().contains("[package]"));
        let list = tauri::async_runtime::block_on(fs_list(here)).unwrap();
        assert!(list[0].dir && list.iter().any(|e| e.name == "Cargo.toml"));
    }
}
