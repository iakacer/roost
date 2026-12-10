// The menus of a conversation and a terminal (right-click in the sidebar, the status bar's lists
// and Settings), and the commands mods add to them. The sidebar's own menus (the + buttons, a
// workspace) stay in +page.svelte, next to what they open.
import { store } from "./store.svelte";
import { t } from "./i18n.svelte";
import { mods, type ModVars } from "./mods.svelte";
import type { MenuItem } from "./Menu.svelte";
import type { Conv } from "./ConvList.svelte";

/** The commands mods add to a menu, after a divider; a failure shows like Roost's own errors. */
export function modItems(menu: "conversation" | "workspace", vars: ModVars): MenuItem[] {
  const list = mods.commands(menu);
  if (!list.length) return [];
  return [
    "-",
    ...list.map(({ mod, command }): MenuItem => ({
      label: command.label,
      hint: mod.name,
      action: () => void mods.run(mod.id, command.id, vars).catch((e) => (store.error = `${mod.name}: ${e}`)),
    })),
  ];
}

export const conversationItems = (id: string, cwd: string, title: string): MenuItem[] => [
  { label: t("Open"), action: () => store.show(id, cwd, title) },
  ...(store.canSleep(id) ? [{ label: t("Sleep"), icon: "moon", action: () => store.sleepAll([id]) } as MenuItem] : []),
  ...(store.canSleep(id) || store.sleepingTab(id) ? [{ label: t("Hibernate"), hint: t("closes its Rex tab"), action: () => store.hibernateAll([id]) } as MenuItem] : []),
  ...(store.runs[id] || store.chats[id]?.running ? [{ label: t("Restart Claude Code"), hint: "/restart", action: () => store.restart(id) } as MenuItem] : []),
  { label: store.keep[id] ? t("Stop keeping running") : t("Keep running"), icon: "pin", action: () => store.toggleKeep(id) },
  { label: t("Copy conversation ID"), action: () => navigator.clipboard.writeText(id) },
  ...modItems("conversation", { id, cwd, title }),
  "-",
  { label: t("Remove from list"), hint: t("Claude's file stays"), action: () => store.hide(id) },
  { label: t("Delete conversation"), hint: t("to the Recycle Bin"), icon: "close", danger: true, confirm: t("Click again: move to the Recycle Bin"), action: () => store.deleteConversation(id) },
];

/** The same for a conversation in one of the lists: no "Open" for a Rex tab Roost doesn't list. */
export const convItems = (c: Conv) => conversationItems(c.id, c.cwd, c.title).filter((it) => c.cwd || it === "-" || it.label !== t("Open"));

export const shellItems = (key: string): MenuItem[] => [
  { label: t("Open"), action: () => store.showShell(key) },
  { label: t("Close terminal"), icon: "close", danger: true, action: () => store.closeShell(key) },
];
