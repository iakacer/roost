<script lang="ts">
  // The few line icons Roost uses (24-unit grid, drawn with the current text colour).
  const paths = {
    search: "M11 4a7 7 0 1 0 0 14a7 7 0 0 0 0-14z M20 20l-4-4",
    plus: "M12 5v14 M5 12h14",
    chevron: "M9 6l6 6l-6 6",
    computer: "M4 5h16v11H4z M9 20h6 M12 16v4",
    files: "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z M14 3v5h5",
    moon: "M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z",
    pin: "M12 17v5 M9 3h6l-1 6l3 4H7l3-4z",
    shield: "M12 3l7 3v5c0 4.5-3 8.5-7 10c-4-1.5-7-5.5-7-10V6z",
    unshield: "M12 3l7 3v5c0 4.5-3 8.5-7 10c-4-1.5-7-5.5-7-10V6z M4 4l16 16",
    cast: "M4 6h16v12H4z M10 10l4 2l-4 2z",
    rex: "M4 5h16v14H4z M7 9l3 3l-3 3 M12 15h5",
    agent: "M12 3v3 M7 8h10a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z M9.5 13h.01 M14.5 13h.01",
    gear: "M12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6z M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3a1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5a1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8a1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1a1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5a1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z",
    github: "M15 22v-4a4.8 4.8 0 0 0-1-3.5c3 0 6-2 6-5.5c.08-1.25-.27-2.48-1-3.5c.28-1.15.28-2.35 0-3.5c0 0-1 0-3 1.5c-2.64-.5-5.36-.5-8 0C6 2 5 2 5 2c-.3 1.15-.3 2.35 0 3.5A5.4 5.4 0 0 0 4 9c0 3.5 3 5.5 6 5.5c-.39.49-.68 1.05-.85 1.65c-.17.6-.22 1.23-.15 1.85v4 M9 18c-4.51 2-5-2-7-2",
    sidebar: "M4 5h16v14H4z M9.5 5v14",
    folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    branch: "M6 3v12 M18 9a3 3 0 1 0 0-6a3 3 0 0 0 0 6z M6 21a3 3 0 1 0 0-6a3 3 0 0 0 0 6z M18 9a9 9 0 0 1-9 9",
    refresh: "M20 11a8 8 0 0 0-14.8-4 M4 4v4h4 M4 13a8 8 0 0 0 14.8 4 M20 20v-4h-4",
    cols: "M4 5h16v14H4z M12 5v14",
    rows: "M4 5h16v14H4z M4 12h16",
    expand: "M4 9V4h5 M20 9V4h-5 M4 15v5h5 M20 15v5h-5",
    shrink: "M9 4v5H4 M15 4v5h5 M9 20v-5H4 M15 20v-5h5",
    min: "M6 12h12",
    max: "M6.5 6.5h11v11h-11z",
    close: "M6.5 6.5l11 11 M17.5 6.5l-11 11",
    sort: "M7 4v16 M4 17l3 3l3-3 M17 20V4 M14 7l3-3l3 3",
    check: "M5 12.5l4.5 4.5L19 7",
    info: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18z M12 11v5 M12 7.5h.01",
    pulse: "M3 12h4l3-7l4 14l3-7h4",
    pr: "M6 3a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5z M6 8v8 M6 16a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5z M18 16a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5z M18 16V9a3 3 0 0 0-3-3h-4 M13 4l-2 2l2 2",
    turn: "M4 13l2.5-8h11L20 13v6H4z M4 13h5a3 3 0 0 0 6 0h5",
    clock: "M12 4a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17z M12 8v4.5l3 2",
    panel: "M4 5h16v14H4z M14.5 5v14",
    issue: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18z M12 10.5a1.5 1.5 0 1 0 0 3a1.5 1.5 0 0 0 0-3z",
  } as const;
  let { name, size = 15 }: { name: keyof typeof paths; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>

<style>
  svg {
    flex: none;
    display: block;
  }
</style>
