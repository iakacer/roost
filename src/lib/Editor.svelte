<script lang="ts">
  import { onMount } from "svelte";
  import { basicSetup } from "codemirror";
  import { EditorView, keymap } from "@codemirror/view";
  import { EditorState, Compartment } from "@codemirror/state";
  import { indentWithTab } from "@codemirror/commands";
  import { LanguageDescription, syntaxHighlighting } from "@codemirror/language";
  import { languages } from "@codemirror/language-data";
  import { unifiedMergeView, getChunks } from "@codemirror/merge";
  import { classHighlighter } from "@lezer/highlight";
  import type { Files, Tab } from "./files.svelte";
  import { t as tr } from "./i18n.svelte";

  let { files, tab }: { files: Files; tab: Tab } = $props();
  let el: HTMLDivElement;
  let view: EditorView;
  let shown: Tab | null = null; // the tab whose state is in the view

  const lang = new Compartment();
  const diff = new Compartment();

  // Roost's own colours; the code's are the tok-* classes of app.css, as in chat and diffs.
  const button = { height: "24px", padding: "0 8px", border: "0", borderRadius: "var(--r-in)", background: "var(--line-2)", color: "var(--fg)", fontFamily: "var(--font)", fontSize: "12px", cursor: "pointer" };
  const theme = EditorView.theme(
    {
      "&": { height: "100%", fontSize: "13px", backgroundColor: "var(--panel)", color: "var(--fg)", userSelect: "text" },
      "&.cm-focused": { outline: "none" },
      ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "20px" },
      ".cm-content": { caretColor: "var(--fg)" },
      ".cm-cursor": { borderLeftColor: "var(--fg)" },
      "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": { backgroundColor: "#ffffff2e" },
      ".cm-gutters": { backgroundColor: "var(--panel)", border: "none", color: "var(--fg-3)" },
      ".cm-activeLine": { backgroundColor: "var(--hover)" },
      ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--fg)" },
      ".cm-foldPlaceholder": { padding: "0 4px", border: "0", background: "var(--raised)", color: "var(--fg-3)" },
      "&.cm-focused .cm-matchingBracket, .cm-selectionMatch, .cm-searchMatch": { backgroundColor: "#ffffff24" },
      ".cm-searchMatch-selected": { backgroundColor: "#ffffff4d" },
      ".cm-panels": { backgroundColor: "var(--raised)", color: "var(--fg-2)", border: "0" },
      ".cm-panels.cm-panels-bottom": { borderTop: "0" },
      // Find and replace: a row each (one in a wide panel), then how to match.
      ".cm-panel.cm-search": { display: "flex", flexWrap: "wrap", alignItems: "center", gap: "8px", padding: "8px 36px 8px 8px", fontFamily: "var(--font)" },
      ".cm-panel.cm-search .cm-textfield": { flex: "1 1 200px", margin: "0" },
      ".cm-panel.cm-search .cm-button": { margin: "0" },
      ".cm-panel.cm-search label": { order: "1", display: "flex", alignItems: "center", gap: "6px", marginRight: "8px", fontSize: "12px" },
      ".cm-panel.cm-search input[type=checkbox]": { margin: "0", accentColor: "var(--accent)" },
      ".cm-panel.cm-search [name=close]": { top: "8px", right: "8px", width: "24px", height: "24px", color: "var(--fg-3)", fontSize: "16px", cursor: "pointer" },
      ".cm-textfield": { height: "24px", boxSizing: "border-box", padding: "0 8px", border: "0", borderRadius: "var(--r-in)", background: "var(--bg)", color: "var(--fg)", fontSize: "12px" },
      ".cm-button": { ...button, backgroundImage: "none" },
      ".cm-tooltip": { border: "1px solid var(--line-2)", borderRadius: "var(--r-sm)", background: "var(--raised)", color: "var(--fg)" },
      ".cm-tooltip-autocomplete ul li[aria-selected]": { background: "var(--sel)", color: "var(--fg)" },
      // The diff. As exact as @codemirror/merge's own rules, or those win.
      "&.cm-merge-b .cm-changedLine": { backgroundColor: "var(--add-bg)" },
      "&.cm-merge-b .cm-deletedChunk": { backgroundColor: "var(--error-bg)" },
      "&.cm-merge-b .cm-changedText": { background: "color-mix(in srgb, var(--working) 25%, transparent)" },
      "&.cm-merge-b .cm-deletedChunk .cm-deletedText": { background: "color-mix(in srgb, var(--error) 30%, transparent)" },
      "&.cm-merge-b .cm-deletedChunk button": { ...button, height: "20px", margin: "0 0 0 4px" },
      ".cm-collapsedLines": { background: "var(--raised)", color: "var(--fg-3)" },
    },
    { dark: true },
  );

  const diffOf = (t: Tab) =>
    t.diff && typeof t.head === "string" ? unifiedMergeView({ original: t.head, gutter: false, syntaxHighlightDeletions: true }) : [];

  function create(t: Tab) {
    const st = EditorState.create({
      doc: t.saved,
      extensions: [
        basicSetup,
        keymap.of([{ key: "Mod-s", preventDefault: true, run: (v) => (files.save(t, v.state.doc.toString()), true) }, indentWithTab]),
        syntaxHighlighting(classHighlighter),
        theme,
        EditorState.phrases.of({
          Accept: tr("Keep"), Reject: tr("Revert"), "Revert this chunk": tr("Revert this chunk"), "$ unchanged lines": tr("$ unchanged lines"),
          Find: tr("Find"), next: tr("Next"), previous: tr("Previous"), all: tr("All"), "match case": tr("Match case"), regexp: tr("Regular expression"), "by word": tr("Whole word"),
          Replace: tr("Replace with"), replace: tr("Replace"), "replace all": tr("Replace all"), close: tr("Close"),
        }),
        lang.of([]),
        diff.of(diffOf(t)),
        EditorView.updateListener.of((u) => {
          if (!u.docChanged) return;
          const d = u.state.doc;
          t.dirty = d.length !== t.saved.length || d.toString() !== t.saved;
          if (!t.dirty) t.closing = false;
        }),
      ],
    });
    LanguageDescription.matchFilename(languages, t.name)
      ?.load()
      .then((support) => {
        const effects = [lang.reconfigure(support), diff.reconfigure(diffOf(t))]; // the diff again: its removed lines in colour too
        if (shown === t) view.dispatch({ effects });
        else {
          const s = files.states.get(t.path);
          if (s) files.states.set(t.path, s.update({ effects }).state);
        }
      })
      .catch(() => {});
    return st;
  }

  const stateFor = (t: Tab) => files.states.get(t.path) ?? create(t);

  onMount(() => {
    view = new EditorView({ parent: el, state: stateFor(tab) });
    shown = tab;
    files.liveText = () => view.state.doc.toString();
    return () => {
      files.liveText = null;
      if (shown && files.tabs.includes(shown)) files.states.set(shown.path, view.state);
      view.destroy();
    };
  });

  // Another tab: keep this one's state (with its undo history) and show the other.
  $effect(() => {
    const t = tab;
    if (!view || t === shown) return;
    if (shown && files.tabs.includes(shown)) files.states.set(shown.path, view.state);
    view.setState(stateFor(t));
    shown = t;
    view.focus();
  });

  // The file was read again from disk: show the new text (still undoable). Only the part that
  // changed is replaced, so the cursor and the scroll stay where they were.
  $effect(() => {
    const t = tab, saved = t.saved, dirty = t.dirty;
    if (!view || shown !== t || dirty) return;
    const old = view.state.doc.toString();
    if (old === saved) return;
    let from = 0;
    while (from < old.length && from < saved.length && old[from] === saved[from]) from++;
    let a = old.length, b = saved.length;
    while (a > from && b > from && old[a - 1] === saved[b - 1]) (a--, b--);
    view.dispatch({ changes: { from, to: a, insert: saved.slice(from, b) } });
  });

  // Diff on or off, or the last committed text changed. Turned on at the top of the file:
  // go to the first change.
  $effect(() => {
    const t = tab, ext = diffOf(t);
    if (!view || shown !== t) return;
    view.dispatch({ effects: diff.reconfigure(ext) });
    const first = t.diff && view.state.selection.main.head === 0 ? getChunks(view.state)?.chunks[0] : undefined;
    if (first) view.dispatch({ selection: { anchor: first.fromB }, effects: EditorView.scrollIntoView(first.fromB, { y: "center" }) });
  });
</script>

<div class="ed" bind:this={el}></div>

<style>
  .ed { position: absolute; inset: 0; }
</style>
