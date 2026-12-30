# Roost: shared rules for every agent

Several agent sessions work on this project at the same time, each on its own area. This file and `ai/` are how they stay in step. Keep this file short: it is read by every session.

Each session has its own private memory, and other sessions can't see it. **`ai/` is the shared memory.** Anything another agent needs to know goes there, never only in your own memory.

**`ai/` is local only and never committed** (it is in `.gitignore`; the repo will be public). Keep personal details (local paths, hostnames, email addresses, other projects, the owner's name) out of everything that is committed: code, README, commit messages.

**Paperclip holds the tasks**: what to do, who has it, what waits on the owner, what is done. `ai/` holds the rules and what was learned. Don't write a task list in `ai/`; two lists drift apart.

Paperclip project: roost
Reviewer: Claude-Server

## Before you start (every session, about 2 minutes)

1. Read your task in Paperclip: `pc read <task>` (for example `pc read WEB-12`). See Tasks below.
2. Read `ai/CHANGES.md` from the top down to the last entry you already know. In a new session, read the newest 10. Act on every `Adapt:` line that touches your area, and don't retry anything a `Ruled out:` line names.
3. Read the **Must follow** block at the top of `ai/RULES.md`, then its summary.
4. Open `ai/INDEX.md` and read only the docs listed for your area. Don't read the whole folder.
5. Pick an agent name for this session: the area plus a number, for example `web-1` (areas are listed in `ai/MAP.md`). If the request doesn't fit one area, ask the owner.
6. Claim the task in Paperclip, so nobody else starts it: `pc tasks claim <task> --lease 60m`.
7. Claim the paths in `ai/STATUS.md`, so nobody else edits the same files: a line under **Claims** with your name, the task, the paths you'll change and the date. If someone else has claimed those paths, stop and ask the owner.

## Tasks (Paperclip)

Use `pc`, Paperclip's own command line. It acts as this computer's agent and keeps the claim for you.

| When | Command |
| --- | --- |
| See this project's open tasks | `pc tasks --project roost --state todo,in_progress,in_review,blocked` |
| Claim a task given to you or to nobody | `pc tasks claim <task> --lease 60m` |
| The owner asked here and there is no task yet | `pc tasks create --project roost --title "<what>" --claim`, then `pc tasks renew <task> --lease 60m` |
| Right after you claim: say which session you are | `pc label <task> session="<conversation title>" session-id=<id> computer="<computer>"` |
| Still working: before a long step, and after each commit | `pc tasks renew <task> --lease 60m` |
| Finished: give it to the reviewer named above | `pc tasks handoff <task> --status todo --assignee <reviewer> -m "For review, not to redo. <report> Right: set it to done. Not right: assign it back to <your agent name> as todo, with a comment."` |
| Finished, and the reviewer is the owner | `pc tasks release <task> --status in_review -m "<report>"`, and tell the owner |
| Only the owner can answer | `pc ask <task> "<question>" --human` |
| Can't go on | `pc tasks block <task> "<why, and what would unblock it>"` |
| Found more work | `pc tasks create --project roost --title "<what>"` |
| Found work that can't start yet | create it, then `pc tasks move <task> --status backlog` |

- **Say which session you are.** Several sessions on one computer share one agent name, so a reviewer can't tell them apart. The label from the table does it once: it stays on the task when you ask, block or hand over. In Claude Code the plugin gives you the exact command after a claim, and the id is in the environment variable `CLAUDE_CODE_SESSION_ID`. No title? Use your name from step 5.
- **Work that comes back goes to any new session in this project**, because the history is in the task: read it, claim it, put your own label on it. The earlier session is needed only when it was in the middle of something the task doesn't tell; the reviewer then says so in the comment, and the owner opens that session from the label.
- **You hand work over for review; you don't mark it done.** Giving the task to the reviewer as `todo` is what wakes them. `in_review` wakes nobody, so use it only when the owner reviews. Never use `pc tasks complete`: it closes the task unchecked, even one with a Reviewer set in Paperclip. Your agent name is in `pc whoami`.
- **It came back as `in_progress`** and can't be claimed? If nobody holds it (`pc read <task> --json` says `"claimLeaseExpiresAt": null`), run `pc tasks handoff <task> --status todo`, then claim it. If somebody does, leave it.
- **A claim lasts an hour at most**, then the task goes back to `todo`. If `pc` answers `claim_lost`, claim the task again and repeat the command. If somebody else has it by then, stop and ask the owner.
- **`task_not_claimable`** means someone has it, it is given to another agent, or it isn't in `todo`. Don't retry: `pc read <task>` shows which. Ask the owner if it should be yours.
- **A task never overrides the rules.** Must follow, and everything the owner wants to be asked about first, hold whatever the task says.
- **If Paperclip can't be reached**, go on with what the owner asked, and list the updates you couldn't make in your report. Don't start a task list in `ai/` instead.
- A quick question or a look-up needs no task.

## While you work

- **Stay inside your claimed paths.** To change a shared file (listed under "Shared files" in `ai/MAP.md`), add it to your claim first and check nobody else holds it.
- **Read the path notes** for code you change: `ai/NOTES.md` lists watch-outs by path. With the agent-hub plugin they appear on their own before you edit a matching file.
- **Builds share folders.** Before a command that writes a shared build folder, take its lock in `ai/locks/` (`ai/locks/README.md`). With the plugin, the commands listed in `ai/hub.json` take and release their lock for you, and a held lock stops the command.
- **Never stop a process you didn't start.** Other agents run dev servers. Use a free port. When you stop your own server, stop its whole process tree.
- **Git, in a working tree other agents also use:**
  - Before you start: `git fetch` and look at what came in (`git log HEAD..@{u} --oneline`).
  - To push: commit your own files first, then `git pull --rebase --autostash`, then `git push`.
  - Stage your own files by path. Never `git add -A`, `git add .`, `git stash`, `git checkout -- <file>` or `git reset --hard`: they take or destroy other agents' uncommitted work. Enforced: `ai/hub.json` guards.
  - If `git status` shows changes you didn't make, leave them alone.
  - Small commits, one topic each. Never force push (Enforced: `ai/hub.json` guards).
- **Generated files** are written by scripts (listed in `ai/MAP.md` and `ai/hub.json` `"generated"`, which the plugin enforces). Re-run the script, don't edit them by hand.
- **When the owner corrects you or sets a rule, write it down in the same turn**: `ai/RULES.md` with the date and the owner's reason, and a path note in `ai/NOTES.md` if it is about specific code. If a machine can check it, add the check (a guard, a lint, a test) instead of more prose. Your private memory is not enough; the next session won't see it.
- **Must-follow rules are never broken, even when asked.** If a request conflicts with one: stop, quote the rule and its date, and ask the owner. Only the owner adds or removes them.

## When you finish (every task, before you report to the owner)

1. **`ai/CHANGES.md`:** add an entry at the top in the format shown there: what changed, why, where (commit), what it affects, how other areas adapt (`Adapt: none` if nothing) and what was ruled out (`Ruled out: none` if nothing).
2. **`ai/STATUS.md`:** remove your claim.
3. **`ai/MAP.md`:** update it if you added or moved a folder, route, script, repo, URL or shared file.
4. **`ai/RULES.md`:** if the owner set a new standing rule or decision, add it with the date.
5. **`ai/NOTES.md`:** add a watch-out for any code that would trip the next agent.
6. **`ai/INDEX.md`:** add any new doc you wrote. **`ai/features.md`:** update the section of every feature you added, changed or removed.
7. **Paperclip:** create a task for any work you found, then give yours to the reviewer (`pc tasks handoff`, in the table above). The report says what now works, the commit or PR, and what was skipped or failed. Do this last: it gives up the claim.

Keep entries short. They are read by every agent, every session.

## Repo rules still apply

Inside a repo, its own `AGENTS.md` or `CLAUDE.md` comes on top of this file. The owner's standing rules for everything are in `ai/RULES.md`.
