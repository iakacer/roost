//! A live connection to the Rex server, so Roost shows Rex's terminals itself: one control
//! connection (WebSocket `rex.control.v1`) for requests, and one data connection per terminal
//! on screen (`rex.data.terminal.v1`), whose bytes go to xterm.js as they are. Rex documents the
//! protocol in its own server (`GET /llms.txt`); what Roost uses is summed up in ai/rex.md.
//!
//! On Windows the local server listens on a named pipe and only accepts clients that open it
//! with identification-level security (tokio's default); elsewhere on a Unix socket. Other Rex
//! hosts (the Mac's server, say) are reached at their `https://` tailnet address, as Rex's own
//! apps do; Tailscale tells them who is calling.

use crate::term::{find, parse_fields, resume_id, OscScanner};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

const API_REVISION: u32 = 31;
const TERMINAL: &str = "rex.data.terminal.v1";

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}
type Ws = WebSocketStream<Box<dyn Io>>;
type Reply = oneshot::Sender<Result<Value, String>>;

/// Where the local Rex server listens, from `rex server status`.
fn endpoint() -> Result<String, String> {
    let out = crate::rex::rex(&["--autostart=false", "server", "status", "--json"], None)?;
    let v: Value = serde_json::from_str(out.trim()).map_err(|e| format!("rex: {e}"))?;
    let listeners = v["listeners"].as_array().cloned().unwrap_or_default();
    let l = listeners.iter().find(|l| l["primary"].as_bool() == Some(true)).or(listeners.first());
    l.and_then(|l| l["addresses"][0].as_str()).map(String::from).ok_or_else(|| "The Rex server isn't running".into())
}

/// `https://name.tailnet.ts.net[:port]` -> (name.tailnet.ts.net, port).
fn https_host(addr: &str) -> Option<(String, u16)> {
    let rest = addr.strip_prefix("https://")?.trim_end_matches('/');
    match rest.rsplit_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)),
        None => Some((rest.to_string(), 443)),
    }
}

async fn dial(addr: &str) -> Result<Box<dyn Io>, String> {
    if let Some((host, port)) = https_host(addr) {
        let tcp = tokio::time::timeout(Duration::from_secs(8), tokio::net::TcpStream::connect((host.as_str(), port)))
            .await
            .map_err(|_| format!("Can't reach {host} (offline or asleep)"))?
            .map_err(|e| format!("Can't reach {host}: {e}"))?;
        let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
        let tls = tokio_native_tls::TlsConnector::from(tls).connect(&host, tcp).await.map_err(|e| format!("{host}: {e}"))?;
        return Ok(Box::new(tls));
    }
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ClientOptions;
        for _ in 0..100 {
            match ClientOptions::new().open(addr) {
                Ok(p) => return Ok(Box::new(p)),
                Err(e) if e.raw_os_error() == Some(231) => tokio::time::sleep(Duration::from_millis(20)).await, // ERROR_PIPE_BUSY
                Err(e) => return Err(format!("Can't reach Rex: {e}")),
            }
        }
        Err("The Rex server stays busy".into())
    }
    #[cfg(unix)]
    {
        let s = tokio::net::UnixStream::connect(addr).await.map_err(|e| format!("Can't reach Rex: {e}"))?;
        Ok(Box::new(s))
    }
}

async fn websocket(addr: &str, path: &str, protocol: &str) -> Result<Ws, String> {
    let io = dial(addr).await?;
    let url = match https_host(addr) {
        Some((host, port)) => format!("wss://{host}:{port}{path}"),
        None => format!("ws://rex{path}"),
    };
    let mut req = url.into_client_request().map_err(|e| e.to_string())?;
    req.headers_mut().insert("Sec-WebSocket-Protocol", HeaderValue::from_str(protocol).unwrap());
    let (ws, _) = tokio_tungstenite::client_async(req, io).await.map_err(|e| format!("Rex: {e}"))?;
    Ok(ws)
}

/// The control connection: requests go in over a channel, a task matches the responses.
#[derive(Clone)]
struct Ctl {
    tx: mpsc::UnboundedSender<(String, Value, Reply)>,
}

impl Ctl {
    async fn open(addr: &str) -> Result<Ctl, String> {
        let mut ws = websocket(addr, "/api/control", "rex.control.v1").await?;
        let platform = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        let hello = json!({
            "type": "hello",
            "api_revision": API_REVISION,
            "client": {"kind": "app", "platform": platform, "name": "Roost", "version": env!("CARGO_PKG_VERSION")},
        });
        ws.send(Message::text(hello.to_string())).await.map_err(|e| e.to_string())?;
        loop {
            match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
                Ok(Some(Ok(Message::Text(t)))) => {
                    let v: Value = serde_json::from_str(&t).unwrap_or_default();
                    if v["type"] == "welcome" {
                        break;
                    }
                }
                Ok(Some(Ok(_))) => {}
                _ => return Err("The Rex server didn't answer".into()),
            }
        }
        let (tx, mut rx) = mpsc::unbounded_channel::<(String, Value, Reply)>();
        tauri::async_runtime::spawn(async move {
            let (mut sink, mut stream) = ws.split();
            let mut pending: HashMap<String, Reply> = HashMap::new();
            let mut n = 0u64;
            loop {
                tokio::select! {
                    req = rx.recv() => {
                        let Some((method, payload, reply)) = req else { break };
                        n += 1;
                        let id = n.to_string();
                        let msg = json!({"type": "request", "id": id, "method": method, "payload": payload});
                        if sink.send(Message::text(msg.to_string())).await.is_err() {
                            let _ = reply.send(Err("The connection to Rex dropped".into()));
                            break;
                        }
                        pending.insert(id, reply);
                    }
                    msg = stream.next() => match msg {
                        Some(Ok(Message::Text(t))) => {
                            let v: Value = serde_json::from_str(&t).unwrap_or_default();
                            if v["type"] != "response" {
                                continue; // events: Roost asks for what it needs instead
                            }
                            if let Some(reply) = v["id"].as_str().and_then(|id| pending.remove(id)) {
                                let _ = reply.send(match v.get("error") {
                                    Some(e) if !e.is_null() => Err(e["message"].as_str().unwrap_or("Rex reported an error").to_string()),
                                    _ => Ok(v["payload"].clone()),
                                });
                            }
                        }
                        Some(Ok(_)) => {}
                        _ => break,
                    }
                }
            }
            for (_, reply) in pending {
                let _ = reply.send(Err("The connection to Rex dropped".into()));
            }
        });
        Ok(Ctl { tx })
    }

    async fn call(&self, method: &str, payload: Value) -> Result<Value, String> {
        let (reply, rx) = oneshot::channel();
        self.tx.send((method.into(), payload, reply)).map_err(|_| "The connection to Rex dropped".to_string())?;
        rx.await.map_err(|_| "The connection to Rex dropped".to_string())?
    }

    async fn block(&self, method: &str, sid: &str, bid: &str, args: Value) -> Result<Value, String> {
        self.call(method, json!({"session_id": sid, "block_id": bid, "args": args})).await
    }
}

/// A Rex terminal shown in Roost.
struct View {
    /// The Rex host: "" for this machine's server, else its `https://` address.
    server: String,
    session_id: String,
    block_id: String,
    /// Ends the data connection (Roost no longer shows it; the terminal keeps running).
    close: Option<oneshot::Sender<()>>,
    /// Keys go to Rex one request at a time, in order.
    typing: Arc<Mutex<()>>,
}

#[derive(Default)]
pub struct Link {
    /// Control connections by server ("" for this machine's).
    ctl: Mutex<HashMap<String, (Ctl, String)>>,
    views: std::sync::Mutex<HashMap<String, View>>,
}

impl Link {
    /// The control connection to `server`, opened (again) when needed; and its address.
    async fn ctl(&self, server: &str) -> Result<(Ctl, String), String> {
        let mut guard = self.ctl.lock().await;
        if let Some((c, a)) = guard.get(server) {
            if !c.tx.is_closed() {
                return Ok((c.clone(), a.clone()));
            }
        }
        let addr = if server.is_empty() {
            tauri::async_runtime::spawn_blocking(endpoint).await.map_err(|e| e.to_string())??
        } else {
            server.to_string()
        };
        let c = Ctl::open(&addr).await?;
        guard.insert(server.to_string(), (c.clone(), addr.clone()));
        Ok((c, addr))
    }

    fn view(&self, key: &str) -> Option<(String, String, String, Arc<Mutex<()>>)> {
        let views = self.views.lock().unwrap();
        views.get(key).map(|v| (v.server.clone(), v.session_id.clone(), v.block_id.clone(), v.typing.clone()))
    }
}

/// Close a terminal, and its session too when that leaves the session with no window (Roost
/// makes a session per workspace; once all its conversations sleep it would stay behind empty).
async fn close_block(ctl: &Ctl, sid: &str, bid: &str) -> Result<(), String> {
    ctl.call("session.attach", json!({"session_id": sid})).await?;
    ctl.call("block.close", json!({"session_id": sid, "block_id": bid})).await?;
    let view = ctl.call("session.view", json!({"session_id": sid})).await?;
    if view["windows"].as_array().map(|w| w.is_empty()).unwrap_or(true) {
        ctl.call("session.destroy", json!({"session_id": sid})).await?;
    }
    Ok(())
}

/// Type into a Rex terminal that Roost doesn't show (to put its Claude to sleep).
#[tauri::command]
pub async fn rex_keys(link: State<'_, Link>, server: Option<String>, session_id: String, block_id: String, data: String) -> Result<(), String> {
    let (ctl, _) = link.ctl(server.as_deref().unwrap_or("")).await?;
    ctl.call("session.attach", json!({"session_id": session_id})).await?;
    ctl.block("com.superlogical.terminal.write", &session_id, &block_id, json!({"data": data})).await.map(|_| ())
}

/// Close a Rex tab (and its session when that was the last one).
#[tauri::command]
pub async fn rex_close(link: State<'_, Link>, server: Option<String>, session_id: String, block_id: String) -> Result<(), String> {
    let (ctl, _) = link.ctl(server.as_deref().unwrap_or("")).await?;
    close_block(&ctl, &session_id, &block_id).await
}

/// Name a Rex tab (its window's label).
#[tauri::command]
pub async fn rex_label(link: State<'_, Link>, server: Option<String>, session_id: String, window_id: String, label: String) -> Result<(), String> {
    let (ctl, _) = link.ctl(server.as_deref().unwrap_or("")).await?;
    ctl.call("session.attach", json!({"session_id": session_id})).await?;
    let label: String = label.chars().filter(|c| !c.is_control()).take(128).collect();
    ctl.call("session.set_window_label", json!({"session_id": session_id, "window_id": window_id, "label": label})).await.map(|_| ())
}

/// Move the divider between two panes of a Rex tab: the share of the first (`before`). The
/// tab looks the same in every Rex app.
#[tauri::command]
pub async fn rex_resize_pane(
    link: State<'_, Link>,
    server: Option<String>,
    session_id: String,
    direction: String,
    before: String,
    after: String,
    ratio: f64,
) -> Result<(), String> {
    if direction != "vertical" && direction != "horizontal" {
        return Err("bad direction".into());
    }
    let (ctl, _) = link.ctl(server.as_deref().unwrap_or("")).await?;
    ctl.call("session.attach", json!({"session_id": session_id})).await?;
    let args = json!({"session_id": session_id, "direction": direction, "before_block_id": before, "after_block_id": after, "ratio": ratio.clamp(0.1, 0.9)});
    ctl.call("session.resize_pane", args).await.map(|_| ())
}

/// Put a Rex terminal beside another of its session, splitting that one's tab (`side`: where
/// it goes, before = left or top). Its own tab closes if that leaves it empty.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn rex_move_block(
    link: State<'_, Link>,
    server: Option<String>,
    session_id: String,
    block_id: String,
    anchor: String,
    direction: String,
    side: String,
    ratio: f64,
    label: String,
) -> Result<(), String> {
    if (direction != "vertical" && direction != "horizontal") || (side != "before" && side != "after") {
        return Err("bad direction".into());
    }
    let (ctl, _) = link.ctl(server.as_deref().unwrap_or("")).await?;
    ctl.call("session.attach", json!({"session_id": session_id})).await?;
    let args = json!({"session_id": session_id, "block_id": block_id, "anchor_block_id": anchor, "direction": direction, "side": side, "ratio": ratio.clamp(0.1, 0.9)});
    ctl.call("session.move_block", args).await?;
    // Its tab's name was its name; in a split it shares the other's, so the pane keeps its own.
    if !label.is_empty() {
        ctl.call("session.set_block_label", json!({"session_id": session_id, "block_id": block_id, "label": label})).await?;
    }
    Ok(())
}

/// Give a terminal of a split Rex tab a tab of its own, named `label`. Rex can only put a block
/// beside another, so a new tab starts with a stand-in shell, the block goes beside it, and the
/// stand-in closes.
#[tauri::command]
pub async fn rex_own_tab(link: State<'_, Link>, server: Option<String>, session_id: String, block_id: String, label: String) -> Result<String, String> {
    let (ctl, _) = link.ctl(server.as_deref().unwrap_or("")).await?;
    ctl.call("session.attach", json!({"session_id": session_id})).await?;
    let layout = json!({"block": {"flavor": "com.superlogical.terminal.shell"}});
    let w = ctl.call("session.new_window", json!({"session_id": session_id, "window_label": label, "focus": false, "layout": layout})).await?;
    let tmp = w["block_ids"][0].as_str().ok_or("rex: no new tab")?.to_string();
    let moved = ctl.call("session.move_block", json!({"session_id": session_id, "block_id": block_id, "anchor_block_id": tmp})).await;
    let _ = ctl.call("block.close", json!({"session_id": session_id, "block_id": tmp})).await;
    moved?;
    Ok(w["window_id"].as_str().unwrap_or("").to_string())
}

#[derive(Serialize, Clone)]
struct KeyEvent {
    key: String,
}

#[derive(Serialize, Clone)]
struct ExitEvent {
    key: String,
    resume: Option<String>,
}

#[derive(Serialize, Clone)]
struct StatusEvent {
    key: String,
    fields: HashMap<String, String>,
}

/// The `vt` screen of a terminal: what it shows and its scrollback, as escape sequences.
async fn screen(ctl: &Ctl, sid: &str, bid: &str) -> String {
    let mut args = json!({"format": "vt"});
    for extra in ["charsets", "cursor", "hyperlink", "keyboard", "kitty_keyboard", "modes", "palette", "scrolling_region", "style", "tabstops"] {
        args[format!("extra_{extra}")] = json!(true);
    }
    match ctl.block("com.superlogical.terminal.format", sid, bid, args).await {
        Ok(v) => v["content"].as_str().unwrap_or("").to_string(),
        Err(_) => String::new(),
    }
}

/// Show a Rex terminal: its screen now, then everything it prints, over `on_data`. Roost becomes
/// the block's owner, so the terminal takes the size of Roost's view.
#[tauri::command]
pub async fn rex_attach(
    app: AppHandle,
    link: State<'_, Link>,
    key: String,
    server: Option<String>,
    session_id: String,
    block_id: String,
    cols: u16,
    rows: u16,
    on_data: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let server = server.unwrap_or_default();
    let (ctl, addr) = link.ctl(&server).await?;
    let (sid, bid) = (session_id, block_id);
    ctl.call("session.attach", json!({"session_id": sid})).await?;
    ctl.call("session.own_block", json!({"session_id": sid, "block_ids": [bid], "mode": "take"})).await?;
    let _ = ctl.block("com.superlogical.terminal.resize", &sid, &bid, json!({"columns": cols, "rows": rows})).await;
    let t = ctl
        .call("data.connect", json!({"session_id": sid, "block_id": bid, "data_ref_id": "terminal", "subprotocol": TERMINAL}))
        .await?;
    let ticket = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(t["ticket"].as_str().unwrap_or(""))
        .map_err(|e| format!("Rex ticket: {e}"))?;
    let mut data = websocket(&addr, "/api/data", TERMINAL).await?;
    let mut hello = vec![0x01u8];
    hello.extend_from_slice(&ticket);
    data.send(Message::binary(hello)).await.map_err(|e| e.to_string())?;
    let nonce = match tokio::time::timeout(Duration::from_secs(5), data.next()).await {
        Ok(Some(Ok(Message::Binary(b)))) if b.len() == 32 && b[0] == 0x81 => u64::from_le_bytes(b[24..32].try_into().unwrap()),
        Ok(Some(Ok(Message::Binary(b)))) if b.len() >= 2 && b[0] == 0x82 => return Err(format!("Rex refused the connection (0x{:02x})", b[1])),
        _ => return Err("Rex's terminal data didn't answer".into()),
    };

    let (close_tx, mut close_rx) = oneshot::channel::<()>();
    {
        let mut views = link.views.lock().unwrap();
        if let Some(old) = views.remove(&key) {
            if let Some(c) = old.close {
                let _ = c.send(());
            }
        }
        let typing = Arc::new(Mutex::new(()));
        views.insert(key.clone(), View { server, session_id: sid.clone(), block_id: bid.clone(), close: Some(close_tx), typing });
    }

    let marker = format!("\x1b_rex1;{nonce};").into_bytes();
    let exited_marker = [marker.as_slice(), b"{\"type\":\"child_exited\""].concat();
    tauri::async_runtime::spawn(async move {
        // The stream starts with a snapshot in Ghostty's own format, which xterm.js can't read;
        // the first Rex message ends it. The screen comes from `format` instead.
        let mut snapshot = Some(Vec::new());
        let mut scanner = OscScanner::default();
        let mut tail: Vec<u8> = Vec::new();
        let mut ended = false; // the program exited, or the block closed
        let mut asked = false; // Roost stopped showing it
        loop {
            tokio::select! {
                _ = &mut close_rx => {
                    let _ = data.close(Some(CloseFrame { code: CloseCode::Normal, reason: "".into() })).await;
                    asked = true;
                    break;
                }
                msg = data.next() => match msg {
                    Some(Ok(Message::Binary(b))) => {
                        let mut chunk = b.to_vec();
                        if let Some(buf) = snapshot.as_mut() {
                            buf.extend_from_slice(&chunk);
                            let Some(at) = find(buf, &marker) else { continue };
                            chunk = buf.split_off(at);
                            snapshot = None;
                            let shown = screen(&ctl, &sid, &bid).await;
                            if on_data.send(InvokeResponseBody::Raw(shown.into_bytes())).is_err() {
                                break;
                            }
                        }
                        for payload in scanner.feed(&chunk) {
                            if !payload.starts_with('?') {
                                let _ = app.emit("term-status", StatusEvent { key: key.clone(), fields: parse_fields(&payload) });
                            }
                        }
                        tail.extend_from_slice(&chunk);
                        if tail.len() > 16384 {
                            let cut = tail.len() - 8192;
                            tail.drain(..cut);
                        }
                        if on_data.send(InvokeResponseBody::Raw(chunk)).is_err() {
                            break;
                        }
                        if find(&tail, &exited_marker).is_some() {
                            ended = true;
                            break;
                        }
                    }
                    Some(Ok(Message::Close(f))) => {
                        ended = f.map(|f| u16::from(f.code) == 4000).unwrap_or(false);
                        break;
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                }
            }
        }
        if asked {
            return;
        }
        app.state::<Link>().views.lock().unwrap().remove(&key);
        if ended {
            // The program ended: close its terminal in Rex too, as Roost's own terminals do.
            let _ = close_block(&ctl, &sid, &bid).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            let resume = resume_id(&String::from_utf8_lossy(&tail));
            let _ = app.emit("term-exit", ExitEvent { key, resume });
        } else {
            // The connection dropped (the server restarted, say): the page attaches again.
            let _ = app.emit("rex-lost", KeyEvent { key });
        }
    });
    Ok(())
}

/// Stop showing a Rex terminal. It keeps running in Rex.
#[tauri::command]
pub fn rex_detach(link: State<'_, Link>, key: String) {
    if let Some(mut v) = link.views.lock().unwrap().remove(&key) {
        if let Some(c) = v.close.take() {
            let _ = c.send(());
        }
    }
}

/// Type into a Rex terminal shown in Roost.
#[tauri::command]
pub async fn rex_write(link: State<'_, Link>, key: String, data: String) -> Result<(), String> {
    let Some((server, sid, bid, typing)) = link.view(&key) else { return Ok(()) };
    let _turn = typing.lock().await;
    let (ctl, _) = link.ctl(&server).await?;
    ctl.block("com.superlogical.terminal.write", &sid, &bid, json!({"data": data})).await.map(|_| ())
}

#[tauri::command]
pub async fn rex_resize(link: State<'_, Link>, key: String, cols: u16, rows: u16) -> Result<(), String> {
    let Some((server, sid, bid, _)) = link.view(&key) else { return Ok(()) };
    let (ctl, _) = link.ctl(&server).await?;
    // Another Rex app may have taken the block (and sized it for itself): take it back.
    ctl.call("session.own_block", json!({"session_id": sid, "block_ids": [bid], "mode": "take"})).await?;
    ctl.block("com.superlogical.terminal.resize", &sid, &bid, json!({"columns": cols, "rows": rows})).await.map(|_| ())
}
