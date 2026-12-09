<script lang="ts">
  import { onMount } from "svelte";
  import { basicSetup } from "codemirror";
  import { EditorView, keymap } from "@codemirror/view";
  import { EditorState, Compartment } from "@codemirror/state";
  import { indentWithTab } from "@codemirror/commands";
  import { LanguageDescription } from "@codemirror/language";
  import { languages } from "@codemirror/language-data";
  import { unifiedMergeView, getChunks } from "@codemirror/merge";
  import { oneDark } from "@codemirror/theme-one-dark";
  import type { Files, Tab } from "./files.svelte";
  import { t as tr } from "./i18n.svelte";

  let { files, tab }: { files: Files; tab: Tab } = $props();
  let el: HTMLDivElement;
  let view: EditorView;
  let shown: Tab | null = null; // the tab whose state is in the view

  const lang = new Compartment();
  const diff = new Compartment();

  const theme = EditorView.theme(
    {
      "&": { height: "100%", fontSize: "13px", backgroundColor: "var(--panel)", userSelect: "text" },
      ".cm-scroller": { fontFamily: "'Cascadia Mono', Consolas, monospace", lineHeight: "1.45" },
      ".cm-gutters": { backgroundColor: "var(--panel)", border: "none" },
      ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "#ffffff0a" },
    },
    { dark: true },
  );

  const diffOf = (t: Tab) =>
    t.diff && typeof t.head === "string" ? unifiedMergeView({ original: t.head, gutter: true, syntaxHighlightDeletions: true }) : [];

  function create(t: Tab) {
    const st = EditorState.create({
      doc: t.saved,
      extensions: [
        basicSetup,
        keymap.of([{ key: "Mod-s", preventDefault: true, run: (v) => (files.save(t, v.state.doc.toString()), true) }, indentWithTab]),
        oneDark,
        theme,
        EditorState.phrases.of({ Accept: tr("Keep"), Reject: tr("Revert"), "Revert this chunk": tr("Revert this chunk"), "$ unchanged lines": tr("$ unchanged lines") }),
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
        const effects = lang.reconfigure(support);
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
