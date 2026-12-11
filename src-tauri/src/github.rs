//! GitHub for a folder's repository, read only, through the GitHub CLI (`gh`) and its own login:
//! Roost never sees a token. Each request is one fixed `gh` command from the list below; nothing
//! else can be run through here.

use std::process::Command;

/// Run `gh` in the folder. Errors are short words the page knows: "nogh" (not installed),
/// "auth" (not logged in), "norepo" (no GitHub remote), "none" (no pull request for this
/// branch); anything else is gh's own message.
fn gh(cwd: &str, args: &[&str]) -> Result<String, String> {
    let exe = which::which("gh").map_err(|_| "nogh".to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args(args).current_dir(cwd).env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").env("NO_COLOR", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(|e| format!("gh: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let low = err.to_lowercase();
    Err(if low.contains("gh auth login") || low.contains("not logged") || low.contains("authentication") {
        "auth".into()
    } else if low.contains("no pull requests found") {
        "none".into()
    } else if low.contains("none of the git remotes") || low.contains("not a git repository") || low.contains("no git remotes") {
        "norepo".into()
    } else {
        err
    })
}

const CHECKS: &str = "statusCheckRollup";

/// One of the fixed reads: `what` is repo, me, branch, prs, issues, pr, prdiff or issue (`n` the
/// number for the last three). JSON as gh gives it; prdiff and me are a string.
#[tauri::command]
pub async fn gh_read(cwd: String, what: String, n: Option<u64>) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let num = n.map(|n| n.to_string()).unwrap_or_default();
        let pr_list = format!("number,title,author,headRefName,isDraft,reviewDecision,reviewRequests,{CHECKS},updatedAt,url");
        let branch = format!("number,title,state,isDraft,url,reviewDecision,{CHECKS}");
        let pr = format!("number,title,body,state,isDraft,author,createdAt,url,headRefName,baseRefName,reviewDecision,{CHECKS},files,additions,deletions,comments,reviews,labels");
        let args: Vec<&str> = match (what.as_str(), n.is_some()) {
            ("repo", _) => vec!["repo", "view", "--json", "nameWithOwner,url"],
            ("me", _) => vec!["api", "user", "--jq", ".login"],
            ("branch", _) => vec!["pr", "view", "--json", &branch],
            ("prs", _) => vec!["pr", "list", "--state", "open", "--limit", "30", "--json", &pr_list],
            ("issues", _) => vec!["issue", "list", "--state", "open", "--limit", "30", "--json", "number,title,author,labels,assignees,updatedAt,url"],
            ("pr", true) => vec!["pr", "view", &num, "--json", &pr],
            ("prdiff", true) => vec!["pr", "diff", &num],
            ("issue", true) => vec!["issue", "view", &num, "--json", "number,title,body,state,author,createdAt,url,labels,assignees,comments"],
            _ => return Err(format!("unknown: {what}")),
        };
        let text = gh(&cwd, &args)?;
        if what == "prdiff" || what == "me" {
            return Ok(serde_json::Value::String(text.trim_end().to_string()));
        }
        serde_json::from_str(&text).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
