// English is the key itself; only the texts with plural forms are here.
import type { Dict } from "../i18n.svelte";

const dict: Dict = {
  "{n} items": { one: "{n} item", other: "{n} items" },
  "({n} more characters)": { one: "({n} more character)", other: "({n} more characters)" },
  "{n} conversations": { one: "{n} conversation", other: "{n} conversations" },
  "{n} Rex apps connected": { one: "{n} Rex app connected", other: "{n} Rex apps connected" },
};
export default dict;
