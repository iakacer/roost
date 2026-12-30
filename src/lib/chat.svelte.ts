// One conversation in chat mode: its messages (from the saved file, then live events) and the
// headless Claude process behind it, which starts on the first message sent and stops when idle.
import { chatHistory, chatStart, chatSend, chatStop } from "./api";
import { t } from "./i18n.svelte";
import { content, type Attachment } from "./attach";

export type Block =
  | { kind: "text"; text: string }
  | { kind: "thinking"; text: string }
  | { kind: "image"; src: string }
  | { kind: "file"; name: string }
  | { kind: "tool"; id: string; name: string; input: any; result?: string; isError?: boolean };

export type Msg = { role: "user" | "assistant" | "note"; blocks: Block[]; id?: string };

/** A tool Claude wants to use and is waiting for the person to allow. */
export type Ask = { requestId: string; tool: string; name: string; input: any; description?: string; suggestions?: any[] };

const resultText = (c: any): string =>
  typeof c === "string" ? c : Array.isArray(c) ? c.map((x) => (x.type === "text" ? x.text : `[${x.type}]`)).join("\n") : JSON.stringify(c);

export class Chat {
  messages = $state<Msg[]>([]);
  draft = $state(""); // text arriving for the current reply
  busy = $state(false); // a turn is in progress
  ask = $state<Ask | null>(null);
  running = $state(false); // the Claude process is up
  loaded = $state(false);
  error = $state("");
  unseen = $state(false); // finished a turn while not on screen
  earlier = $state(0); // where in the saved file the shown history starts; 0: from the beginning
  loadingEarlier = $state(false);
  model = $state(""); // the model the running Claude said it uses
  lastActive = Date.now();
  private startedWith = ""; // the model and effort the running process was started with
  private tools = new Map<string, Extract<Block, { kind: "tool" }>>();

  constructor(public key: string, public cwd: string, public isNew = false) {}

  /** A sub-agent's transcript: every line of it is a "sidechain". */
  get sub() {
    return this.key.includes("/subagents/");
  }

  async load() {
    if (this.loaded || this.isNew) {
      this.loaded = true;
      return;
    }
    const h = await chatHistory(this.key);
    this.applyLines(h.lines);
    this.earlier = h.start;
    this.loaded = true;
  }

  private applyLines(lines: string[]) {
    for (const l of lines) {
      try {
        this.apply(JSON.parse(l));
      } catch {
        /* a damaged line */
      }
    }
  }

  /** Put the messages before the shown ones on top. */
  async loadEarlier() {
    if (!this.earlier || this.loadingEarlier) return;
    this.loadingEarlier = true;
    try {
      const h = await chatHistory(this.key, this.earlier);
      const shown = this.messages;
      this.messages = [];
      this.applyLines(h.lines);
      this.messages = [...this.messages, ...shown];
      this.earlier = h.start;
    } finally {
      this.loadingEarlier = false;
    }
  }

  /** A saved line or a live event that carries a message. */
  apply(e: any) {
    if ((e.isSidechain && !this.sub) || e.isMeta) return;
    if (e.type === "user") {
      if (e.isCompactSummary) {
        this.messages.push({ role: "note", blocks: [{ kind: "text", text: t("Earlier messages were compacted into a summary") }] });
        return;
      }
      const c = e.message?.content;
      const texts: string[] = [];
      const images: Block[] = [];
      if (typeof c === "string") texts.push(c);
      else if (Array.isArray(c)) {
        for (const x of c) {
          if (x.type === "tool_result") {
            const t = this.tools.get(x.tool_use_id);
            if (t) Object.assign(t, { result: resultText(x.content), isError: Boolean(x.is_error) });
          } else if (x.type === "text") texts.push(x.text);
          else if (x.type === "image" && x.source?.type === "base64") images.push({ kind: "image", src: `data:${x.source.media_type};base64,${x.source.data}` });
          else if (x.type === "image") texts.push(t("[image]"));
        }
      }
      // Files sent along (attach.ts) show as their names.
      const files: Block[] = [];
      const text = texts.filter((t) => !t.trimStart().startsWith("<")).join("\n")
        .replace(/^Attached file: (.+)\n?/gm, (_, p) => (files.push({ kind: "file", name: p.split(/[\\/]/).pop() }), "")).trim();
      if (text || files.length || images.length) this.messages.push({ role: "user", blocks: [...images, ...(text ? [{ kind: "text" as const, text }] : []), ...files] });
    } else if (e.type === "assistant") {
      const id = e.message?.id;
      let m = this.messages[this.messages.length - 1];
      if (!m || m.role !== "assistant" || (id && m.id && m.id !== id)) {
        m = { role: "assistant", blocks: [], id };
        this.messages.push(m);
        m = this.messages[this.messages.length - 1]; // the reactive copy
      }
      for (const x of e.message?.content ?? []) {
        if (x.type === "text" && x.text?.trim()) m.blocks.push({ kind: "text", text: x.text });
        else if (x.type === "thinking" && x.thinking?.trim()) m.blocks.push({ kind: "thinking", text: x.thinking });
        else if (x.type === "tool_use") {
          m.blocks.push({ kind: "tool", id: x.id, name: x.name, input: x.input });
          this.tools.set(x.id, m.blocks[m.blocks.length - 1] as any);
        }
      }
    }
  }

  /** Live events from the running process. */
  private onEvent(e: any, isOpen: () => boolean) {
    this.lastActive = Date.now();
    if (e.type === "system" && e.subtype === "init" && e.model) this.model = e.model;
    if (e.type === "stream_event") {
      const ev = e.event;
      if (ev?.type === "message_start") this.draft = "";
      else if (ev?.type === "content_block_delta" && ev.delta?.type === "text_delta") this.draft += ev.delta.text;
    } else if (e.type === "assistant" || e.type === "user") {
      if (e.type === "assistant") this.draft = "";
      this.apply(e);
    } else if (e.type === "control_request" && e.request?.subtype === "can_use_tool") {
      const r = e.request;
      this.ask = { requestId: e.request_id, tool: r.display_name ?? r.tool_name, name: r.tool_name, input: r.input, description: r.description, suggestions: r.permission_suggestions };
    } else if (e.type === "result") {
      this.busy = false;
      this.draft = "";
      this.ask = null;
      if (e.is_error && e.subtype !== "error_during_execution") this.error = String(e.result ?? e.subtype);
      if (!isOpen()) this.unseen = true;
    }
  }

  /** opts: the model and effort to run with ("" for Claude Code's own setting). */
  async send(text: string, isOpen: () => boolean, opts: { model: string; effort: string; bypass?: boolean } = { model: "", effort: "" }, att: Attachment[] = []) {
    text = text.trim();
    if ((!text && !att.length) || this.busy) return;
    this.error = "";
    const shown: Block[] = att.flatMap((a) => ("image" in a ? [{ kind: "image" as const, src: a.image }] : []));
    const files: Block[] = att.flatMap((a) => ("path" in a ? [{ kind: "file" as const, name: a.name }] : []));
    this.messages.push({ role: "user", blocks: [...shown, ...(text ? [{ kind: "text" as const, text }] : []), ...files] });
    this.busy = true;
    this.lastActive = Date.now();
    try {
      // Another model, effort or permission mode: Claude Code takes them when it starts, so start it again.
      const want = `${opts.model}|${opts.effort}|${Boolean(opts.bypass)}`;
      if (this.running && this.startedWith !== want) {
        await this.end();
        Object.assign(this, { busy: true, error: "" }); // its exit isn't the end of this turn
      }
      if (!this.running) {
        await chatStart(this.key, this.cwd, !this.isNew, opts, (e) => this.onEvent(e, isOpen));
        this.running = true;
        this.startedWith = want;
        this.isNew = false; // saved from the first message on: later starts resume it
      }
      await chatSend(this.key, { type: "user", message: { role: "user", content: content(text, att) } });
    } catch (err) {
      this.busy = false;
      this.error = t("Couldn't send: {e}", { e: String(err) });
    }
  }

  answer(allow: boolean, always = false) {
    const a = this.ask;
    if (!a) return;
    this.ask = null;
    const response = allow
      ? { behavior: "allow", updatedInput: a.input, ...(always && a.suggestions ? { updatedPermissions: a.suggestions } : {}) }
      : { behavior: "deny", message: "The user denied this." };
    chatSend(this.key, { type: "control_response", response: { subtype: "success", request_id: a.requestId, response } });
  }

  interrupt() {
    if (!this.running) return;
    chatSend(this.key, { type: "control_request", request_id: crypto.randomUUID(), request: { subtype: "interrupt" } });
  }

  stop() {
    if (this.running) chatStop(this.key);
  }

  /** Stop the process and wait until it has gone (chat-exit), at most 5 s. */
  private async end() {
    chatStop(this.key);
    this.model = "";
    for (let i = 0; i < 100 && this.running; i++) await new Promise((r) => setTimeout(r, 50));
  }

  exited(error: string | null) {
    this.running = false;
    this.busy = false;
    this.ask = null;
    this.draft = "";
    if (error) this.error = error.split("\n").slice(-3).join("\n");
  }
}
