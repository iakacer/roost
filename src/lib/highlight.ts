// Syntax colours for code blocks in chat replies, using the same parsers as the editor.
// Tokens get `tok-*` classes (coloured in ChatView); languages load on first use.
import { classHighlighter, highlightCode } from "@lezer/highlight";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";

/** Colour every ```lang block inside `node` that isn't coloured yet. */
export async function highlightBlocks(node: HTMLElement) {
  for (const code of node.querySelectorAll<HTMLElement>("pre > code[class*='language-']:not([data-hl])")) {
    code.dataset.hl = "1";
    const name = /language-(\S+)/.exec(code.className)?.[1];
    const desc = name && LanguageDescription.matchLanguageName(languages, name, true);
    if (!desc) continue;
    try {
      const { language } = await desc.load();
      const text = code.textContent ?? "";
      const out = document.createDocumentFragment();
      highlightCode(
        text,
        language.parser.parse(text),
        classHighlighter,
        (t, cls) => {
          if (!cls) return void out.append(t);
          const s = document.createElement("span");
          s.className = cls;
          s.textContent = t;
          out.append(s);
        },
        () => out.append("\n"),
      );
      code.replaceChildren(out);
    } catch {
      /* leave it plain */
    }
  }
}
