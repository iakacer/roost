<script lang="ts">
  import { onMount, untrack, tick } from "svelte";
  import { chime, readySound } from "$lib/sound";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir, openUrl } from "@tauri-apps/plugin-opener";
  import { getVersion } from "@tauri-apps/api/app";
  import { invoke } from "@tauri-apps/api/core";
  import { store, subRunning, SHELLS, STATUS_WORDS as label, type Status, type Layout, type Parked } from "$lib/store.svelte";
  import Pane from "$lib/Pane.svelte";
  import { ago, folderKey, listShells, type Workspace, type SubAgent, type RexHost, type RemoteTerm } from "$lib/api";
  import Menu, { menuAt, type MenuAt, type MenuItem } from "$lib/Menu.svelte";
  import { drag } from "$lib/drag";
  import Terminal from "$lib/Terminal.svelte";
  import FilePanel from "$lib/FilePanel.svelte";
  import Icon from "$lib/Icon.svelte";
  import Settings, { type SettingsTab } from "$lib/Settings.svelte";
  import ConvList, { type Conv, type ConvGroup } from "$lib/ConvList.svelte";
  import { conversationItems, convItems, shellItems, modItems } from "$lib/menus";
  import { emit, onEvent } from "$lib/events";
  import { mods } from "$lib/mods.svelte";
  import ModPanel from "$lib/ModPanel.svelte";
  import TurnPanel from "$lib/TurnPanel.svelte";
  import { turn } from "$lib/turn.svelte";
  import { work } from "$lib/work.svelte";
  import { todos } from "$lib/todos.svelte";
  import { prefs, applyPrefs, THEMES, HUES } from "$lib/prefs.svelte";
  import Palette, { type PaletteItem } from "$lib/Palette.svelte";
  import { panel, showPanel, filesFor } from "$lib/files.svelte";
  import { t } from "$lib/i18n.svelte";
  import { usage, watchUsage, GROUPS, sum, cpuSum, bytes, pct } from "$lib/usage.svelte";
  import { update, watchUpdates, available, RELEASES, canInstall, installUpdate } from "$lib/update.svelte";

  /** A workspace's badge colour, the same every time for the same name. */
  const BADGES = ["#3fae8f", "#d9677a", "#5b8def", "#e08a3c", "#9b7be0", "#4aa8c9"];
  const hue = (name: string) => BADGES[[...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % BADGES.length];

  const SHOWN = 6;
  let showAll = $state<Record<string, boolean>>({});
  let settings = $state(false);
  let settingsTab = $state<SettingsTab>("general");
  /** The project the settings' plugins page is about. */
  let settingsFor = $state("");
  const openSettings = (tab: SettingsTab = "general", project = "") => ((settingsTab = tab), (settingsFor = project), (settings = true));
  const projectSettings = (cwd: string) => openSettings("plugins", store.workspaces.find((w) => folderKey(w.path) === folderKey(cwd))?.path ?? cwd);
  /** Windows: Roost draws its own title bar (the window has no frame; see tauri.windows.conf.json). */
  const ownFrame = navigator.userAgent.includes("Windows");
  const win = getCurrentWindow();
  // The right-hand panel leaves the conversation at least 400 px; where that leaves less than 280
  // for itself, it folds and comes over the conversation instead (files.svelte.ts).
  const RAIL = 46, CONV = 400, PANEL = 280;
  let panelW = $state(Number(localStorage.getItem("panelW")) || 480);
  let winW = $state(innerWidth);
  let room = $derived(winW - (prefs.p.sideHidden ? 8 : prefs.p.sidebar + 8) - 8 - RAIL);
  $effect(() => {
    panel.narrow = room - CONV < PANEL;
  });
  let panelShown = $derived(Math.min(panelW, panel.narrow ? room - 24 : room - CONV));

  const dragPanel = (e: PointerEvent) =>
    drag(e, (m) => (panelW = Math.max(PANEL, Math.min(innerWidth - m.clientX - 4 - RAIL, room - CONV))),
      () => localStorage.setItem("panelW", String(panelW)));

  /** The folder Files and Git are about: the open conversation's, on this computer. */
  let folder = $derived(store.open && !store.open.host ? store.open.cwd : null);
  let modPanel = $derived(mods.panels.find((p) => panel.page === `mod:${p.key}`));
  /** The page on screen: one that has nothing to show now gives way to "Your turn" until it has. */
  let page = $derived(modPanel ? panel.page : folder && (panel.page === "files" || panel.page === "git") ? panel.page : "turn");
  /** Its icon opens a page; the open page's own icon folds the panel to the icons. */
  const pickPage = (p: string) => showPanel(!(panel.open && page === p), p);
  let repo = $derived(folder ? filesFor(folder) : null);
  // On its own: a derived value doesn't follow state it made itself (filesFor makes it).
  let changes = $derived(repo?.changes?.length ?? 0);
  // The Files and Git pages keep themselves up to date; for the number on the icon alone, slower.
  $effect(() => {
    const f = repo;
    if (!f || (panel.open && (page === "files" || page === "git"))) return;
    f.poll();
    const id = setInterval(() => document.hasFocus() && f.poll(), 15_000);
    return () => clearInterval(id);
  });
  /** The splitter between two panes: the share of the first follows the pointer. */
  const dragRatio = (e: PointerEvent, n: Extract<Layout, { dir: string }>) => {
    const box = (e.currentTarget as HTMLElement).parentElement!.getBoundingClientRect();
    drag(e, (m) => {
      const r = n.dir === "row" ? (m.clientX - box.left) / box.width : (m.clientY - box.top) / box.height;
      n.ratio = Math.max(0.15, Math.min(0.85, r));
    }, () => store.pushRatio(n));
  };
  const dragSide = (e: PointerEvent) =>
    drag(e, (m) => (prefs.p.sidebar = Math.max(200, Math.min(m.clientX, 520))), () => prefs.set("sidebar", prefs.p.sidebar));


  /** The open menu (a + button's or a right-click's). */
  let menu = $state<MenuAt | null>(null);
  let shells = $state<[string, string[]][]>([]);
  listShells().then((s) => (shells = s));

  /** What a + in a workspace can start there. */
  const addItems = (cwd: string): MenuItem[] => [
    { label: "Claude Code", hint: t("New conversation"), action: () => store.newConversation(cwd) },
    ...shells.map(([name, argv]): MenuItem => ({ label: t(name), hint: t("Terminal"), action: () => store.newShell(cwd, name, argv) })),
  ];
  /** A new tab in a space of another Rex host. */
  const remoteAdd = (h: RexHost, sessionId: string): MenuItem[] => [
    { label: "Claude Code", hint: t("New conversation"), action: () => store.newRemote(h, sessionId, true) },
    { label: t("Terminal"), hint: h.label, action: () => store.newRemote(h, sessionId, false) },
  ];
  /** A terminal of another Rex host; a lazy agent tab (claude-tab) sleeps and hibernates. */
  const remoteItems = (h: RexHost, sessionId: string, term: RemoteTerm): MenuItem[] => {
    const key = `rex:${h.label}:${term.block_id}`;
    const close: MenuItem = { label: t("Close terminal"), danger: true, confirm: t("Click again: close it (what runs in it stops)"), action: () => store.closeRemote(key) };
    if (!term.tab) return [{ label: t("Open"), action: () => store.showRemote(h, sessionId, term) }, "-", close];
    return [
      { label: t("Open"), action: () => store.showRemote(h, sessionId, term) },
      ...(term.state ? [{ label: t("Sleep"), action: () => store.sleepRemote(key) } as MenuItem] : []),
      ...(store.canPark(key) ? [{ label: t("Hibernate"), hint: t("closes its Rex tab"), action: () => store.hibernateRemote(key) } as MenuItem] : []),
      { label: store.keep[key] ? t("Stop keeping running") : t("Keep running"), action: () => store.toggleKeep(key) },
      "-",
      close,
    ];
  };
  const parkedItems = (h: RexHost, p: Parked): MenuItem[] => [
    { label: t("Open"), action: () => store.unpark(h, p) },
    { label: t("Remove from list"), hint: t("Claude's file stays"), action: () => store.setParked(h.label, (store.parked[h.label] ?? []).filter((x) => x.id !== p.id)) },
  ];
  const awakeIn = (keys: string[]) => keys.filter((k) => store.canSleep(k));
  /** Put a folder in the list. A new one shows its settings first, so that its conversations start
   *  with what it needs; then `next`. */
  function addProject(path: string, label: string, next = () => {}) {
    if (store.workspaces.some((w) => folderKey(w.path) === folderKey(path))) return next();
    store.addFolder(path);
    openSettings("plugins", path);
    first = { label, next };
  }
  let first = $state<{ label: string; next: () => void } | null>(null);
  $effect(() => {
    if (settings || !first) return;
    const { next } = first;
    first = null;
    untrack(next);
  });
  async function importFolder() {
    const path = await pickFolder({ directory: true, title: t("Import a folder as a workspace") }).catch(() => null);
    if (typeof path === "string") addProject(path, t("All set"));
  }
  /** A new conversation in a folder picked now (added to the list if it isn't there). */
  async function newInFolder() {
    const path = await pickFolder({ directory: true, title: t("New conversation in a folder…") }).catch(() => null);
    if (typeof path !== "string") return;
    addProject(path, t("Start the conversation"), () => store.newConversation(path));
  }
  /** Running, or asleep in a Rex tab: what "Hibernate all" would end. */
  const deepIn = (keys: string[]) => keys.filter((k) => store.canSleep(k) || store.sleepingTab(k));
  const headItems = (): MenuItem[] => {
    const ids = store.workspaces.flatMap((w) => rows(w).map((r) => r.id));
    const awake = awakeIn(ids), deep = deepIn(ids);
    // A conversation belongs to a folder: the one of the conversation open now, else the first.
    const here = store.workspaces.find((w) => store.open && folderKey(w.path) === folderKey(store.open.cwd)) ?? store.workspaces[0];
    return [
      ...(here ? [{ label: t("New conversation"), hint: here.name, action: () => store.newConversation(here.path) } as MenuItem] : []),
      { label: t("New conversation in a folder…"), action: newInFolder },
      "-",
      { label: t("Import folder…"), hint: t("as a workspace"), action: importFolder },
      { label: t("Sleep all"), hint: awake.length ? t("{n} running", { n: awake.length }) : t("none running"), action: () => store.sleepAll(awake) },
      { label: t("Hibernate all"), hint: t("closes Rex tabs"), action: () => store.hibernateAll(deep) },
    ];
  };
  /** Background colours picked by right-click (prefs.tints): a Rex host's block, a folder's. */
  const tintOf = (key: string): string | undefined => prefs.p.tints[key];
  function setTint(key: string, c: string | null) {
    const next = { ...prefs.p.tints };
    if (c) next[key] = c;
    else delete next[key];
    prefs.set("tints", next);
  }
  // The colour picker lives outside the menu: the menu closes when the picker takes the focus.
  let picker = $state<HTMLInputElement>();
  let picking = "";
  let menuPos = { x: 0, y: 0 };
  $effect(() => {
    if (menu) menuPos = { x: menu.x, y: menu.y };
  });
  function pickTint(key: string) {
    if (!picker) return;
    picking = key;
    picker.value = tintOf(key) ?? HUES[0];
    picker.style.left = `${menuPos.x}px`;
    picker.style.top = `${menuPos.y}px`;
    picker.click();
  }
  const tintItems = (key: string): MenuItem[] => [
    { label: t("Background colour"), swatches: HUES, current: tintOf(key), pick: (c) => setTint(key, c), custom: () => pickTint(key) },
  ];

  /** The sidebar's order (prefs.sort): "recent" as listed, or "custom" (prefs.order). One not in
   *  the custom order yet (a new folder) comes first, in recent order. */
  function arranged<T>(list: T[], key: (x: T) => string): T[] {
    if (prefs.p.sort !== "custom") return list;
    const at = new Map(prefs.p.order.map((k, i) => [k, i]));
    return list.map((x, i) => ({ x, i, o: at.get(key(x)) ?? -1 })).sort((a, b) => a.o - b.o || a.i - b.i).map((v) => v.x);
  }
  const wsKey = (w: Workspace) => "ws:" + folderKey(w.path);
  /** A worktree listed under its repository (which is in the list too). */
  const nestedWt = (w: Workspace) => !!w.worktreeOf && store.workspaces.some((m) => folderKey(m.path) === folderKey(w.worktreeOf!));
  /** Workspaces in sidebar order; a repository's worktrees stay right after it. */
  let sideWs = $derived.by(() => {
    const ws = store.workspaces;
    if (prefs.p.sort !== "custom") return ws;
    const wts = (top: Workspace) => ws.filter((w) => nestedWt(w) && folderKey(w.worktreeOf!) === folderKey(top.path));
    return arranged(ws.filter((w) => !nestedWt(w)), wsKey).flatMap((top) => [top, ...arranged(wts(top), wsKey)]);
  });
  let sideHosts = $derived(arranged(store.hosts, (h) => "host:" + h.label));
  const sortItems = (): MenuItem[] => [
    { label: t("Recent"), hint: t("latest conversation first"), checked: prefs.p.sort === "recent", action: () => prefs.set("sort", "recent") },
    { label: t("Custom"), hint: t("drag to reorder (or Alt+↑/↓)"), checked: prefs.p.sort === "custom", action: () => prefs.set("sort", "custom") },
  ];

  // Custom order by hand: a heading drags up or down within its own list (`data-sort`: hosts, a
  // host's spaces, workspaces, a repository's worktrees); Alt+Up/Down moves it from the keyboard.
  let moving = $state<{ key: string; over: string; after: boolean } | null>(null);
  const rowsOf = (list: string) => [...document.querySelectorAll<HTMLElement>(`aside [data-sort="${CSS.escape(list)}"]`)];
  function reorder(list: string, key: string, over: string, after: boolean) {
    if (over === key) return;
    const keys = rowsOf(list).map((r) => r.dataset.key!).filter((k) => k !== key);
    keys.splice(keys.indexOf(over) + (after ? 1 : 0), 0, key);
    prefs.set("order", [...keys, ...prefs.p.order.filter((k) => !keys.includes(k) && k !== key)]);
  }
  function sortDrag(e: PointerEvent) {
    const row = e.currentTarget as HTMLElement;
    const { sort: list, key } = row.dataset as { sort: string; key: string };
    if (prefs.p.sort !== "custom" || e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    const y0 = e.clientY;
    const move = (m: PointerEvent) => {
      if (!moving) {
        if (Math.abs(m.clientY - y0) < 5) return;
        row.setPointerCapture(m.pointerId);
      }
      const rows = rowsOf(list);
      const hit = rows.find((r) => {
        const b = r.getBoundingClientRect();
        return m.clientY < b.top + b.height / 2;
      });
      moving = hit ? { key, over: hit.dataset.key!, after: false } : { key, over: rows[rows.length - 1].dataset.key!, after: true };
    };
    const up = () => {
      removeEventListener("pointermove", move);
      if (!moving) return;
      reorder(list, moving.key, moving.over, moving.after);
      moving = null;
      // The click that ends a drag doesn't also fold the heading.
      const swallow = (c: Event) => c.stopPropagation();
      addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => removeEventListener("click", swallow, { capture: true }));
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up, { once: true });
  }
  // A row of the list dragged into the main area: dropped on a pane's edge it opens beside that
  // pane (a split), in its middle it takes the pane's place. A row of a split tab dropped back on
  // the list leaves the split and shows alone; dropped on another row of the list, the two show
  // side by side.
  type Side = "left" | "right" | "top" | "bottom" | "center";
  let carrying = $state<{ key: string; title: string; x: number; y: number; w: number; zone: { side: Side; box: DOMRect } | null; out: boolean; onto: string | null } | null>(null);
  function rowDrag(e: PointerEvent, key: string, title: string, show: () => void) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    const row = e.currentTarget as HTMLElement;
    const [x0, y0] = [e.clientX, e.clientY];
    const zoneAt = (x: number, y: number) => {
      const pane = (document.elementFromPoint(x, y) as HTMLElement | null)?.closest<HTMLElement>("[data-pane]");
      if (!pane) return null;
      const box = pane.getBoundingClientRect();
      const fx = (x - box.left) / box.width, fy = (y - box.top) / box.height;
      const edges: [Side, number][] = [["left", fx], ["right", 1 - fx], ["top", fy], ["bottom", 1 - fy]];
      const [side, d] = edges.sort((a, b) => a[1] - b[1])[0];
      return { side: d < 0.3 ? side : ("center" as Side), box, pane: pane.dataset.pane! };
    };
    let target: ReturnType<typeof zoneAt> = null;
    let out = false;
    let onto: HTMLElement | null = null;
    const w = row.getBoundingClientRect().width;
    const move = (m: PointerEvent) => {
      if (!carrying) {
        if (Math.hypot(m.clientX - x0, m.clientY - y0) < 6) return;
        row.setPointerCapture(m.pointerId); // keep the pointer's events while over a terminal
        document.body.classList.add("carrying");
      }
      target = zoneAt(m.clientX, m.clientY);
      // The pane it is in already: nowhere to go there.
      if (target && store.panes[target.pane]?.key === key) target = null;
      const at = document.elementFromPoint(m.clientX, m.clientY) as HTMLElement | null;
      // Another row of the list, not already shown with this one.
      const over = at?.closest<HTMLElement>("aside [data-row]")?.dataset.row;
      const together = (k?: string) => Boolean(k && (k === key || stacks.get(key)?.includes(k)));
      onto = over && !together(over) ? at!.closest<HTMLElement>("aside [data-row]") : null;
      out = !target && !onto && !together(over) && Boolean(at?.closest("aside")) && stacks.has(key);
      carrying = { key, title, x: m.clientX, y: m.clientY, w, zone: target && { side: target.side, box: target.box }, out, onto: onto?.dataset.row ?? null };
    };
    const end = (drop: boolean) => {
      removeEventListener("pointermove", move);
      removeEventListener("pointercancel", cancel);
      document.body.classList.remove("carrying");
      if (!carrying) return;
      carrying = null;
      if (drop && target) {
        store.placeAt(target.pane, target.side, key, show);
        tick().then(() => flash(document.querySelector(`[data-pane="${store.paneOf(key) ?? ""}"]`)));
      } else if (drop && onto) {
        // The other one as a click shows it, then this one beside it.
        const other = onto.dataset.row!;
        onto.click();
        const p = store.paneOf(other);
        if (p) store.placeAt(p, "right", key, show);
        tick().then(() => flash(document.querySelector(`[data-pane="${store.paneOf(key) ?? ""}"]`)));
      } else if (drop && out) {
        store.detach(key);
        tick().then(() => flash(document.querySelector(`aside [data-row="${CSS.escape(key)}"]`)));
      }
      // The click that ends a drag doesn't also open the row.
      const swallow = (c: Event) => c.stopPropagation();
      addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => removeEventListener("click", swallow, { capture: true }));
    };
    const cancel = () => end(false);
    addEventListener("pointermove", move);
    addEventListener("pointercancel", cancel);
    addEventListener("pointerup", () => end(true), { once: true });
  }
  /** A short glow where something just landed. */
  const flash = (el: Element | null) =>
    el?.animate([{ boxShadow: "0 0 0 2px var(--accent)" }, { boxShadow: "0 0 0 2px transparent" }], { duration: 900, easing: "ease-out" });
  /** Alt+Up/Down on a heading, in custom order. True when it moved (or tried to). */
  function nudge(e: KeyboardEvent) {
    if (prefs.p.sort !== "custom" || !e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return false;
    e.preventDefault();
    const { sort: list, key } = (e.currentTarget as HTMLElement).dataset as { sort: string; key: string };
    const keys = rowsOf(list).map((r) => r.dataset.key!);
    const j = keys.indexOf(key) + (e.key === "ArrowUp" ? -1 : 1);
    if (j < 0 || j >= keys.length) return true;
    reorder(list, key, keys[j], e.key === "ArrowDown");
    tick().then(() => rowsOf(list).find((r) => r.dataset.key === key)?.focus());
    return true;
  }

  const workspaceItems = (w: Workspace): MenuItem[] => {
    const awake = awakeIn(rows(w).map((r) => r.id)), deep = deepIn(rows(w).map((r) => r.id));
    const imported = store.folders.some((f) => folderKey(f) === folderKey(w.path)) && !w.sessions.length;
    return [
      ...addItems(w.path),
      "-",
      { label: t("Project settings"), hint: t("Plugins, MCP, skills"), action: () => projectSettings(w.path) },
      { label: t("Sleep all conversations here"), hint: awake.length ? String(awake.length) : "", action: () => store.sleepAll(awake) },
      { label: t("Hibernate all conversations here"), hint: t("closes Rex tabs"), action: () => store.hibernateAll(deep) },
      { label: t("Show in file manager"), action: () => revealItemInDir(w.path) },
      ...modItems("workspace", { cwd: w.path, name: w.name }),
      ...(imported ? [{ label: t("Remove from list"), action: () => store.removeFolder(w.path) } as MenuItem] : []),
      "-",
      ...tintItems("ws:" + folderKey(w.path)),
    ];
  };
  const shellsIn = (w: Workspace) => Object.values(store.shells).filter((s) => folderKey(s.cwd) === folderKey(w.path));

  applyPrefs();
  let version = $state("");
  getVersion().then((v) => (version = v));
  // An error goes away by itself after a while (or on a click).
  $effect(() => {
    const e = store.error;
    if (!e) return;
    const timer = setTimeout(() => store.error === e && (store.error = ""), 10_000);
    return () => clearTimeout(timer);
  });

  // For the next start (store.again).
  $effect(() => {
    if (store.open) localStorage.setItem("open", JSON.stringify(store.open));
  });

  onMount(() => {
    store.init().then(() => (store.again(), work.start(), turn.start()));
    mods.load().catch(() => {});
    addEventListener("roostpalette", () => (palette = true));
    // "Update now" in Settings > About Roost: the same as the status bar's.
    addEventListener("roostupdate", () => (busy ? (update.pending = true) : install()));
    watchUpdates();
    readySound();
  });

  type Row = { id: string; title: string; modified: number };

  /** The workspace's saved conversations, plus new ones not written to disk yet. */
  function rows(w: Workspace): Row[] {
    const listed = new Set(w.sessions.map((s) => s.id));
    const fresh = Object.entries(store.fresh)
      .filter(([id, f]) => folderKey(f.cwd) === folderKey(w.path) && !listed.has(id))
      .map(([id, f]) => ({ id, title: f.title, modified: Date.now() }));
    return [...fresh, ...w.sessions];
  }

  const stateOf = (id: string): Status => store.statusOf(id);
  /** Split tabs: each one's conversations, the one in front first (by each of them). */
  const stacks = $derived(store.stacks);
  /** Behind another one of its split tab that this list shows: drawn under that one. */
  const tucked = (key: string, here: string[]) => {
    const st = stacks.get(key);
    return Boolean(st && st[0] !== key && here.includes(st[0]));
  };
  const memberDot = (key: string): Status => {
    const m = store.memberOf(key);
    if (m.shell && !m.term) return store.runs[key] || store.shells[key]?.rex ? "idle" : "asleep";
    return stateOf(key);
  };
  /** When a listed conversation last changed; 0 for anything else. */
  const timeOf = (id: string) => store.workspaces.flatMap((w) => w.sessions).find((s) => s.id === id)?.modified ?? 0;
  /** The states that show on a folded heading, the one to act on last: in the lights' column. */
  const LIGHTS = ["working", "error", "done", "blocked"] as const;
  const termStates = (h: RexHost, terms: RemoteTerm[]) => terms.map((x) => stateOf(`rex:${h.label}:${x.block_id}`));

  /** Conversations in the middle of something: working, or waiting for an answer to go on. */
  let busy = $derived(
    store.workspaces.reduce((n, w) => n + rows(w).filter((r) => ["working", "starting", "blocked"].includes(stateOf(r.id))).length, 0),
  );
  const install = () => installUpdate().catch((e) => (store.error = t("Couldn't update: {e}", { e: String(e?.message ?? e) })));
  const updateItems = (): MenuItem[] => [
    busy
      ? { label: t("Update once nothing is working ({n} now)", { n: busy }), action: () => (update.pending = true) }
      : { label: t("Update now"), action: install },
    ...(busy ? [{ label: t("Update now anyway"), action: install }] : []),
    { label: t("What's new"), action: () => openUrl(RELEASES) },
  ];
  // Waiting to update: once nothing has worked for 10 s (not just between two steps of a task).
  $effect(() => {
    if (!update.pending || busy) return;
    const timer = setTimeout(() => update.pending && !busy && install(), 10_000);
    return () => clearTimeout(timer);
  });
  // A conversation finishes, or Claude needs an answer: an event (events.ts), unless it is the
  // one being looked at (Roost in front and the conversation on screen). Roost answers with a
  // sound and a note beside the sidebar.
  let heard: Record<string, Status> = {};
  $effect(() => {
    const now: Record<string, Status> = {};
    const where: Record<string, [string, string]> = {};
    for (const w of store.workspaces) for (const r of rows(w)) (now[r.id] = stateOf(r.id)), (where[r.id] = [r.title, w.path]);
    untrack(() => {
      for (const [id, s] of Object.entries(now)) {
        const was = heard[id];
        if (!was || was === s || (document.hasFocus() && store.shown(id))) continue;
        // From asleep straight to waiting: one that already waited when Roost started (or first
        // saw it), not news.
        if (was === "asleep") continue;
        const [title, cwd] = where[id];
        if (s === "blocked") emit({ kind: "input", id, title, cwd });
        else if (s === "done" && (was === "working" || was === "starting")) emit({ kind: "done", id, title, cwd });
      }
      heard = now;
    });
  });
  onEvent((e) => {
    const mode = prefs.p.sounds;
    if (mode === "all" || (mode === "input" && e.kind === "input")) chime(e.kind);
    popNote(e.id, e.kind, e.title, e.cwd);
    // Roost behind other windows: the system's notification centre too.
    if (prefs.p.osNotes && !document.hasFocus())
      invoke("notify", { title: e.title, body: e.kind === "done" ? t("Finished") : t("Needs you") }).catch(() => {});
    mods.fire(e, (msg) => (store.error = msg));
  });

  /** The notes: at most three, beside the sidebar, each with a line to its conversation's status
   *  light (or its workspace, folded). Its fading line counts prefs.noteSecs (held while the
   *  pointer is on it; 0: it stays until opened or closed); then it fades out. */
  type Note = { key: number; id: string; kind: "done" | "input"; title: string; cwd: string; secs: number; leaving?: boolean };
  let notes = $state<Note[]>([]);
  let noteKey = 0;
  const noted = (id: string) => notes.some((n) => n.id === id);
  function popNote(id: string, kind: Note["kind"], title: string, cwd: string) {
    if (!prefs.p.notes || (prefs.p.noteKinds === "input" && kind !== "input")) return;
    // On screen in a pane already (even with Roost in the background): a note would only cover
    // it. The sound and the system notification still come.
    if (store.shown(id)) return;
    const n = { key: ++noteKey, id, kind, title, cwd, secs: prefs.p.noteSecs };
    notes = [...notes.filter((x) => x.id !== id), n].slice(-3);
    (document as any).ariaNotify?.(`${title}: ${kind === "done" ? t("Finished") : t("Needs you")}`);
  }
  function noteEnded(e: AnimationEvent, n: Note) {
    if (e.pseudoElement === "::after") n.leaving = true; // its time is up
    else if (n.leaving) notes = notes.filter((x) => x !== n);
  }
  // Opened some other way: the note has done its job.
  $effect(() => {
    const keep = notes.filter((n) => !store.shown(n.id));
    if (keep.length !== notes.length) notes = keep;
  });

  /** Where each note sits: level with its light, or held at the top or bottom of the sidebar's
   *  list while the light is scrolled out of sight, its line bending up or down towards it.
   *  Notes don't overlap: they stack. Measured each frame while there are notes. */
  type NotePos = { y: number; x: number; line: string };
  let notePos = $state<Record<number, NotePos>>({});
  $effect(() => {
    if (!notes.length) return;
    let frame = requestAnimationFrame(function tick() {
      layoutNotes();
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  });
  function layoutNotes() {
    const side = document.querySelector("aside")?.getBoundingClientRect();
    const list = document.querySelector("aside .list")?.getBoundingClientRect();
    if (!side || !list) return;
    const H = 32, GAP = 8, top = list.top + 18, bottom = list.bottom - 18; // room for the bend
    const x = side.right + 16, gx = side.right + 4; // the note's left edge; the gutter its line bends in
    const at = notes.map((n) => {
      const r = document.querySelector(`aside [data-note~="${CSS.escape(n.id)}"]`)?.getBoundingClientRect();
      const ay = r ? r.top + r.height / 2 : top;
      return { n, r, ay, y: Math.max(top + H / 2, Math.min(bottom - H / 2, ay)) };
    });
    const order = [...at].sort((a, b) => a.y - b.y);
    for (let i = 1; i < order.length; i++) order[i].y = Math.max(order[i].y, order[i - 1].y + H + GAP);
    for (let i = order.length - 1; i >= 0; i--) {
      const max = i === order.length - 1 ? bottom - H / 2 : order[i + 1].y - H - GAP;
      order[i].y = Math.min(order[i].y, max);
    }
    const next: Record<number, NotePos> = {};
    for (const { n, r, ay, y } of at) {
      let line = "";
      if (r && ay >= list.top && ay <= list.bottom) {
        // In sight: a soft S from the note to just right of the light.
        const ax = r.right + 4, mx = (x + ax) / 2;
        line = `M${x} ${y}C${mx} ${y} ${mx} ${ay} ${ax} ${ay}`;
      } else if (r) {
        // Out of sight: left into the gutter, round the corner, up or down to the list's edge.
        const ey = ay < list.top ? list.top + 2 : list.bottom - 2, d = Math.sign(ey - y), rr = Math.min(8, Math.abs(ey - y) / 2);
        line = `M${x} ${y}H${gx + rr}Q${gx} ${y} ${gx} ${y + d * rr}V${ey}`;
      }
      next[n.key] = { y, x, line };
    }
    if (JSON.stringify(next) !== JSON.stringify(notePos)) notePos = next;
  }
  /** The status bar's lists, shown while the pointer is on an item: what runs in Rex (and, in
   *  Settings, all that runs). A row jumps to its conversation. */
  type PeekKind = "rex" | "running" | "usage";
  let peek = $state<{ kind: PeekKind; x: number; y: number } | null>(null);
  let peekTimer: ReturnType<typeof setTimeout> | undefined;
  function peekOpen(kind: PeekKind, e: Event) {
    clearTimeout(peekTimer);
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    peek = { kind, x: Math.min(r.left, innerWidth - 316), y: innerHeight - r.top + 6 };
  }
  const peekClose = () => (clearTimeout(peekTimer), (peekTimer = setTimeout(() => (peek = null), 180)));
  const peekStay = () => clearTimeout(peekTimer);
  $effect(() => watchUsage(prefs.p.usage));
  let usageNow = $derived(usage.samples.at(-1));

  function peekGroups(kind: PeekKind): ConvGroup[] {
    const all: Conv[] = store.workspaces.flatMap((w) => rows(w).map((r) => ({ id: r.id, title: r.title, cwd: w.path, ws: w.name })));
    let list: Conv[];
    if (kind === "rex") {
      const byId = new Map(all.map((c) => [c.id, c]));
      list = (store.rex?.convs ?? []).map(
        (c) => byId.get(c.id) ?? { id: c.id, title: c.label || c.id.slice(0, 8), cwd: "", ws: store.rex?.sessions.find((s) => s.session_id === c.session_id)?.label ?? "Rex" },
      );
    } else {
      const rank = (c: Conv) => ["working", "starting", "blocked", "done"].indexOf(stateOf(c.id)) >>> 0; // working first, idle last
      list = all.filter((c) => store.awake(c.id)).sort((a, b) => rank(a) - rank(b));
    }
    const groups = new Map<string, Conv[]>();
    for (const c of list) groups.set(c.ws, [...(groups.get(c.ws) ?? []), c]);
    return [...groups].map(([ws, items]) => ({ ws, items }));
  }
  function jump(c: Conv) {
    peek = null;
    settings = false;
    if (c.cwd) store.show(c.id, c.cwd, c.title);
  }

  let openRun = $derived(store.open ? store.runs[store.open.key] : undefined);
  let openView = $derived(store.open ? store.viewOf(store.open.key) : "chat");

  /** A conversation's sub-agents worth listing: those at work, and, while the conversation
   *  (or one of them) is open, the last few. */
  function subsOf(id: string): SubAgent[] {
    const all = store.subs[id] ?? [];
    const opened = store.open?.key === id || store.open?.key.startsWith(id + "/");
    if (!prefs.p.subs) return [];
    return opened ? all.filter((s, i) => i < 5 || subRunning(s)) : all.filter(subRunning);
  }

  /** Search everything (Palette.svelte): Ctrl+K, or Ctrl+Shift+K (a terminal keeps Ctrl+K for
   *  its program and passes this one on: Terminal.svelte). */
  let palette = $state(false);
  function paletteItems(): PaletteItem[] {
    const out: PaletteItem[] = [];
    const convs = store.workspaces.flatMap((w) => rows(w).map((r) => ({ r, w }))).sort((a, b) => b.r.modified - a.r.modified);
    const C = t("Conversations"), A = t("Actions"), S = t("Settings");
    for (const { r, w } of convs) out.push({ group: C, label: r.title, hint: w.name, dot: stateOf(r.id), run: () => store.show(r.id, w.path, r.title) });
    for (const sh of Object.values(store.shells)) out.push({ group: C, label: sh.title, hint: t("Terminal"), run: () => store.showShell(sh.key) });
    for (const x of todos.list) out.push({ group: t("Later"), label: x.text.split("\n")[0], hint: todos.place(x).project, run: () => (showPanel(true, "turn"), setTimeout(() => (todos.editing = `todo:${x.id}`))) }); // after this dialog has given the focus back
    // What the conversation on screen can do (not the ones that ask twice: delete).
    const o = store.open;
    if (o && !o.shell && !o.host && !o.sub)
      for (const it of conversationItems(o.key, o.cwd, o.title))
        if (it !== "-" && "action" in it && !it.confirm && it.label !== t("Open")) out.push({ group: o.title, label: it.label, hint: it.hint, run: it.action });
    for (const it of headItems()) if (it !== "-" && "action" in it) out.push({ group: A, label: it.label, hint: it.hint, run: it.action });
    for (const w of store.workspaces) out.push({ group: A, label: t("New conversation in {name}", { name: w.name }), run: () => store.newConversation(w.path) });
    for (const [p, name] of [["turn", t("Your turn")], ...(folder ? [["files", t("Files")], ["git", "Git"]] : [])])
      if (!panel.open || page !== p) out.push({ group: A, label: t("Show {name}", { name }), run: () => showPanel(true, p) });
    if (panel.open) out.push({ group: A, label: t("Hide the right panel"), run: () => showPanel(false) });
    out.push({ group: A, label: prefs.p.sideHidden ? t("Show sidebar") : t("Hide sidebar"), run: () => prefs.set("sideHidden", !prefs.p.sideHidden) });
    for (const it of sortItems()) if (it !== "-" && "action" in it) out.push({ group: S, label: `${t("Sidebar order")}: ${it.label}`, hint: it.hint, checked: it.checked, run: it.action });
    for (const [tab, name] of [["general", "General"], ["notify", "Notifications"], ["look", "Appearance"], ["side", "Sidebar"], ["plugins", "Plugins and MCP"], ["rex", "Rex"], ["mods", "Mods"], ["about", "About Roost"], ["running", "Running"]] as const)
      if (tab !== "rex" || store.rex) out.push({ group: S, label: `${S} › ${t(name)}`, run: () => openSettings(tab) });
    for (const [id, th] of Object.entries(THEMES)) out.push({ group: S, label: `${t("Theme")}: ${t(th.name)}`, checked: prefs.p.theme === id, run: () => prefs.set("theme", id) });
    for (const [id, th] of mods.themes) out.push({ group: S, label: `${t("Theme")}: ${th.name}`, checked: prefs.p.theme === id, run: () => prefs.set("theme", id) });
    return out;
  }

  function onKey(e: KeyboardEvent) {
    // In a terminal its own handler decides (Ctrl+K is the program's).
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "k" && !(e.target as HTMLElement)?.closest?.(".xterm")) {
      e.preventDefault();
      palette = !palette;
      return;
    }
    const t = e.target as HTMLElement;
    const typing = t?.tagName === "INPUT" || t?.tagName === "TEXTAREA" || t?.isContentEditable;
    if (e.key === "Enter" && store.open && !store.open.shell && !store.open.sub && openView === "terminal" && !openRun && !typing) {
      store.reopen(store.open);
      e.preventDefault();
    }
  }
</script>

<svelte:window onkeydown={onKey} bind:innerWidth={winW} />

{#snippet tree(n: Layout)}
  {#if "pane" in n}
    <!-- One Pane per id: another layout reusing it under a new id would lose its stage. -->
    {#key n.pane}<Pane id={n.pane} onproject={projectSettings} />{/key}
  {:else}
    <div class="split dir-{n.dir}">
      <div class="part" style:flex="{n.ratio} 1 0">{@render tree(n.a)}</div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="splitter" class:y={n.dir === "col"} onpointerdown={(e) => dragRatio(e, n)} ondblclick={() => ((n.ratio = 0.5), store.pushRatio(n))}
        title={t("Drag to resize, double-click to split evenly")}></div>
      <div class="part" style:flex="{1 - n.ratio} 1 0">{@render tree(n.b)}</div>
    </div>
  {/if}
{/snippet}

<!-- The others of a split tab, under the one in front (its last active pane). -->
{#snippet behind(front: string)}
  {@const st = stacks.get(front)}
  {#if st && st[0] === front}
    {#each st.slice(1) as k (k)}
      {@const m = store.memberOf(k)}
      <div class="row back" class:active={store.shown(k)} role="button" tabindex="0" data-row={k} class:lifting={carrying?.key === k} class:drop-on={carrying?.onto === k}
        onpointerdown={(e) => rowDrag(e, k, m.title, () => store.openOf(k))}
        onclick={() => store.reveal(k)} onkeydown={(e) => e.key === "Enter" && store.reveal(k)} title={m.title}>
        {#if m.shell}<Icon name="rex" />{/if}
        <span class="name">{m.title}</span>
        {#if prefs.p.times && timeOf(k)}<span class="meta">{ago(timeOf(k))}</span>{/if}
        <span class="dot {memberDot(k)}" class:deep={!m.shell && !store.sleepingTab(k)}></span>
      </div>
    {/each}
  {/if}
{/snippet}

<!-- What goes on in what a heading hides: a light for each state worth a look, with how many. A
     note about one of them points here. -->
{#snippet lights(states: Status[], ids?: string)}
  <span class="lights" data-note={ids}>
    {#each LIGHTS as s}
      {@const n = states.filter((x) => (x === "starting" ? "working" : x) === s).length}
      {#if n}<span title={n > 1 ? `${label[s]}: ${n}` : label[s]}>{#if n > 1}{n}{/if}<span class="dot {s}"></span></span>{/if}
    {/each}
  </span>
{/snippet}

{#snippet badge(name: string, icon: "folder" | "branch")}
  {#if prefs.p.wsIcon === "folder"}
    <Icon name={icon} />
  {:else if prefs.p.wsIcon !== "none"}
    <span class="badge {prefs.p.wsIcon}" style:--h={hue(name)}>{[...name][0]?.toUpperCase()}</span>
  {/if}
{/snippet}

{#snippet railBtn(p: string, name: string, icon: "turn" | "files" | "branch" | null, n: number, off = false)}
  <button class="ib r" class:on={panel.open && page === p} title={name} aria-label={n ? `${name}, ${n}` : name} aria-pressed={panel.open && page === p} disabled={off} onclick={() => pickPage(p)}>
    {#if icon}<Icon name={icon} />{:else}<span class="letter">{[...name][0]}</span>{/if}
    {#if n}<span class="count" class:hot={p === "turn"}>{n > 99 ? "99+" : n}</span>{/if}
  </button>
{/snippet}

<!-- The colour picker of "Other colour…" (pickTint): invisible, placed where the menu was. -->
<input type="color" class="picker" bind:this={picker} tabindex="-1" aria-hidden="true"
  oninput={(e) => picking && setTint(picking, e.currentTarget.value)} />

{#if carrying}
  {#if carrying.zone}
    {@const b = carrying.zone.box}
    {@const s = carrying.zone.side}
    <div class="drop-zone" style:left="{s === 'right' ? b.left + b.width / 2 : b.left}px" style:top="{s === 'bottom' ? b.top + b.height / 2 : b.top}px"
      style:width="{s === 'left' || s === 'right' ? b.width / 2 : b.width}px" style:height="{s === 'top' || s === 'bottom' ? b.height / 2 : b.height}px"></div>
  {/if}
  <div class="carried float" class:ok={!!carrying.zone || carrying.out || !!carrying.onto} style:width="{carrying.w}px"
    style:left="{Math.min(carrying.x + 14, window.innerWidth - carrying.w - 8)}px" style:top="{carrying.y + 14}px">{carrying.title}</div>
{/if}

<!-- Every terminal stays here, running, and is moved into the pane that shows it. -->
<div class="pool">
  {#each Object.values(store.runs) as run (run.key)}
    {@const pane = store.paneOf(run.key)}
    {@const seen = pane && store.viewOf(run.key) === "terminal" && (!store.zoomed || store.zoomed === pane)}
    <div><Terminal {run} target={seen ? store.stages[pane] : undefined} active={pane === store.focus} /></div>
  {/each}
</div>

<div class="app">
  {#if !prefs.p.sideHidden}
  <aside class:take-out={carrying?.out} class:mac={navigator.userAgent.includes("Mac")} class:quiet={!prefs.p.asleepDots}>
    <div class="brand" data-tauri-drag-region>
      <img src="/logo.svg" alt="" /><span class="fill" data-tauri-drag-region>Roost</span>
      <button class="ib" class:on={prefs.p.sort === "custom"} title={`${t("Sidebar order")}: ${t(prefs.p.sort === "custom" ? "Custom" : "Recent")}`}
        onclick={(e) => (menu = menuAt(e, sortItems()))}><Icon name="sort" /></button>
      <button class="ib" title={t("New conversation, import folder, hibernate all")} onclick={(e) => (menu = menuAt(e, headItems()))}><Icon name="plus" /></button>
      <button class="ib" title={t("Hide sidebar")} onclick={() => prefs.set("sideHidden", true)}><Icon name="sidebar" /></button>
    </div>
    <div class="list scroll" class:custom={prefs.p.sort === "custom"} class:moving={!!moving}>
      {#each sideHosts as h (h.label)}
        {@const r = store.remotes[h.label]}
        {@const away = r && !r.online && !r.past}
        <!-- Another computer: a block in its own colour, the name centred on more of it; its Rex
             spaces look and fold like the folders here. -->
        {@const hk = "host:" + h.label}
        {@const wide = store.isExpanded("rex:" + h.label)}
        <div class="group host" class:closed={!wide} style:--tint={tintOf(hk)}
          class:lifted={moving?.key === hk} class:drop-before={moving?.over === hk && !moving.after} class:drop-after={moving?.over === hk && moving.after}>
          <div class="g-row host-head" role="button" tabindex="0" onclick={() => store.toggle("rex:" + h.label)}
            data-sort="hosts" data-key={hk} onpointerdown={sortDrag}
            oncontextmenu={(e) => (menu = menuAt(e, tintItems(hk)))}
            onkeydown={(e) => nudge(e) || (e.key === "Enter" && store.toggle("rex:" + h.label))} title={`${t("Rex host {name}", { name: h.label })}\n${h.endpoint}`}>
            <Icon name="computer" />
            <span>{h.label}</span>
            {#if !wide && away}<span class="lights">{t("offline")}</span>{:else if !wide && r}{@render lights(termStates(h, r.sessions.flatMap((s) => s.terms)))}{/if}
          </div>
          {#if wide}
            {#if away}
              <div class="empty">{t("Can't reach it (asleep or offline)")}</div>
            {:else if r}
              {#each arranged(r.sessions, (s) => `space:${h.label}:${s.label}`) as s (s.session_id)}
                {@const sk = `rex:${h.label}:${s.session_id}`}
                {@const tk = `space:${h.label}:${s.label}`}
                {@const here = s.terms.map((x) => `rex:${h.label}:${x.block_id}`)}
                {@const open = store.isExpanded(sk)}
                <div class="group" class:open class:tinted={!!tintOf(tk)} style:--tint={tintOf(tk)}
                  class:lifted={moving?.key === tk} class:drop-before={moving?.over === tk && !moving.after} class:drop-after={moving?.over === tk && moving.after}>
                  <div class="g-row" role="button" tabindex="0" onclick={() => store.toggle(sk)}
                    data-sort={"spaces:" + h.label} data-key={tk} onpointerdown={sortDrag}
                    oncontextmenu={(e) => (menu = menuAt(e, tintItems(tk)))}
                    onkeydown={(e) => nudge(e) || (e.key === "Enter" && store.toggle(sk))} title={s.label}>
                    {@render badge(s.label, "folder")}
                    <span class="name">{s.label}</span>
                    <button class="ib s add" title={t("New…")} onclick={(e) => (menu = menuAt(e, remoteAdd(h, s.session_id)))}><Icon name="plus" size={14} /></button>
                    {#if !open}{@render lights(termStates(h, s.terms))}{/if}
                  </div>
                  {#if open}
                    {@const parked = (store.parked[h.label] ?? []).filter((p) => p.session_id === s.session_id)}
                    <div class="tree">
                      {#each s.terms.filter((x) => !tucked(`rex:${h.label}:${x.block_id}`, here)) as term (term.block_id)}
                        {@const key = `rex:${h.label}:${term.block_id}`}
                        {@const shell = !term.state && !term.tab && SHELLS.includes(term.program)}
                        {@const dir = term.cwd.split(/[\\/]/).filter(Boolean).pop() ?? ""}
                        <div class="node">
                          <div class:stack={stacks.get(key)?.[0] === key}>
                            <div class="row" class:active={store.shown(key)} role="button" tabindex="0" data-row={key} class:lifting={carrying?.key === key} class:drop-on={carrying?.onto === key}
                              onpointerdown={(e) => rowDrag(e, key, store.remoteName(h.label, term), () => store.showRemote(h, s.session_id, term))}
                              onclick={() => store.showRemote(h, s.session_id, term)}
                              oncontextmenu={(e) => (menu = menuAt(e, remoteItems(h, s.session_id, term)))}
                              onkeydown={(e) => e.key === "Enter" && store.showRemote(h, s.session_id, term)}
                              title={[term.label || term.title, term.cwd, shell ? "" : store.wordOf(key)].filter(Boolean).join("\n")}>
                              {#if shell}<Icon name="rex" />{/if}
                              <span class="name">{store.remoteName(h.label, term)}</span>
                              {#if dir !== s.label}<span class="meta">{dir}</span>{/if}
                              <span class="dot {stateOf(key)}"></span>
                            </div>
                            {@render behind(key)}
                          </div>
                        </div>
                      {/each}
                      {#each parked as p (p.id)}
                        <div class="node">
                          <div class="row" role="button" tabindex="0" onclick={() => store.unpark(h, p)}
                            oncontextmenu={(e) => (menu = menuAt(e, parkedItems(h, p)))}
                            onkeydown={(e) => e.key === "Enter" && store.unpark(h, p)}
                            title={`${p.label}\n${p.cwd}\n${t("Hibernated (no memory used)")}`}>
                            <span class="name">{p.label}</span>
                            <span class="dot asleep deep"></span>
                          </div>
                        </div>
                      {/each}
                    </div>
                    {#if !s.terms.length && !parked.length}<div class="empty">{t("No terminals")}</div>{/if}
                  {/if}
                </div>
              {:else}
                <div class="empty">{t("No sessions")}</div>
              {/each}
            {/if}
          {/if}
        </div>
      {/each}
      {#each sideWs as w (w.path)}
        {@const all = rows(w)}
        {@const open = store.isExpanded(w.path)}
        {@const listed = open ? (showAll[w.path] ? all : all.slice(0, SHOWN)) : []}
        {@const unlisted = all.filter((r) => !listed.includes(r))}
        {@const noteIds = unlisted.filter((r) => noted(r.id)).map((r) => r.id)}
        {@const nested = nestedWt(w)}
        {@const tk = wsKey(w)}
        {@const here = [...shellsIn(w).map((x) => x.key), ...listed.map((x) => x.id)]}
        <div class="group" class:open class:wt={nested} class:tinted={!!tintOf(tk)} style:--tint={tintOf(tk)}
          class:lifted={moving?.key === tk} class:drop-before={moving?.over === tk && !moving.after} class:drop-after={moving?.over === tk && moving.after}>
          <div class="g-row" role="button" tabindex="0" onclick={() => store.toggle(w.path)}
            data-sort={nested ? "wt:" + folderKey(w.worktreeOf!) : "ws"} data-key={tk} onpointerdown={sortDrag}
            oncontextmenu={(e) => (menu = menuAt(e, workspaceItems(w)))}
            onkeydown={(e) => nudge(e) || (e.key === "Enter" && store.toggle(w.path))} title={w.path}>
            {@render badge(w.name, w.worktreeOf ? "branch" : "folder")}
            <span class="name">{w.name}</span>
            {#if w.worktreeOf}<span class="meta" title={t("Git worktree of {path}", { path: w.worktreeOf })}>{w.branch ?? t("detached")}</span>{/if}
            <button class="ib s add" title={t("New…")} onclick={(e) => (menu = menuAt(e, addItems(w.path)))}><Icon name="plus" size={14} /></button>
            {@render lights(unlisted.map((r) => stateOf(r.id)), noteIds.length ? noteIds.join(" ") : undefined)}
          </div>
          {#if open}
            <div class="tree">
              {#each shellsIn(w).filter((x) => !tucked(x.key, here)) as sh (sh.key)}
                <div class="node">
                  <div class:stack={stacks.get(sh.key)?.[0] === sh.key}>
                    <div class="row" class:active={store.shown(sh.key)} role="button" tabindex="0" data-row={sh.key} class:lifting={carrying?.key === sh.key} class:drop-on={carrying?.onto === sh.key}
                      onpointerdown={(e) => rowDrag(e, sh.key, sh.title, () => store.showShell(sh.key))}
                      onclick={() => store.showShell(sh.key)} oncontextmenu={(e) => (menu = menuAt(e, shellItems(sh.key)))}
                      onkeydown={(e) => e.key === "Enter" && store.showShell(sh.key)} title={`${sh.title}\n${sh.rex ? t("In Rex") : t("Roost terminal")}`}>
                      <Icon name="rex" />
                      <span class="name">{sh.title}</span>
                      <span class="dot {store.runs[sh.key] || sh.rex ? 'idle' : 'asleep'}"></span>
                    </div>
                    {@render behind(sh.key)}
                  </div>
                </div>
              {/each}
              {#each listed.filter((x) => !tucked(x.id, here)) as s (s.id)}
                {@const st = stateOf(s.id)}
                {@const subs = subsOf(s.id)}
                <div class="node">
                  <div class:stack={stacks.get(s.id)?.[0] === s.id}>
                    <div class="row" class:active={store.shown(s.id)} role="button" tabindex="0" data-row={s.id} class:lifting={carrying?.key === s.id} class:drop-on={carrying?.onto === s.id}
                      onpointerdown={(e) => rowDrag(e, s.id, s.title, () => store.show(s.id, w.path, s.title))}
                      onclick={() => store.show(s.id, w.path, s.title)}
                      oncontextmenu={(e) => (menu = menuAt(e, conversationItems(s.id, w.path, s.title)))}
                      onkeydown={(e) => e.key === "Enter" && store.show(s.id, w.path, s.title)}
                      title={[s.title, store.wordOf(s.id), store.whereText(s.id)].filter(Boolean).join("\n")}>
                      <span class="name">{s.title}</span>
                      {#if prefs.p.times}<span class="meta">{ago(s.modified)}</span>{/if}
                      <span class="dot {st}" class:deep={st === "asleep" && !store.sleepingTab(s.id)} class:ping={noted(s.id)} data-note={noted(s.id) ? s.id : undefined}></span>
                    </div>
                    {@render behind(s.id)}
                  </div>
                  {#if subs.length}
                    <div class="tree">
                      {#each subs as a (a.id)}
                        {@const key = `${s.id}/subagents/agent-${a.id}`}
                        <div class="node">
                          <div class="row" class:active={store.shown(key)} role="button" tabindex="0"
                            onclick={() => store.showSub(s.id, w.path, a)}
                            onkeydown={(e) => e.key === "Enter" && store.showSub(s.id, w.path, a)}
                            title={`${t("Subagent")}: ${a.description}\n${subRunning(a) ? t("Working") : t("Finished")} (${t("read-only")})`}>
                            <span class="name">{a.description}</span>
                            {#if prefs.p.times}<span class="meta">{ago(a.modified)}</span>{/if}
                            <span class="dot {subRunning(a) ? 'working' : 'none'}"></span>
                          </div>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
            {#if !all.length && !shellsIn(w).length}<div class="empty">{t("No conversations yet; click + to start")}</div>{/if}
            {#if all.length > SHOWN}
              <button class="more" onclick={() => (showAll[w.path] = !showAll[w.path])}>
                {showAll[w.path] ? t("Show less") : t("Show all {n}", { n: all.length })}
              </button>
            {/if}
          {/if}
        </div>
      {/each}
    </div>
    <div class="side-foot">
      <button class="item" onclick={() => openSettings()}><Icon name="settings" /><span class="name">{t("Settings")}</span></button>
    </div>
  </aside>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="splitter" onpointerdown={dragSide} ondblclick={() => prefs.set("sidebar", 280)} title={t("Drag to change the width, double-click to reset")}></div>
  {/if}

  <div class="content" class:solo={prefs.p.sideHidden}>
    <div class="topbar" data-tauri-drag-region>
      {#if prefs.p.sideHidden}
        <button class="ib" title={t("Show sidebar")} onclick={() => prefs.set("sideHidden", false)}><Icon name="sidebar" /></button>
      {/if}
      <span class="fill" data-tauri-drag-region></span>
      <button class="search" title={`${t("Search conversations, actions and settings")}\n${t("In a terminal: Ctrl+Shift+K")}`} onclick={() => (palette = true)}>
        <Icon name="search" /><span class="fill">{t("Search")}</span><span class="meta">Ctrl K</span>
      </button>
      <span class="fill" data-tauri-drag-region></span>
      {#if ownFrame}
        <div class="winbtns">
          <button title={t("Minimize")} onclick={() => win.minimize()}><Icon name="min" /></button>
          <button title={t("Maximize")} onclick={() => win.toggleMaximize()}><Icon name="max" /></button>
          <button class="close" title={t("Close")} onclick={() => win.close()}><Icon name="close" /></button>
        </div>
      {/if}
    </div>

    <div class="panes">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="area" onpointerdowncapture={() => panel.narrow && panel.open && showPanel(false)}>
        {#if store.zoomed && store.panes[store.zoomed] !== undefined}
          <Pane id={store.zoomed} onproject={projectSettings} />
        {:else}
          {@render tree(store.layout)}
        {/if}
      </div>
      {#if panel.open}
        {#if !panel.narrow}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="splitter" onpointerdown={dragPanel} ondblclick={() => localStorage.setItem("panelW", String((panelW = 480)))} title={t("Drag to change the width, double-click to reset")}></div>
        {/if}
        <section class="page" class:over={panel.narrow} class:float={panel.narrow} style:width="{panelShown}px">
          {#if modPanel}
            {#key modPanel.key}<ModPanel mod={modPanel.mod} panel={modPanel.panel} />{/key}
          {:else if folder && page !== "turn"}
            {#key folderKey(folder)}<FilePanel cwd={folder} view={page === "git" ? "git" : "files"} />{/key}
          {:else}
            <TurnPanel />
          {/if}
        </section>
      {/if}
      <!-- Every computer's page, then the open conversation's folder, and mods. -->
      <nav class="rail">
        {@render railBtn("turn", t("Your turn"), "turn", turn.count)}
        <span class="r-sep"></span>
        {@render railBtn("files", t("Files"), "files", 0, !folder)}
        {@render railBtn("git", "Git", "branch", changes, !folder)}
        {#each mods.panels as p (p.key)}
          {@render railBtn(`mod:${p.key}`, p.panel.title, null, 0)}
        {/each}
        <span class="fill"></span>
        <button class="ib r" title={panel.open ? t("Hide the right panel") : t("Show the right panel")} aria-label={panel.open ? t("Hide the right panel") : t("Show the right panel")}
          onclick={() => showPanel(!panel.open)}><Icon name="panel" /></button>
      </nav>
    </div>

    {#if prefs.p.statusBar}
    <footer>
      {#if store.rex?.found}
        <!-- Words only when something is wrong; the list on hover says the rest. -->
        <button class="st" onclick={() => ((peek = null), openSettings(store.rex?.running ? "inrex" : "rex"))} onpointerenter={(e) => store.rex?.running && peekOpen("rex", e)} onpointerleave={peekClose}>
          Rex
          {#if store.rex.coming}<span>{t("Starting")}</span>
          {:else if !store.rex.running}<span class="bad">{t("The server isn't running")}</span>
          {:else if store.rex.convs.length}<span>{t("{n} conversations", { n: store.rex.convs.length })}</span>{/if}
        </button>
      {/if}
      <span class="fill"></span>
      {#if available(version)}
        {#if update.installing}
          <span class="st news">{t("Installing Roost {v}…", { v: update.latest })}</span>
        {:else if update.pending}
          <button class="st news" title={t("Click to stop waiting")} onclick={() => (update.pending = false)}>{t("Roost {v} installs once nothing is working", { v: update.latest })}</button>
        {:else if canInstall}
          <button class="st news" onclick={(e) => (menu = menuAt(e, updateItems()))}>{t("Roost {v} is out", { v: update.latest })}</button>
        {:else}
          <button class="st news" title={RELEASES} onclick={() => openUrl(RELEASES)}>{t("Roost {v} is out", { v: update.latest })}</button>
        {/if}
      {/if}
      {#if prefs.p.usage && usageNow}
        <button class="st" onclick={() => ((peek = null), openSettings("usage"))} onpointerenter={(e) => peekOpen("usage", e)} onpointerleave={peekClose}>
          <span>{bytes(sum(usageNow))}</span><span>{pct(cpuSum(usageNow))}</span>
        </button>
      {/if}
    </footer>
    {:else}
      <div class="foot-gap"></div>
    {/if}

    {#if notes.length && !settings && !prefs.p.sideHidden}
      <div class="notes" role="region" aria-label={t("Notifications")}>
        <svg class="note-lines" aria-hidden="true">
          <defs>
            {#each ["done", "input"] as k}
              <marker id="n-arrow-{k}" class={k} viewBox="0 0 10 10" refX="7" refY="5" markerWidth="10" markerHeight="10" markerUnits="userSpaceOnUse" orient="auto">
                <path d="M2 1.5L7.5 5L2 8.5" />
              </marker>
            {/each}
          </defs>
          {#each notes as n (n.key)}
            {#if notePos[n.key]?.line}
              <path class="n-line {n.kind}" class:leaving={n.leaving} d={notePos[n.key].line} pathLength="1" marker-end="url(#n-arrow-{n.kind})" />
            {/if}
          {/each}
        </svg>
        {#each notes as n (n.key)}
          {@const p = notePos[n.key]}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="note float {n.kind}" class:leaving={n.leaving} class:stay={!n.secs} style:--secs="{n.secs}s"
            style:top={p ? `${p.y}px` : undefined} style:left={p ? `${p.x}px` : undefined} style:visibility={p ? undefined : "hidden"}
            onanimationend={(e) => noteEnded(e, n)}>
            <button class="n-open" onclick={() => ((notes = notes.filter((x) => x !== n)), store.show(n.id, n.cwd, n.title))}>
              <span class="dot still {n.kind === 'done' ? 'done' : 'blocked'}"></span><span class="n-title">{n.title}</span><span class="meta">{n.kind === "done" ? t("Finished") : t("Needs you")}</span>
            </button>
            <button class="ib s n-x" title={t("Close")} aria-label={t("Close")} onclick={() => (notes = notes.filter((x) => x !== n))}><Icon name="close" size={14} /></button>
          </div>
        {/each}
      </div>
    {/if}
    {#if peek}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="peek float" style:left="{peek.x}px" style:bottom="{peek.y}px" onpointerenter={peekStay} onpointerleave={peekClose}>
        {#if peek.kind === "usage"}
          {#if usageNow}
            <table class="use">
              <tbody>
                {#each GROUPS as [g, name]}
                  <tr><th>{name}</th><td>{bytes(usageNow[g].mem)}</td><td>{pct(usageNow[g].cpu)}</td></tr>
                {/each}
                <tr class="all"><th>{t("This computer")}</th><td colspan="2">{t("{used} of {total}", { used: bytes(usageNow.used), total: bytes(usageNow.total) })}</td></tr>
              </tbody>
            </table>
          {/if}
        {:else}
          <div class="pk-head hint">{store.rex?.apps ? t("{n} Rex apps connected", { n: store.rex.apps }) : t("No Rex app open")}</div>
          {#if store.rex?.convs.length}<ConvList groups={peekGroups(peek.kind)} onopen={jump} onmenu={(e, c) => (menu = menuAt(e, convItems(c)))} />{/if}
        {/if}
      </div>
    {/if}

    {#if store.error}
      <button class="toast float" title={t("Close")} onclick={() => (store.error = "")}><span class="dot error"></span>{store.error}<Icon name="close" size={14} /></button>
    {/if}
  </div>
</div>

<Palette bind:open={palette} items={paletteItems} />
<Settings bind:open={settings} bind:tab={settingsTab} bind:project={settingsFor} first={first?.label} lists={peekGroups} itemsFor={convItems} onopen={jump} />
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .app {
    display: flex;
    height: 100vh;
  }

  /* Sidebar. Its columns: icons at 16 px, names at 40, what lies under a name 24 further in; the
     lights end 16 px from its right edge. */
  aside {
    width: var(--side-w);
    flex: none;
    display: flex;
    flex-direction: column;
  }
  .brand,
  .topbar {
    flex: none;
    display: flex;
    align-items: center;
    height: 40px;
  }
  .brand {
    padding: 0 10px 0 12px;
    font-size: var(--read);
    font-weight: 600;
  }
  aside.mac .brand {
    padding-left: 84px; /* the window buttons */
  }
  .brand img {
    width: 24px;
    margin-right: 4px;
    pointer-events: none;
  }
  .list {
    --pad: 8px; /* a heading's own room at both ends: less inside a coloured block */
    flex: 1;
    padding: 0 0 16px 8px;
  }
  .side-foot {
    flex: none;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    height: 32px;
    padding: 0 8px;
    border-top: 1px solid var(--line);
  }
  .group + .group {
    margin-top: 4px;
  }
  .group.open + .group {
    margin-top: 12px;
  }
  .g-row,
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: var(--row);
    border-radius: var(--r-sm);
    white-space: nowrap;
    cursor: pointer;
  }
  .g-row {
    position: relative;
    padding: 0 var(--pad);
    font-weight: 500;
  }
  .row {
    padding: 0 var(--pad) 0 8px;
    color: var(--fg-2);
  }
  .g-row:hover,
  .row:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .g-row > :global(svg) {
    color: var(--fg-3);
  }
  .g-row .meta {
    flex: 0 1 auto;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 400;
  }
  .add {
    display: none;
  }
  .g-row:hover .add,
  .g-row:focus-within .add {
    display: grid;
  }
  .lights,
  .lights span {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg-3);
    font-size: var(--small);
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .lights span {
    gap: 6px;
  }
  /* A folder's first letter, instead of the folder. */
  .badge {
    flex: none;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    margin: 0 -1px;
    border-radius: var(--r-in);
    font-size: var(--small);
    font-weight: 600;
  }
  .badge.letter {
    box-shadow: inset 0 0 0 1px var(--line-2);
    color: var(--fg-2);
  }
  .badge.tint {
    background: color-mix(in srgb, var(--h) 18%, transparent);
    color: color-mix(in srgb, var(--h) 75%, white);
  }
  .badge.color {
    background: var(--h);
    color: #fff;
  }
  /* Hibernated: nothing of it runs anywhere; fainter than one asleep in a Rex tab. Not shown in
     the quiet list, where only lights that say something stay (the column keeps its place). */
  .dot.asleep.deep {
    opacity: 0.5;
  }
  .quiet .dot.asleep.deep {
    visibility: hidden;
  }
  /* A worktree under its repository steps in, with its conversations. */
  .group.wt {
    margin-left: 24px;
  }
  /* Another computer (a Rex host): a wash of its colour over the block, more of it behind the
     name. The same colour marks its name everywhere else (.tag). */
  .host {
    --pad: 4px;
    padding: 0 4px 4px;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--tint, var(--fg-3)) 8%, transparent);
  }
  .host + .group {
    margin-top: 12px;
  }
  .host-head {
    justify-content: center;
    margin: 0 -4px 4px;
    padding: 0 8px;
    border-radius: var(--radius) var(--radius) 0 0;
    background: color-mix(in srgb, var(--tint, var(--fg-3)) 18%, transparent);
    font-weight: 600;
  }
  .host-head:hover {
    background: color-mix(in srgb, var(--tint, var(--fg-3)) 26%, transparent);
  }
  .host-head > .lights {
    position: absolute;
    right: 8px;
  }
  .host.closed {
    padding-bottom: 0;
  }
  .host.closed .host-head {
    margin-bottom: 0;
    border-radius: var(--radius);
  }
  /* A folder given a colour (right-click). */
  .group.tinted {
    --pad: 4px;
    padding: 0 4px;
    border-radius: var(--r-sm);
    background: color-mix(in srgb, var(--tint) 11%, transparent);
  }
  .group.tinted.open {
    padding-bottom: 4px;
    border-radius: var(--radius);
  }
  .host .group.tinted {
    padding: 0;
    border-radius: var(--r-sm);
  }
  .picker {
    position: fixed;
    width: 1px;
    height: 1px;
    padding: 0;
    border: 0;
    opacity: 0;
    pointer-events: none;
  }
  /* Custom order: headings drag (sortDrag); a line shows where the one dragged will land. */
  .list.moving,
  .list.moving * {
    cursor: grabbing;
  }
  .group.lifted {
    opacity: 0.45;
  }
  .group.drop-before {
    box-shadow: 0 -2px 0 var(--accent);
  }
  .group.drop-after {
    box-shadow: 0 2px 0 var(--accent);
  }
  /* The tree: each node hangs off its parent's line on a rounded elbow (the last one ends the
     line there). The line runs under the middle of the folder. */
  .tree {
    margin-left: calc(var(--pad) + 8px);
  }
  .node .tree {
    margin-left: 16px;
  }
  .node {
    position: relative;
    padding-left: 8px;
  }
  .node::before,
  .node::after {
    content: "";
    position: absolute;
    top: 0;
    left: 0;
    border: 0 solid color-mix(in srgb, var(--fg-3) 55%, transparent);
    border-left-width: 1px;
  }
  .node::before {
    bottom: 0;
  }
  .node:last-child::before {
    display: none;
  }
  /* From the top to the middle of the node's first row, then right. */
  .node::after {
    width: 5px;
    height: calc(var(--row) / 2);
    border-bottom-width: 1px;
    border-bottom-left-radius: 6px;
  }
  .row.active {
    background: var(--sel);
    color: var(--fg);
  }
  /* A split tab: one block, the pane last active on top, the others under it. */
  .stack {
    border-radius: var(--r-sm);
    background: var(--hover);
  }
  .stack:has(> .active) {
    background: var(--sel);
  }
  .stack > .row.active {
    background: none;
  }
  .stack > .row.back {
    color: var(--fg-3);
  }
  .row.back:hover {
    color: var(--fg);
  }
  .empty,
  .more {
    box-sizing: border-box;
    width: 100%;
    min-height: var(--row);
    padding: 5px var(--pad) 5px calc(var(--pad) + 24px);
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg-3);
    text-align: left;
  }
  .more:hover {
    background: var(--hover);
    color: var(--fg);
  }

  /* Dragging a row (rowDrag): every pane shows it can take it; the part it would take is
     filled; the list is outlined when letting go there takes it out of its split. No words:
     the shapes say it. */
  :global(body.carrying),
  :global(body.carrying *) {
    cursor: grabbing !important;
  }
  :global(body.carrying [data-pane]) {
    outline: 1px dashed color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: -1px;
  }
  .row.lifting {
    opacity: 0.35;
    outline: 1px dashed var(--fg-3);
    outline-offset: -1px;
  }
  aside.take-out .list {
    outline: 2px dashed var(--accent);
    outline-offset: -4px;
    border-radius: var(--radius);
  }
  .drop-zone {
    position: fixed;
    z-index: 50;
    pointer-events: none;
    box-sizing: border-box;
    border: 2px solid var(--accent);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    transition: left 0.08s, top 0.08s, width 0.08s, height 0.08s;
  }
  /* The row being dragged, as a row lifted off the list. */
  .carried {
    position: fixed;
    z-index: 51;
    pointer-events: none;
    box-sizing: border-box;
    height: var(--row);
    padding: 0 8px;
    border-radius: var(--r-sm);
    line-height: calc(var(--row) - 2px);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transform: rotate(-1.5deg) scale(1.02);
    transition: border-color 0.1s, transform 0.1s;
  }
  .carried.ok {
    border-color: var(--accent);
    transform: none;
  }
  /* A row it would be shown beside. */
  .row.drop-on {
    background: var(--accent-bg);
    box-shadow: inset 0 0 0 2px var(--accent);
  }

  /* The rest of the window: its bar (empty space drags the window), the panes and the right-hand
     panel, the status bar. */
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  .solo {
    padding-left: 8px;
  }
  .topbar > .fill {
    align-self: stretch;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(340px, 40%);
    height: 28px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: var(--panel);
    color: var(--fg-3);
    text-align: left;
  }
  .search:hover {
    background: var(--raised);
    color: var(--fg-2);
  }
  .winbtns {
    display: flex;
    align-self: stretch;
  }
  .winbtns button {
    width: 46px;
    border: 0;
    background: none;
    color: var(--fg-2);
    display: grid;
    place-items: center;
  }
  .winbtns button:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .winbtns .close:hover {
    background: #c42b1c;
    color: #fff;
  }
  .panes {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
  }
  /* The main area: panes split as a tree. */
  .area {
    flex: 1;
    min-width: 0;
    display: flex;
  }
  .split {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .split.dir-col {
    flex-direction: column;
  }
  .part {
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .pool {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
  }
  /* The right-hand panel lies on the window, like the sidebar; its icons stand under the close
     button. Over the conversation only in a narrow window. */
  .page {
    flex: none;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    min-width: 0;
  }
  .page:not(.over) {
    border-right: 1px solid var(--line);
  }
  .page.over {
    background: var(--bg); /* as beside the conversation: its cards and buttons are lighter */
    position: absolute;
    z-index: 20;
    top: 0;
    bottom: 0;
    right: 46px;
    box-sizing: border-box;
    padding-left: 8px;
  }
  .rail {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    width: 46px;
    padding: 4px 0;
  }
  .r {
    position: relative;
    width: 32px;
    height: 32px;
  }
  .r:disabled {
    opacity: 0.4;
  }
  .r-sep {
    width: 16px;
    margin: 4px 0;
    border-top: 1px solid var(--line-2);
  }
  .letter {
    font-size: var(--read);
    font-weight: 600;
  }
  .count {
    position: absolute;
    top: -1px;
    right: -3px;
    box-sizing: border-box;
    min-width: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--line-2);
    color: var(--fg);
    font-size: var(--small);
    line-height: 16px;
    text-align: center;
  }
  .count.hot {
    background: var(--blocked);
    color: #1a1204;
    font-weight: 600;
  }

  .foot-gap {
    height: 8px;
    flex: none;
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    height: 32px;
    padding: 0 8px;
  }
  .st {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 24px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg-3);
    font-size: var(--small);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  button.st:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .st.news,
  .st .bad {
    color: var(--fg);
  }
  .peek {
    position: fixed;
    z-index: 40;
    box-sizing: border-box;
    width: 300px;
    max-height: 60vh;
    overflow-y: auto;
    padding: 4px;
  }
  .pk-head {
    padding: 5px 8px;
  }
  .use {
    width: 100%;
    padding: 4px 8px;
    border-spacing: 0;
    color: var(--fg-2);
    font-variant-numeric: tabular-nums;
  }
  .use th,
  .use td {
    padding: 3px 0;
    font-weight: 400;
    text-align: left;
  }
  .use td {
    width: 72px;
    text-align: right;
  }
  .use .all > * {
    padding-top: 12px;
    color: var(--fg-3);
  }

  /* A note beside the sidebar; a line with an arrow runs from it to the light it is about
     (layoutNotes places both). */
  .notes {
    display: contents;
  }
  .note-lines {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 39;
    pointer-events: none;
    overflow: visible;
  }
  .note,
  .n-line,
  marker {
    --c: var(--done);
  }
  .note.input,
  .n-line.input,
  marker.input {
    --c: var(--blocked);
  }
  .n-line {
    fill: none;
    stroke: var(--c);
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-dasharray: 1;
    animation: line-in 0.35s ease-out both;
    transition: opacity 0.25s;
  }
  marker path {
    fill: none;
    stroke: var(--c);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .n-line.leaving {
    opacity: 0;
  }
  @keyframes line-in {
    from {
      stroke-dashoffset: 1;
    }
  }
  .note {
    position: fixed;
    z-index: 40;
    translate: 0 -50%;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    height: 32px;
    max-width: 380px;
    padding-right: 6px;
    border-radius: var(--r-sm);
    white-space: nowrap;
    overflow: hidden;
    transition: top 0.2s ease-out;
    animation: note-in 0.2s ease-out both;
  }
  .n-open {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    height: 100%;
    padding: 0 6px 0 12px;
    border: 0;
    background: none;
  }
  .n-title {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .n-x {
    opacity: 0;
  }
  .note:hover .n-x,
  .n-x:focus-visible,
  .note.stay .n-x {
    opacity: 1;
  }
  /* The time it stays (Settings), as a line running out; held while the pointer is on it. */
  .note::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: var(--c);
    transform-origin: left;
    animation: note-time var(--secs, 3s) linear both;
  }
  .note.stay::after {
    content: none;
  }
  .note:hover::after {
    animation-play-state: paused;
  }
  .note.leaving {
    animation: note-out 0.25s ease-in both;
  }
  @keyframes note-in {
    from {
      opacity: 0;
      translate: 6px -50%;
    }
  }
  @keyframes note-out {
    to {
      opacity: 0;
      translate: 8px -50%;
    }
  }
  @keyframes note-time {
    to {
      transform: scaleX(0);
    }
  }
  /* The light the note is about rings, a few times. */
  .dot.ping {
    animation: ping 1s ease-out 3;
  }
  @keyframes ping {
    from {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--fg) 55%, transparent);
    }
    to {
      box-shadow: 0 0 0 7px transparent;
    }
  }
  /* Reduced motion: no slide, line drawing or ring. The time line still runs (it is the clock),
     and leaving is a blink, so its end still takes the note away. */
  @media (prefers-reduced-motion: reduce) {
    .note,
    .n-line,
    .dot.ping {
      animation-name: none;
    }
    .note.leaving {
      animation-name: note-out;
      animation-duration: 0.01s;
    }
  }
  .toast {
    position: absolute;
    right: 16px;
    bottom: 40px;
    z-index: 50;
    display: flex;
    align-items: baseline;
    gap: 8px;
    max-width: min(60%, 520px);
    padding: 10px 12px;
    border-radius: var(--r-sm);
    text-align: left;
    overflow-wrap: anywhere;
  }
  .toast > :global(svg) {
    align-self: flex-start;
    margin-top: 2px;
    color: var(--fg-3);
  }
</style>
