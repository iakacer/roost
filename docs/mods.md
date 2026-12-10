# Mods

A mod adds themes, sounds or menu commands to Roost. It is a folder with a `mod.json`, and
nothing else is needed: no build step, no code that runs inside Roost.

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
  ]
}
```

Every field except `api` and `name` can be left out.

| Field | What it is |
| --- | --- |
| `api` | The mods API the mod is written for. Roost 0.15 speaks `1`. |
| `name`, `version`, `description`, `author` | Shown in Settings > Mods. |
| `roost` | The oldest Roost it works with, as `">=0.15.0"`. An older Roost says so instead of loading it. |
| `themes` | Colour sets. They show under Settings > Appearance > Theme, after Roost's own. |
| `sounds` | Files in the mod's folder for `done` (a conversation finished) and `input` (Claude needs an answer). wav or mp3, at most 10 MB each. Pick them in Settings > General > Sound set. |
| `commands` | Items for the right-click menu of a conversation (`"conversation"`) or a workspace (`"workspace"`). |

### Theme colours

All eight are needed, each as `#rgb`, `#rrggbb` or `#rrggbbaa`. Roost is dark, and Claude's
terminal colours are made for a dark background, so keep `bg` dark.

| Colour | Used for |
| --- | --- |
| `bg` | The window behind everything |
| `panel` | The sidebar, the panes, menus |
| `raised` | Buttons and fields |
| `line`, `line2` | Borders, then stronger borders |
| `fg`, `fg2`, `fg3` | Text, then quieter text, then the quietest (hints, times) |

The accent colour stays the person's own choice.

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

One that doesn't apply in that menu is empty. The program starts in `{cwd}`, and Roost doesn't
wait for it.

A mod with commands starts turned off. Settings > Mods shows each command exactly as it will run,
so people can see what they turn on.

## Compatibility

- Roost reads a mod's files; it never runs a mod's code inside itself. A new Roost doesn't break
  a mod because of how Roost works inside.
- Within `api: 1`, Roost only adds things. Fields it doesn't know are ignored, so a mod can carry
  fields for a newer Roost.
- If a mod can't be used (bad JSON, a colour that isn't one, a sound file that isn't there, an
  API this Roost doesn't speak), Settings > Mods says why, and nothing of that mod loads.

## Not here

Some things belong to the tools Roost runs, and work in Roost already:

- What Claude does (hooks, skills, MCP servers, plugins): Claude Code's own plugins and settings.
- The terminals in Rex: Rex's own Lua config.
