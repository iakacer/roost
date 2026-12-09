# Builds a made-up world of projects and Claude conversations for screenshots, so no real
# project shows. Usage: python scripts/demo.py <empty folder>, then start Roost with
#   ROOST_INSTANCE=1 ROOST_HOME=<folder>\home ROOST_REX=none
# It also starts two idle `node` processes that stand in for running Claude conversations (one
# working, one waiting); their pids are in <folder>/pids.txt: stop them when done.
import json, os, sys, time, uuid, subprocess, re
R = os.path.abspath(sys.argv[1])
if os.path.exists(R) and os.listdir(R):
    sys.exit(f"{R} is not empty: give a new or empty folder")
HOME = os.path.join(R, "home")
P = lambda *a: os.path.join(R, *a)
now = time.time()
def w(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w", encoding="utf-8", newline="\n").write(text)

# --- acme-web: a real git repo with one change and one new file
web = P("acme-web")
w(os.path.join(web, "package.json"), json.dumps({"name": "acme-web", "private": True, "scripts": {"dev": "vite", "test": "vitest run"}}, indent=2) + "\n")
w(os.path.join(web, "README.md"), "# acme-web\n\nThe Acme storefront.\n")
w(os.path.join(web, "src", "routes", "checkout.ts"), '''import { cart } from "../lib/cart";

export function total(items: { price: number; qty: number }[]) {
  return items.reduce((sum, i) => sum + i.price * i.qty, 0);
}

export function checkout() {
  const sum = total(cart.items);
  return { sum, currency: "AUD" };
}
''')
w(os.path.join(web, "src", "lib", "cart.ts"), "export const cart = { items: [] as { price: number; qty: number }[] };\n")
w(os.path.join(web, "src", "app.ts"), 'import { checkout } from "./routes/checkout";\n\nconsole.log(checkout());\n')
g = lambda *a: subprocess.run(["git", "-C", web, *a], check=True, capture_output=True)
g("init", "-q", "-b", "main"); g("config", "user.name", "Demo"); g("config", "user.email", "demo@example.com")
g("add", "-A"); g("commit", "-q", "-m", "Cart and checkout")
w(os.path.join(web, "src", "routes", "checkout.ts"), '''import { cart } from "../lib/cart";
import { discount } from "../lib/coupons";

export function total(items: { price: number; qty: number }[]) {
  return items.reduce((sum, i) => sum + i.price * i.qty, 0);
}

export function checkout(code?: string) {
  const sum = total(cart.items);
  return { sum: sum - discount(code, sum), currency: "AUD" };
}
''')
w(os.path.join(web, "src", "lib", "coupons.ts"), '''const CODES: Record<string, number> = { WELCOME10: 0.1, SPRING25: 0.25 };

/** How much a coupon takes off: 0 for an unknown or expired code. */
export function discount(code: string | undefined, sum: number) {
  const rate = code ? CODES[code.toUpperCase()] ?? 0 : 0;
  return Math.round(sum * rate * 100) / 100;
}
''')
w(os.path.join(web, "src", "lib", "coupons.test.ts"), 'import { discount } from "./coupons";\n')
for name, files in {"lantern-api": ["main.go", "go.mod"], "field-notes": ["index.md"], "dotfiles": [".zshrc"]}.items():
    for f in files: w(P(name, f), "\n")

# --- conversations
def enc(path): return re.sub(r"[^A-Za-z0-9]", "-", path)
def conv(cwd, title, msgs, ago_s):
    sid = str(uuid.uuid4())
    lines = []
    for role, content in msgs:
        if role == "user":
            lines.append({"type": "user", "message": {"role": "user", "content": content}, "cwd": cwd, "sessionId": sid})
        else:
            lines.append({"type": "assistant", "message": {"id": "msg_" + uuid.uuid4().hex[:12], "role": "assistant", "content": content}, "cwd": cwd, "sessionId": sid})
    lines.append({"type": "ai-title", "aiTitle": title, "sessionId": sid})
    path = os.path.join(HOME, ".claude", "projects", enc(cwd), sid + ".jsonl")
    w(path, "".join(json.dumps(l, separators=(",", ":"), ensure_ascii=False) + "\n" for l in lines))
    os.utime(path, (now - ago_s, now - ago_s))
    return sid

def tool(name, inp): 
    i = "toolu_" + uuid.uuid4().hex[:12]
    return i, {"type": "tool_use", "id": i, "name": name, "input": inp}
def res(i, text): return {"type": "tool_result", "tool_use_id": i, "content": text}

c = os.path.join(web, "src")
r1, t1 = tool("Read", {"file_path": os.path.join(c, "routes", "checkout.ts")})
r2, t2 = tool("Write", {"file_path": os.path.join(c, "lib", "coupons.ts"), "content": "..."})
r3, t3 = tool("Edit", {"file_path": os.path.join(c, "routes", "checkout.ts"), "old_string": "a", "new_string": "b"})
r4, t4 = tool("Bash", {"command": "npm test -- coupons", "description": "Run the coupon tests"})
main = conv(web, "Add coupon codes to checkout", [
    ("user", "Customers keep asking for discount codes. Can checkout take a coupon code? WELCOME10 should take 10% off."),
    ("assistant", [{"type": "text", "text": "I'll look at how checkout adds up the cart first."}, t1]),
    ("user", [res(r1, "export function checkout() { ... }")]),
    ("assistant", [{"type": "text", "text": "Checkout sums the cart in `total()`. I'll keep coupon rules in their own module so pricing stays easy to test."}, t2, t3]),
    ("user", [res(r2, "File created"), res(r3, "File updated")]),
    ("assistant", [t4]),
    ("user", [res(r4, " ✓ coupons.test.ts (4 tests) 12ms\n\n Test Files  1 passed (1)\n      Tests  4 passed (4)")]),
    ("assistant", [{"type": "text", "text": "Done. `checkout()` now takes an optional code:\n\n```ts\ncheckout(\"WELCOME10\"); // 10% off\ncheckout(\"spring25\");  // codes are case-insensitive\ncheckout(\"NOPE\");      // unknown codes take nothing off\n```\n\nThe rates live in `src/lib/coupons.ts`. All 4 tests pass."}]),
    ("user", "Nice. Can SPRING25 expire at the end of October?"),
], 60)
working = conv(web, "Fix the flaky cart test on CI", [("user", "The cart test fails on CI about one run in five. Find out why."), ("assistant", [{"type": "text", "text": "Looking at the test run logs."}])], 30)
waiting = conv(P("lantern-api"), "Rate limit the /search endpoint", [("user", "Add rate limiting to /search, 30 requests a minute per key."), ("assistant", [{"type": "text", "text": "Should the limit apply per API key or per IP for anonymous calls?"}])], 300)
conv(P("lantern-api"), "Health check for the load balancer", [("user", "Add a /healthz endpoint."), ("assistant", [{"type": "text", "text": "Added."}])], 3 * 3600)
conv(P("lantern-api"), "Upgrade to Go 1.24", [("user", "Upgrade the project to Go 1.24."), ("assistant", [{"type": "text", "text": "Upgraded."}])], 26 * 3600)
conv(P("field-notes"), "Summarise this week's interviews", [("user", "Summarise the interview notes from this week."), ("assistant", [{"type": "text", "text": "Here is the summary."}])], 2 * 3600)
conv(P("field-notes"), "Tag notes by theme", [("user", "Tag every note by theme."), ("assistant", [{"type": "text", "text": "Tagged."}])], 4 * 86400)
conv(P("dotfiles"), "Speed up zsh startup", [("user", "zsh takes two seconds to start. Make it faster."), ("assistant", [{"type": "text", "text": "Done."}])], 5 * 86400)
conv(web, "Product page images load slowly", [("user", "Product images load slowly on mobile."), ("assistant", [{"type": "text", "text": "Fixed."}])], 7 * 3600)

w(os.path.join(HOME, "project-manager.json"), json.dumps([{"name": n, "rootPath": P(n), "enabled": True} for n in ["acme-web", "lantern-api", "field-notes", "dotfiles"]]))

# --- two "running elsewhere" Claude stand-ins (idle node processes) so the dots are alive
pids = []
for sid, status, cwd in [(working, "busy", web), (waiting, "waiting", P("lantern-api"))]:
    p = subprocess.Popen(["node", "-e", "setInterval(()=>{},1<<30)"], creationflags=0x08000000)
    pids.append(p.pid)
    w(os.path.join(HOME, ".claude", "sessions", f"{p.pid}.json"), json.dumps({"pid": p.pid, "sessionId": sid, "status": status, "cwd": cwd}))
open(os.path.join(R, "pids.txt"), "w").write(" ".join(map(str, pids)))
print("main", main, "pids", pids)
