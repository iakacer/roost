//! Installing a newer Roost from its GitHub release: download the installer, check it against
//! the SHA-256 GitHub lists for it, then quit, let it install, and start Roost again. The page
//! decides when (it waits until no conversation is working).

use std::process::Command;
use tauri::AppHandle;

/// The installer of `version` at `url`, checked against `sha256`. Returns where it was saved; a
/// test instance (ROOST_INSTANCE) stops there and never installs over the real Roost.
#[tauri::command]
pub async fn update_install(app: AppHandle, url: String, sha256: String, version: String) -> Result<String, String> {
    let test = std::env::var_os("ROOST_INSTANCE").is_some();
    if !cfg!(windows) {
        return Err("not on this system".into());
    }
    if !url.starts_with("https://github.com/iakacer/roost/releases/download/") && !test {
        return Err(format!("not a Roost release: {url}"));
    }
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err(format!("not a version: {version}"));
    }
    let want = sha256.trim().trim_start_matches("sha256:").to_ascii_lowercase();
    if want.len() != 64 {
        return Err("no checksum for the installer".into());
    }
    let dir = std::env::temp_dir().join("roost-update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("Roost_{version}_x64-setup.exe"));
    let path = file.clone();
    tauri::async_runtime::spawn_blocking(move || download(&url, &path)).await.map_err(|e| e.to_string())??;

    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    let got: String = {
        use sha2::Digest;
        sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()
    };
    if got != want {
        let _ = std::fs::remove_file(&file);
        return Err(format!("the download doesn't match its checksum (got {got})"));
    }
    let saved = file.to_string_lossy().into_owned();
    if test {
        return Ok(saved);
    }
    install(&file)?;
    // Let the page hear back first; quitting ends Roost's own terminals and chats as usual.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        app.exit(0);
    });
    Ok(saved)
}

/// Windows' own curl (there since Windows 10 1803).
fn download(url: &str, to: &std::path::Path) -> Result<(), String> {
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-fsSL", "--max-time", "600", "-o"]).arg(to).arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("download failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// A small cmd, on its own, that waits for Roost to quit, runs the installer silently and starts
/// the new Roost. /UPDATE: an update, so the installer leaves the shortcuts (and their pins) alone.
#[cfg(windows)]
fn install(installer: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let line = format!(
        "/c ping -n 3 127.0.0.1 >nul & start \"\" /wait \"{}\" /S /UPDATE & start \"\" \"{}\"",
        installer.display(),
        exe.display()
    );
    Command::new("cmd.exe")
        .raw_arg(line)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW: its own hidden console, which ping shares
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn install(_: &std::path::Path) -> Result<(), String> {
    Err("not on this system".into())
}
