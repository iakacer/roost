<script lang="ts">
  // A mod's panel in the right-hand column (one per panel: +page.svelte keys it): its own page in a sandboxed frame (no access to Roost,
  // the network or other mods; mods.rs `serve`). It talks to Roost by messages only, the API in
  // docs/mods.md: Roost tells it the colours, the open conversation and (with "conversations")
  // what happens; it may ask for its own storage, the clipboard, its own commands and (with
  // "conversations") the list of conversations.
  import { onMount } from "svelte";
  import { mods, type Mod, type ModPanel } from "./mods.svelte";
  import { store } from "./store.svelte";
  import { prefs } from "./prefs.svelte";
  import { onEvent } from "./events";
  import { t, lang } from "./i18n.svelte";

  let { mod, panel }: { mod: Mod; panel: ModPanel } = $props();
  let frame = $state<HTMLIFrameElement>();
  const may = (p: string) => mod.permissions.includes(p);

  const VARS = ["--bg", "--panel", "--raised", "--line", "--line-2", "--fg", "--fg-2", "--fg-3", "--accent", "--radius", "--r-sm", "--mono"];
  function vars() {
    const cs = getComputedStyle(document.documentElement);
    return { ...Object.fromEntries(VARS.map((v) => [v, cs.getPropertyValue(v).trim()])), "--font": getComputedStyle(document.body).fontFamily };
  }
  function context() {
    const o = store.open;
    return o && !o.shell && !o.host ? { id: o.key, title: o.title, cwd: o.cwd } : o ? { id: "", title: o.title, cwd: o.cwd } : null;
  }
  // Plain copies: state proxies can't cross to the frame.
  const post = (msg: object) => frame?.contentWindow?.postMessage(JSON.parse(JSON.stringify({ roost: 1, ...msg })), "*");
  const hello = () => post({ type: "init", api: 1, mod: mod.id, panel: panel.id, lang: lang(), permissions: mod.permissions, vars: vars(), context: context() });

  // Colours and the open conversation follow the page.
  $effect(() => {
    void [prefs.colors, prefs.p.accent, prefs.p.radius];
    queueMicrotask(() => post({ type: "theme", vars: vars() }));
  });
  $effect(() => {
    const c = context();
    post({ type: "context", context: c });
  });

  /** Its storage: a JSON object in localStorage, at most 1 MB. */
  const key = () => `modData:${mod.id}`;
  const data = (): Record<string, unknown> => JSON.parse(localStorage.getItem(key()) ?? "{}");

  function conversations() {
    return store.workspaces.flatMap((w) =>
      w.sessions.map((s) => ({ id: s.id, title: s.title, cwd: w.path, workspace: w.name, status: store.statusOf(s.id), modified: s.modified })),
    );
  }

  async function answer(method: string, p: any): Promise<unknown> {
    switch (method) {
      case "storage.get":
        return data()[String(p?.key)] ?? null;
      case "storage.keys":
        return Object.keys(data());
      case "storage.set": {
        const d = data();
        if (p?.value === null || p?.value === undefined) delete d[String(p?.key)];
        else d[String(p?.key)] = p.value;
        const json = JSON.stringify(d);
        if (json.length > 1_000_000) throw "storage is full (1 MB)";
        localStorage.setItem(key(), json);
        return null;
      }
      case "copy":
        await navigator.clipboard.writeText(String(p?.text ?? ""));
        return null;
      case "run": {
        if (!mod.commands.some((c) => c.id === p?.command)) throw `no command "${p?.command}" in mod.json`;
        const c = context();
        await mods.run(mod.id, p.command, c ? { id: c.id, title: c.title, cwd: c.cwd } : {});
        return null;
      }
      case "conversations":
        if (!may("conversations")) throw 'needs the "conversations" permission';
        return conversations();
      case "open": {
        if (!may("conversations")) throw 'needs the "conversations" permission';
        const c = conversations().find((x) => x.id === p?.id);
        if (!c) throw "no such conversation";
        store.show(c.id, c.cwd, c.title);
        return null;
      }
      default:
        throw `unknown method "${method}"`;
    }
  }

  onMount(() => {
    const onMessage = (e: MessageEvent) => {
      if (e.source !== frame?.contentWindow || e.data?.roost !== 1 || e.data.type !== "request") return;
      const { id, method, params } = e.data;
      answer(String(method), params).then(
        (result) => post({ type: "reply", id, result }),
        (error) => post({ type: "reply", id, error: String(error) }),
      );
    };
    addEventListener("message", onMessage);
    const off = may("conversations") ? onEvent((ev) => post({ type: "event", event: ev })) : () => {};
    return () => (removeEventListener("message", onMessage), off());
  });
</script>

<div class="panel">
  <div class="head">
    {#each [["files", "Files"], ["git", "Git"]] as [v, name]}
      <button class="vtab" onclick={() => (localStorage.setItem("panelView", v), mods.show(""))}>{t(name)}</button>
    {/each}
    {#each mods.panels as p (p.key)}
      <button class="vtab" class:on={p.key === mods.shown} title={p.mod.name} onclick={() => mods.show(p.key)}>{p.panel.title}</button>
    {/each}
  </div>
  <iframe bind:this={frame} title={panel.title} src={mods.url(mod.id, panel.entry)} sandbox="allow-scripts" onload={hello}></iframe>
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .head { display: flex; align-items: center; gap: 2px; height: 38px; flex: none; padding: 0 12px; border-bottom: 1px solid var(--line); }
  .vtab { display: flex; align-items: center; gap: 6px; padding: 4px 10px; border: 0; border-radius: var(--r-sm); background: none; color: var(--fg-2); font-weight: 600; }
  .vtab:hover { background: var(--hover); color: var(--fg); }
  .vtab.on { background: var(--raised); color: var(--fg); }
  iframe {
    flex: 1;
    min-height: 0;
    width: 100%;
    border: 0;
    background: var(--panel);
  }
</style>
