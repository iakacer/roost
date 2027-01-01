<p align="center"><img src="static/logo.svg" width="180" alt="Roost logo"></p>

<h1 align="center">Roost</h1>

<p align="center">One window for all your Claude Code conversations, across every project.</p>

<p align="center">
  <a href="https://github.com/iakacer/roost/releases/latest"><img src="https://img.shields.io/github/v/release/iakacer/roost?label=download" alt="Latest release"></a>
  <a href="https://github.com/iakacer/roost/releases"><img src="https://img.shields.io/github/downloads/iakacer/roost/total" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2011-0078d4" alt="Platform: Windows 11">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/iakacer/roost" alt="MIT license"></a>
</p>

Roost is a free, open-source Windows desktop app for
[Claude Code](https://code.claude.com/docs/en/overview), Anthropic's coding agent.

If you use Claude Code in a lot of folders, you know the mess: a dozen terminal tabs, no idea
which one finished and which one is waiting for your answer, and old sessions you forgot about
still holding memory in the background.

Roost lists every project and every conversation in one sidebar. A dot next to each one tells you
what Claude is doing right now. Conversations you stop looking at go to sleep and free their
memory, and they pick up where they left off when you click them.

![Roost with a conversation in chat view and, on the right, Your turn: what waits for you on this computer and a Mac, the first with answers to press, above a box to hand out work](docs/screenshot.png)

## What you get

### Every conversation in one list

- Your projects in a sidebar, each with its conversations, newest first. Roost reads the list from
  VS Code's Project Manager and adds every folder that has Claude Code conversations. You can
  import any other folder.
- A live status for each conversation, reported by Claude itself: working, waiting for you, done,
  idle, asleep or hibernated (no light; Settings > Sidebar can give those an empty circle). A
  folded project shows the lights of what goes on inside it. Conversations running somewhere else
  (VS Code, another terminal) show up too.
- The sort button at the top of the sidebar picks the order: Recent (the latest conversation
  first) or Custom. In Custom, drag a workspace up or down (or Alt+Up/Down). Roost keeps the
  custom order while Recent is on, so switching back brings it back.
- Right-click a workspace to give it a colour.
- Search everything with Ctrl+K (Ctrl+Shift+K inside a terminal, where Ctrl+K belongs to the
  program), or the search bar at the top: conversations, work kept for later, actions, settings
  pages and themes.
- Roost opens on the conversation you last had on screen, without starting Claude for it.
- Subagents listed under the conversation that started them, so you can read what they did.
- Plain shells too (PowerShell, Command Prompt, Git Bash, zsh and so on) next to the conversations.

### Your turn

- The first page of the panel on the right holds what waits for you, over every project and every
  Rex host, each in one sentence that says what Claude needs from you. One matter is on top, the
  rest wait below it. The number on its icon stays in sight when the panel is folded.
- **Answer right there**: press one of the answers Claude offers (with its plugin, below), or write
  your own. It goes into the conversation by itself, and the next matter comes up. A conversation
  that is asleep wakes on the answer, one that is at work gets it once it is free, and another Rex
  host gets it when it is back. For three seconds you can take it back; an answer that couldn't be
  delivered comes back to the top and says why. Claude's permission prompts are still answered in
  the conversation.
- A matter also leaves when you reply in the conversation, when you tick it, or when you put it off
  to another day (it comes back on that day). Looking at it changes nothing. A deadline in Claude's
  message shows on it, in red once it has passed.
- Below it: what Claude is working on, what came of finished work (say it is good, or write what
  isn't right and Claude goes on with it), and what comes later.
- **Hand out work** in the box at the bottom: write what to do, pick the project (on this computer or
  another Rex host) and press Enter. Claude starts on it in a new conversation of that project,
  behind what you are looking at, and the work moves through the list like any other. If the
  other computer sleeps, it starts when that computer is back (Roost has to be running then).
  Claude asks for permission as usual; click the shield first and it doesn't, for that one piece
  of work. With Rex it goes on when you close Roost; without Rex it runs as a chat, which ends
  with Roost. Another host needs a Rex space open for the project and Claude Code installed;
  for now only Macs and Linux computers can take work from here.
- **Keep it for later** with the clock next to Send: it waits under Later, in the same list, until
  you start it with one click, change it, or give it a day on which it comes back up by itself. A
  Claude that has the plugin (below) can leave work there too that came up in its conversation and
  belongs in another one. Each is a small file in `~/.claude/roost/todo`; no conversation reads
  them, so they cost no tokens.
- **Have it checked**: click the check next to the shield before you send. When Claude has
  finished, a second Claude, which can only read, compares the work with what you asked for. If
  something is missing or wrong, that goes back into the conversation by itself, once; if it can't
  be sent, it waits for you at the top. It is off unless you ask for it, and starts at about
  12,000 tokens per check. For now only for work on this computer.
- Without any tokens, the card of finished work that you handed out on this computer says what is
  not committed or not pushed yet.
- What didn't start stays at the top and says so, with the reason if there is one, to open, try
  again or take back.
- **Claude reports itself.** Roost offers its plugin for Claude Code when you first open it: one
  click adds it in `~/.claude/skills/roost` (Settings > General has the switch for each computer).
  From a conversation's next start, Claude puts each matter that needs you on the list in its own
  words, with answers to pick from and a deadline if there is one, and strikes it once it is
  settled. One conversation can have several. For finished work it writes one sentence on what came
  of it. If Claude is about to stop with a question or changed files and hasn't reported, the
  plugin's hook holds it back once to do so. It costs about 700 tokens at a conversation's start and
  one short step in a turn with something to report; a plain answer costs nothing extra. What it
  reports stays in small files on that computer (`~/.claude/roost/turns`).
- In conversations without the plugin, Claude Haiku reads Claude's last message, decides whether it
  waits for you and writes the sentence, through the Claude Code login you already have: about
  2,000 tokens for a conversation you left unanswered. It sorts well but not perfectly. Settings >
  General turns it off; those conversations then show their last words.
- The same goes for another Rex host: Roost reads the reports there, or without the plugin Claude's
  screen. When that computer sleeps, its entries stay and say when it was last seen.

### A note when Claude finishes or needs you

- A sound and a short note beside the sidebar when a conversation finishes or Claude needs an
  answer, unless you are looking at it (and a system notification while Roost is in the
  background). A curved line runs from the note to the conversation's status light. When the
  conversation is scrolled out of sight, the note stays at the top or bottom of the list and its
  line bends up or down. A click opens the conversation.
- A conversation open in a pane gets no note, even with Roost in the background, so nothing
  covers it.
- Settings > Notifications has all of it. The sound and the note come for both moments, only when
  Claude needs you, or not at all; system notifications come while Roost is in the background,
  or not at all. A note stays 3, 6 or 10 seconds (it waits while the pointer is on it), or until
  you open or close it.

### Chat or terminal

- Each conversation as a chat or as the real Claude Code terminal. Switch whenever you like.
- In chat, pick the model and effort under the message box, and send images (paste, drop or +)
  and files along with a message.
- Copying in the terminal: selecting text copies it (Ctrl+C too, while text is selected), and so
  does Claude Code's own mouse selection. If the clipboard refuses, Roost says why.
- Shift+Enter starts a new line in Claude Code's input in the terminal, as Alt+Enter does.
- Click a file Claude shows in the terminal (its images, or a full path) to open it; Ctrl+click
  shows it in its folder. Scripts and programs are only ever shown in their folder.
- Files dropped on a terminal, and an image pasted into it with Ctrl+V, go in as their paths, as
  in Windows Terminal; Claude Code takes an image by its path. A pasted image is saved in the
  temp folder first (roost-paste, cleared after a day).
- Panes: split left and right or top and bottom, and maximize one when you need room. A split
  stays with its conversations as one tab: show another conversation and the split waits,
  stacked in the list with the pane last active in front; click any of them to get it back.
  A Rex tab split into panes (on this computer or another Rex host) comes up the same way, laid
  out as Rex has it, and its dividers stay in step: move one in Roost or in a Rex app and the
  other follows. Split two Rex terminals of the same Rex space in Roost and Rex splits their tab
  the same way.
- Drag a conversation or terminal from the list onto a pane: near an edge it opens beside that
  pane, in the middle it takes the pane's place. Drop it on another row of the list and the two
  show side by side. Drag one of a split tab back onto the list and it leaves the split and
  shows alone (in Rex too, in a tab of its own).

### Files, Git and GitHub

<img src="docs/github.png" align="right" width="360" alt="The Git panel with this branch's pull request, the open pull requests, and one of them open with its checks (made-up repository)">

- Files and Git pages in the panel on the right, for the open conversation's folder: file tree, search, changed files, a diff
  against the last commit, an editor (Ctrl+S saves), worktrees and recent commits. Click a
  commit to see what it changed.
- GitHub in the Git panel, read only: the current branch's pull request (review state and
  checks), then the repository's open pull requests and issues. One opens in a tab below with
  its description, checks, changed files with their diffs, and comments; "Open on GitHub" goes
  to the browser.
- It reads through the GitHub CLI (`gh`) and its login, so Roost never handles a token: install
  it and run `gh auth login` once.
- Git worktrees: make one for a branch and start a conversation in it in one step. It shows in
  the sidebar under its repository, with its branch. Remove it from the Git panel once nothing
  runs in it (the folder goes; the branch and its commits stay).

<br clear="right">

### Sleep, and what runs

- Sleep and hibernation: after 15 idle minutes (you can change that) a conversation's Claude
  process exits. In Rex its tab stays, waiting, so every Rex app still shows it. After a day
  asleep (or an hour, eight hours, or never) it hibernates: the tab closes too, and nothing of it
  runs until you click it. A right-click on a
  conversation sleeps it now, or keeps it running.
- The shield in a conversation's bar (in its "..." menu while the pane is narrow) runs its Claude
  with permission checks bypassed (`--dangerously-skip-permissions`), in chat, in Roost's terminal
  and in its Rex tab; Claude restarts to take it, and the shield stays lit while it is on. Click
  again to be asked again.
- Claude Code's background sessions (`claude --bg`, or pressing ← while Claude is busy) are listed
  with their state. Opening one shows it with `claude attach`; Sleep stops it (`claude stop`) and
  opening it again starts it; Delete takes it off Claude's list too. When ← moves a conversation
  to the background, only the new one is listed.
- The status bar counts the conversations Rex holds. Point at it for a quick list, or click it
  for the full list in Settings; Settings > Running lists every one that runs. In every list a right-click sleeps, hibernates or deletes a conversation.
- The status bar also shows the memory and CPU that Roost, the Rex server and Claude Code use on
  this computer (with what they start, such as MCP servers), and nothing else. Point at it for
  each one; click it for Settings > Resources, with charts of the last 5 minutes, 30 minutes or
  2 hours. It is measured every 5 seconds and can be turned off there.

<p align="center"><img src="docs/resources.png" width="640" alt="Settings > Resources: memory and CPU of Roost, Rex and Claude Code, with charts"></p>

### Make it yours

- Five dark themes, an accent colour if you want one, zoom, and the interface in 10 languages:
  English, 简体中文, 繁體中文, 日本語, 한국어, Español, Français, Deutsch, Português (Brasil) and
  Русский.
- Project settings (a right-click on a project, or the plug above a conversation) turns Claude Code's own plugins, MCP
  servers and skills on or off, for one project or, plugins and skills, for all of them. Every
  conversation loads what is on, so a project that skips what it doesn't need starts with fewer
  tokens. The page shows how many, in all and for each, as Claude Code estimates them (no model is
  asked), and when a plugin or skill was last used. A folder you add shows this page first. The
  choices are in Claude Code's own files (a project's `.claude/settings.local.json`,
  kept out of git), so they also count without Roost.
- Mods: a folder with a `mod.json` adds themes, sounds, commands in the right-click menus, hooks
  (a command when a conversation finishes or needs you), or pages in the panel on the right (the
  mod's own page, sealed off from the network and from Roost). Settings > Mods turns each on or
  off. How to make one: [docs/mods.md](docs/mods.md).

## Install

Roost runs on Windows 11. The Mac build exists in the code but hasn't been tested yet.

1. Install [Claude Code](https://code.claude.com/docs/en/overview) and sign in once.
2. Download `Roost_<version>_x64-setup.exe` from the
   [Releases](https://github.com/iakacer/roost/releases) page and run it. It installs for your
   user only, without admin rights.
3. The installer isn't code-signed, so Windows SmartScreen will warn you the first time. Click
   "More info", then "Run anyway".
4. Microsoft Defender has also quarantined a Roost build as `Trojan:Win32/Bearfoos.A!ml`. The
   `!ml` marks a machine-learning guess, which unsigned programs get more often, not a match with
   known malware. If it happens to you: Windows Security > Virus & threat protection > Protection
   history, open the entry, and choose Restore. The whole source is in this repository if you'd
   rather build Roost yourself.

Roost uses the Claude Code you already have and its login. It doesn't ask for an API key.

Every hour Roost asks GitHub for the latest release and shows a link in the status bar when there
is a newer one. Nothing about you or your projects is sent. Settings > About Roost has a Check for
updates button and a switch that turns the automatic check off.
On Windows that link can install the update: right away, or once no conversation is working.
Roost checks the installer against the SHA-256 GitHub lists for it, quits, installs, and starts
again. Sleeping Rex tabs then get the new waiting screen; a tab with Claude running in it gets
it after it goes to sleep.

## Works with Rex (optional)

[Rex](https://superlogical.com/rex) is a terminal from Superlogical that keeps its sessions on a
server. With Rex installed, Roost runs each conversation's terminal in the Rex server instead of
its own:

- Terminals keep running when you close Roost, and Roost picks them up again when it opens.
- If Rex runs as a Windows service, that starts a minute or two after Windows. Roost waits for it
  instead of starting a server of its own in its place.
- The same terminals show up in the Rex apps on your Mac, iPhone or iPad.
- A sleeping conversation keeps its tab in Rex, with its name and a short screen: press Enter to
  resume it, or q for a plain shell.
- Other Rex servers your Rex knows about (a Mac on your Tailscale network, for example) appear in
  the sidebar at the top, each in its own block with its name centred. Their Rex spaces fold like
  your workspaces, and Roost can show and type into their terminals. The + on a
  space opens a new tab there, with Claude Code (typed into its shell, so that machine's own
  setup applies) or a plain shell, without changing what that machine's screen shows.
- On another host, a tab that waits for Enter before it resumes its conversation (a script whose
  name ends in `-tab` and that tells Rex how to start it again) is listed as a conversation:
  click it to resume, right-click to put it to sleep (Ctrl+C twice) or to hibernate it (its tab
  closes and it stays listed under its space, to open again with a click). Idle ones sleep on
  their own like the ones here; they only hibernate when you ask, so that machine's Rex apps
  keep the tab. Any terminal of another host can be closed from its right-click menu.
- Right-click a host's name or a Rex space to give it a colour too. The host's name has that
  colour wherever it shows up: on the entries of Your turn and in the bar of its terminals. A
  space keeps its own inside its host's block, so you can see what belongs where. In Custom order,
  hosts and Rex spaces drag like workspaces.
- Rex's command palette gets an "Open in Roost" action for the terminal you're looking at.

Without Rex, Roost uses its own terminals, which stop when Roost closes. Settings > Rex chooses
between them.

## Build from source

You need Node.js and Rust.

    npm install
    npm run tauri dev                      # run with hot reload
    npm run build:installer                # installer in src-tauri/target/release/bundle/nsis
    npm run check                          # type check
    node scripts/i18n-check.mjs            # every language has every text

`build:installer` is `npm run tauri build` without the paths of your home folder in the programs,
which Rust would otherwise write there.

`ROOST_INSTANCE=1` starts a second Roost next to the one you use, for testing. `ROOST_HOME` reads
Claude's files from another folder instead of your home (the screenshots use made-up
projects this way). `ROOST_REX` points at a `rex` binary in an unusual place, and
`ROOST_REX=none` acts as if Rex weren't installed. `ROOST_DEBUG=1` saves the first 64 KB of each
terminal's output to `%TEMP%\roost-<id>.raw`.

## FAQ

**Does Roost need an API key?** No. It runs the Claude Code you already have, with its own login.

**Is Roost made by Anthropic?** No. It is an independent project; see Credits.

**Does it run on Mac or Linux?** Roost runs on Windows 11. The Mac build exists in the code but
hasn't been tested yet.

**Do I need Rex?** No. Without Rex, Roost uses its own terminals, which stop when Roost closes.

**What does it cost?** Nothing. Roost is open source under the MIT license.

## Credits

Roost is an independent project. It isn't made by, or affiliated with, Anthropic or Superlogical.

- [Claude Code](https://code.claude.com/docs/en/overview) by Anthropic does the actual
  work. Roost only organizes it.
- [Rex](https://superlogical.com/rex) by Superlogical runs the terminals when it's installed. The
  status dots use OSC 7501, the program status protocol Superlogical published with Rex.
- [herdr](https://herdr.dev) and the Rex apps shaped the look of the sidebar and the pane bars.
  The screen of a sleeping tab follows an agent-sleep mod made for herdr.
- [Project Manager](https://marketplace.visualstudio.com/items?itemName=alefragnani.project-manager)
  by Alessandro Fragnani keeps the project list that Roost reads.
- Built with [Tauri](https://tauri.app), [Svelte](https://svelte.dev),
  [xterm.js](https://xtermjs.org), [CodeMirror](https://codemirror.net),
  [portable-pty](https://crates.io/crates/portable-pty), [marked](https://marked.js.org) and
  [DOMPurify](https://github.com/cure53/DOMPurify). On Windows it ships Microsoft's
  [ConPTY](https://github.com/microsoft/terminal) (MIT).

## License

MIT, see [LICENSE](LICENSE).
