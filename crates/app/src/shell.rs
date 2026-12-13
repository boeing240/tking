//! Shell integration: the embedded PowerShell script and its launch hook.

use tking_core::CommandSpec;

/// The PowerShell integration script, embedded in the binary.
const SCRIPT: &str = include_str!("../shell/tking.ps1");

/// The arguments that mean the user runs their own command, so tking must
/// not append one of its own.
const OWN_COMMAND_ARGS: [&str; 4] = ["-command", "-c", "-encodedcommand", "-e"];

/// Whether `program` is PowerShell 5.1 or 7.
pub fn is_powershell(program: &str) -> bool {
    let name = std::path::Path::new(program)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    matches!(name.as_str(), "powershell" | "pwsh")
}

/// Append the integration to a PowerShell command.
///
/// The script travels as `-EncodedCommand` (base64 UTF-16LE) instead of a
/// `.ps1` file: a default Windows machine has the `Restricted` execution
/// policy, which refuses to run any script file, and a command line has no
/// such gate. Returns false and leaves the command alone for other shells
/// or when the user already runs a command of their own.
pub fn inject(command: &mut CommandSpec) -> bool {
    if !is_powershell(&command.program) {
        return false;
    }
    if command
        .args
        .iter()
        .any(|arg| OWN_COMMAND_ARGS.contains(&arg.to_ascii_lowercase().as_str()))
    {
        return false;
    }
    command.args.push("-NoExit".to_owned());
    command.args.push("-EncodedCommand".to_owned());
    command.args.push(encoded_script());
    true
}

/// The embedded script as base64 of its UTF-16LE bytes.
fn encoded_script() -> String {
    let mut bytes = Vec::with_capacity(SCRIPT.len() * 2);
    for unit in SCRIPT.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(ALPHABET[((n >> 18) & 63) as usize]));
        out.push(char::from(ALPHABET[((n >> 12) & 63) as usize]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[((n >> 6) & 63) as usize])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[(n & 63) as usize])
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(program: &str, args: &[&str]) -> CommandSpec {
        CommandSpec {
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn powershell_is_recognized_with_any_case_or_path() {
        assert!(is_powershell("powershell.exe"));
        assert!(is_powershell("pwsh"));
        assert!(is_powershell(r"C:\Program Files\PowerShell\7\pwsh.exe"));
        assert!(is_powershell("PowerShell.EXE"));
        assert!(!is_powershell("cmd.exe"));
        assert!(!is_powershell("bash"));
    }

    #[test]
    fn base64_matches_the_rfc_examples() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Many hands"), "TWFueSBoYW5kcw==");
    }

    #[test]
    fn the_script_is_appended_to_powershell_as_an_encoded_command() {
        let mut spec = command("pwsh", &["-NoLogo"]);
        assert!(inject(&mut spec));
        assert_eq!(spec.args[0], "-NoLogo");
        assert_eq!(spec.args[1], "-NoExit");
        assert_eq!(spec.args[2], "-EncodedCommand");
        let encoded = &spec.args[3];
        assert!(!encoded.contains([' ', '\'', '"']), "{encoded}");
        let bytes = decode_base64(encoded).expect("valid base64");
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(String::from_utf16(&units).expect("utf-16"), SCRIPT);
    }

    #[test]
    fn other_shells_and_own_commands_are_left_alone() {
        let mut cmd = command("cmd.exe", &[]);
        assert!(!inject(&mut cmd));
        assert!(cmd.args.is_empty());

        let mut own = command("pwsh", &["-NoProfile", "-Command", "Get-Date"]);
        assert!(!inject(&mut own));
        assert_eq!(own.args.len(), 3);

        let mut encoded = command("powershell.exe", &["-EncodedCommand", "AAAA"]);
        assert!(!inject(&mut encoded));
        assert_eq!(encoded.args.len(), 2);
    }

    fn decode_base64(text: &str) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0u32;
        for byte in text.bytes() {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                b'=' => break,
                _ => return None,
            };
            acc = (acc << 6) | u32::from(value);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
        Some(out)
    }
}
