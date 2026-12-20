//! `agent.input` push commands (keys, paste, resize for an agent-mode pane)
//! and the decoding of the commands an agent pushes back (`agent.frame`,
//! `agent.exit`). Pure encoding so the routing can be tested without a
//! window.

use tking_core::{GhosttyKey, KeyAction, KeyInput, Value};

/// The last ghostty key code (`GhosttyKey::Paste`). Values follow the W3C
/// `KeyboardEvent.code` order; every code in `0..=MAX_KEY` is a known key.
const MAX_KEY: i32 = 175;

/// `mods` bit for Ctrl, Alt, Shift and Super (`GhosttyMods`).
const MODS_SHIFT: u16 = 1 << 0;
const MODS_CTRL: u16 = 1 << 1;
const MODS_ALT: u16 = 1 << 2;
const MODS_SUPER: u16 = 1 << 3;

const ACTIONS: [(KeyAction, i32); 3] = [
    (KeyAction::Press, 1),
    (KeyAction::Release, 0),
    (KeyAction::Repeat, 2),
];

/// `{"command":"agent.input","params":{...}}` for one key event.
///
/// The wire key is the numeric `GhosttyKey`, so the agent can restore the
/// exact key without a name table. Release events are encoded too: a TUI that
/// tracks held keys sees them, one that ignores them drops the action.
pub fn key_command(input: &KeyInput) -> Value {
    let key = key_from_wire(input.key as i32).unwrap_or(GhosttyKey::Unidentified);
    let mods = input.mods & (MODS_SHIFT | MODS_CTRL | MODS_ALT | MODS_SUPER);
    let action = ACTIONS
        .iter()
        .find(|(known, _)| *known == input.action)
        .map_or(1, |(_, wire)| *wire);
    let unshifted = input
        .unshifted
        .map_or(Value::Null, |c| Value::String(c.to_string()));
    input_command(Value::Object(vec![
        ("kind".to_owned(), Value::String("key".to_owned())),
        (
            "key".to_owned(),
            Value::Object(vec![
                ("key".to_owned(), Value::Number(f64::from(key as i32))),
                ("mods".to_owned(), Value::Number(f64::from(mods))),
                ("text".to_owned(), Value::String(input.text.clone())),
                ("action".to_owned(), Value::Number(f64::from(action))),
                ("unshifted".to_owned(), unshifted),
            ]),
        ),
    ]))
}

/// `agent.input {kind:"paste", text}`.
pub fn paste_command(text: &str) -> Value {
    input_command(Value::Object(vec![
        ("kind".to_owned(), Value::String("paste".to_owned())),
        ("text".to_owned(), Value::String(text.to_owned())),
    ]))
}

/// `agent.input {kind:"resize", cols, rows}`.
pub fn resize_command(cols: u16, rows: u16) -> Value {
    input_command(Value::Object(vec![
        ("kind".to_owned(), Value::String("resize".to_owned())),
        ("cols".to_owned(), Value::Number(f64::from(cols))),
        ("rows".to_owned(), Value::Number(f64::from(rows))),
    ]))
}

fn input_command(params: Value) -> Value {
    Value::Object(vec![
        (
            "command".to_owned(),
            Value::String("agent.input".to_owned()),
        ),
        ("params".to_owned(), params),
    ])
}

/// The key for a wire code; `None` outside the known `GhosttyKey` values.
fn key_from_wire(code: i32) -> Option<GhosttyKey> {
    // SAFETY: `GhosttyKey` is a repr(i32) fieldless enum covering 0..=MAX_KEY;
    // the range check keeps the transmute inside its discriminant set.
    if !(0..=MAX_KEY).contains(&code) {
        return None;
    }
    Some(unsafe { std::mem::transmute::<i32, GhosttyKey>(code) })
}

/// One command pushed by an agent-mode agent to tking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentCommand {
    /// `agent.frame {ansi}`: one ANSI frame for the pane's VT.
    Frame(String),
    /// `agent.exit {code?}`: the agent leaves agent-mode; `code` is for
    /// diagnostics only.
    Exit(Option<i32>),
}

/// Decode one push command from an agent-mode bridge; `None` for a command
/// tking does not handle or one with bad params (logged, never fatal).
pub fn parse_command(command: &crate::bridge::BridgeCommand) -> Option<AgentCommand> {
    match command.command.as_str() {
        "agent.frame" => {
            let ansi = command.params.get("ansi").and_then(Value::as_str)?;
            Some(AgentCommand::Frame(ansi.to_owned()))
        }
        "agent.exit" => {
            let code = match command.params.get("code") {
                None | Some(Value::Null) => None,
                Some(value) => Some(i32::try_from(value.as_i64()?).ok()?),
            };
            Some(AgentCommand::Exit(code))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tking_core::GhosttyMods;
    use tking_vt_sys::{
        GHOSTTY_MODS_ALT, GHOSTTY_MODS_CTRL, GHOSTTY_MODS_SHIFT, GHOSTTY_MODS_SUPER,
    };

    #[test]
    fn key_command_carries_the_wire_key_mods_and_text() {
        let input = KeyInput {
            key: GhosttyKey::A,
            mods: GHOSTTY_MODS_CTRL,
            action: KeyAction::Press,
            consumed_mods: 0,
            text: "a".to_owned(),
            unshifted: Some('a'),
        };
        let line = key_command(&input).to_string();
        let parsed = crate::bridge::parse_command(&line).unwrap();
        assert_eq!(parsed.command, "agent.input");
        assert_eq!(
            parsed.params.get("kind").and_then(Value::as_str),
            Some("key")
        );
        let key = parsed.params.get("key").unwrap();
        assert_eq!(
            key.get("key").and_then(Value::as_i64),
            Some(GhosttyKey::A as i64)
        );
        assert_eq!(
            key.get("mods").and_then(Value::as_i64),
            Some(i64::from(GHOSTTY_MODS_CTRL))
        );
        assert_eq!(key.get("text").and_then(Value::as_str), Some("a"));
        assert_eq!(key.get("action").and_then(Value::as_i64), Some(1));
        assert_eq!(key.get("unshifted").and_then(Value::as_str), Some("a"));
    }

    #[test]
    fn every_modifier_and_action_maps_to_its_wire_number() {
        let mods: GhosttyMods =
            GHOSTTY_MODS_SHIFT | GHOSTTY_MODS_CTRL | GHOSTTY_MODS_ALT | GHOSTTY_MODS_SUPER;
        for (action, wire) in ACTIONS {
            let input = KeyInput {
                key: GhosttyKey::Enter,
                mods,
                action,
                consumed_mods: 0,
                text: String::new(),
                unshifted: None,
            };
            let value = key_command(&input);
            let params = value.get("params").unwrap();
            let key = params.get("key").unwrap();
            assert_eq!(
                key.get("action").and_then(Value::as_i64),
                Some(i64::from(wire))
            );
            assert_eq!(
                key.get("mods").and_then(Value::as_i64),
                Some(i64::from(MODS_SHIFT | MODS_CTRL | MODS_ALT | MODS_SUPER))
            );
            assert!(key.get("unshifted").is_some_and(Value::is_null));
        }
    }

    #[test]
    fn wire_keys_round_trip_for_every_ghostty_key() {
        assert_eq!(key_from_wire(GhosttyKey::A as i32), Some(GhosttyKey::A));
        assert_eq!(
            key_from_wire(GhosttyKey::Paste as i32),
            Some(GhosttyKey::Paste)
        );
        assert_eq!(
            key_from_wire(GhosttyKey::Unidentified as i32),
            Some(GhosttyKey::Unidentified)
        );
        assert_eq!(key_from_wire(-1), None);
        assert_eq!(key_from_wire(MAX_KEY + 1), None);
    }

    #[test]
    fn paste_and_resize_commands_have_their_kinds() {
        let paste = paste_command("привет\n").to_string();
        let parsed = crate::bridge::parse_command(&paste).unwrap();
        assert_eq!(parsed.command, "agent.input");
        assert_eq!(
            parsed.params.get("kind").and_then(Value::as_str),
            Some("paste")
        );
        assert_eq!(
            parsed.params.get("text").and_then(Value::as_str),
            Some("привет\n")
        );

        let resize = resize_command(120, 40).to_string();
        let parsed = crate::bridge::parse_command(&resize).unwrap();
        assert_eq!(parsed.command, "agent.input");
        assert_eq!(
            parsed.params.get("kind").and_then(Value::as_str),
            Some("resize")
        );
        assert_eq!(parsed.params.get("cols").and_then(Value::as_i64), Some(120));
        assert_eq!(parsed.params.get("rows").and_then(Value::as_i64), Some(40));
    }

    #[test]
    fn agent_frame_decodes_the_ansi_payload() {
        let line = r#"{"command":"agent.frame","params":{"ansi":"\u001b[1;1Hhi\r\n"}}"#;
        let command = crate::bridge::parse_command(line).unwrap();
        assert_eq!(
            parse_command(&command),
            Some(AgentCommand::Frame("\x1b[1;1Hhi\r\n".to_owned()))
        );
    }

    #[test]
    fn agent_exit_takes_an_optional_code() {
        for (line, expected) in [
            (
                r#"{"command":"agent.exit"}"#,
                Some(AgentCommand::Exit(None)),
            ),
            (
                r#"{"command":"agent.exit","params":{"code":null}}"#,
                Some(AgentCommand::Exit(None)),
            ),
            (
                r#"{"command":"agent.exit","params":{"code":3}}"#,
                Some(AgentCommand::Exit(Some(3))),
            ),
            (r#"{"command":"agent.exit","params":{"code":"x"}}"#, None),
            (r#"{"command":"agent.exit","params":{"code":1.5}}"#, None),
            (
                r#"{"command":"agent.exit","params":{"code":99999999999}}"#,
                None,
            ),
            (r#"{"command":"agent.frame","params":{}}"#, None),
            (r#"{"command":"agent.frame","params":{"ansi":7}}"#, None),
            (r#"{"command":"agent.unknown","params":{}}"#, None),
        ] {
            let command = crate::bridge::parse_command(line).unwrap();
            assert_eq!(parse_command(&command), expected, "{line}");
        }
    }
}
