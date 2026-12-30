<script lang="ts">
  import { onMount } from "svelte";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import { WebglAddon } from "@xterm/addon-webgl";
  import { Unicode11Addon } from "@xterm/addon-unicode11";
  import { WebLinksAddon } from "@xterm/addon-web-links";
  import "@xterm/xterm/css/xterm.css";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { openFile, termStart, termWrite, termResize, rexAttach, rexDetach, rexWrite, rexResize, pasteImage } from "./api";
  import { store, isShell, type Run } from "./store.svelte";
  import { prefs } from "./prefs.svelte";
  import { filePath, isFile, pathLinks } from "./paths";
  import { dragging } from "./drag";
  import { t } from "./i18n.svelte";

  /** xterm draws on a canvas, so it takes colours as values, not CSS variables. */
  const colors = () => ({ background: prefs.colors.panel, foreground: prefs.colors.fg, cursor: prefs.colors.fg, selectionBackground: prefs.p.accent + "55" });

  /** target: the stage of the pane showing it (none: kept out of sight, still running).
   *  active: that pane has the focus, so the keyboard goes here. */
  let { run, target, active }: { run: Run; target?: HTMLElement; active: boolean } = $props();
  let visible = $derived(Boolean(target));
  let el: HTMLDivElement;
  let root: HTMLDivElement;

  // Shown in a pane by moving its element there, so it never restarts or loses its screen when
  // it changes pane or goes out of sight. (Before onMount: xterm opens where it will be seen.)
  let home: HTMLElement | null = null;
  $effect(() => {
    const t = target;
    home ??= root.parentElement;
    const to = t ?? home;
    if (to && root.parentElement !== to) to.appendChild(root);
  });
  let term: Terminal;
  let fit: FitAddon;
  let copied = $state(false);
  let dropping = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout>;

  // The question the part on screen answers: Claude prints each of the person's messages as a
  // line starting with "❯ ". Shown in one line over the top while it is scrolled out of view.
  const PROMPT = /^[❯>] (\S.*)$/;
  let pin = $state<{ text: string; line: number } | null>(null);
  let pinQueued = false;
  function updatePin() {
    if (pinQueued) return;
    pinQueued = true;
    requestAnimationFrame(() => {
      pinQueued = false;
      if (!term) return;
      const b = term.buffer.active;
      for (let i = b.viewportY - 1; i >= Math.max(0, b.viewportY - 5000); i--) {
        const m = PROMPT.exec(b.getLine(i)?.translateToString(true) ?? "");
        if (m) return void (pin = { text: m[1].trim(), line: i });
      }
      pin = null;
    });
  }

  /** Addresses printed in a terminal open in the browser (the app window can't open others). */
  const openLink = (uri: string) => openUrl(uri).catch((e) => (store.error = String(e)));
  /** A file opens in its app; with Ctrl it is shown in its folder. */
  function openPath(e: MouseEvent, path: string | null) {
    if (run.server || !path) return void (store.error = t("This file is on another computer"));
    openFile(path, e.ctrlKey || e.metaKey).catch((err) => (store.error = t("Couldn't open: {e}", { e: String(err) })));
  }
  const fileHint = () => (el.title = t("Click to open, Ctrl+click to show in its folder"));
  const noHint = () => (el.title = "");

  // Claude shows "Update installed · Restart to update" at the bottom once a new version is in:
  // looked for in the last lines at most every 2 s, to light the bar's restart button.
  let lookedAt = 0;
  function lookForUpdate() {
    if (run.update || isShell(run.key) || run.server || Date.now() - lookedAt < 2000) return;
    lookedAt = Date.now();
    const b = term.buffer.active;
    for (let i = b.baseY + term.rows - 1; i >= Math.max(0, b.baseY + term.rows - 4); i--) {
      if (/restart to (update|apply)/i.test(b.getLine(i)?.translateToString(true) ?? "")) return void (run.update = true);
    }
  }

  /** Copy the selection, and say so in the corner. */
  function copy() {
    const text = term.getSelection();
    if (text) toClipboard(text);
  }
  /** Put text on the clipboard; "Copied" in the corner (`say`), or the reason it failed. */
  function toClipboard(text: string, say = true) {
    navigator.clipboard.writeText(text).then(
      () => {
        if (!say) return;
        copied = true;
        clearTimeout(copiedTimer);
        copiedTimer = setTimeout(() => (copied = false), 1200);
      },
      (e) => (store.error = t("Couldn't copy: {e}", { e: String(e) })),
    );
  }
  /** Files dropped or an image pasted: their paths typed in, as Windows Terminal does (Claude
   *  Code takes an image by its path). Only here: a terminal on another computer can't open them. */
  function givePaths(paths: string[]) {
    if (!paths.length) return;
    if (run.server) return void (store.error = t("Files go only to terminals on this computer"));
    term.paste(paths.map((p) => (/\s/.test(p) ? `"${p}"` : p)).join(" ") + " ");
    term.focus();
  }
  /** An image on the clipboard without text: saved to a temp file, its path typed in. */
  function onPaste(e: ClipboardEvent) {
    const d = e.clipboardData;
    const img = d && !d.getData("text/plain") ? [...d.files].find((f) => f.type.startsWith("image/")) : undefined;
    if (!img) return; // text: xterm pastes it
    e.preventDefault();
    e.stopPropagation();
    if (run.server) return void (store.error = t("Files go only to terminals on this computer"));
    const r = new FileReader();
    r.onload = () => pasteImage(String(r.result)).then((p) => givePaths([p]), (err) => (store.error = t("Couldn't attach: {e}", { e: String(err) })));
    r.readAsDataURL(img);
  }
  // Files dropped from Explorer come with their paths (the webview's own drop, not the page's).
  $effect(() => {
    const inside = (p: { x: number; y: number }) => {
      const r = root?.getBoundingClientRect(), x = p.x / devicePixelRatio, y = p.y / devicePixelRatio;
      return Boolean(visible && r?.width && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom);
    };
    const off = getCurrentWebview().onDragDropEvent(({ payload: d }) => {
      if (d.type === "over") dropping = inside(d.position);
      else if (d.type === "drop") {
        if (inside(d.position)) givePaths(d.paths);
        dropping = false;
      } else if (d.type === "leave") dropping = false;
    });
    return () => void off.then((f) => f());
  });
  /** OSC 52: the program asks the terminal to copy. Claude Code selects with the mouse itself and
   *  copies this way, and says so itself: no "Copied" here. Writing only: a request to read the
   *  clipboard ("?") gets nothing. */
  function osc52(data: string) {
    const b64 = data.slice(data.indexOf(";") + 1);
    if (!b64 || b64 === "?" || b64.length > 4_000_000) return true;
    try {
      toClipboard(new TextDecoder().decode(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0))), false);
    } catch {
      /* not base64: ignore */
    }
    return true;
  }

  // A terminal in Rex is shown over Rex's connection; Roost's own one runs here.
  const send = (d: string) => (store.typed(run.key, d), run.rex ? rexWrite(run.key, d) : termWrite(run.key, d));
  // Claude Code on Windows has no /restart (or /update): Roost does it instead (store.restart). The
  // line typed so far is followed while it is plain text; arrows, Tab or a paste lose track of it.
  // The terminal's own answers to the program (cursor position, its type, focus) come this way
  // too and are not typing.
  const ownRestart = $derived(navigator.userAgent.includes("Windows") && !isShell(run.key) && !run.server);
  const ANSWERS = /\x1b\[[?>=]?[\d;]*[cRIO]|\x1b\[\?[\d;]*\$y|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1bP[\s\S]*?\x1b\\/g;
  let line: string | null = "";
  function write(d: string) {
    const keys = ownRestart ? d.replace(ANSWERS, "") : "";
    if (keys === "\r" && /^\/(restart|update)$/.test(line?.trim() ?? "")) return void ((line = ""), store.restart(run.key, true));
    if (keys.includes("\r") || keys === "\x03") line = "";
    else if (keys === "\x7f" || keys === "\b") line = line === null ? null : line.slice(0, -1);
    else if (keys) line = line !== null && /^[^\x00-\x1f\x7f]+$/.test(keys) ? line + keys : null;
    send(d);
  }
  const resize = () => (run.rex ? rexResize(run.key, term.cols, term.rows) : termResize(run.key, term.cols, term.rows));

  const refit = () => {
    if (!visible || !el?.offsetWidth || dragging()) return;
    fit.fit();
    resize();
  };

  function attach() {
    const ids = run.rex!;
    rexAttach(run.key, run.server ?? null, ids.session_id, ids.block_id, term.cols, term.rows, (b) => term.write(b))
      .then(() => {
        refit(); // a size taken before the link was up went nowhere
        if (!run.wake) return;
        run.wake = false;
        rexWrite(run.key, "\r"); // its tab is asleep: Enter resumes it
      })
      .catch((e) => {
        if (isShell(run.key)) return store.dropShell(run.key); // its Rex tab is gone
        store.error = `Rex: ${e}`;
        delete store.runs[run.key];
      });
  }

  onMount(() => {
    term = new Terminal({
      fontFamily: prefs.termFamily,
      fontSize: prefs.p.termSize,
      lineHeight: 1.1,
      cursorBlink: true,
      scrollback: 10000,
      allowProposedApi: true,
      theme: colors(),
      // Links (OSC 8) open in the browser; xterm's own handler asks with a dialog, then fails.
      // Claude Code links the files it shows (file:///..., or a path from the conversation's folder).
      linkHandler: {
        allowNonHttpProtocols: true,
        activate: (e, uri) => (isFile(uri) ? openPath(e, filePath(uri, run.cwd)) : openLink(uri)),
        hover: (_e, uri) => void (isFile(uri) && fileHint()),
        leave: noHint,
      },
    });
    fit = new FitAddon();
    term.loadAddon(fit);
    term.loadAddon(new Unicode11Addon());
    term.parser.registerOscHandler(52, osc52);
    term.unicode.activeVersion = "11"; // Chinese and emoji take two columns
    term.loadAddon(new WebLinksAddon((_e, uri) => openLink(uri)));
    if (!run.server) term.registerLinkProvider(pathLinks(term, { activate: openPath, hover: fileHint, leave: noHint }));
    term.open(el);
    // Claude Code takes mouse events and opens a Ctrl+clicked link by itself: keep that click from
    // it, or the link opens twice. xterm's links listen on the screen, its mouse reports outside it.
    const screen = el.querySelector<HTMLElement>(".xterm-screen")!;
    screen.addEventListener("mousedown", (e) => {
      if (!(e.ctrlKey || e.metaKey) || !screen.classList.contains("xterm-cursor-pointer")) return;
      e.stopPropagation();
      e.preventDefault();
      term.focus();
    });
    try {
      term.loadAddon(new WebglAddon());
    } catch {
      /* falls back to the DOM renderer */
    }
    // Ctrl+C copies when text is selected (else it goes to the program); Ctrl+V pastes.
    term.attachCustomKeyEventHandler((e) => {
      // Ctrl+Shift+K: Roost's search (+page.svelte). Ctrl+K stays with the program (Claude Code uses it).
      if (e.type === "keydown" && e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        dispatchEvent(new Event("roostpalette"));
        return false;
      }
      // Shift+Enter: a new line in Claude Code's input. It takes Esc then Enter for that (as
      // Alt+Enter), which is what VS Code's terminal sends after Claude Code's /terminal-setup.
      // A plain shell keeps Shift+Enter as Enter.
      if (e.key === "Enter" && e.shiftKey && !e.ctrlKey && !e.altKey && !isShell(run.key)) {
        if (e.type === "keydown") write("\x1b\r");
        return false;
      }
      if (e.type !== "keydown" || !e.ctrlKey || e.shiftKey || e.altKey) return true;
      if (e.key === "c" && term.hasSelection()) {
        copy();
        term.clearSelection();
        return false;
      }
      return e.key !== "v"; // let the browser fire its paste event, which xterm handles
    });
    // Not in the hidden pool: it is 0 wide there and would make the terminal 2 columns wide.
    if (visible) fit.fit();
    term.onData(write);
    let unlisten: (() => void) | undefined;
    if (run.rex) {
      attach();
      // The connection to Rex dropped (its server restarted, say): show the terminal again.
      listen<{ key: string }>("rex-lost", ({ payload }) => {
        if (payload.key !== run.key) return;
        term.reset();
        setTimeout(attach, 1000);
      }).then((u) => (unlisten = u));
    } else {
      termStart(run.key, run.cwd, run.argv, term.cols, term.rows, (b) => term.write(b)).then(refit, (e) => {
        store.error = t("Couldn't start: {e}", { e: String(e) });
        delete store.runs[run.key];
      });
    }
    // Selecting copies, like Windows Terminal (after the drag or double-click is done).
    const onUp = () => setTimeout(() => term.hasSelection() && copy());
    el.addEventListener("mouseup", onUp);
    el.addEventListener("paste", onPaste, true); // before xterm's own, on its textarea inside
    // A Rex app that is used (the Mac's) takes the block and sizes it for itself, and this view
    // then shows Claude drawn for that size. Back here (Roost in front again, or a click in the
    // terminal): take it back at this size, and Claude draws it again.
    const retake = () => run.rex && refit();
    window.addEventListener("focus", retake);
    el.addEventListener("pointerdown", retake);
    term.onScroll(updatePin);
    term.onWriteParsed(updatePin);
    term.onWriteParsed(lookForUpdate);
    el.addEventListener("wheel", updatePin, { passive: true });
    // At most once a frame (a window being resized fires many times), and again once a
    // splitter drag ends.
    let frame = 0;
    const ro = new ResizeObserver(() => (frame ||= requestAnimationFrame(() => ((frame = 0), refit()))));
    window.addEventListener("roost-relayout", refit);
    ro.observe(el);
    return () => {
      unlisten?.();
      if (run.rex) rexDetach(run.key); // it keeps running in Rex
      ro.disconnect();
      cancelAnimationFrame(frame);
      window.removeEventListener("roost-relayout", refit);
      el.removeEventListener("mouseup", onUp);
      el.removeEventListener("paste", onPaste, true);
      window.removeEventListener("focus", retake);
      el.removeEventListener("pointerdown", retake);
      el.removeEventListener("wheel", updatePin);
      clearTimeout(copiedTimer);
      term.dispose();
      root.remove(); // moved into a pane: Svelte takes away only the place it came from
    };
  });

  // Settings > Appearance: font and colours change in place.
  $effect(() => {
    const [family, size, theme] = [prefs.termFamily, prefs.p.termSize, colors()];
    if (!term) return;
    term.options.fontFamily = family;
    term.options.fontSize = size;
    term.options.theme = theme;
    refit();
  });

  $effect(() => {
    const focus = active;
    if (visible && term) {
      requestAnimationFrame(() => {
        refit();
        if (focus) term.focus();
      });
    }
  });
</script>

<div class="tw" class:dropping bind:this={root}>
  <div class="term" bind:this={el}></div>
  {#if visible && pin}
    <button class="pinbar" title={pin.text} onclick={() => pin && term.scrollToLine(Math.max(0, pin.line - 1))}>{pin.text}</button>
  {/if}
  {#if visible && copied}<div class="copied">{t("Copied")}</div>{/if}
</div>

<style>
  .tw {
    position: absolute;
    inset: 0;
  }
  .term {
    position: absolute;
    inset: 8px 4px 4px 12px;
  }
  .tw.dropping::after {
    content: "";
    position: absolute;
    inset: 4px;
    z-index: 3;
    border: 2px dashed var(--accent);
    border-radius: var(--r-sm);
    pointer-events: none;
  }
  .copied {
    position: absolute;
    right: 18px;
    bottom: 14px;
    z-index: 3;
    padding: 4px 12px;
    border-radius: var(--r-sm);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    pointer-events: none;
  }
</style>
