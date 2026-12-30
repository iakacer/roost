// English is the key itself; only the texts with plural forms are here.
import type { Dict } from "../i18n.svelte";

const dict: Dict = {
  // "Open" is also the verb (open a file): the state of a pull request or issue has its own key.
  "state: open": "Open",
  "{n} items": { one: "{n} item", other: "{n} items" },
  "({n} more characters)": { one: "({n} more character)", other: "({n} more characters)" },
  "{n} conversations": { one: "{n} conversation", other: "{n} conversations" },
  "{n} Rex apps connected": { one: "{n} Rex app connected", other: "{n} Rex apps connected" },
  "in {n} days": { one: "in {n} day", other: "in {n} days" },
  "{n} days overdue": { one: "{n} day overdue", other: "{n} days overdue" },
  "{n} days left": { one: "{n} day left", other: "{n} days left" },
};
export default dict;
