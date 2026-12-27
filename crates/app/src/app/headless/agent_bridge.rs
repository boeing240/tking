//! Agent-mode bridge: `context.pane` reports the full pane size, so the
//! agent's TUI fills a maximized window instead of falling back to 80x24.

use std::sync::mpsc;

use tking_core::Value;
use winit::dpi::PhysicalSize;

use super::{Child, READY_ECHO_SCRIPT, TestWindow, pane_has_line};
use crate::app::bridge;

#[test]
fn agent_bridge_context_pane_reports_the_pane_size() {
    let mut child = Child::start("tking-agent-bridge", READY_ECHO_SCRIPT);
    let pane = child.state.workspace.focused_pane();
    child.wait_for("shell ready", |state| pane_has_line(state, pane, "ready"));
    // A maximized window: the agent pane is larger than the 80x24 fallback.
    let size = PhysicalSize::new(1400, 900);
    child.state.window = std::sync::Arc::new(TestWindow::new(size));
    child.state.resized(size);
    let (cols, rows) = child.state.surfaces[&pane].session.size().unwrap();
    assert!(
        cols > 80 && rows > 24,
        "the pane is larger than 80x24: {cols}x{rows}"
    );

    child.state.enter_agent_mode(pane);
    assert!(child.state.agent_panes.contains_key(&pane));
    let endpoint = child.state.ensure_agent_bridge(pane).unwrap();
    let (reply_tx, reply_rx) = mpsc::channel();
    child.state.handle_bridge(
        pane,
        bridge::BridgeRequest {
            id: 1,
            method: "hello".to_owned(),
            params: Value::Object(vec![
                ("token".to_owned(), Value::String(endpoint.token.clone())),
                ("api".to_owned(), Value::Number(2.0)),
            ]),
        },
        reply_tx,
    );
    let hello = reply_rx.try_recv().expect("hello reply");
    let permissions = hello
        .get("result")
        .and_then(|result| result.get("permissions"))
        .and_then(Value::as_array)
        .expect("hello permissions");
    assert!(
        permissions
            .iter()
            .any(|permission| permission.as_str() == Some("terminal.read")),
        "agent-mode bridge may read its pane context: {permissions:?}"
    );

    let (reply_tx, reply_rx) = mpsc::channel();
    child.state.handle_bridge(
        pane,
        bridge::BridgeRequest {
            id: 2,
            method: "context.pane".to_owned(),
            params: Value::Object(Vec::new()),
        },
        reply_tx,
    );
    let reply = reply_rx.try_recv().expect("context.pane reply");
    assert!(
        reply.get("error").is_none(),
        "context.pane is allowed: {reply}"
    );
    let result = reply.get("result").expect("context.pane result");
    assert_eq!(
        result.get("cols").and_then(Value::as_u64),
        Some(cols as u64),
        "{reply}"
    );
    assert_eq!(
        result.get("rows").and_then(Value::as_u64),
        Some(rows as u64),
        "{reply}"
    );
    child.finish();
}
