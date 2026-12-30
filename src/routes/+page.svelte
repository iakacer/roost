<script lang="ts">
  import { onMount, untrack, tick } from "svelte";
  import { chime, readySound } from "$lib/sound";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir, openUrl } from "@tauri-apps/plugin-opener";
  import { getVersion } from "@tauri-apps/api/app";
  import { invoke } from "@tauri-apps/api/core";
  import { store, subRunning, tabAsleep, STATUS_WORDS as label, type Status, type Layout, type Parked } from "$lib/store.svelte";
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
  import { prefs, applyPrefs, THEMES, ACCENTS } from "$lib/prefs.svelte";
  import Palette, { type PaletteItem } from "$lib/Palette.svelte";
  import { panel, showPanel, filesFor } from "$lib/files.svelte";
  import { t } from "$lib/i18n.svelte";
  import { usage, watchUsage, GROUPS, COLORS, sum, cpuSum, bytes, pct } from "$lib/usage.svelte";
  import { update, watchUpdates, available, RELEASES, canInstall, installUpdate } from "$lib/update.svelte";

  /** A workspace's badge colour, the same every time for the same name. */
  const HUES = ["#3fae8f", "#d9677a", "#5b8def", "#e08a3c", "#9b7be0", "#4aa8c9"];
  const hue = (name: string) => HUES[[...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % HUES.length];

  const SHOWN = 6;
  let showAll = $state<Record<string, boolean>>({});
  let settings = $state(false);
  let settingsTab = $state<SettingsTab>("general");
  const openSettings = (tab: SettingsTab = "general") => ((settingsTab = tab), (settings = true));
  /** Windows: Roost draws its own title bar (the window has no frame; see tauri.windows.conf.json). */
  const ownFrame = navigator.userAgent.includes("Windows");
  const win = getCurrentWindow();
  const where = (key: string) => store.whereText(key);
  let panelW = $state(Number(localStorage.getItem("panelW")) || 520);
  // On a narrow window the panel gives way, so the conversation keeps at least 400 px.
  let winW = $state(innerWidth);
  const RAIL = 46;
  let panelShown = $derived(Math.max(260, Math.min(panelW, winW - (prefs.p.sideHidden ? 0 : prefs.p.sidebar) - 400 - RAIL)));

  const dragPanel = (e: PointerEvent) =>
    drag(e, (m) => (panelW = Math.max(260, Math.min(innerWidth - m.clientX - 8 - RAIL, innerWidth - prefs.p.sidebar - 320 - RAIL))),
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
    { label: "Claude Code", hint: t("New conversation"), icon: "agent", action: () => store.newConversation(cwd) },
    ...shells.map(([name, argv]): MenuItem => ({ label: t(name), hint: t("Terminal"), icon: "rex", action: () => store.newShell(cwd, name, argv) })),
  ];
  /** A new tab in a space of another Rex host. */
  const remoteAdd = (h: RexHost, sessionId: string): MenuItem[] => [
    { label: "Claude Code", hint: t("New conversation"), icon: "agent", action: () => store.newRemote(h, sessionId, true) },
    { label: t("Terminal"), hint: h.label, icon: "rex", action: () => store.newRemote(h, sessionId, false) },
  ];
  /** A terminal of another Rex host; a lazy agent tab (claude-tab) sleeps and hibernates. */
  const remoteItems = (h: RexHost, sessionId: string, term: RemoteTerm): MenuItem[] => {
    const key = `rex:${h.label}:${term.block_id}`;
    const close: MenuItem = { label: t("Close terminal"), icon: "close", danger: true, confirm: t("Click again: close it (what runs in it stops)"), action: () => store.closeRemote(key) };
    if (!term.tab) return [{ label: t("Open"), action: () => store.showRemote(h, sessionId, term) }, "-", close];
    return [
      { label: t("Open"), action: () => store.showRemote(h, sessionId, term) },
      ...(term.state ? [{ label: t("Sleep"), icon: "moon", action: () => store.sleepRemote(key) } as MenuItem] : []),
      ...(store.canPark(key) ? [{ label: t("Hibernate"), hint: t("closes its Rex tab"), action: () => store.hibernateRemote(key) } as MenuItem] : []),
      { label: store.keep[key] ? t("Stop keeping running") : t("Keep running"), icon: "pin", action: () => store.toggleKeep(key) },
      "-",
      close,
    ];
  };
  const parkedItems = (h: RexHost, p: Parked): MenuItem[] => [
    { label: t("Open"), action: () => store.unpark(h, p) },
    { label: t("Remove from list"), hint: t("Claude's file stays"), action: () => store.setParked(h.label, (store.parked[h.label] ?? []).filter((x) => x.id !== p.id)) },
  ];
  const awakeIn = (keys: string[]) => keys.filter((k) => store.canSleep(k));
  async function importFolder() {
    const path = await pickFolder({ directory: true, title: t("Import a folder as a workspace") }).catch(() => null);
    if (typeof path === "string") store.addFolder(path);
  }
  /** A new conversation in a folder picked now (added to the list if it isn't there). */
  async function newInFolder() {
    const path = await pickFolder({ directory: true, title: t("New conversation in a folder…") }).catch(() => null);
    if (typeof path !== "string") return;
    if (!store.workspaces.some((w) => folderKey(w.path) === folderKey(path))) store.addFolder(path);
    store.newConversation(path);
  }
  /** Running, or asleep in a Rex tab: what "Hibernate all" would end. */
  const deepIn = (keys: string[]) => keys.filter((k) => store.canSleep(k) || store.sleepingTab(k));
  const headItems = (): MenuItem[] => {
    const ids = store.workspaces.flatMap((w) => rows(w).map((r) => r.id));
    const awake = awakeIn(ids), deep = deepIn(ids);
    // A conversation belongs to a folder: the one of the conversation open now, else the first.
    const here = store.workspaces.find((w) => store.open && folderKey(w.path) === folderKey(store.open.cwd)) ?? store.workspaces[0];
    return [
      ...(here ? [{ label: t("New conversation"), hint: here.name, icon: "agent", action: () => store.newConversation(here.path) } as MenuItem] : []),
      { label: t("New conversation in a folder…"), icon: "agent", action: newInFolder },
      "-",
      { label: t("Import folder…"), hint: t("as a workspace"), icon: "folder", action: importFolder },
      { label: t("Sleep all"), hint: awake.length ? t("{n} running", { n: awake.length }) : t("none running"), icon: "moon", action: () => store.sleepAll(awake) },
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
    picker.value = tintOf(key) ?? prefs.p.accent;
    picker.style.left = `${menuPos.x}px`;
    picker.style.top = `${menuPos.y}px`;
    picker.click();
  }
  const tintItems = (key: string): MenuItem[] => [
    { label: t("Background colour"), swatches: ACCENTS, current: tintOf(key), pick: (c) => setTint(key, c), custom: () => pickTint(key) },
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
    { label: t("Recent"), hint: t("latest conversation first"), icon: prefs.p.sort === "recent" ? "check" : undefined, action: () => prefs.set("sort", "recent") },
    { label: t("Custom"), hint: t("drag to reorder (or Alt+↑/↓)"), icon: prefs.p.sort === "custom" ? "check" : undefined, action: () => prefs.set("sort", "custom") },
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
      { label: t("Sleep all conversations here"), hint: awake.length ? String(awake.length) : "", icon: "moon", action: () => store.sleepAll(awake) },
      { label: t("Hibernate all conversations here"), hint: t("closes Rex tabs"), action: () => store.hibernateAll(deep) },
      { label: t("Show in file manager"), icon: "folder", action: () => revealItemInDir(w.path) },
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

  onMount(() => {
    store.init().then(() => turn.start());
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
    if (m.term) return remoteState(key, m.term);
    if (m.shell) return store.runs[key] || store.shells[key]?.rex ? "idle" : "asleep";
    return stateOf(key);
  };
  /** A terminal on another Rex host: Claude's state if it reports one, else it just runs. */
  const SHELLS = ["bash", "zsh", "fish", "sh", "pwsh", "pwsh.exe", "cmd.exe", "powershell.exe"];
  const remoteState = (key: string, term: RemoteTerm): Status => {
    if (tabAsleep(term)) return "asleep"; // a lazy agent tab waiting for Enter
    if (store.runs[key]) return store.statusOf(key);
    const s = term.state;
    if (s === "working" || s === "blocked" || s === "done" || s === "error") return s;
    // A shell, or Roost's holder, with no Claude in it: a tab waiting for Enter.
    return !s && (SHELLS.includes(term.program) || term.program.startsWith("roost-hold")) ? "asleep" : "idle";
  };


  function counts(w: Workspace) {
    let working = 0, blocked = 0;
    for (const r of rows(w)) {
      const s = stateOf(r.id);
      if (s === "working" || s === "starting") working++;
      if (s === "blocked" || s === "done") blocked++;
    }
    return { working, blocked };
  }
  /** Conversations in the middle of something: working, or waiting for an answer to go on. */
  let busy = $derived(
    store.workspaces.reduce((n, w) => n + rows(w).filter((r) => ["working", "starting", "blocked"].includes(stateOf(r.id))).length, 0),
  );
  const install = () => installUpdate().catch((e) => (store.error = t("Couldn't update: {e}", { e: String(e?.message ?? e) })));
  const updateItems = (): MenuItem[] => [
    busy
      ? { label: t("Update once nothing is working ({n} now)", { n: busy }), icon: "refresh", action: () => (update.pending = true) }
      : { label: t("Update now"), icon: "refresh", action: install },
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
    const H = 32, GAP = 6, top = list.top + 18, bottom = list.bottom - 18; // room for the bend
    const x = side.right + 16, gx = side.right + 5; // the note's left edge; the gutter its line bends in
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
  const PEEK_HEAD = { rex: "Conversations in Rex", running: "Running", usage: "Resources" };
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
    for (const it of sortItems()) if (it !== "-" && "action" in it) out.push({ group: S, label: `${t("Sidebar order")}: ${it.label}`, hint: it.icon ? "✓" : it.hint, run: it.action });
    for (const [tab, name] of [["general", "General"], ["notify", "Notifications"], ["look", "Appearance"], ["rex", "Rex"], ["mods", "Mods"], ["about", "About Roost"], ["running", "Running"]] as const)
      if (tab !== "rex" || store.rex) out.push({ group: S, label: `${S} › ${t(name)}`, run: () => openSettings(tab) });
    for (const [id, th] of Object.entries(THEMES)) out.push({ group: S, label: `${t("Theme")}: ${t(th.name)}`, hint: prefs.p.theme === id ? "✓" : "", run: () => prefs.set("theme", id) });
    for (const [id, th] of mods.themes) out.push({ group: S, label: `${t("Theme")}: ${th.name}`, hint: prefs.p.theme === id ? "✓" : "", run: () => prefs.set("theme", id) });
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
      store.show(store.open.key, store.open.cwd, store.open.title);
      e.preventDefault();
    }
  }
</script>


<svelte:window onkeydown={onKey} bind:innerWidth={winW} />

{#snippet tree(n: Layout)}
  {#if "pane" in n}
    <!-- One Pane per id: another layout reusing it under a new id would lose its stage. -->
    {#key n.pane}<Pane id={n.pane} />{/key}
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

<!-- The others of a split tab, tucked under the one in front (its last active pane). -->
{#snippet behind(front: string)}
  {@const st = stacks.get(front)}
  {#if st && st[0] === front}
    <div class="behind">
      {#each st.slice(1) as k (k)}
        {@const m = store.memberOf(k)}
        <div class="row back" class:active={store.shown(k)} role="button" tabindex="0" data-row={k} class:lifting={carrying?.key === k} class:drop-on={carrying?.onto === k}
          onpointerdown={(e) => rowDrag(e, k, m.title, () => store.openOf(k))}
          onclick={() => store.reveal(k)} onkeydown={(e) => e.key === "Enter" && store.reveal(k)} title={m.title}>
          {#if m.shell}<Icon name="rex" size={12} />{/if}
          <span class="r-title">{m.title}</span>
          <span class="dot {memberDot(k)}"></span>
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet railBtn(p: string, name: string, icon: "turn" | "files" | "branch" | null, n: number, off = false)}
  <button class="r" class:on={panel.open && page === p} title={name} aria-label={n ? `${name}, ${n}` : name} aria-pressed={panel.open && page === p} disabled={off} onclick={() => pickPage(p)}>
    {#if icon}<Icon name={icon} size={18} />{:else}<span class="r-letter">{[...name][0]}</span>{/if}
    {#if n}<i class:hot={p === "turn"}>{n > 99 ? "99+" : n}</i>{/if}
  </button>
{/snippet}

<!-- Every terminal stays here, running, and is moved into the pane that shows it. -->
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
  <div class="carried" class:ok={!!carrying.zone || carrying.out || !!carrying.onto} style:width="{carrying.w}px"
    style:left="{Math.min(carrying.x + 14, window.innerWidth - carrying.w - 8)}px" style:top="{carrying.y + 14}px">{carrying.title}</div>
{/if}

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
      <img src="/logo.svg" alt="" /><span class="grow" data-tauri-drag-region>Roost</span>
      <button class="icon-btn" class:on={prefs.p.sort === "custom"} title={`${t("Sidebar order")}: ${t(prefs.p.sort === "custom" ? "Custom" : "Recent")}`}
        onclick={(e) => (menu = menuAt(e, sortItems()))}><Icon name="sort" size={15} /></button>
      <button class="icon-btn" title={t("New conversation, import folder, hibernate all")} onclick={(e) => (menu = menuAt(e, headItems()))}><Icon name="plus" size={16} /></button>
      <button class="icon-btn" title={t("Hide sidebar")} onclick={() => prefs.set("sideHidden", true)}><Icon name="sidebar" size={15} /></button>
    </div>
    <div class="list" class:custom={prefs.p.sort === "custom"} class:moving={!!moving}>
      {#each sideHosts as h (h.label)}
        {@const r = store.remotes[h.label]}
        <!-- Another computer: its own tinted block, the name centred on a stronger tint; its Rex
             spaces look and fold like the workspaces here. -->
        {@const hk = "host:" + h.label}
        <div class="group host-block" class:closed={!store.isExpanded("rex:" + h.label)} style:--tint={tintOf(hk)}
          class:lifted={moving?.key === hk} class:drop-before={moving?.over === hk && !moving.after} class:drop-after={moving?.over === hk && moving.after}>
          <div class="g-row host-head" role="button" tabindex="0" onclick={() => store.toggle("rex:" + h.label)}
            data-sort="hosts" data-key={hk} onpointerdown={sortDrag}
            oncontextmenu={(e) => (menu = menuAt(e, tintItems(hk)))}
            onkeydown={(e) => nudge(e) || (e.key === "Enter" && store.toggle("rex:" + h.label))} title={`${t("Rex host {name}", { name: h.label })}\n${h.endpoint}`}>
            <Icon name="computer" size={14} />
            <span class="h-name">{h.label}</span>
            {#if !r || !r.online}<span class="g-tag">{!r ? "…" : t("offline")}</span>{/if}
          </div>
          {#if store.isExpanded("rex:" + h.label)}
            {#if r && !r.online}
              <div class="empty">{t("Can't reach it (asleep or offline)")}</div>
            {:else if r}
              {#each arranged(r.sessions, (s) => `space:${h.label}:${s.label}`) as s (s.session_id)}
                {@const sk = `rex:${h.label}:${s.session_id}`}
                {@const tk = `space:${h.label}:${s.label}`}
                {@const here = s.terms.map((x) => `rex:${h.label}:${x.block_id}`)}
                <div class="group" class:tinted={!!tintOf(tk)} style:--tint={tintOf(tk)}
                  class:lifted={moving?.key === tk} class:drop-before={moving?.over === tk && !moving.after} class:drop-after={moving?.over === tk && moving.after}>
                  <div class="g-row" role="button" tabindex="0" onclick={() => store.toggle(sk)}
                    data-sort={"spaces:" + h.label} data-key={tk} onpointerdown={sortDrag}
                    oncontextmenu={(e) => (menu = menuAt(e, tintItems(tk)))}
                    onkeydown={(e) => nudge(e) || (e.key === "Enter" && store.toggle(sk))} title={s.label}>
                    {#if prefs.p.wsIcon !== "none"}
                      <span class="g-icon {prefs.p.wsIcon}" style:--h={hue(s.label)}>
                        {#if prefs.p.wsIcon === "folder"}<Icon name="folder" size={15} />{:else}{[...s.label][0]?.toUpperCase()}{/if}
                      </span>
                    {/if}
                    <span class="g-name">{s.label}</span>
                    <button class="add" title={t("New…")} onclick={(e) => (menu = menuAt(e, remoteAdd(h, s.session_id)))}><Icon name="plus" size={14} /></button>
                  </div>
                  {#if store.isExpanded(sk)}
                    <div class="tree">
                      {#each s.terms.filter((x) => !tucked(`rex:${h.label}:${x.block_id}`, here)) as term (term.block_id)}
                        {@const key = `rex:${h.label}:${term.block_id}`}
                        {@const st = remoteState(key, term)}
                        {@const shell = !term.state && !term.tab && SHELLS.includes(term.program)}
                        {@const dir = term.cwd.split(/[\\/]/).filter(Boolean).pop() ?? ""}
                        <div class="node" class:stacked={stacks.get(key)?.[0] === key}>
                          <div class="row" class:shell class:active={store.shown(key)} role="button" tabindex="0" data-row={key} class:lifting={carrying?.key === key} class:drop-on={carrying?.onto === key}
                            onpointerdown={(e) => rowDrag(e, key, store.remoteName(h.label, term), () => store.showRemote(h, s.session_id, term))}
                            onclick={() => store.showRemote(h, s.session_id, term)}
                            oncontextmenu={(e) => (menu = menuAt(e, remoteItems(h, s.session_id, term)))}
                            onkeydown={(e) => e.key === "Enter" && store.showRemote(h, s.session_id, term)}
                            title={`${term.label || term.title}\n${term.cwd}\n${label[st]}`}>
                            {#if shell}<Icon name="rex" size={13} />{/if}
                            <span class="r-title">{store.remoteName(h.label, term)}</span>
                            {#if dir !== s.label}<span class="r-meta">{dir}</span>{/if}
                            <span class="dot {st}"></span>
                          </div>
                          {@render behind(key)}
                        </div>
                      {:else}
                        <div class="node"><div class="empty">{t("No terminals")}</div></div>
                      {/each}
                      {#each (store.parked[h.label] ?? []).filter((p) => p.session_id === s.session_id) as p (p.id)}
                        <div class="node">
                          <div class="row" role="button" tabindex="0" onclick={() => store.unpark(h, p)}
                            oncontextmenu={(e) => (menu = menuAt(e, parkedItems(h, p)))}
                            onkeydown={(e) => e.key === "Enter" && store.unpark(h, p)}
                            title={`${p.label}\n${p.cwd}\n${t("Hibernated (no memory used)")}`}>
                            <span class="r-title">{p.label}</span>
                            <span class="dot asleep deep"></span>
                          </div>
                        </div>
                      {/each}
                    </div>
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
        {@const c = counts(w)}
        {@const all = rows(w)}
        {@const open = store.isExpanded(w.path)}
        {@const listed = open ? (showAll[w.path] ? all : all.slice(0, SHOWN)) : []}
        {@const unlisted = notes.filter((n) => all.some((r) => r.id === n.id) && !listed.some((r) => r.id === n.id))}
        {@const nested = nestedWt(w)}
        {@const tk = wsKey(w)}
        {@const here = [...shellsIn(w).map((x) => x.key), ...listed.map((x) => x.id)]}
        <div class="group" class:wt={nested} class:tinted={!!tintOf(tk)} style:--tint={tintOf(tk)}
          class:lifted={moving?.key === tk} class:drop-before={moving?.over === tk && !moving.after} class:drop-after={moving?.over === tk && moving.after}>
          <div class="g-row" role="button" tabindex="0" onclick={() => store.toggle(w.path)}
            data-sort={nested ? "wt:" + folderKey(w.worktreeOf!) : "ws"} data-key={tk} onpointerdown={sortDrag}
            data-note={unlisted.length ? unlisted.map((n) => n.id).join(" ") : undefined}
            oncontextmenu={(e) => (menu = menuAt(e, workspaceItems(w)))}
            onkeydown={(e) => nudge(e) || (e.key === "Enter" && store.toggle(w.path))} title={w.path}>
            {#if prefs.p.wsIcon !== "none"}
              <span class="g-icon {prefs.p.wsIcon}" style:--h={hue(w.name)}>
                {#if prefs.p.wsIcon === "folder"}<Icon name={w.worktreeOf ? "branch" : "folder"} size={15} />{:else}{[...w.name][0]?.toUpperCase()}{/if}
              </span>
            {/if}
            <span class="g-name">{w.name}</span>
            {#if w.worktreeOf}<span class="g-tag" title={t("Git worktree of {path}", { path: w.worktreeOf })}>{w.branch ?? t("detached")}</span>{/if}
            {#if c.working}<span class="count working">{c.working}</span>{/if}
            {#if c.blocked}<span class="count blocked">{c.blocked}</span>{/if}
            <button class="add" title={t("New…")} onclick={(e) => (menu = menuAt(e, addItems(w.path)))}><Icon name="plus" size={14} /></button>
          </div>
          {#if open}
            <div class="tree">
              {#each shellsIn(w).filter((x) => !tucked(x.key, here)) as sh (sh.key)}
                <div class="node" class:stacked={stacks.get(sh.key)?.[0] === sh.key}>
                  <div class="row shell" class:active={store.shown(sh.key)} role="button" tabindex="0" data-row={sh.key} class:lifting={carrying?.key === sh.key} class:drop-on={carrying?.onto === sh.key}
                    onpointerdown={(e) => rowDrag(e, sh.key, sh.title, () => store.showShell(sh.key))}
                    onclick={() => store.showShell(sh.key)} oncontextmenu={(e) => (menu = menuAt(e, shellItems(sh.key)))}
                    onkeydown={(e) => e.key === "Enter" && store.showShell(sh.key)} title={`${sh.title}\n${sh.rex ? t("In Rex") : t("Roost terminal")}`}>
                    <Icon name="rex" size={13} />
                    <span class="r-title">{sh.title}</span>
                    <span class="dot {store.runs[sh.key] || sh.rex ? 'idle' : 'asleep'}"></span>
                  </div>
                  {@render behind(sh.key)}
                </div>
              {/each}
              {#each listed.filter((x) => !tucked(x.id, here)) as s (s.id)}
                {@const st = stateOf(s.id)}
                {@const subs = subsOf(s.id)}
                <div class="node" class:stacked={stacks.get(s.id)?.[0] === s.id}>
                  <div class="row" class:active={store.shown(s.id)} role="button" tabindex="0" data-row={s.id} class:lifting={carrying?.key === s.id} class:drop-on={carrying?.onto === s.id}
                    onpointerdown={(e) => rowDrag(e, s.id, s.title, () => store.show(s.id, w.path, s.title))}
                    onclick={() => store.show(s.id, w.path, s.title)}
                    oncontextmenu={(e) => (menu = menuAt(e, conversationItems(s.id, w.path, s.title)))}
                    onkeydown={(e) => e.key === "Enter" && store.show(s.id, w.path, s.title)}
                    title={`${s.title}\n${store.wordOf(s.id)}${where(s.id)}`}>
                    <span class="r-title">{s.title}</span>
                    {#if prefs.p.times}<span class="r-meta">{ago(s.modified)}</span>{/if}
                    <span class="dot {st}" class:deep={st === "asleep" && !store.sleepingTab(s.id)} class:ping={noted(s.id)} data-note={noted(s.id) ? s.id : undefined}></span>
                  </div>
                  {@render behind(s.id)}
                  {#if subs.length}
                    <div class="tree">
                      {#each subs as a (a.id)}
                        {@const key = `${s.id}/subagents/agent-${a.id}`}
                        <div class="node">
                          <div class="row agent" class:active={store.shown(key)} role="button" tabindex="0"
                            onclick={() => store.showSub(s.id, w.path, a)}
                            onkeydown={(e) => e.key === "Enter" && store.showSub(s.id, w.path, a)}
                            title={`${t("Subagent")}: ${a.description}\n${subRunning(a) ? t("Working") : t("Finished")} (${t("read-only")})`}>
                            <Icon name="agent" size={13} />
                            <span class="r-title">{a.description}</span>
                            {#if prefs.p.times}<span class="r-meta">{ago(a.modified)}</span>{/if}
                            <span class="dot {subRunning(a) ? 'working' : 'idle'}"></span>
                          </div>
                        </div>
                      {/each}
                    </div>
                  {/if}
                </div>
              {:else}
                {#if !shellsIn(w).length}<div class="node"><div class="empty">{t("No conversations yet; click + to start")}</div></div>{/if}
              {/each}
            </div>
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
      <button class="btn ghost" onclick={() => openSettings()}><Icon name="gear" size={14} />{t("Settings")}</button>
    </div>
  </aside>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="splitter" onpointerdown={dragSide} ondblclick={() => prefs.set("sidebar", 280)} title={t("Drag to change the width, double-click to reset")}></div>
  {/if}

  <div class="content" class:solo={prefs.p.sideHidden}>
    <div class="topbar" data-tauri-drag-region>
      {#if prefs.p.sideHidden}
        <button class="icon-btn" title={t("Show sidebar")} onclick={() => prefs.set("sideHidden", false)}><Icon name="sidebar" size={15} /></button>
      {/if}
      <span class="grow" data-tauri-drag-region></span>
      <button class="search" title={t("Search conversations, actions and settings")} onclick={() => (palette = true)}>
        <Icon name="search" size={13} /><span class="lbl">{t("Search")}</span><kbd>Ctrl K</kbd>
      </button>
      <span class="grow" data-tauri-drag-region></span>
      {#if ownFrame}
        <div class="winbtns">
          <button title={t("Minimize")} onclick={() => win.minimize()}><Icon name="min" size={14} /></button>
          <button title={t("Maximize")} onclick={() => win.toggleMaximize()}><Icon name="max" size={13} /></button>
          <button class="close" title={t("Close")} onclick={() => win.close()}><Icon name="close" size={14} /></button>
        </div>
      {/if}
    </div>

    <div class="panes">
      <div class="area">
        {#if store.zoomed && store.panes[store.zoomed] !== undefined}
          <Pane id={store.zoomed} />
        {:else}
          {@render tree(store.layout)}
        {/if}
      </div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      {#if panel.open}
        <div class="splitter" onpointerdown={dragPanel} ondblclick={() => localStorage.setItem("panelW", String((panelW = 520)))} title={t("Drag to change the width, double-click to reset")}></div>
      {:else}
        <div class="gap"></div>
      {/if}
      <div class="card side-panel">
        {#if panel.open}
          <section style:width="{panelShown}px">
            {#if modPanel}
              {#key modPanel.key}<ModPanel mod={modPanel.mod} panel={modPanel.panel} />{/key}
            {:else if folder && page !== "turn"}
              {#key folderKey(folder)}<FilePanel cwd={folder} view={page === "git" ? "git" : "files"} />{/key}
            {:else}
              <TurnPanel />
            {/if}
          </section>
        {/if}
        <!-- Above the line: every computer. Below: the open conversation's folder, and mods. -->
        <nav class="rail">
          {@render railBtn("turn", t("Your turn"), "turn", turn.count)}
          <span class="r-sep"></span>
          {@render railBtn("files", t("Files"), "files", 0, !folder)}
          {@render railBtn("git", "Git", "branch", changes, !folder)}
          {#each mods.panels as p (p.key)}
            {@render railBtn(`mod:${p.key}`, p.panel.title, null, 0)}
          {/each}
          <span class="grow"></span>
          <button class="r" title={panel.open ? t("Hide the right panel") : t("Show the right panel")} aria-label={panel.open ? t("Hide the right panel") : t("Show the right panel")}
            onclick={() => showPanel(!panel.open)}><Icon name="panel" size={17} /></button>
        </nav>
      </div>
    </div>

    {#if prefs.p.statusBar}
    <footer>
      {#if store.rex?.found}
        <!-- Words only when something is wrong; the dot shows the rest, the tooltip says it. -->
        <button class="st-item" onclick={() => ((peek = null), openSettings(store.rex?.running ? "inrex" : "rex"))} onpointerenter={(e) => store.rex?.running && peekOpen("rex", e)} onpointerleave={peekClose}
          title={store.rex.running ? `Rex · ${store.rex.apps ? t("connected") : t("no Rex app open")}` : undefined}>
          <span class="dot {store.rex.running && store.rex.apps ? 'working' : store.rex.running ? 'idle' : 'asleep'} still"></span>
          Rex{#if !store.rex.running} · {t("The server isn't running")}{/if}
          {#if store.rex.convs.length}<span class="st-n">· {t("{n} conversations", { n: store.rex.convs.length })}</span>{/if}
        </button>
      {/if}
      <span class="grow"></span>
      {#if available(version)}
        {#if update.installing}
          <span class="st-item update">{t("Installing Roost {v}…", { v: update.latest })}</span>
        {:else if update.pending}
          <button class="st-item update" title={t("Click to stop waiting")} onclick={() => (update.pending = false)}>{t("Roost {v} installs once nothing is working", { v: update.latest })}</button>
        {:else if canInstall}
          <button class="st-item update" onclick={(e) => (menu = menuAt(e, updateItems()))}>{t("Roost {v} is out", { v: update.latest })}</button>
        {:else}
          <button class="st-item update" title={RELEASES} onclick={() => openUrl(RELEASES)}>{t("Roost {v} is out", { v: update.latest })}</button>
        {/if}
      {/if}
      {#if prefs.p.usage && usageNow}
        <button class="st-item dim" onclick={() => ((peek = null), openSettings("usage"))} onpointerenter={(e) => peekOpen("usage", e)} onpointerleave={peekClose}>
          <Icon name="pulse" size={13} />{bytes(sum(usageNow))}<span class="st-n">· {pct(cpuSum(usageNow))}</span>
        </button>
      {/if}
      <button class="st-item dim" onclick={() => openSettings()}
        title={`${t("Terminals open in {where}", { where: store.useRex ? "Rex" : "Roost" })} · ${store.sleepMinutes ? t("sleep after {n} min idle", { n: store.sleepMinutes }) : t("never sleep")}`}>
        <Icon name={store.useRex ? "rex" : "computer"} size={13} />{store.useRex ? "Rex" : "Roost"}
        <Icon name="moon" size={13} />{store.sleepMinutes ? t("{n} min", { n: store.sleepMinutes }) : t("Off")}
      </button>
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
          <div class="note {n.kind}" class:leaving={n.leaving} class:stay={!n.secs} style:--secs="{n.secs}s"
            style:top={p ? `${p.y}px` : undefined} style:left={p ? `${p.x}px` : undefined} style:visibility={p ? undefined : "hidden"}
            onanimationend={(e) => noteEnded(e, n)}>
            <button class="n-open" onclick={() => ((notes = notes.filter((x) => x !== n)), store.show(n.id, n.cwd, n.title))}>
              <span class="n-dot"></span><span class="n-title">{n.title}</span><span class="n-what">{n.kind === "done" ? t("Finished") : t("Needs you")}</span>
            </button>
            <button class="n-x" title={t("Close")} aria-label={t("Close")} onclick={() => (notes = notes.filter((x) => x !== n))}><Icon name="close" size={11} /></button>
          </div>
        {/each}
      </div>
    {/if}
    {#if peek}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="peek" style:left="{peek.x}px" style:bottom="{peek.y}px" onpointerenter={peekStay} onpointerleave={peekClose}>
        <div class="pk-head">
          {t(PEEK_HEAD[peek.kind])}
          {#if peek.kind === "rex" && store.rex}<span class="pk-sub">{store.rex.apps ? t("{n} Rex apps connected", { n: store.rex.apps }) : t("no Rex app open")}</span>{/if}
        </div>
        {#if peek.kind === "usage"}
          {#if usageNow}
            <div class="pk-use">
              {#each GROUPS as [g, name]}
                <div><i style:background={COLORS[g]}></i><span class="grow">{name}</span><b>{bytes(usageNow[g].mem)}</b><span class="pk-cpu">{pct(usageNow[g].cpu)}</span></div>
              {/each}
              <div class="pk-all"><span class="grow">{t("This computer")}</span><span>{t("{used} of {total}", { used: bytes(usageNow.used), total: bytes(usageNow.total) })}</span></div>
            </div>
          {/if}
        {:else}
          <ConvList groups={peekGroups(peek.kind)} onopen={jump} onmenu={(e, c) => (menu = menuAt(e, convItems(c)))} />
        {/if}
      </div>
    {/if}

    {#if store.error}
      <button class="toast" onclick={() => (store.error = "")}>{store.error}<Icon name="close" size={12} /></button>
    {/if}
  </div>
</div>

<Palette bind:open={palette} items={paletteItems} />
<Settings bind:open={settings} bind:tab={settingsTab} lists={peekGroups} itemsFor={convItems} onopen={jump} />
{#if menu}<Menu at={menu} onclose={() => (menu = null)} />{/if}

<style>
  .app {
    display: flex;
    height: 100vh;
  }
  .grow {
    flex: 1;
  }

  /* Sidebar */
  /* A note beside the sidebar; a line with an arrow runs from it to the status light it is
     about (layoutNotes places both). */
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
  .n-line {
    --c: var(--done);
    fill: none;
    stroke: color-mix(in srgb, var(--c) 75%, transparent);
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-dasharray: 1;
    animation: line-in 0.35s ease-out both;
    transition: opacity 0.25s;
  }
  .n-line.input,
  marker.input {
    --c: var(--blocked);
  }
  marker {
    --c: var(--done);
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
    --c: var(--done);
    position: fixed;
    z-index: 40;
    translate: 0 -50%;
    display: flex;
    align-items: center;
    max-width: 360px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--c) 40%, var(--line-2));
    background: var(--raised);
    color: var(--fg);
    font-size: 12.5px;
    white-space: nowrap;
    box-shadow: 0 8px 24px #0009, 0 0 16px color-mix(in srgb, var(--c) 22%, transparent);
    transition: top 0.2s ease-out;
    animation: note-in 0.22s cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
  }
  .note.input {
    --c: var(--blocked);
  }
  .n-open {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px 4px 6px 10px;
    border: 0;
    border-radius: 999px 0 0 999px;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .n-x {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-right: 5px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--fg-3);
    opacity: 0;
    transition: opacity 0.15s;
  }
  .note:hover .n-x,
  .n-x:focus-visible,
  .note.stay .n-x {
    opacity: 1;
  }
  .n-x:hover {
    background: var(--hover);
    color: var(--fg);
  }
  /* The time it stays (Settings), as a line running out; held while the pointer is on it. */
  .note::after {
    content: "";
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: 0;
    height: 1.5px;
    border-radius: 1px;
    background: var(--c);
    opacity: 0.7;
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
  .n-dot {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 8px var(--c);
  }
  .n-title {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 220px;
  }
  .n-what {
    flex: none;
    color: var(--c);
    font-size: 11.5px;
  }
  @keyframes note-in {
    from {
      opacity: 0;
      translate: 6px -50%;
      scale: 0.94;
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
  aside {
    width: var(--side-w);
    flex: none;
    display: flex;
    flex-direction: column;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 40px;
    padding: 0 8px 0 16px;
    font-weight: 600;
    font-size: 14px;
  }
  aside.mac .brand {
    padding-left: 84px; /* the window buttons */
  }
  .icon-btn {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--r-sm);
    background: none;
    color: var(--fg-3);
  }
  .icon-btn:hover,
  .icon-btn.on {
    background: var(--hover);
    color: var(--fg);
  }
  .row.shell {
    gap: 6px;
  }
  .brand img {
    height: 16px;
    margin-right: 4px;
    pointer-events: none;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 0 8px 12px;
  }
  .side-foot {
    flex: none;
    padding: 6px 8px;
    border-top: 1px solid var(--line);
  }
  .group {
    margin-top: 2px;
  }
  .g-row,
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: var(--r-sm);
    cursor: pointer;
  }
  .g-row {
    padding: calc(var(--row-y) + 1px) 8px;
    font-weight: 500;
  }
  /* A worktree under its repository: the whole group, its conversations too, steps in. */
  .group.wt {
    margin-left: 14px;
  }
  .group.wt .g-tag {
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .g-row:hover,
  .row:hover {
    background: var(--hover);
  }
  .g-icon {
    width: 18px;
    height: 18px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 5px;
    color: var(--fg-2);
    font-size: 11px;
    font-weight: 700;
  }
  /* Hibernated: nothing of it runs anywhere; fainter than one asleep in a Rex tab. Hidden in
     the quiet list, so only the dots that say something stay (the column keeps its place). */
  .dot.asleep.deep {
    opacity: 0.45;
  }
  aside.quiet .dot.asleep.deep {
    visibility: hidden;
  }
  .g-icon.folder {
    color: var(--fg-3);
  }
  .g-icon.letter {
    border: 1px solid var(--line-2);
    font-weight: 600;
  }
  .g-icon.tint {
    background: color-mix(in srgb, var(--h) 18%, transparent);
    color: color-mix(in srgb, var(--h) 75%, white);
  }
  .g-icon.color {
    background: var(--h);
    color: #fff;
  }
  /* Another computer (a Rex host): a faint wash of the accent over its whole block, a stronger
     one behind its centred name. The block reaches into the list's padding, so what is inside
     lines up with the workspaces of this computer. */
  .host-block {
    margin: 4px -6px 8px;
    padding: 0 6px 4px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--tint, var(--accent)) 5%, transparent);
  }
  .host-head {
    justify-content: center;
    gap: 6px;
    margin: 0 -6px 2px;
    border-radius: 8px 8px 0 0;
    background: color-mix(in srgb, var(--tint, var(--accent)) 13%, transparent);
    color: var(--fg);
    font-weight: 600;
  }
  .host-block.closed {
    padding-bottom: 0;
  }
  .host-block.closed .host-head {
    margin-bottom: 0;
    border-radius: 8px;
  }
  .host-head:hover {
    background: color-mix(in srgb, var(--tint, var(--accent)) 18%, transparent);
  }
  /* A folder given a colour (right-click): its whole block on a wash of it. Inside a host's block
     it stays a little inside the host's edge, so the host's colour frames it. */
  .group.tinted {
    margin: 3px -6px 4px;
    padding: 0 6px 2px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--tint) 10%, transparent);
  }
  .group.wt.tinted {
    margin-left: 8px;
  }
  .host-block .group.tinted {
    margin: 3px -3px 4px;
    padding: 0 3px 2px;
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
  .host-block .empty {
    padding-left: 10px;
  }
  /* Custom order: headings drag (sortDrag); a line shows where the one dragged will land. */
  .list.custom [data-sort] {
    user-select: none;
  }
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
  .g-name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .g-tag {
    color: var(--fg-3);
    font-size: 11px;
    font-weight: 400;
  }
  .count {
    font-size: 11px;
    padding: 0 6px;
    border-radius: 8px;
    font-weight: 600;
  }
  .count.working {
    background: #4cc47a26;
    color: var(--working);
  }
  .count.blocked {
    background: #f2a33a26;
    color: var(--blocked);
  }
  .add {
    visibility: hidden;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--fg-2);
  }
  .g-row:hover .add {
    visibility: visible;
  }
  .add:hover {
    background: var(--sel);
    color: var(--fg);
  }
  /* The tree: each node hangs off its parent's line on a rounded elbow (the last one ends
     the line there). The line runs under the middle of the parent's badge. */
  .tree {
    margin-left: 16px;
  }
  .node .tree {
    margin-left: 10px;
  }
  .node {
    position: relative;
    padding-left: 13px;
  }
  .node::before,
  .node::after {
    content: "";
    position: absolute;
    left: 0;
    border-color: color-mix(in srgb, var(--fg-3) 70%, transparent);
    border-style: solid;
    border-width: 0;
  }
  .node::before {
    top: 0;
    bottom: 0;
    border-left-width: 1px;
  }
  .node:last-child::before {
    display: none;
  }
  /* From the top to the middle of the node's first row, then right. */
  .node::after {
    top: 0;
    width: 9px;
    height: calc(var(--row-y) + 0.68em);
    border-left-width: 1px;
    border-bottom-width: 1px;
    border-bottom-left-radius: 6px;
  }
  .row {
    padding: var(--row-y) 8px;
    color: var(--fg-2);
  }
  .row.active {
    background: var(--sel);
    color: var(--fg);
  }
  /* A split tab: a stack of cards, the pane last active on top and the others peeking out
     under it, smaller. */
  .node.stacked > .row {
    position: relative;
    z-index: 1;
    background: var(--raised);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.35);
  }
  .node.stacked > .row.active {
    background: var(--sel);
  }
  .behind {
    margin: -4px 0 3px 7px;
    padding: 6px 0 2px;
    border-radius: 0 0 var(--r-sm) var(--r-sm);
    background: color-mix(in srgb, var(--raised) 55%, transparent);
  }
  .row.back {
    gap: 6px;
    padding: 1px 8px;
    font-size: 12px;
    color: var(--fg-3);
  }
  .row.back.active,
  .row.back:hover {
    color: var(--fg);
  }
  .row.agent {
    gap: 6px;
    font-size: 12px;
    color: var(--fg-3);
  }
  .row.agent.active,
  .row.agent:hover {
    color: var(--fg);
  }
  .r-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .r-meta {
    color: var(--fg-3);
    font-size: 11px;
    flex: none;
  }
  .empty {
    padding: var(--row-y) 8px;
    color: var(--fg-3);
  }
  .more {
    border: 0;
    background: none;
    color: var(--accent);
    padding: 3px 8px 3px 37px;
    font-size: 12px;
  }

  /* Window bar: the sidebar toggle, the files panel, (Windows) the window buttons; empty space
     drags the window. */
  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  .topbar {
    height: 40px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 6px;
  }
  .topbar > :last-child:not(.winbtns) {
    margin-right: 8px;
  }
  .topbar .grow {
    align-self: stretch;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    width: min(340px, 40%);
    padding: 4px 6px 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--r-sm);
    background: var(--panel);
    color: var(--fg-3);
    font-size: 12.5px;
  }
  .search:hover {
    border-color: var(--line-2);
    color: var(--fg-2);
  }
  .search .lbl {
    flex: 1;
    text-align: left;
  }
  .search kbd {
    font-size: 11px;
  }
  .winbtns {
    display: flex;
    align-self: stretch;
    margin-left: 4px;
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

  /* Cards: the conversation and the files */
  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
    padding-right: 8px;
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
    outline: 1px dashed var(--line-2);
    outline-offset: -1px;
  }
  aside.take-out .list {
    outline: 2px dashed var(--accent);
    outline-offset: -4px;
    border-radius: 8px;
  }
  .drop-zone {
    position: fixed;
    z-index: 50;
    pointer-events: none;
    box-sizing: border-box;
    border: 2px solid var(--accent);
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    transition: left 0.08s, top 0.08s, width 0.08s, height 0.08s;
  }
  /* The row being dragged, as a row lifted off the list. */
  .carried {
    position: fixed;
    z-index: 51;
    pointer-events: none;
    box-sizing: border-box;
    padding: var(--row-y) 8px;
    border-radius: var(--r-sm);
    background: var(--raised);
    border: 1px solid var(--line-2);
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    box-shadow: 0 8px 22px rgb(0 0 0 / 0.45);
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
  .pool {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
  }
  .gap { flex: none; width: 8px; }
  .side-panel { flex: none; display: flex; min-width: 0; }
  .side-panel > section { position: relative; min-width: 0; border-right: 1px solid var(--line); }
  .rail { flex: none; display: flex; flex-direction: column; align-items: center; gap: 6px; box-sizing: border-box; width: 45px; padding: 7px 0; }
  .r { position: relative; flex: none; display: grid; place-items: center; width: 34px; height: 34px; padding: 0; border: 0; border-radius: var(--r-sm); background: none; color: var(--fg-3); }
  .r:hover { background: var(--hover); color: var(--fg); }
  .r.on { background: var(--accent-bg); color: var(--accent); }
  .r:disabled { background: none; color: var(--fg-3); opacity: 0.35; }
  .r i { position: absolute; top: -2px; right: -3px; box-sizing: border-box; min-width: 15px; padding: 0 4px; border-radius: 8px; background: var(--line-2); color: var(--fg);
    font-size: 10px; font-style: normal; font-weight: 600; line-height: 15px; text-align: center; }
  .r i.hot { background: #f2a33a; color: #1a1204; }
  .r-sep { flex: none; width: 20px; border-top: 1px solid var(--line-2); margin: 3px 0; }
  .r-letter { font-size: 14px; font-weight: 600; }

  .foot-gap {
    height: 8px;
    flex: none;
  }
  .solo .panes,
  .solo footer {
    padding-left: 8px;
  }
  /* Status bar */
  footer {
    height: 30px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px 0 0;
    color: var(--fg-2);
    font-size: 12px;
  }
  .st-item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: inherit;
    white-space: nowrap;
  }
  button.st-item:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .st-item.dim {
    color: var(--fg-3);
  }
  .st-item.update {
    color: var(--accent);
  }
  .st-n {
    color: var(--fg-3);
  }
  .peek {
    position: fixed;
    z-index: 40;
    width: 300px;
    max-height: 60vh;
    overflow-y: auto;
    padding: 4px;
    background: var(--panel);
    border: 1px solid var(--line-2);
    border-radius: var(--radius);
    box-shadow: 0 12px 32px #0009;
    font-size: 12.5px;
  }
  .pk-head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 6px 8px 4px;
    font-weight: 600;
  }
  .pk-use {
    padding: 2px 8px 6px;
    font-variant-numeric: tabular-nums;
  }
  .pk-use > div {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 0;
  }
  .pk-use i {
    width: 12px;
    height: 2px;
    border-radius: 1px;
  }
  .pk-use b {
    font-weight: 600;
  }
  .pk-cpu {
    width: 44px;
    text-align: right;
    color: var(--fg-2);
  }
  .pk-all {
    margin-top: 4px;
    padding-top: 6px !important;
    border-top: 1px solid var(--line);
    color: var(--fg-2);
  }
  .pk-sub {
    color: var(--fg-3);
    font-weight: 400;
    font-size: 12px;
  }
  .toast {
    position: absolute;
    bottom: 40px;
    right: 16px;
    max-width: 60%;
    z-index: 11;
    padding: 9px 14px;
    border: 1px solid #f06b6b40;
    border-radius: var(--r-sm);
    background: #2a1717;
    color: #ffb8b8;
    text-align: left;
    box-shadow: 0 8px 24px #0008;
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }
  .toast :global(svg) {
    flex: none;
    margin-top: 3px;
    opacity: 0.7;
  }
</style>
