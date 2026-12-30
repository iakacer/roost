# Mods

A mod adds themes, sounds, menu commands, hooks or panels to Roost. It is a folder with a `mod.json`,
and nothing else is needed: no build step, and no code of the mod runs inside Roost. A panel is
the mod's own web page, shown in a sealed-off frame.

Settings > Mods lists every mod, turns each on or off, and opens the mods folder:

- Windows: `%APPDATA%\Roost\mods`
- Mac: `~/Library/Application Support/Roost/mods`

Put a mod's folder there and click Reload. To share a mod, zip its folder.

## mod.json

```json
{
  "api": 1,
  "name": "Nord and friends",
  "version": "1.0.0",
  "description": "A Nord theme, two soft sounds, and Open in VS Code.",
  "author": "you",
  "roost": ">=0.15.0",
  "themes": [
    {
      "id": "nord",
      "name": "Nord",
      "bg": "#2e3440", "panel": "#3b4252", "raised": "#434c5e",
      "line": "#4c566a", "line2": "#5b657a",
      "fg": "#eceff4", "fg2": "#d8dee9", "fg3": "#9aa3b5"
    }
  ],
  "sounds": { "done": "done.wav", "input": "input.wav" },
  "commands": [
    { "id": "vscode", "label": "Open in VS Code", "in": ["conversation", "workspace"], "run": ["code", "{cwd}"] }
  ],
  "hooks": [{ "on": ["done", "input"], "command": "vscode" }],
  "panels": [{ "id": "notes", "title": "Notes", "entry": "notes.html" }],
  "permissions": ["conversations"]
}
```

Every field except `api` and `name` can be left out.

| Field | What it is |
| --- | --- |
| `api` | The mods API the mod is written for. Roost 0.15 and later speak `1`. |
| `name`, `version`, `description`, `author` | Shown in Settings > Mods. |
| `roost` | The oldest Roost it works with, as `">=0.15.0"`. An older Roost says so instead of loading it. |
| `themes` | Colour sets. They show under Settings > Appearance > Theme, after Roost's own. |
| `sounds` | Files in the mod's folder for `done` (a conversation finished) and `input` (Claude needs an answer). wav or mp3, at most 10 MB each. Pick them in Settings > Notifications > Sound set. |
| `commands` | Items for the right-click menu of a conversation (`"conversation"`) or a workspace (`"workspace"`). With `"in": []` a command shows in no menu, and only the mod's panel can run it. |
| `hooks` | Run one of the mod's commands when a conversation finishes (`"done"`) or needs an answer (`"input"`). See [Hooks](#hooks). |
| `panels` | Pages in the mod's folder, shown in the panel on the right, each with an icon (its title's first letter) under Files and Git. See [Panels](#panels). |
| `permissions` | What its panels may ask for beyond the basics. Roost 0.16 knows `"conversations"`; others are ignored. |

### Theme colours

All eight are needed, each as `#rgb`, `#rrggbb` or `#rrggbbaa`. Roost is dark, and Claude's
terminal colours are made for a dark background, so keep `bg` dark.

| Colour | Used for |
| --- | --- |
| `bg` | The window, with the lists that lie on it: the sidebar and the panel on the right |
| `panel` | What is read and worked in: a conversation, an open file, Settings |
| `raised` | Buttons and fields, menus, your own messages |
| `line`, `line2` | Thin lines, then stronger ones |
| `fg`, `fg2`, `fg3` | Text, then quieter text, then the quietest (hints, times) |

`fg` is also the colour of the main button and of switches, until the person picks an accent colour.
Keep `fg3` readable: at least 4.5 to 1 on all three backgrounds.

### Commands

`run` is a program and its arguments. It runs as it is, without a shell, so a title with odd
characters in it stays one argument. A bare program name is looked for on PATH. These are filled
in, inside any argument:

| | In a conversation's menu | In a workspace's menu |
| --- | --- | --- |
| `{cwd}` | its folder | the workspace folder |
| `{id}` | the conversation ID | |
| `{title}` | its title | |
| `{name}` | | the workspace name |
| `{event}` | `done` or `input`, when a hook runs it | |

One that doesn't apply in that menu is empty. The program starts in `{cwd}`, and Roost doesn't
wait for it.

A mod with commands starts turned off. Settings > Mods shows each command exactly as it will run,
so people can see what they turn on.

## Hooks

```json
"commands": [
  { "id": "push", "label": "Push to my phone", "in": [], "run": ["curl", "-d", "{title}: {event}", "https://ntfy.sh/my-private-topic"] }
],
"hooks": [{ "on": ["done", "input"], "command": "push" }]
```

A hook runs a command from `commands` at the same moments as Roost's sound: a conversation
finished, or Claude needs an answer, unless it is the conversation you are looking at. The
command gets `{id}`, `{title}`, `{cwd}` and `{event}` of that conversation. With `"in": []` it
shows in no menu.

A hook runs a command, so a mod with hooks starts turned off, like any mod with commands, and
Settings > Mods shows what runs when. Sending something to the internet, as above, sends the
conversation's title there: say so in your mod's description.

## Panels

A panel is an `.html` page in the mod's folder, with any scripts, styles, images and data files
next to it. Roost shows it in a frame that is sealed off:

- It loads only its own mod's files. No network, no other mod's files, no Roost page.
- It has no origin of its own: no cookies, no localStorage, no access to the page around it.
- It can't call Roost's internals. It talks to Roost by messages only, below.

So a panel can't send anything out of the computer, and it can do only what the messages allow.
Inline `<script>` and `<style>` are fine. A mod with a panel starts turned off, like one with
commands.

### Messages from Roost

Every message is an object with `roost: 1` and a `type`:

| `type` | When | Fields |
| --- | --- | --- |
| `init` | The page has loaded | `api`, `mod`, `panel`, `lang` (the interface language), `permissions`, `vars`, `context` |
| `theme` | The colours changed | `vars` |
| `context` | Another conversation is open | `context` |
| `event` | A conversation finished or needs an answer (only with `"conversations"`) | `event`: `{ kind: "done" \| "input", id, title, cwd }` |
| `reply` | The answer to a request | `id`, then `result` or `error` |

`vars` holds Roost's CSS variables, so a panel can look like the rest: `--bg`, `--panel`,
`--raised`, `--line`, `--line-2`, `--fg`, `--fg-2`, `--fg-3`, `--accent`, `--radius`, `--r-sm`,
`--mono`, `--font`. `context` is the conversation open in Roost (`{ id, title, cwd }`; `id` is
empty for a plain terminal), or `null`.

### Requests to Roost

Send `{ roost: 1, type: "request", id, method, params }` to `parent`; the `reply` carries the
same `id`.

| `method` | `params` | Result |
| --- | --- | --- |
| `storage.get` | `{ key }` | What was stored, or `null` |
| `storage.set` | `{ key, value }` | Stores any JSON value (`null` removes it). At most 1 MB for the whole mod. |
| `storage.keys` | | The keys stored |
| `copy` | `{ text }` | Puts the text on the clipboard |
| `run` | `{ command }` | Runs one of the mod's own commands for the open conversation |
| `conversations` | | Every conversation: `{ id, title, cwd, workspace, status, modified }` (needs `"conversations"`) |
| `open` | `{ id }` | Opens a conversation in Roost (needs `"conversations"`) |

`status` is one of `starting`, `working`, `blocked` (needs an answer), `done`, `idle`, `asleep`,
`error`.

### A starting point

```html
<!doctype html>
<meta charset="utf-8">
<style>
  body { margin: 0; padding: 4px 16px 16px; background: var(--panel); color: var(--fg); font: 13px/18px var(--font); }
  textarea { box-sizing: border-box; width: 100%; height: 50vh; padding: 8px; border: 0; border-radius: var(--r-sm); background: var(--raised); color: inherit; font: inherit; }
</style>
<p id="open">Nothing open</p>
<textarea id="note"></textarea>
<script>
  let n = 0;
  const waiting = {};
  const ask = (method, params) => new Promise((ok, fail) => {
    const id = ++n;
    waiting[id] = { ok, fail };
    parent.postMessage({ roost: 1, type: "request", id, method, params }, "*");
  });
  let folder = "";
  addEventListener("message", async (e) => {
    const m = e.data;
    if (!m || m.roost !== 1) return;
    if (m.type === "reply") {
      const w = waiting[m.id];
      delete waiting[m.id];
      return m.error ? w.fail(m.error) : w.ok(m.result);
    }
    if (m.vars) for (const [k, v] of Object.entries(m.vars)) document.documentElement.style.setProperty(k, v);
    if (m.type === "init" || m.type === "context") {
      folder = m.context?.cwd ?? "";
      document.getElementById("open").textContent = m.context ? m.context.title : "Nothing open";
      document.getElementById("note").value = (await ask("storage.get", { key: folder })) ?? "";
    }
  });
  document.getElementById("note").addEventListener("input", (e) => ask("storage.set", { key: folder, value: e.target.value }));
</script>
```

This keeps a note per folder: open a conversation, write, and the note is there next time.

## Compatibility

- Roost reads a mod's files; it never runs a mod's code inside itself. A new Roost doesn't break
  a mod because of how Roost works inside.
- Within `api: 1`, Roost only adds things. Fields it doesn't know are ignored, so a mod can carry
  fields for a newer Roost.
- If a mod can't be used (bad JSON, a colour that isn't one, a sound file or panel page that
  isn't there, an API this Roost doesn't speak), Settings > Mods says why, and nothing of that
  mod loads.
- Panels and permissions came in Roost 0.16, hooks and `{event}` in 0.17: a mod that uses them
  should say `"roost": ">=0.16.0"` or `">=0.17.0"`. An older Roost ignores what it doesn't know.

## Not here

Some things belong to the tools Roost runs, and work in Roost already:

- What Claude does (hooks, skills, MCP servers, plugins): Claude Code's own plugins and settings.
- The terminals in Rex: Rex's own Lua config.
