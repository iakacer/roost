// Things sent with a chat message: images go along inside the message (pasted, dropped or
// picked), other files as their path, for Claude to read itself.
import { attachImage } from "./api";

export type Attachment = { name: string; image: string } | { name: string; path: string };

const IMAGE = /\.(png|jpe?g|gif|webp|bmp)$/i;
const SENDABLE = ["image/png", "image/jpeg", "image/gif", "image/webp"];
const MAX_SIDE = 2000; // larger only costs more: Claude scales images down to about this
const MAX_BYTES = 3_700_000; // the API takes 5 MB of base64 per image

const name = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** An image as a data URL Claude takes: one of its types, not too big. */
async function fit(url: string): Promise<string> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const scale = Math.min(1, MAX_SIDE / Math.max(img.naturalWidth, img.naturalHeight));
  const mime = url.slice(5, url.indexOf(";"));
  if (scale === 1 && SENDABLE.includes(mime) && (url.length - url.indexOf(",")) * 0.75 <= MAX_BYTES) return url;
  const c = document.createElement("canvas");
  c.width = Math.round(img.naturalWidth * scale);
  c.height = Math.round(img.naturalHeight * scale);
  c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
  const png = c.toDataURL("image/png");
  return png.length * 0.75 <= MAX_BYTES ? png : c.toDataURL("image/jpeg", 0.85);
}

/** Files picked in the dialog or dropped on the window. */
export async function fromPaths(paths: string[]): Promise<Attachment[]> {
  const out: Attachment[] = [];
  for (const p of paths) out.push(IMAGE.test(p) ? { name: name(p), image: await fit(await attachImage(p)) } : { name: name(p), path: p });
  return out;
}

/** Images pasted from the clipboard. */
export async function fromFiles(files: File[]): Promise<Attachment[]> {
  const out: Attachment[] = [];
  for (const f of files.filter((f) => f.type.startsWith("image/"))) {
    const url = await new Promise<string>((ok, fail) => {
      const r = new FileReader();
      r.onload = () => ok(String(r.result));
      r.onerror = () => fail(r.error);
      r.readAsDataURL(f);
    });
    out.push({ name: f.name || "image.png", image: await fit(url) });
  }
  return out;
}

/** The message's content for Claude: images first, then the text and the files' paths. */
export function content(text: string, att: Attachment[]) {
  if (!att.length) return text;
  const files = att.filter((a) => "path" in a).map((a) => `Attached file: ${(a as { path: string }).path}`);
  const body = [text, ...files].filter(Boolean).join("\n");
  return [
    ...att.flatMap((a) => {
      if (!("image" in a)) return [];
      const i = a.image.indexOf(",");
      return [{ type: "image", source: { type: "base64", media_type: a.image.slice(5, a.image.indexOf(";")), data: a.image.slice(i + 1) } }];
    }),
    ...(body ? [{ type: "text", text: body }] : []),
  ];
}
