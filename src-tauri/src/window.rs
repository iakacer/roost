//! The window opens as it was left: its size, its place, and whether it filled the screen.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

/// In physical pixels. While the window fills the screen, the rest stays what it was before.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
struct Place {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

/// `%APPDATA%\Roost\window.json` (a test instance: in its `ROOST_HOME`).
fn file() -> Option<PathBuf> {
    match std::env::var_os("ROOST_HOME") {
        Some(h) => Some(PathBuf::from(h).join("window.json")),
        None => dirs::config_dir().map(|d| d.join("Roost").join("window.json")),
    }
}

fn saved() -> Option<Place> {
    serde_json::from_slice(&std::fs::read(file()?).ok()?).ok()
}

/// Its top bar can be reached on a screen that is there: enough of it to drag the window by.
fn reachable(p: &Place, (x, y): (i32, i32), (w, h): (u32, u32)) -> bool {
    let across = (p.x + p.width as i32).min(x + w as i32) - p.x.max(x);
    across >= 200 && p.y >= y - 20 && p.y <= y + h as i32 - 40
}

fn on_a_screen(p: &Place, screens: &[Monitor]) -> bool {
    screens.iter().any(|m| reachable(p, (m.position().x, m.position().y), (m.size().width, m.size().height)))
}

fn save(w: &WebviewWindow) {
    if w.is_minimized().unwrap_or(true) || w.is_fullscreen().unwrap_or(true) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let was = saved();
    let now = match was {
        Some(p) if maximized => Place { maximized, ..p },
        _ => {
            let (Ok(at), Ok(size)) = (w.outer_position(), w.inner_size()) else { return };
            Place { x: at.x, y: at.y, width: size.width, height: size.height, maximized }
        }
    };
    if was == Some(now) {
        return;
    }
    let Some(f) = file() else { return };
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, serde_json::to_vec(&now).unwrap_or_default());
}

/// Shows the window (it is made hidden, so that it doesn't jump), then keeps the file in step. It is
/// written a second after a change, not only at the end: an update or a crash ends Roost without one.
pub fn restore(w: &WebviewWindow) {
    if let Some(p) = saved() {
        // The place first: a screen with another scale resizes what comes onto it.
        if on_a_screen(&p, &w.available_monitors().unwrap_or_default()) {
            let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
            let _ = w.set_size(PhysicalSize::new(p.width, p.height));
        }
        if p.maximized {
            let _ = w.maximize();
        }
    }
    let _ = w.show();
    let _ = w.set_focus();

    static WAITING: AtomicBool = AtomicBool::new(false);
    let win = w.clone();
    w.on_window_event(move |e| match e {
        WindowEvent::Resized(_) | WindowEvent::Moved(_) if !WAITING.swap(true, Ordering::SeqCst) => {
            let win = win.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                WAITING.store(false, Ordering::SeqCst);
                save(&win);
            });
        }
        WindowEvent::CloseRequested { .. } => save(&win),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_whose_screen_is_gone_is_not_put_there() {
        let p = |x, y| Place { x, y, width: 1400, height: 900, maximized: false };
        let screen = |p: Place| reachable(&p, (0, 0), (2560, 1440));
        assert!(screen(p(100, 100)));
        assert!(screen(p(-1000, 0))); // half out at the left
        assert!(screen(p(-8, -8)));
        assert!(!screen(p(2560, 100))); // on a second screen, now unplugged
        assert!(!screen(p(-1300, 100))); // only a sliver left
        assert!(!screen(p(100, -900))); // above: nothing to drag it by
        assert!(!screen(p(100, 1430)));
    }
}
