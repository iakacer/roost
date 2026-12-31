mod agents;
mod chat;
mod files;
mod github;
mod hold;
mod mods;
mod plugin;
mod rex;
mod rexlink;
mod running;
mod sessions;
mod setup;
mod term;
mod todo;
mod turn;
mod update;
mod usage;
mod window;
mod work;

use tauri::Manager;
use tauri_plugin_deep_link::DeepLinkExt;

#[tauri::command]
async fn list_workspaces() -> Vec<sessions::Workspace> {
    // Reading conversation files can take a moment the first time: keep it off the UI thread.
    tauri::async_runtime::spawn_blocking(sessions::workspaces).await.unwrap_or_default()
}

#[tauri::command]
async fn list_subagents(ids: Vec<String>) -> std::collections::HashMap<String, Vec<sessions::SubAgent>> {
    tauri::async_runtime::spawn_blocking(move || sessions::subagents(&ids)).await.unwrap_or_default()
}

#[tauri::command]
async fn delete_conversation(id: String) -> Result<(), String> {
    if id.contains(['/', '\\', '.']) {
        return Err("bad id".into());
    }
    tauri::async_runtime::spawn_blocking(move || sessions::delete(&id)).await.map_err(|e| e.to_string())?
}

/// The shells this machine has, as (name, argv), for "new terminal" menus.
#[tauri::command]
fn list_shells() -> Vec<(String, Vec<String>)> {
    let has = |p: &str| which::which(p).is_ok();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |name: &str, argv: &[&str]| out.push((name.into(), argv.iter().map(|s| s.to_string()).collect()));
    if cfg!(windows) {
        if has("pwsh") {
            add("PowerShell", &["pwsh", "-NoLogo"]);
        }
        add("Windows PowerShell", &["powershell", "-NoLogo"]);
        add("Command Prompt", &["cmd"]);
        let bash = r"C:\Program Files\Git\bin\bash.exe";
        if std::path::Path::new(bash).is_file() {
            add("Git Bash", &[bash, "--login", "-i"]);
        }
    } else {
        let login = std::env::var("SHELL").unwrap_or_default();
        for sh in ["zsh", "bash", "fish"] {
            if has(sh) || login.ends_with(sh) {
                add(sh, &[sh, "-l"]);
            }
        }
    }
    out
}

/// The page (re)loaded: Roost's own terminals and chats from before have no page to show them any
/// more. End them (their conversations resume from their files) so they can start again.
#[tauri::command]
fn reset_runs(terms: tauri::State<'_, term::Terms>, chats: tauri::State<'_, chat::Chats>) {
    terms.reset();
    chats.reset();
}

/// The window only ever shows Roost itself. A link or form that would load another page in it is
/// stopped (links open in the browser instead).
fn own_page(url: &tauri::Url) -> bool {
    url.host_str() == Some("tauri.localhost") || url.scheme() == "tauri" || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
}

/// A system notification (on Windows, a toast in the notification centre): a conversation
/// finished or needs an answer while Roost isn't in front.
#[tauri::command]
fn notify(app: tauri::AppHandle, title: String, body: String) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification().builder().title(title).body(body).show().map_err(|e| e.to_string())
}

#[tauri::command]
fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `roost-hold <id> <run|new|wait>`: Roost's part in a Rex terminal (see hold.rs).
pub fn hold(id: &str, mode: &str) -> ! {
    hold::main(id, mode)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ROOST_INSTANCE: a second Roost for testing, next to the person's own. It neither hands
    // its launch over to the running one nor takes over roost:// links.
    let test_instance = std::env::var_os("ROOST_INSTANCE").is_some();
    let mut builder = tauri::Builder::default();
    if !test_instance {
        // Opening Roost again (or a roost:// link) brings the running one to the front.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .register_uri_scheme_protocol("roostmod", |_, request| mods::serve(&request))
        .plugin(tauri::plugin::Builder::<_, ()>::new("own-page").on_navigation(|_, url| own_page(url)).build())
        .setup(move |app| {
            // The installer registers roost:// too; this covers a copy run straight from a folder.
            #[cfg(windows)]
            if !test_instance {
                let _ = app.deep_link().register_all();
            }
            if let Some(w) = app.get_webview_window("main") {
                window::restore(&w);
            }
            Ok(())
        })
        .manage(term::Terms::default())
        .manage(chat::Chats::default())
        .manage(rexlink::Link::default())
        .invoke_handler(tauri::generate_handler![
            hold::set_lang,
            hold::set_bypass,
            agents::claude_agents,
            agents::claude_agent,
            turn::turn_read,
            turn::turn_sort,
            plugin::plugin_state,
            plugin::plugin_set,
            plugin::turn_reports,
            setup::setup_read,
            setup::setup_set,
            setup::setup_measure,
            work::work_text,
            work::work_remote,
            work::work_git,
            work::work_check,
            todo::todo_save,
            todo::todo_drop,
            usage::usage,
            github::gh_read,
            files::git_show,
            usage::usage_on,
            list_workspaces,
            list_subagents,
            delete_conversation,
            list_shells,
            files::git_info,
            files::fs_find,
            files::git_worktree_add,
            files::git_worktree_remove,
            files::worktree_of,
            rex::rex_shell,
            new_session_id,
            notify,
            reset_runs,
            term::term_start,
            term::term_write,
            term::term_resize,
            term::term_kill,
            chat::chat_history,
            chat::chat_start,
            chat::chat_send,
            chat::chat_stop,
            chat::chat_stamp,
            chat::attach_image,
            chat::paste_image,
            update::update_install,
            mods::mods_list,
            mods::mod_file,
            mods::mod_run,
            mods::mods_open_folder,
            files::fs_list,
            files::fs_read,
            files::fs_stat,
            files::open_file,
            files::fs_write,
            files::git_status,
            files::git_head,
            running::claude_running,
            rex::rex_state,
            rex::rex_open,
            rex::rex_rehold,
            rex::rex_only_waiting,
            rex::rex_hosts,
            rex::rex_remote,
            rex::rex_remote_window,
            rex::rex_action_installed,
            rex::rex_install_action,
            rex::rex_use,
            rex::rex_start,
            rexlink::rex_attach,
            rexlink::rex_detach,
            rexlink::rex_write,
            rexlink::rex_resize,
            rexlink::rex_keys,
            rexlink::rex_label,
            rexlink::rex_resize_pane,
            rexlink::rex_move_block,
            rexlink::rex_own_tab,
            rexlink::rex_close,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Roost")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<term::Terms>().kill_all();
                app.state::<chat::Chats>().kill_all();
            }
        });
}
