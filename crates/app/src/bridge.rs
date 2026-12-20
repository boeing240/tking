//! The host bridge for extension surfaces.
//!
//! Every extension surface gets a private named pipe carrying line-delimited
//! JSON. One thread owns the pipe: it polls for requests and hands them to
//! the UI thread through a reply channel, and writes the replies and the
//! events the UI thread queues for the extension. A synchronous Windows named
//! pipe cannot have a `WriteFile` and a `ReadFile` pending on the same handle
//! at once (the write blocks or fails with `ERROR_PIPE_CLOSING`), so the
//! thread reads only when `PeekNamedPipe` reports data waiting.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tking_core::PaneId;
use tking_core::extension::{API_VERSION, Manifest, Surface, allows, known_method};
use tking_core::json::Value;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE};
use windows::Win32::Storage::FileSystem::{PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
use windows::Win32::System::IO::CancelIoEx;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
    PeekNamedPipe,
};
use windows::core::PCWSTR;

/// The events an extension may subscribe to.
pub const EVENTS: [&str; 4] = [
    "command_finished",
    "focus_changed",
    "pane_closed",
    "theme_changed",
];

/// The longest request line accepted from an extension.
const MAX_LINE: usize = 1 << 20;

static NEXT_ENDPOINT: AtomicU64 = AtomicU64::new(1);

/// Where an extension connects and the secret it must present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub pipe: String,
    pub token: String,
}

impl Endpoint {
    /// A fresh pipe name and a 32-hex token derived from the process id,
    /// the clock and a counter.
    pub fn new() -> Endpoint {
        let counter = NEXT_ENDPOINT.fetch_add(1, Ordering::Relaxed);
        let token = new_token(counter);
        let pipe = format!(
            r"\\.\pipe\tking-ext-{}-{}-{}",
            std::process::id(),
            counter,
            &token[..8]
        );
        Endpoint { pipe, token }
    }
}

impl Default for Endpoint {
    fn default() -> Endpoint {
        Endpoint::new()
    }
}

/// One parsed bridge request.
#[derive(Debug, Clone, PartialEq)]
pub struct BridgeRequest {
    pub id: u64,
    pub method: String,
    pub params: Value,
}

/// Parse one request line.
pub fn parse_request(line: &str) -> Result<BridgeRequest, String> {
    let value = Value::parse(line).map_err(|err| format!("bad request: {err}"))?;
    if value.as_object().is_none() {
        return Err("bad request: not an object".to_owned());
    }
    let id = value
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| "bad request: missing id".to_owned())?;
    let method = value
        .get("method")
        .and_then(Value::as_str)
        .ok_or_else(|| "bad request: missing method".to_owned())?
        .to_owned();
    let params = match value.get("params") {
        None | Some(Value::Null) => Value::Object(Vec::new()),
        Some(Value::Object(_)) => value
            .get("params")
            .cloned()
            .unwrap_or(Value::Object(Vec::new())),
        Some(_) => return Err("bad request: params must be an object".to_owned()),
    };
    Ok(BridgeRequest { id, method, params })
}

/// One parsed bridge command pushed by an extension (no `id`, no reply).
#[derive(Debug, Clone, PartialEq)]
pub struct BridgeCommand {
    pub command: String,
    pub params: Value,
}

/// Parse one command line: `{"command":"...","params":{...}}`.
pub fn parse_command(line: &str) -> Result<BridgeCommand, String> {
    let value = Value::parse(line).map_err(|err| format!("bad command: {err}"))?;
    if value.as_object().is_none() {
        return Err("bad command: not an object".to_owned());
    }
    let command = value
        .get("command")
        .and_then(Value::as_str)
        .ok_or_else(|| "bad command: missing command".to_owned())?
        .to_owned();
    let params = match value.get("params") {
        None | Some(Value::Null) => Value::Object(Vec::new()),
        Some(Value::Object(_)) => value
            .get("params")
            .cloned()
            .unwrap_or(Value::Object(Vec::new())),
        Some(_) => return Err("bad command: params must be an object".to_owned()),
    };
    Ok(BridgeCommand { command, params })
}

/// `{"id":N,"result":...}`.
pub fn reply_value(id: u64, result: Value) -> Value {
    Value::Object(vec![
        ("id".to_owned(), Value::Number(id as f64)),
        ("result".to_owned(), result),
    ])
}

/// `{"id":N,"error":"..."}`; `id` may be null when the request did not parse.
pub fn error_value(id: Option<u64>, message: &str) -> Value {
    Value::Object(vec![
        (
            "id".to_owned(),
            id.map(|id| Value::Number(id as f64)).unwrap_or(Value::Null),
        ),
        ("error".to_owned(), Value::String(message.to_owned())),
    ])
}

/// `{"event":"...","params":...}`.
pub fn event_value(name: &str, params: Value) -> Value {
    Value::Object(vec![
        ("event".to_owned(), Value::String(name.to_owned())),
        ("params".to_owned(), params),
    ])
}

/// Read a required string field from request params.
pub fn required_string(params: &Value, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("`{key}` must be a string"))
}

/// The optional `pane` field of a request.
pub fn params_pane(params: &Value) -> Result<Option<PaneId>, String> {
    match params.get("pane") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => {
            let id = value
                .as_u64()
                .ok_or_else(|| "`pane` must be a number".to_owned())?;
            let id = u32::try_from(id).map_err(|_| "`pane` is out of range".to_owned())?;
            Ok(Some(PaneId(id)))
        }
    }
}

/// Parse `dialog.choose` params: optional title, a message and non-empty options.
pub fn choose_params(params: &Value) -> Result<(String, String, Vec<String>), String> {
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("tking extension")
        .to_owned();
    let message = required_string(params, "message")?;
    let items = params
        .get("options")
        .and_then(Value::as_array)
        .ok_or_else(|| "`options` must be an array".to_owned())?;
    let mut options = Vec::new();
    for item in items {
        let label = item
            .as_str()
            .ok_or_else(|| "`options` entries must be strings".to_owned())?;
        options.push(label.to_owned());
    }
    if options.is_empty() {
        return Err("`options` must not be empty".to_owned());
    }
    Ok((title, message, options))
}

/// The bytes `pane.keys` sends for a chord.
pub fn key_bytes(chord: &str) -> Result<Vec<u8>, String> {
    let lower = chord.trim().to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("ctrl+") {
        let bytes = rest.as_bytes();
        if bytes.len() == 1 && bytes[0].is_ascii_lowercase() {
            return Ok(vec![bytes[0] & 0x1f]);
        }
        return Err(format!("unknown key `{chord}`"));
    }
    match lower.as_str() {
        "enter" | "return" => Ok(b"\r".to_vec()),
        "escape" | "esc" => Ok(b"\x1b".to_vec()),
        "tab" => Ok(b"\t".to_vec()),
        "up" => Ok(b"\x1b[A".to_vec()),
        "down" => Ok(b"\x1b[B".to_vec()),
        "right" => Ok(b"\x1b[C".to_vec()),
        "left" => Ok(b"\x1b[D".to_vec()),
        _ => Err(format!("unknown key `{chord}`")),
    }
}

fn new_token(counter: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(std::process::id().to_le_bytes());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    hasher.update(now.as_nanos().to_le_bytes());
    hasher.update(counter.to_le_bytes());
    let digest = hasher.finalize();
    digest
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The server end of one surface's pipe.
pub struct Bridge {
    pipe: Option<Arc<Pipe>>,
    endpoint: Endpoint,
    manifest: Manifest,
    surface: Surface,
    authenticated: bool,
    subscriptions: HashSet<String>,
    /// Panes this extension opened and may close again.
    opened: HashSet<PaneId>,
    close: Arc<AtomicBool>,
    events: mpsc::Sender<Value>,
}

impl Bridge {
    /// Create the pipe and start its I/O thread.
    pub fn start(
        endpoint: Endpoint,
        manifest: &Manifest,
        surface: &Surface,
        on_request: impl Fn(BridgeRequest, mpsc::Sender<Value>) + Send + Sync + 'static,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Bridge, String> {
        Self::start_with_commands(endpoint, manifest, surface, on_request, |_| {}, on_closed)
    }

    /// Like [`Bridge::start`], with a handler for commands the extension
    /// pushes on its own (`{"command":...}`, no reply). The handler only
    /// runs after a `hello` reply succeeded on this pipe.
    pub fn start_with_commands(
        endpoint: Endpoint,
        manifest: &Manifest,
        surface: &Surface,
        on_request: impl Fn(BridgeRequest, mpsc::Sender<Value>) + Send + Sync + 'static,
        on_command: impl Fn(BridgeCommand) + Send + Sync + 'static,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Bridge, String> {
        let name = wide(&endpoint.pipe);
        // SAFETY: `name` is a valid NUL-terminated string and the sizes are
        // plain numbers.
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                64 * 1024,
                64 * 1024,
                0,
                None,
            )
        };
        if handle.is_invalid() {
            return Err("cannot create the extension bridge pipe".to_owned());
        }
        let pipe = Arc::new(Pipe {
            handle,
            closed: AtomicBool::new(false),
        });
        let close = Arc::new(AtomicBool::new(false));
        let (events, receiver) = mpsc::channel::<Value>();
        {
            let pipe = pipe.clone();
            let close = close.clone();
            let on_request = Arc::new(on_request);
            let on_command = Arc::new(on_command);
            let on_closed = Arc::new(on_closed);
            thread::spawn(move || serve(pipe, close, on_request, on_command, on_closed, receiver));
        }
        Ok(Bridge {
            pipe: Some(pipe),
            endpoint,
            manifest: manifest.clone(),
            surface: surface.clone(),
            authenticated: false,
            subscriptions: HashSet::new(),
            opened: HashSet::new(),
            close,
            events,
        })
    }

    /// The manifest this surface was started from.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The pipe name and token this bridge listens on.
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// The surface this bridge belongs to.
    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    /// Check `hello { token, api }`; marks the bridge authenticated.
    pub fn authenticate(&mut self, params: &Value) -> Result<(), String> {
        let token = params
            .get("token")
            .and_then(Value::as_str)
            .ok_or_else(|| "hello needs a token".to_owned())?;
        let api = params
            .get("api")
            .and_then(Value::as_u64)
            .ok_or_else(|| "hello needs an api".to_owned())?;
        if token != self.endpoint.token {
            return Err("bad token".to_owned());
        }
        if api != u64::from(API_VERSION) {
            return Err(format!("unsupported api {api}"));
        }
        self.authenticated = true;
        Ok(())
    }

    /// Whether the handshake happened and the manifest allows `method`.
    pub fn authorize(&self, method: &str) -> Result<(), String> {
        if !self.authenticated {
            return Err("handshake required".to_owned());
        }
        if !known_method(method) {
            return Err(format!("unknown method `{method}`"));
        }
        if !allows(method, &self.manifest.permissions) {
            return Err("permission denied".to_owned());
        }
        Ok(())
    }

    /// Replace the subscription set; returns the accepted event names.
    pub fn set_subscriptions(&mut self, events: Vec<String>) -> Result<Vec<String>, String> {
        let mut accepted = Vec::new();
        for name in events {
            if !EVENTS.contains(&name.as_str()) {
                return Err(format!("unknown event `{name}`"));
            }
            if !accepted.contains(&name) {
                accepted.push(name);
            }
        }
        self.subscriptions = accepted.iter().cloned().collect();
        Ok(accepted)
    }

    /// Whether this extension subscribed to `event`.
    pub fn wants(&self, event: &str) -> bool {
        self.subscriptions.contains(event)
    }

    /// Queue an event for the extension.
    pub fn send_event(&self, name: &str, params: Value) {
        let _ = self.events.send(event_value(name, params));
    }

    /// Queue a push command for the extension (`{"command":...,"params":...}`):
    /// the reverse direction, for example user input for an agent-mode pane.
    /// `command_line` is the complete line built by [`crate::agent_input`].
    pub fn send_command(&self, line: Value) {
        let _ = self.events.send(line);
    }

    /// Panes this extension opened and may close.
    pub fn opened(&self) -> &HashSet<PaneId> {
        &self.opened
    }

    pub fn opened_insert(&mut self, pane: PaneId) {
        self.opened.insert(pane);
    }

    pub fn opened_remove(&mut self, pane: PaneId) -> bool {
        self.opened.remove(&pane)
    }

    /// Mark the pipe closed; the reader exits after its current reply.
    pub fn close(&self) {
        self.close.store(true, Ordering::Relaxed);
        if let Some(pipe) = &self.pipe {
            pipe.close();
        }
    }

    /// Whether this bridge has stopped serving (its reader exited or
    /// [`Bridge::close`] ran).
    pub fn is_closed(&self) -> bool {
        self.close.load(Ordering::Relaxed)
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.close();
    }
}

struct Pipe {
    handle: HANDLE,
    closed: AtomicBool,
}

// SAFETY: the handle is owned by this wrapper and only used by the bridge's
// single I/O thread.
unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}

impl Pipe {
    /// Write one line; `false` once the pipe cannot take it.
    fn write_line(&self, value: &Value) -> bool {
        let mut line = value.to_string();
        line.push('\n');
        let mut written = 0u32;
        // SAFETY: the pipe handle is open and the buffer outlives the call.
        let outcome =
            unsafe { WriteFile(self.handle, Some(line.as_bytes()), Some(&mut written), None) };
        outcome.is_ok() && written as usize == line.len()
    }
}

impl Pipe {
    /// Mark the pipe closed and abort I/O pending on it, so a thread blocked
    /// in a synchronous read or write returns. The handle itself is closed by
    /// [`Drop`], once the last holder is gone: closing it while another thread
    /// waits in `ReadFile` would block the caller (the UI thread when a pane
    /// closes) until the extension happens to write something.
    fn close(&self) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            // SAFETY: the handle stays open until every `Arc<Pipe>` is gone;
            // `CancelIoEx` only aborts I/O pending on it.
            unsafe {
                let _ = CancelIoEx(self.handle, None);
            }
        }
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.close();
        // SAFETY: no other holder of the pipe remains, so no read or write is
        // pending and closing the handle cannot wait.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

fn serve(
    pipe: Arc<Pipe>,
    close: Arc<AtomicBool>,
    on_request: Arc<dyn Fn(BridgeRequest, mpsc::Sender<Value>) + Send + Sync>,
    on_command: Arc<dyn Fn(BridgeCommand) + Send + Sync>,
    on_closed: Arc<dyn Fn() + Send + Sync>,
    events: mpsc::Receiver<Value>,
) {
    // The reader sees the outcome of the `hello` reply it writes itself: a
    // line with `result` marks the pipe authenticated for commands.
    let mut authenticated = false;
    // SAFETY: the handle was just created by `CreateNamedPipeW`.
    let connected = unsafe { ConnectNamedPipe(pipe.handle, None) }.is_ok()
        // SAFETY: reports the last call's error.
        || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
    if !connected {
        close.store(true, Ordering::Relaxed);
        on_closed();
        return;
    }
    let mut pending: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 8192];
    'read: loop {
        if close.load(Ordering::Relaxed) {
            break;
        }
        // Events and push commands queued by the UI thread go out first.
        loop {
            match events.try_recv() {
                Ok(value) => {
                    if !pipe.write_line(&value) {
                        break 'read;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break 'read,
            }
        }
        // Read only what is already waiting: a pending `ReadFile` would
        // block the next write on this handle.
        let mut available = 0u32;
        // SAFETY: the handle is open for as long as `pipe` is alive.
        if unsafe { PeekNamedPipe(pipe.handle, None, 0, None, Some(&mut available), None) }.is_err()
        {
            break;
        }
        if available == 0 {
            thread::sleep(Duration::from_millis(2));
            continue;
        }
        let mut read = 0u32;
        // SAFETY: the buffer is valid and the pipe has bytes waiting.
        match unsafe { ReadFile(pipe.handle, Some(&mut buffer), Some(&mut read), None) } {
            Ok(()) if read > 0 => {
                pending.extend_from_slice(&buffer[..read as usize]);
                while let Some(pos) = pending.iter().position(|&byte| byte == b'\n') {
                    let line: Vec<u8> = pending.drain(..=pos).collect();
                    let text = String::from_utf8_lossy(&line[..line.len() - 1]);
                    let text = text.trim_end_matches('\r').trim();
                    if text.is_empty() {
                        continue;
                    }
                    if let Ok(command) = parse_command(text) {
                        // Commands carry no reply; unauthenticated or
                        // malformed ones are dropped silently.
                        if authenticated {
                            on_command(command);
                        }
                        continue;
                    }
                    match parse_request(text) {
                        Ok(request) => {
                            let (reply_tx, reply_rx) = mpsc::channel();
                            on_request(request, reply_tx);
                            let Ok(value) = reply_rx.recv() else {
                                break 'read;
                            };
                            // A successful `hello` answers an object result;
                            // only then do commands from this pipe count.
                            if value.as_object().is_some_and(|fields| {
                                fields.iter().any(|(key, result)| {
                                    key == "result" && result.as_object().is_some()
                                })
                            }) {
                                authenticated = true;
                            }
                            if !pipe.write_line(&value) || close.load(Ordering::Relaxed) {
                                break 'read;
                            }
                        }
                        Err(_) => {
                            if !pipe.write_line(&error_value(None, "bad request")) {
                                break 'read;
                            }
                        }
                    }
                }
                if pending.len() > MAX_LINE {
                    break;
                }
            }
            _ => break,
        }
    }
    close.store(true, Ordering::Relaxed);
    on_closed();
}

/// Reads one line from a pipe client before `timeout` passes: `PeekNamedPipe`
/// keeps the deadline real instead of blocking in `read` forever.
#[cfg(test)]
pub(crate) fn read_line_within(file: &mut std::fs::File, timeout: Duration) -> String {
    use std::io::Read;
    use std::os::windows::io::AsRawHandle;
    let handle = HANDLE(file.as_raw_handle());
    let deadline = std::time::Instant::now() + timeout;
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while std::time::Instant::now() < deadline {
        let mut available = 0u32;
        // SAFETY: the handle stays open for the whole call.
        if unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut available), None) }.is_err() {
            break;
        }
        if available == 0 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }
        if file.read(&mut byte).unwrap_or(0) == 0 || byte[0] == b'\n' {
            break;
        }
        line.push(byte[0]);
    }
    String::from_utf8_lossy(&line).to_string()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_parse_and_reject_bad_lines() {
        let request = parse_request(r#"{"id":7,"method":"context.pane","params":{}}"#).unwrap();
        assert_eq!(request.id, 7);
        assert_eq!(request.method, "context.pane");
        assert_eq!(request.params.get("pane"), None);
        let request = parse_request(r#"{"id":1,"method":"notify"}"#).unwrap();
        assert_eq!(request.params, Value::Object(Vec::new()));
        assert!(parse_request("not json").is_err());
        assert!(parse_request(r#"{"id":1}"#).is_err());
        assert!(parse_request(r#"{"id":1,"method":"notify","params":[]}"#).is_err());
        assert!(parse_request(r#"{"id":"x","method":"notify"}"#).is_err());
    }

    #[test]
    fn replies_and_events_have_the_wire_shape() {
        let reply = reply_value(3, Value::Bool(true)).to_string();
        assert_eq!(reply, r#"{"id":3,"result":true}"#);
        let error = error_value(None, "bad request").to_string();
        assert_eq!(error, r#"{"id":null,"error":"bad request"}"#);
        let event = event_value("pane_closed", Value::Object(Vec::new())).to_string();
        assert_eq!(event, r#"{"event":"pane_closed","params":{}}"#);
    }

    #[test]
    fn tokens_are_32_hex_and_endpoints_differ() {
        let first = Endpoint::new();
        let second = Endpoint::new();
        assert_eq!(first.token.len(), 32);
        assert!(first.token.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(first.token, second.token);
        assert_ne!(first.pipe, second.pipe);
        assert!(first.pipe.starts_with(r"\\.\pipe\tking-ext-"));
    }

    #[test]
    fn key_chords_become_fixed_bytes() {
        assert_eq!(key_bytes("ctrl+c").unwrap(), vec![0x03]);
        assert_eq!(key_bytes("Ctrl+A").unwrap(), vec![0x01]);
        assert_eq!(key_bytes("enter").unwrap(), b"\r");
        assert_eq!(key_bytes("escape").unwrap(), b"\x1b");
        assert_eq!(key_bytes("tab").unwrap(), b"\t");
        assert_eq!(key_bytes("up").unwrap(), b"\x1b[A");
        assert_eq!(key_bytes("down").unwrap(), b"\x1b[B");
        assert_eq!(key_bytes("right").unwrap(), b"\x1b[C");
        assert_eq!(key_bytes("left").unwrap(), b"\x1b[D");
        assert!(key_bytes("ctrl+1").is_err());
        assert!(key_bytes("f13").is_err());
    }

    #[test]
    fn choose_params_require_a_message_and_options() {
        let params = Value::Object(vec![
            ("message".to_owned(), Value::String("Pick one".to_owned())),
            (
                "options".to_owned(),
                Value::Array(vec![
                    Value::String("Allow once".to_owned()),
                    Value::String("Deny".to_owned()),
                ]),
            ),
        ]);
        let (title, message, options) = choose_params(&params).unwrap();
        assert_eq!(title, "tking extension");
        assert_eq!(message, "Pick one");
        assert_eq!(options, vec!["Allow once".to_owned(), "Deny".to_owned()]);

        let empty = Value::Object(vec![
            ("message".to_owned(), Value::String("Pick".to_owned())),
            ("options".to_owned(), Value::Array(Vec::new())),
        ]);
        assert_eq!(
            choose_params(&empty).unwrap_err(),
            "`options` must not be empty"
        );
        let missing = Value::Object(vec![(
            "options".to_owned(),
            Value::Array(vec![Value::String("A".to_owned())]),
        )]);
        assert_eq!(
            choose_params(&missing).unwrap_err(),
            "`message` must be a string"
        );
        let bad_item = Value::Object(vec![
            ("message".to_owned(), Value::String("Pick".to_owned())),
            ("options".to_owned(), Value::Array(vec![Value::Number(1.0)])),
        ]);
        assert_eq!(
            choose_params(&bad_item).unwrap_err(),
            "`options` entries must be strings"
        );
    }

    #[test]
    fn pane_param_parses_numbers_only() {
        let params = Value::Object(vec![("pane".to_owned(), Value::Number(4.0))]);
        assert_eq!(params_pane(&params).unwrap(), Some(PaneId(4)));
        let params = Value::Object(vec![("pane".to_owned(), Value::String("4".to_owned()))]);
        assert!(params_pane(&params).is_err());
        let params = Value::Object(vec![("pane".to_owned(), Value::Null)]);
        assert_eq!(params_pane(&params).unwrap(), None);
    }

    #[test]
    fn dropping_a_bridge_with_a_silent_client_does_not_block() {
        use std::time::Duration;

        let manifest = tking_core::parse_manifest(
            r#"{
                "id": "echo",
                "name": "Echo",
                "version": "0.1.0",
                "api": 2,
                "min_tking": "0.10.0",
                "permissions": [],
                "surfaces": [{"id": "echo", "title": "Echo", "program": "echo.ps1"}]
            }"#,
        )
        .unwrap();
        let surface = manifest.surface(None).unwrap().clone();
        let endpoint = Endpoint::new();
        let bridge =
            Bridge::start(endpoint.clone(), &manifest, &surface, |_, _| {}, || {}).unwrap();
        // The client connects and stays quiet, so the bridge reader sits in
        // `ReadFile` while the pane closes.
        let client = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&endpoint.pipe)
            .unwrap();
        thread::sleep(Duration::from_millis(100));
        let (done, dropped) = mpsc::channel();
        let closer = thread::spawn(move || {
            drop(bridge);
            let _ = done.send(());
        });
        let outcome = dropped.recv_timeout(Duration::from_secs(2));
        drop(client);
        closer.join().unwrap();
        assert!(
            outcome.is_ok(),
            "dropping the bridge blocked on the reader's pending read"
        );
    }

    #[test]
    fn subscriptions_accept_known_events_only() {
        let manifest = tking_core::parse_manifest(
            r#"{
                "id": "echo",
                "name": "Echo",
                "version": "0.1.0",
                "api": 2,
                "min_tking": "0.10.0",
                "permissions": [],
                "surfaces": [{"id": "echo", "title": "Echo", "program": "echo.ps1"}]
            }"#,
        )
        .unwrap();
        let surface = manifest.surface(None).unwrap().clone();
        let endpoint = Endpoint::new();
        let mut bridge = Bridge {
            pipe: None,
            endpoint,
            manifest,
            surface,
            authenticated: false,
            subscriptions: HashSet::new(),
            opened: HashSet::new(),
            close: Arc::new(AtomicBool::new(false)),
            events: mpsc::channel().0,
        };
        assert_eq!(
            bridge.authorize("context.pane").unwrap_err(),
            "handshake required"
        );
        let bad = Value::Object(vec![
            ("token".to_owned(), Value::String("nope".to_owned())),
            ("api".to_owned(), Value::Number(2.0)),
        ]);
        assert_eq!(bridge.authenticate(&bad).unwrap_err(), "bad token");
        let old_api = Value::Object(vec![
            (
                "token".to_owned(),
                Value::String(bridge.endpoint.token.clone()),
            ),
            ("api".to_owned(), Value::Number(1.0)),
        ]);
        assert_eq!(
            bridge.authenticate(&old_api).unwrap_err(),
            "unsupported api 1"
        );
        let good = Value::Object(vec![
            (
                "token".to_owned(),
                Value::String(bridge.endpoint.token.clone()),
            ),
            ("api".to_owned(), Value::Number(2.0)),
        ]);
        bridge.authenticate(&good).unwrap();
        assert_eq!(
            bridge.authorize("context.pane").unwrap_err(),
            "permission denied"
        );
        assert_eq!(
            bridge.authorize("bogus").unwrap_err(),
            "unknown method `bogus`"
        );
        let subscribed = bridge
            .set_subscriptions(vec!["pane_closed".to_owned(), "pane_closed".to_owned()])
            .unwrap();
        assert_eq!(subscribed, vec!["pane_closed".to_owned()]);
        assert!(bridge.wants("pane_closed"));
        assert!(!bridge.wants("focus_changed"));
        assert!(bridge.set_subscriptions(vec!["bogus".to_owned()]).is_err());
    }

    #[test]
    fn commands_parse_without_an_id() {
        let command = parse_command(r#"{"command":"agent.frame","params":{"ansi":"hi"}}"#).unwrap();
        assert_eq!(command.command, "agent.frame");
        assert_eq!(
            command.params.get("ansi").and_then(Value::as_str),
            Some("hi")
        );
        let command = parse_command(r#"{"command":"agent.exit"}"#).unwrap();
        assert_eq!(command.command, "agent.exit");
        assert_eq!(command.params, Value::Object(Vec::new()));
        assert!(parse_command("not json").is_err());
        assert!(parse_command(r#"{"id":1,"method":"notify"}"#).is_err());
        assert!(parse_command(r#"{"command":7}"#).is_err());
        assert!(parse_command(r#"{"command":"agent.exit","params":[]}"#).is_err());
    }

    fn echo_bridge() -> (Manifest, Surface) {
        let manifest = tking_core::parse_manifest(
            r#"{
                "id": "echo",
                "name": "Echo",
                "version": "0.1.0",
                "api": 2,
                "min_tking": "0.10.0",
                "permissions": [],
                "surfaces": [{"id": "echo", "title": "Echo", "program": "echo.ps1"}]
            }"#,
        )
        .unwrap();
        let surface = manifest.surface(None).unwrap().clone();
        (manifest, surface)
    }

    #[test]
    fn commands_reach_the_handler_only_after_hello() {
        use std::io::Write;
        use std::time::Duration;

        let (manifest, surface) = echo_bridge();
        let endpoint = Endpoint::new();
        let (commands_tx, commands) = mpsc::channel();
        let (requests_tx, request) = mpsc::channel();
        let bridge = Bridge::start_with_commands(
            endpoint.clone(),
            &manifest,
            &surface,
            move |request, reply| {
                let _ = requests_tx.send(request.id);
                // Mirror the real hello handler: object result, other
                // methods a bool.
                let result = if request.method == "hello" {
                    Value::Object(Vec::new())
                } else {
                    Value::Bool(true)
                };
                let _ = reply.send(reply_value(request.id, result));
            },
            move |command| {
                let _ = commands_tx.send(command);
            },
            || {},
        )
        .unwrap();
        let mut client = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&endpoint.pipe)
            .unwrap();
        let mut reader = client.try_clone().unwrap();
        let mut line = String::new();
        let mut read_line = |reader: &mut std::fs::File| {
            line.clear();
            let mut byte = [0u8; 1];
            use std::io::Read;
            loop {
                let n = reader.read(&mut byte).unwrap();
                if n == 0 || byte[0] == b'\n' {
                    break;
                }
                line.push(byte[0] as char);
            }
            line.clone()
        };

        // Before hello a command is dropped and gets no reply.
        client.write_all(b"{\"command\":\"agent.exit\"}\n").unwrap();
        assert!(commands.recv_timeout(Duration::from_millis(150)).is_err());

        let hello = format!(
            "{{\"id\":1,\"method\":\"hello\",\"params\":{{\"token\":\"{}\",\"api\":2}}}}\n",
            endpoint.token
        );
        client.write_all(hello.as_bytes()).unwrap();
        assert!(read_line(&mut reader).starts_with(r#"{"id":1,"result":"#));

        client
            .write_all(b"{\"command\":\"agent.frame\",\"params\":{\"ansi\":\"x\"}}\n")
            .unwrap();
        let command = commands.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(command.command, "agent.frame");
        assert_eq!(
            command.params.get("ansi").and_then(Value::as_str),
            Some("x")
        );

        // A request after the command still gets its reply.
        client
            .write_all(b"{\"id\":2,\"method\":\"notify\",\"params\":{\"message\":\"m\"}}\n")
            .unwrap();
        assert_eq!(read_line(&mut reader), r#"{"id":2,"result":true}"#);
        assert_eq!(request.recv_timeout(Duration::from_secs(2)).unwrap(), 1);
        drop(client);
        drop(bridge);
    }

    #[test]
    fn send_command_writes_an_agent_input_line() {
        use std::io::Read;
        use std::time::Duration;

        let (manifest, surface) = echo_bridge();
        let endpoint = Endpoint::new();
        let bridge = Bridge::start_with_commands(
            endpoint.clone(),
            &manifest,
            &surface,
            |_request, reply| {
                let _ = reply.send(reply_value(1, Value::Bool(true)));
            },
            |_| {},
            || {},
        )
        .unwrap();
        let mut client = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&endpoint.pipe)
            .unwrap();
        bridge.send_command(crate::agent_input::resize_command(80, 24));
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while byte[0] != b'\n' && std::time::Instant::now() < deadline {
            let n = client.read(&mut byte).unwrap();
            if n == 1 {
                line.push(byte[0]);
            }
        }
        let text = String::from_utf8(line).unwrap();
        assert_eq!(
            text.trim_end(),
            r#"{"command":"agent.input","params":{"kind":"resize","cols":80,"rows":24}}"#
        );
        drop(client);
        drop(bridge);
    }

    /// Push commands and events reach an extension whose pipe is idle (the
    /// I/O thread is polling, not parked in a read).
    #[test]
    fn push_commands_reach_an_idle_extension() {
        use std::io::Write;
        let (manifest, surface) = echo_bridge();
        let endpoint = Endpoint::new();
        let bridge = Bridge::start_with_commands(
            endpoint.clone(),
            &manifest,
            &surface,
            |request, reply| {
                let _ = reply.send(reply_value(request.id, Value::Bool(true)));
            },
            |_| {},
            || {},
        )
        .unwrap();
        let mut client = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&endpoint.pipe)
            .unwrap();
        let hello = format!(
            "{{\"id\":1,\"method\":\"hello\",\"params\":{{\"token\":\"{}\",\"api\":2}}}}",
            endpoint.token
        );
        writeln!(client, "{hello}").unwrap();
        let reply = read_line_within(&mut client, Duration::from_secs(2));
        assert!(reply.contains("result"), "{reply}");
        // Let the I/O thread go back to polling an empty pipe.
        std::thread::sleep(Duration::from_millis(100));
        bridge.send_command(crate::agent_input::resize_command(80, 24));
        let text = read_line_within(&mut client, Duration::from_secs(2));
        assert!(text.contains("agent.input"), "{text:?}");
        // An event written while the pipe is idle arrives too.
        std::thread::sleep(Duration::from_millis(100));
        bridge.send_event("theme_changed", Value::Object(Vec::new()));
        let text = read_line_within(&mut client, Duration::from_secs(2));
        assert!(text.contains("theme_changed"), "{text:?}");
        drop(client);
        drop(bridge);
    }
}
