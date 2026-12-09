// Claude's replies as HTML. A reply can be steered by what Claude reads (a web page, a file), so
// only what markdown itself makes is kept: nothing that loads from the network (an image's
// address can carry data out), no styles or app classes that change the window, no forms that
// take it to another page. An image shows as a link to it.
import { marked } from "marked";
import DOMPurify from "dompurify";

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => `&${{ "&": "amp", "<": "lt", ">": "gt", '"': "quot" }[c]};`);
marked.use({ renderer: { image: ({ href, text }) => `<a href="${esc(href)}">${esc(text || href)}</a>` } });

const TAGS = "p br hr h1 h2 h3 h4 h5 h6 strong em del s code pre blockquote ul ol li a table thead tbody tr th td input span div sup sub kbd";
const OPTIONS = { ALLOWED_TAGS: TAGS.split(" "), ALLOWED_ATTR: ["href", "title", "class", "type", "checked", "disabled", "start", "align", "colspan", "rowspan"] };

DOMPurify.addHook("uponSanitizeAttribute", (_node, data) => {
  // Classes only for code colours (language-ts), never the app's own.
  if (data.attrName === "class" && !/^language-[\w+#.-]+$/.test(data.attrValue)) data.keepAttr = false;
});
DOMPurify.addHook("afterSanitizeAttributes", (node) => {
  // Task lists' boxes, and nothing else to type into.
  if (node.tagName === "INPUT") {
    node.setAttribute("type", "checkbox");
    node.setAttribute("disabled", "");
  }
});

export const md = (s: string) => DOMPurify.sanitize(marked.parse(s, { async: false, breaks: true }) as string, OPTIONS);
