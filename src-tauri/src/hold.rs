//! `roost-hold <id> <run|new|wait>`: what Roost runs in a Rex terminal for a conversation. A
//! program of its own (`src/bin/roost-hold.rs`) because Roost is a windowed program, which a
//! terminal can't run.
//!
//! It runs Claude in the terminal. When Claude quits (Roost puts it to sleep, or the person
//! presses Ctrl+C twice), the terminal stays, with the conversation's name and a waiting screen,
//! so every Rex app still shows it: Enter resumes the conversation, `q` opens a plain shell.
//! Waiting, only this small process runs, not Claude. Same screen as the owner's herdr
//! "agent sleep" mod.
//!
//! Roost knows which conversation a terminal holds from this process's command line.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Where Roost keeps the interface language it is set to (Settings > General), for this screen.
fn lang_file() -> Option<std::path::PathBuf> {
    Some(dirs::data_local_dir()?.join("Roost").join("lang.txt"))
}

/// A file about one conversation, by its id.
fn file_of(kind: &str, id: &str) -> Option<std::path::PathBuf> {
    let plain = !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    plain.then(|| Some(dirs::data_local_dir()?.join("Roost").join(kind).join(id)))?
}

/// A conversation that runs with its permission checks bypassed: a marker file.
fn bypass_file(id: &str) -> Option<std::path::PathBuf> {
    file_of("bypass", id)
}

/// What a conversation starts with (work.rs): the work handed out, or an answer to one asleep.
pub(crate) fn first_file(id: &str) -> Option<std::path::PathBuf> {
    file_of("first", id)
}

/// Run this conversation's Claude with `--dangerously-skip-permissions` from its next start
/// (`on`), or not: in Roost's own terminal, in chat, and in its Rex tab (read here each time).
#[tauri::command]
pub fn set_bypass(id: String, on: bool) -> Result<(), String> {
    let file = bypass_file(&id).ok_or("not a conversation id")?;
    if on {
        std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&file, b"").map_err(|e| e.to_string())
    } else {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

/// Roost's language, saved where the holder can read it.
#[tauri::command]
pub fn set_lang(lang: String) -> Result<(), String> {
    let file = lang_file().ok_or("No local data folder")?;
    if std::fs::read_to_string(&file).is_ok_and(|l| l == lang) {
        return Ok(());
    }
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&file, lang).map_err(|e| e.to_string())
}

/// This screen's words: not found, new conversation, Enter resumes, q opens a shell, how to get here.
fn words() -> [&'static str; 5] {
    let lang = lang_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    match lang.trim() {
        "zh-CN" => ["找不到", "新对话", "按 Enter 恢复对话", "输入 q 打开普通 shell", "（在 Claude 里快速按两次 Ctrl+C 退出，会回到这里并释放内存）"],
        "zh-TW" => ["找不到", "新對話", "按 Enter 繼續對話", "輸入 q 開啟一般 shell", "（在 Claude 裡快速按兩次 Ctrl+C 離開，會回到這裡並釋放記憶體）"],
        "ja" => ["見つかりません:", "新しい会話", "Enter で会話を再開", "q で通常のシェルを開く", "（Claude で Ctrl+C を素早く 2 回押すと終了し、ここに戻ってメモリを解放します）"],
        "ko" => ["찾을 수 없음:", "새 대화", "Enter를 눌러 대화 재개", "q를 입력하면 일반 셸 열기", "(Claude에서 Ctrl+C를 빠르게 두 번 누르면 종료되고, 여기로 돌아와 메모리를 해제합니다)"],
        "es" => ["No se encuentra", "Conversación nueva", "Pulsa Enter para reanudar la conversación", "Escribe q para abrir una shell normal", "(En Claude, pulsa Ctrl+C dos veces rápido para salir: vuelves aquí y se libera la memoria)"],
        "fr" => ["Introuvable :", "Nouvelle conversation", "Appuyez sur Entrée pour reprendre la conversation", "Tapez q pour ouvrir un shell normal", "(Dans Claude, appuyez deux fois vite sur Ctrl+C pour quitter : vous revenez ici et la mémoire est libérée)"],
        "de" => ["Nicht gefunden:", "Neue Unterhaltung", "Enter setzt die Unterhaltung fort", "q öffnet eine normale Shell", "(In Claude zweimal schnell Strg+C drücken zum Beenden: Sie landen wieder hier, der Speicher wird frei)"],
        "pt-BR" => ["Não encontrado:", "Nova conversa", "Pressione Enter para retomar a conversa", "Digite q para abrir um shell comum", "(No Claude, pressione Ctrl+C duas vezes rápido para sair: você volta aqui e a memória é liberada)"],
        "ru" => ["Не найдено:", "Новый разговор", "Нажмите Enter, чтобы продолжить разговор", "Введите q, чтобы открыть обычную оболочку", "(В Claude быстро нажмите Ctrl+C дважды, чтобы выйти: вы вернётесь сюда, а память освободится)"],
        _ => ["Can't find", "New conversation", "Press Enter to resume the conversation", "Type q for a plain shell", "(In Claude, press Ctrl+C twice quickly to quit: you come back here and its memory is freed)"],
    }
}

#[cfg(windows)]
mod console {
    use std::os::windows::io::AsRawHandle;
    type Handle = *mut core::ffi::c_void;
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
        fn GetConsoleMode(h: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(h: Handle, mode: u32) -> i32;
        fn SetConsoleOutputCP(cp: u32) -> i32;
        fn SetConsoleCP(cp: u32) -> i32;
    }

    /// Ctrl+C and Ctrl+Break are for Claude, not for this process. (A handler, unlike ignoring
    /// them, isn't passed on to the programs it starts.)
    unsafe extern "system" fn ignore(event: u32) -> i32 {
        (event <= 1) as i32
    }

    pub fn keep_ctrl_c() {
        unsafe { SetConsoleCtrlHandler(Some(ignore), 1) };
    }

    /// The screen is UTF-8 (Chinese text).
    pub fn utf8() {
        unsafe {
            SetConsoleOutputCP(65001);
            SetConsoleCP(65001);
        }
    }

    /// The console itself, so Claude gets it as is whatever this program's handles are.
    pub fn open() -> Option<(std::fs::File, std::fs::File)> {
        let rw = |p| std::fs::OpenOptions::new().read(true).write(true).open(p).ok();
        Some((rw("CONIN$")?, rw("CONOUT$")?))
    }

    /// Typed lines echoed and ended by Enter; escape sequences drawn. Claude changes these and
    /// may not put them back.
    pub fn reset(input: &std::fs::File, output: &std::fs::File) {
        unsafe {
            SetConsoleMode(input.as_raw_handle() as Handle, 0x1 | 0x2 | 0x4 | 0x80); // processed, line, echo, extended
            let mut m = 0;
            GetConsoleMode(output.as_raw_handle() as Handle, &mut m);
            SetConsoleMode(output.as_raw_handle() as Handle, m | 0x1 | 0x4); // processed, VT
        }
    }
}

#[cfg(unix)]
mod console {
    extern "C" fn ignore(_: libc::c_int) {}

    /// SIGINT is for Claude. (A handler, unlike ignoring it, is reset for programs it starts.)
    pub fn keep_ctrl_c() {
        unsafe { libc::signal(libc::SIGINT, ignore as libc::sighandler_t) };
    }

    pub fn open() -> Option<(std::fs::File, std::fs::File)> {
        let tty = |w| std::fs::OpenOptions::new().read(true).write(w).open("/dev/tty").ok();
        Some((tty(false)?, tty(true)?))
    }

    pub fn utf8() {}

    pub fn reset(_: &std::fs::File, _: &std::fs::File) {
        let _ = std::process::Command::new("stty").arg("sane").status();
    }
}

/// Run `argv` in this terminal and wait for it.
fn run(argv: &[&str], input: &std::fs::File, output: &std::fs::File) {
    let Ok(path) = which::which(argv[0]) else {
        let _ = writeln!(&*output, "\r\n  {} {}\r", words()[0], argv[0]);
        std::thread::sleep(Duration::from_secs(3));
        return;
    };
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // Rust quotes for cmd.exe when it runs one of these, but refuses line breaks.
    let batch = ext == "cmd" || ext == "bat";
    let mut cmd = Command::new(&path);
    cmd.args(argv[1..].iter().map(|a| if batch { a.replace(['\r', '\n'], " ") } else { a.to_string() }));
    let io = |f: &std::fs::File| f.try_clone().map(Stdio::from).unwrap_or(Stdio::inherit());
    cmd.stdin(io(input)).stdout(io(output)).stderr(io(output));
    if let Ok(mut child) = cmd.spawn() {
        let _ = child.wait();
    }
}

fn shell() -> Vec<String> {
    if cfg!(windows) {
        if which::which("pwsh").is_ok() { vec!["pwsh".into(), "-NoLogo".into()] } else { vec!["cmd".into()] }
    } else {
        vec![std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()), "-l".into()]
    }
}

pub fn main(id: &str, mode: &str) -> ! {
    let id = id.to_string();
    // Not saved yet (no message sent): start it under this id instead of resuming it.
    let mut fresh = mode == "new";
    let mut start = mode != "wait";
    let Some((input, output)) = console::open() else { std::process::exit(1) };
    console::keep_ctrl_c();
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let mut lines = BufReader::new(input.try_clone().expect("console"));
    loop {
        if start {
            let mut argv = vec!["claude", if fresh { "--session-id" } else { "--resume" }, &id];
            if bypass_file(&id).is_some_and(|f| f.exists()) {
                argv.push("--dangerously-skip-permissions");
            }
            // Work handed out: Claude starts on it (until the conversation is saved with it). An
            // answer goes in once, whatever comes of it.
            let file = first_file(&id);
            let first = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
            if let (false, Some(f), Some(_)) = (fresh, &file, &first) {
                let _ = std::fs::remove_file(f);
            }
            if let Some(text) = &first {
                argv.extend(["--", text]);
            }
            run(&argv, &input, &output);
            fresh = fresh && crate::sessions::title_of(&id).is_none();
        }
        console::reset(&input, &output);
        console::utf8();
        let [_, new, resume, plain, how] = words();
        let title = crate::sessions::title_of(&id).unwrap_or_else(|| new.into());
        let short: String = id.chars().take(8).collect();
        let screen = format!(
            "\x1b]2;{title}\x07\x1b[0m\x1b[2J\x1b[H\r\n  \x1b[1m{title}\x1b[0m  (Claude)\r\n\r\n  {resume}\r\n  \x1b[2m{plain}\r\n  {how}\r\n\r\n  {cwd}  ·  {short}\x1b[0m\r\n\r\n> "
        );
        let _ = (&output).write_all(screen.as_bytes());
        let mut line = String::new();
        start = false;
        match lines.read_line(&mut line) {
            // Ctrl+C at the prompt, or the terminal going away: nothing to resume for.
            Ok(0) | Err(_) => std::thread::sleep(Duration::from_millis(300)),
            Ok(_) if line.trim().eq_ignore_ascii_case("q") => {
                let sh = shell();
                run(&sh.iter().map(String::as_str).collect::<Vec<_>>(), &input, &output);
            }
            Ok(_) => start = true,
        }
    }
}
