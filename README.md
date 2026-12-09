<p align="center"><img src="static/logo.svg" width="200" alt="Roost logo"></p>

# Roost

A small desktop app for working with Claude Code across projects, in the spirit of
VS Code + Project Manager + the Claude Code extension. It works alongside Rex
(Superlogical's terminal multiplexer) when Rex is installed.

- Left: workspaces (VS Code Project Manager's list plus every folder with Claude conversations),
  each with its conversations from `~/.claude/projects`, newest first.
- Each conversation opens as a chat (headless `claude -p`, stream-json) or a terminal
  (`claude --resume <id>`); `+` starts a new one. Only one of them runs it at a time.
- Status dots come from Claude itself (OSC 7501): working, waiting for you, done, idle, asleep.
  Conversations running elsewhere on the machine (Rex, VS Code, another terminal) show their
  status too, and their chat view follows along read-only.
- Right: a file panel for the conversation's folder: git changes, the file tree, and a
  CodeMirror editor with a diff against the last commit. Ctrl+S saves.
- Conversations nobody is looking at are shut down after 15 idle minutes and resume on click,
  so only the ones in use take memory. "保持运行" (keep running) exempts one.

## Rex

The Rex bar at the bottom of the sidebar shows Rex's state. Roost looks for `rex` on PATH and
where its installers put it; if it is somewhere else, paste its path into the bar. The bar can
also start the Rex server. When Rex is installed, terminals run in the Rex server (one Rex
session per workspace, one window per conversation) and Roost shows them itself over Rex's
server API, so they keep running when Roost closes and Roost picks them up again when it
opens. Each runs under `roost-hold`, a small helper (about 2 MB): when Claude quits, whether
put to sleep after 15 idle minutes or with Ctrl+C twice, the tab stays in Rex with the
conversation's name and a waiting screen ("按 Enter 恢复对话", q for a plain shell), so every Rex
app still shows it and can resume it. "保持运行" (keep running) exempts one from sleeping. Roost
names each of its tabs after the conversation and renames it when a new conversation gets its
title. With a Rex app connected (Rex for Mac), "在 Rex 应用里显示" shows the same
terminal there. The bar also adds "Open in Roost" to Rex's command palette, which shows the
conversation of the focused terminal in Roost (via a `roost://open?pid=` link).

Other Rex hosts this machine's Rex knows (`rex hosts`, such as a Mac's Rex server over
Tailscale) are listed at the top of the sidebar with their sessions and terminals; Roost shows
and drives those terminals too. Their conversations live on that machine, so there is no chat
view or file panel for them, and Roost doesn't put them to sleep on its own. When the last
terminal of a Rex session closes, Roost closes the empty session too.
Details and what was tried: `ai/rex.md`.

Stack: Tauri 2 (Rust) + Svelte 5 + xterm.js + CodeMirror 6; terminals via portable-pty.
On Windows a newer ConPTY is bundled (`src-tauri/conpty`, see its README).

## Develop

    npm install
    npm run tauri dev
    npm run tauri build -- --no-bundle   # src-tauri/target/release/roost.exe
    npm run tauri build                  # Windows: an NSIS installer in target/release/bundle/nsis

`ROOST_DEBUG=1` saves the first 64 KB of each terminal's raw output to `%TEMP%\roost-<id>.raw`.
`ROOST_INSTANCE=1` runs a second Roost next to the usual one (for testing); `ROOST_REX` points at
a `rex` binary that isn't in a usual place.

## License

MIT, see [LICENSE](LICENSE). The bundled ConPTY (`src-tauri/conpty/`) is Microsoft's, also MIT.
