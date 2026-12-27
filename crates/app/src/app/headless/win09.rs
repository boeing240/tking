//! WIN-09: different windows can have the same pane ID.

use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, Instant};

use super::{Child, READY_ECHO_SCRIPT, pane_has_line, type_text};
use crate::app::{PaneEvent, Role, UserEvent, dispatch_pane_event};

#[test]
fn win_09_local_pty_output_and_exit_belong_to_the_originating_window() {
    let mut main = Child::start("tking-win09-main", READY_ECHO_SCRIPT);
    let mut quick = Child::start("tking-win09-quick", READY_ECHO_SCRIPT);
    quick.state.role = Role::Quick;
    let pane = main.state.workspace.focused_pane();
    assert_eq!(quick.state.workspace.focused_pane(), pane);
    main.wait_for("main ready", |state| pane_has_line(state, pane, "ready"));
    quick.wait_for("quick ready", |state| pane_has_line(state, pane, "ready"));
    // Feed quick's response through the dispatcher until it or the wrong
    // window shows our marker. Closing ConPTY then gives the reader a real EOF.
    type_text(&mut quick.state, "ok\r");

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut main_got_output = false;
    let mut quick_got_output = false;
    loop {
        let event = quick
            .rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("quick PTY event");
        let UserEvent::Pane(target, event) = event else {
            panic!("unexpected event from quick terminal");
        };
        assert_eq!(target.pane, pane);
        let exited = matches!(event, PaneEvent::Exited);
        // Put main first to make the collision deterministic.
        dispatch_pane_event([&mut main.state, &mut quick.state], target, event);
        main_got_output |= pane_has_line(&mut main.state, pane, "got:ok");
        quick_got_output |= pane_has_line(&mut quick.state, pane, "got:ok");
        if (main_got_output || quick_got_output)
            && let Some(pty) = quick.state.surfaces.get_mut(&pane).unwrap().pty.take()
        {
            quick.state.reaper.pty(pty);
        }
        if exited {
            break;
        }
    }

    let quick_result = (quick_got_output, quick.state.surfaces[&pane].exited);
    let quick_target = quick.state.pane_target(pane);
    quick.finish();
    // A queued notification for a gone window must not have a fallback.
    dispatch_pane_event([&mut main.state], quick_target, PaneEvent::Exited);
    let main_result = (main_got_output, main.state.surfaces[&pane].exited);
    main.finish();
    assert_eq!(main_result, (false, false), "main got a quick PTY event");
    assert_eq!(quick_result, (true, true), "quick missed its PTY event");
}

#[test]
fn win_09_local_bridge_request_command_and_close_belong_to_the_originating_window() {
    let mut main = Child::start("tking-win09-bridge-main", READY_ECHO_SCRIPT);
    let mut quick = Child::start("tking-win09-bridge-quick", READY_ECHO_SCRIPT);
    quick.state.role = Role::Quick;
    let pane = main.state.workspace.focused_pane();
    assert_eq!(quick.state.workspace.focused_pane(), pane);
    main.wait_for("main ready", |state| pane_has_line(state, pane, "ready"));
    quick.wait_for("quick ready", |state| pane_has_line(state, pane, "ready"));
    // Drive both bridge-equipped states even though the quick UI does not
    // expose agent mode. This also covers PTY extension surfaces' callbacks.
    main.state.enter_agent_mode(pane);
    quick.state.enter_agent_mode(pane);
    let endpoint = quick.state.bridges[&pane].endpoint().clone();
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&endpoint.pipe)
        .expect("quick pipe");

    fn route_next(main: &mut Child, quick: &mut Child, expected: fn(&PaneEvent) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let UserEvent::Pane(target, event) = quick
                .rx
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("quick pane event")
            else {
                panic!("unexpected event from quick terminal");
            };
            let done = expected(&event);
            dispatch_pane_event([&mut main.state, &mut quick.state], target, event);
            if done {
                break;
            }
        }
    }

    writeln!(
        pipe,
        r#"{{"id":1,"method":"hello","params":{{"token":"{}","api":2}}}}"#,
        endpoint.token
    )
    .unwrap();
    route_next(&mut main, &mut quick, |e| {
        matches!(e, PaneEvent::Bridge { .. })
    });
    assert!(quick.state.agent_target(pane).is_some());
    assert!(main.state.agent_target(pane).is_none());
    assert!(main.state.bridges.contains_key(&pane));

    writeln!(
        pipe,
        r#"{{"command":"agent.frame","params":{{"ansi":"\u001b[1;1Hquick frame"}}}}"#
    )
    .unwrap();
    route_next(&mut main, &mut quick, |e| {
        matches!(e, PaneEvent::BridgeCommand(_))
    });
    assert!(pane_has_line(&mut quick.state, pane, "quick frame"));
    assert!(!pane_has_line(&mut main.state, pane, "quick frame"));

    drop(pipe);
    route_next(&mut main, &mut quick, |e| {
        matches!(e, PaneEvent::BridgeClosed)
    });
    assert!(!quick.state.bridges.contains_key(&pane));
    assert!(!quick.state.agent_panes.contains_key(&pane));
    assert!(main.state.bridges.contains_key(&pane));
    assert!(main.state.agent_panes.contains_key(&pane));
    quick.finish();
    main.finish();
}
