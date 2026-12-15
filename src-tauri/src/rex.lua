-- Run by Roost with `rex do -` (this script on stdin) and `op=...` arguments.
--   op=snapshot  print every session's terminal blocks (with Claude's status, the
--                foreground pid and, for a lazy agent tab, its command), how its split tabs are laid out, and which clients can show
--                a session (Rex apps)
--   op=select    session_id=... window_id=... block_id=...: focus that block, and ask
--                every Rex app to show it
local T = "com.superlogical.terminal"
local args = rex.args or {}

-- Clients that can show a session: Rex apps declare session.select; the CLI doesn't.
local function apps()
  local out = {}
  local list = rex.call("client.list") or {}
  for _, c in ipairs(list.clients or {}) do
    local info = rex.call("client.inspect", { client_id = c.client_id }) or {}
    for _, a in ipairs(info.actions or {}) do
      if a.name == "session.select" then
        table.insert(out, c.client_id)
        break
      end
    end
  end
  return out
end

local function method(sid, bid, name)
  return rex.call("block.method", { session_id = sid, block_id = bid, method = name, args = {} })
end

if args.op == "select" then
  rex.call("session.attach", { session_id = args.session_id })
  rex.call("session.focus_block", { session_id = args.session_id, block_id = args.block_id })
  rex.call("session.detach", { session_id = args.session_id })
  local shown = 0
  for _, id in ipairs(apps()) do
    local _, err = rex.call("client.perform", {
      client_id = id,
      action = "session.select",
      args = { session_id = args.session_id, window_id = args.window_id },
      origin = "api",
    })
    if not err then shown = shown + 1 end
  end
  print(rex.json.encode({ shown = shown }))
  return
end

local out = { sessions = {}, apps = apps() }
local list = rex.call("session.list") or {}
for _, s in ipairs(list.sessions or {}) do
  rex.call("session.attach", { session_id = s.session_id })
  local labels = {}
  local splits = {} -- tabs split into panes: their layout tree and the pane last focused
  local view = rex.call("session.view", { session_id = s.session_id }) or {}
  for _, w in ipairs(view.windows or {}) do
    labels[w.window_id] = w.label
    for _, l in ipairs(w.layers or {}) do
      if l.kind == "tiled" and l.layout and l.layout.split then
        table.insert(splits, { window_id = w.window_id, focused = w.focused_block_id, layout = l.layout })
      end
    end
  end
  local blocks = {}
  local bl = rex.call("session.list_blocks", { session_id = s.session_id }) or {}
  for _, b in ipairs(bl.blocks or {}) do
    if b.creator_name == T then
      local p = method(s.session_id, b.block_id, "process") or {}
      local st = method(s.session_id, b.block_id, "program_status") or {}
      local t = method(s.session_id, b.block_id, "title") or {}
      local fg = p.foreground or p.child or {}
      -- A lazy agent tab (a "*-tab" script: waits for Enter, then resumes its conversation):
      -- the command Rex would start it again with. Only those: another command may hold secrets.
      local tab
      local rr = method(s.session_id, b.block_id, "program_resume_records") or {}
      for _, x in ipairs(rr.records or {}) do
        if x.chosen and type(x.program) == "string" and x.program:match("%-tab$") then tab = x.command end
      end
      table.insert(blocks, {
        block_id = b.block_id,
        window_id = b.window_id,
        pid = p.foreground and p.foreground.pid or nil,
        status = st.records,
        title = t.title,
        cwd = fg.cwd,
        program = fg.name,
        child_pid = p.child and p.child.pid or nil,
        child_name = p.child and p.child.name or nil,
        label = b.window_id and labels[b.window_id] or nil,
        tab = tab,
        block_label = b.label,
      })
    end
  end
  rex.call("session.detach", { session_id = s.session_id })
  table.insert(out.sessions, { session_id = s.session_id, label = s.label, blocks = blocks, splits = splits })
end
print(rex.json.encode(out))
