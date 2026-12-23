// Files printed in a terminal: Claude Code's own links to them (file:///C:/..., OSC 8), and full
// paths written as plain text.
import type { ILink, ILinkProvider, Terminal } from "@xterm/xterm";
import { fsStat } from "./api";

/** Whether a link is to a file and not the web: file:, a full path, or one without a scheme
 *  (Claude links `docs/plan.md` as it wrote it, from the conversation's folder). */
export const isFile = (uri: string) => /^(file:|[a-z]:[\\/])/i.test(uri) || !/^[a-z][a-z\d+.-]*:/i.test(noLine(uri));
/** Without the line number of `store.ts:42` or `store.ts:42:7`. */
const noLine = (uri: string) => uri.replace(/(:\d+){1,2}$/, "");

/** The path a file link points at, from `cwd` if it is a relative one; null when it names another
 *  computer (file://host/...). */
export function filePath(uri: string, cwd: string): string | null {
  try {
    const base = encodeURI(`file:///${cwd.replaceAll("\\", "/").replace(/^\//, "")}/`).replace(/[#?]/g, encodeURIComponent);
    const u = new URL(noLine(uri).replace(/^(?=[a-z]:[\\/])/i, "file:///"), base);
    if (u.protocol !== "file:" || u.hostname) return null;
    const p = decodeURIComponent(u.pathname);
    return /^\/[A-Za-z]:/.test(p) ? p.slice(1).replaceAll("/", "\\") : p;
  } catch {
    return null;
  }
}

/** A full Windows path without spaces (where one with spaces ends can't be told). */
const PATH = /(?<![\w/\\])[A-Za-z]:[\\/][^\s"'`<>|:*?()[\]{}\u2500-\u257f\u3000-\u303f\uff00-\uffef]+/g;

/** Links for plain paths, only to files and folders that exist. */
export function pathLinks(term: Terminal, link: Pick<ILink, "activate" | "hover" | "leave">): ILinkProvider {
  return {
    provideLinks(y, done) {
      const b = term.buffer.active;
      let first = y - 1;
      while (first > 0 && b.getLine(first)?.isWrapped) first--;
      // The text of the line, and the cell each character of it is in (Chinese takes two cells).
      let text = "";
      const at: { x: number; y: number }[] = [];
      for (let row = first; row === first || b.getLine(row)?.isWrapped; row++) {
        const line = b.getLine(row);
        for (let x = 0; line && x < line.length; x++) {
          const c = line.getCell(x);
          if (!c?.getWidth()) continue; // the second half of a wide character
          const s = c.getChars() || " ";
          for (let i = 0; i < s.length; i++) at.push({ x: x + 1, y: row + 1 });
          text += s;
        }
      }
      const found = [...text.matchAll(PATH)].map((m) => ({ i: m.index, path: m[0].replace(/[.,;!]+$/, "") }));
      if (!found.length) return done(undefined);
      fsStat(found.map((f) => f.path)).then(
        (there) =>
          done(
            found
              .filter((_, n) => there[n] !== null)
              .map(({ i, path }) => ({ ...link, text: path, range: { start: at[i], end: at[i + path.length - 1] } })),
          ),
        () => done(undefined),
      );
    },
  };
}
