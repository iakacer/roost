//! What is to be done some day and has no conversation yet ("Later" in Your turn): one small file
//! each in `~/.claude/roost/todo`, so Claude can add one too (`roost todo`, plugin/bin/roost) and
//! nothing about them is read at the start of a conversation. The first line, tabs between:
//!   <time> <folder> <day or nothing> <the conversation it came up in> <host> <project>
//! and below it the text. An empty file is one that is done with: Rex deletes nothing on another
//! host, so there it stays until the plugin's next start clears it away.

use crate::plugin::{copy, Temp};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Todo {
    id: String,
    at: String,
    /// The folder it is to be done in.
    cwd: String,
    /// YYYY-MM-DD: the day it comes up.
    by: Option<String>,
    /// The conversation it came up in, if Claude added it.
    from: Option<String>,
    /// Another Rex host's label, and the project's name; kept here for one that is to be done there.
    host: Option<String>,
    project: Option<String>,
    text: String,
}

fn parse(id: &str, file: &str) -> Option<Todo> {
    let (head, text) = file.split_once('\n')?;
    let f: Vec<&str> = head.trim_end_matches('\r').split('\t').collect();
    let own = |i: usize| f.get(i).map(|s| s.to_string()).filter(|s| !s.is_empty());
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(())?;
    Some(Todo { id: id.into(), at: own(0)?, cwd: own(1)?, by: own(2), from: own(3), host: own(4), project: own(5), text })
}

fn write(t: &Todo) -> String {
    let one = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let opt = |s: &Option<String>| one(s.as_deref().unwrap_or(""));
    format!("{}\t{}\t{}\t{}\t{}\t{}\n{}\n", one(&t.at), one(&t.cwd), opt(&t.by), opt(&t.from), opt(&t.host), opt(&t.project), t.text.trim())
}

pub(crate) fn read_all(dir: &Path) -> Vec<Todo> {
    let Ok(files) = std::fs::read_dir(dir) else { return Vec::new() };
    let one = |f: std::fs::DirEntry| parse(f.file_name().to_str().filter(|n| named(n))?, &String::from_utf8_lossy(&std::fs::read(f.path()).ok()?));
    files.flatten().filter_map(one).collect()
}

fn named(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn dir() -> Result<PathBuf, String> {
    Ok(crate::plugin::turns_dir().ok_or("no home folder")?.with_file_name("todo"))
}

/// Keep one on this computer, new or changed.
#[tauri::command]
pub fn todo_save(todo: Todo) -> Result<(), String> {
    if !named(&todo.id) {
        return Err("not a name".into());
    }
    let dir = dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Whole or not at all: a name with a dot isn't read.
    let new = dir.join(format!("{}.new", todo.id));
    std::fs::write(&new, write(&todo)).and_then(|_| std::fs::rename(&new, dir.join(&todo.id))).map_err(|e| e.to_string())
}

/// Done with it, on this computer or on another Rex host.
#[tauri::command]
pub async fn todo_drop(endpoint: Option<String>, id: String) -> Result<(), String> {
    if !named(&id) {
        return Err("not a name".into());
    }
    let Some(endpoint) = endpoint else {
        return match std::fs::remove_file(dir()?.join(&id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    };
    tauri::async_runtime::spawn_blocking(move || {
        let temp = Temp::new()?;
        let file = temp.0.join(&id);
        std::fs::write(&file, "").map_err(|e| e.to_string())?;
        copy(&endpoint, &file.to_string_lossy(), ":~/.claude/roost/todo/").map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_was_written() {
        let t = Todo { id: "a-1".into(), at: "2026-01-02T03:04:05Z".into(), cwd: "C:\\x y".into(), by: None, from: None, host: Some("Mac".into()), project: Some("shop".into()), text: "Fix\tthe \"menu\"\n\nand more".into() };
        assert_eq!(parse("a-1", &write(&t)), Some(t));
        // As bin/roost writes it: no host, no project.
        let c = parse("b", "2026-01-02T03:04:05Z\t/x/shop\t2026-02-03\tc-9\t\t\nUpdate the logo\n").unwrap();
        assert_eq!((c.by.as_deref(), c.from.as_deref(), c.host, c.text.as_str()), (Some("2026-02-03"), Some("c-9"), None, "Update the logo"));
        assert_eq!(parse("c", ""), None);
        assert!(!named("../x") && !named("a.new") && !named(""));
    }
}
