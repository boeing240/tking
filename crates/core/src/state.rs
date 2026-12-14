//! The saved window geometry and session layout in `%APPDATA%\tking\state`.
//!
//! A small line-based `key = value` file. Each `tab` line carries the focused
//! leaf index and an S-expression shape of the split tree:
//!
//! ```text
//! version = 1
//! window-x = 120
//! window-y = 80
//! window-width = 1200
//! window-height = 760
//! window-maximized = false
//! active-tab = 0
//! tab = 1 [H 0.5 leaf "C:/Users/me" ext "echo.echo" [V 0.6 leaf "C:/work" leaf ""]]
//! ```
//!
//! Leaf strings are quoted with `\\`, `\"`, `\n`, `\r` and `\t` escapes. An
//! extension pane adds `ext "<id>.<surface>"` after its working directory.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use crate::extension::SurfaceRef;
use crate::layout::{SplitAxis, TabSnapshot, TreeShape, WorkspaceSnapshot};

/// The format version written by [`render`] and accepted by [`parse`].
pub const STATE_VERSION: u32 = 1;

/// The window's outer rectangle in physical pixels, plus its maximized flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// A monitor's work area in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What the app persists between runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppState {
    pub window: Option<WindowGeometry>,
    pub workspace: Option<WorkspaceSnapshot>,
}

/// Fit saved geometry into `work`, clamping the size to the minimum and the
/// position into the work area.
///
/// Returns `None` when the saved rectangle does not overlap `work` at all, so
/// the caller falls back to the default placement.
pub fn fit_to_work_area(
    saved: &WindowGeometry,
    work: WorkArea,
    min_width: u32,
    min_height: u32,
) -> Option<WindowGeometry> {
    let right = saved.x.saturating_add(saved.width as i32);
    let bottom = saved.y.saturating_add(saved.height as i32);
    let work_right = work.x.saturating_add(work.width as i32);
    let work_bottom = work.y.saturating_add(work.height as i32);
    if right <= work.x || saved.x >= work_right || bottom <= work.y || saved.y >= work_bottom {
        return None;
    }
    let width = saved.width.max(min_width).min(work.width.max(min_width));
    let height = saved
        .height
        .max(min_height)
        .min(work.height.max(min_height));
    let x = if work.width > width {
        saved.x.clamp(work.x, work_right - width as i32)
    } else {
        work.x
    };
    let y = if work.height > height {
        saved.y.clamp(work.y, work_bottom - height as i32)
    } else {
        work.y
    };
    Some(WindowGeometry {
        x,
        y,
        width,
        height,
        maximized: saved.maximized,
    })
}

/// Parse the text of a state file.
pub fn parse(text: &str) -> Result<AppState, String> {
    let mut x = None;
    let mut y = None;
    let mut width = None;
    let mut height = None;
    let mut maximized = false;
    let mut active = 0usize;
    let mut tabs: Vec<TabSnapshot> = Vec::new();

    for (number, raw) in text.lines().enumerate() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `key = value`", number + 1));
        };
        let name = name.trim();
        let value = value.trim();
        let at = || format!("line {} (`{name}`)", number + 1);
        match name {
            "version" => {
                let version: u32 = value
                    .parse()
                    .map_err(|_| format!("{}: not a number", at()))?;
                if version != STATE_VERSION {
                    return Err(format!(
                        "{}: unsupported version {version} (expected {STATE_VERSION})",
                        at()
                    ));
                }
            }
            "window-x" => {
                x = Some(
                    value
                        .parse::<i32>()
                        .map_err(|_| format!("{}: not a number", at()))?,
                )
            }
            "window-y" => {
                y = Some(
                    value
                        .parse::<i32>()
                        .map_err(|_| format!("{}: not a number", at()))?,
                )
            }
            "window-width" => {
                width = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| format!("{}: not a number", at()))?,
                )
            }
            "window-height" => {
                height = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| format!("{}: not a number", at()))?,
                )
            }
            "window-maximized" => {
                maximized = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err(format!("{}: expected `true` or `false`", at())),
                }
            }
            "active-tab" => {
                active = value
                    .parse::<usize>()
                    .map_err(|_| format!("{}: not a number", at()))?
            }
            "tab" => tabs.push(parse_tab(value).map_err(|err| format!("{}: {err}", at()))?),
            _ => {}
        }
    }

    let window = match (x, y, width, height) {
        (Some(x), Some(y), Some(width), Some(height)) if width > 0 && height > 0 => {
            Some(WindowGeometry {
                x,
                y,
                width,
                height,
                maximized,
            })
        }
        _ => None,
    };
    let workspace = (!tabs.is_empty()).then_some(WorkspaceSnapshot { tabs, active });
    Ok(AppState { window, workspace })
}

/// Render a state file the parser reads back.
pub fn render(state: &AppState) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "version = {STATE_VERSION}");
    if let Some(window) = &state.window {
        let _ = writeln!(text, "window-x = {}", window.x);
        let _ = writeln!(text, "window-y = {}", window.y);
        let _ = writeln!(text, "window-width = {}", window.width);
        let _ = writeln!(text, "window-height = {}", window.height);
        let _ = writeln!(
            text,
            "window-maximized = {}",
            if window.maximized { "true" } else { "false" }
        );
    }
    if let Some(workspace) = &state.workspace {
        let _ = writeln!(text, "active-tab = {}", workspace.active);
        for tab in &workspace.tabs {
            let _ = write!(text, "tab = {} ", tab.focused);
            let mut index = 0;
            render_tree(&tab.shape, &tab.cwds, &tab.kinds, &mut index, &mut text);
            text.push('\n');
        }
    }
    text
}

/// Load a state file; a missing or broken file yields `None` (a broken one
/// prints its error).
pub fn load(path: &Path) -> Option<AppState> {
    let text = fs::read_to_string(path).ok()?;
    match parse(&text) {
        Ok(state) => Some(state),
        Err(err) => {
            eprintln!("tking: {}: {err}", path.display());
            None
        }
    }
}

/// Write a state file atomically: a temporary sibling then a rename.
pub fn save(path: &Path, state: &AppState) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, render(state))?;
    fs::rename(&temp, path)
}

fn parse_tab(value: &str) -> Result<TabSnapshot, String> {
    let value = value.trim();
    let (focused, tree) = match value.find(char::is_whitespace) {
        Some(index) => (&value[..index], value[index..].trim()),
        None => return Err("expected `<focused> <tree>`".to_owned()),
    };
    let focused: usize = focused
        .parse()
        .map_err(|_| "the focused leaf index is not a number".to_owned())?;
    let mut parser = TreeParser::new(tree);
    let (shape, cwds, kinds) = parser.parse_tree()?;
    parser.skip_ws();
    if parser.peek().is_some() {
        return Err("trailing text after the split tree".to_owned());
    }
    if focused >= cwds.len() {
        return Err("the focused leaf index is out of range".to_owned());
    }
    Ok(TabSnapshot {
        shape,
        focused,
        cwds,
        kinds,
    })
}

fn render_tree(
    shape: &TreeShape,
    cwds: &[Option<String>],
    kinds: &[SurfaceRef],
    index: &mut usize,
    out: &mut String,
) {
    match shape {
        TreeShape::Leaf => {
            let cwd = cwds.get(*index).cloned().flatten().unwrap_or_default();
            let ext = kinds.get(*index).and_then(SurfaceRef::ext_text);
            *index += 1;
            out.push_str("leaf ");
            push_quoted(out, &cwd);
            if let Some(ext) = ext {
                out.push_str(" ext ");
                push_quoted(out, &ext);
            }
        }
        TreeShape::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let axis = match axis {
                SplitAxis::Horizontal => 'H',
                SplitAxis::Vertical => 'V',
            };
            let _ = write!(out, "[{axis} {ratio} ");
            render_tree(first, cwds, kinds, index, out);
            out.push(' ');
            render_tree(second, cwds, kinds, index, out);
            out.push(']');
        }
    }
}

fn push_quoted(out: &mut String, value: &str) {
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
}

type ParsedTree = (TreeShape, Vec<Option<String>>, Vec<SurfaceRef>);

struct TreeParser {
    chars: Vec<char>,
    pos: usize,
}

impl TreeParser {
    fn new(text: &str) -> TreeParser {
        TreeParser {
            chars: text.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        match self.bump() {
            Some(c) if c == expected => Ok(()),
            Some(c) => Err(format!("expected `{expected}`, found `{c}`")),
            None => Err(format!("expected `{expected}`, reached the end")),
        }
    }

    fn keyword(&mut self, word: &str) -> bool {
        let end = self.pos + word.chars().count();
        if end <= self.chars.len() && self.chars[self.pos..end].iter().copied().eq(word.chars()) {
            self.pos = end;
            true
        } else {
            false
        }
    }

    fn parse_tree(&mut self) -> Result<ParsedTree, String> {
        self.skip_ws();
        match self.peek() {
            Some('[') => {
                self.pos += 1;
                self.skip_ws();
                let axis = match self.bump() {
                    Some('H') => SplitAxis::Horizontal,
                    Some('V') => SplitAxis::Vertical,
                    Some(c) => return Err(format!("expected `H` or `V`, found `{c}`")),
                    None => return Err("expected `H` or `V`, reached the end".to_owned()),
                };
                self.skip_ws();
                let start = self.pos;
                while self
                    .peek()
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | 'e' | 'E'))
                {
                    self.pos += 1;
                }
                let raw: String = self.chars[start..self.pos].iter().collect();
                let ratio: f32 = raw
                    .parse()
                    .map_err(|_| format!("`{raw}` is not a split ratio"))?;
                if !ratio.is_finite() {
                    return Err("the split ratio is not finite".to_owned());
                }
                let (first, mut cwds, mut kinds) = self.parse_tree()?;
                let (second, second_cwds, second_kinds) = self.parse_tree()?;
                cwds.extend(second_cwds);
                kinds.extend(second_kinds);
                self.skip_ws();
                self.expect(']')?;
                Ok((
                    TreeShape::Split {
                        axis,
                        ratio,
                        first: Box::new(first),
                        second: Box::new(second),
                    },
                    cwds,
                    kinds,
                ))
            }
            Some(_) => {
                if !self.keyword("leaf") {
                    return Err("expected `leaf` or `[`".to_owned());
                }
                self.skip_ws();
                let cwd = if self.peek() == Some('"') {
                    let text = self.parse_string()?;
                    (!text.is_empty()).then_some(text)
                } else {
                    None
                };
                self.skip_ws();
                let mut kind = SurfaceRef::Shell;
                if self.keyword("ext") {
                    self.skip_ws();
                    if self.peek() != Some('"') {
                        return Err("expected a quoted extension name after `ext`".to_owned());
                    }
                    let text = self.parse_string()?;
                    kind = SurfaceRef::parse_ext(&text)?;
                }
                Ok((TreeShape::Leaf, vec![cwd], vec![kind]))
            }
            None => Err("expected `leaf` or `[`, reached the end".to_owned()),
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut text = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(text),
                Some('\\') => match self.bump() {
                    Some('\\') => text.push('\\'),
                    Some('"') => text.push('"'),
                    Some('n') => text.push('\n'),
                    Some('r') => text.push('\r'),
                    Some('t') => text.push('\t'),
                    Some(c) => return Err(format!("unknown escape `\\{c}`")),
                    None => return Err("unterminated string".to_owned()),
                },
                Some(c) => text.push(c),
                None => return Err("unterminated string".to_owned()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AppState {
        AppState {
            window: Some(WindowGeometry {
                x: -120,
                y: 40,
                width: 1280,
                height: 800,
                maximized: true,
            }),
            workspace: Some(WorkspaceSnapshot {
                active: 1,
                tabs: vec![
                    TabSnapshot {
                        shape: TreeShape::Split {
                            axis: SplitAxis::Horizontal,
                            ratio: 0.35,
                            first: Box::new(TreeShape::Leaf),
                            second: Box::new(TreeShape::Split {
                                axis: SplitAxis::Vertical,
                                ratio: 0.6,
                                first: Box::new(TreeShape::Leaf),
                                second: Box::new(TreeShape::Leaf),
                            }),
                        },
                        focused: 2,
                        cwds: vec![
                            Some("C:/Users/me".to_owned()),
                            None,
                            Some("D:/work \\ \"quoted\"\nстрока".to_owned()),
                        ],
                        kinds: vec![
                            SurfaceRef::Shell,
                            SurfaceRef::Extension {
                                id: "echo".to_owned(),
                                surface: "echo".to_owned(),
                            },
                            SurfaceRef::Shell,
                        ],
                    },
                    TabSnapshot {
                        shape: TreeShape::Leaf,
                        focused: 0,
                        cwds: vec![None],
                        kinds: vec![SurfaceRef::Shell],
                    },
                ],
            }),
        }
    }

    #[test]
    fn a_state_round_trips_through_render_and_parse() {
        let state = sample();
        let text = render(&state);
        let parsed = parse(&text).expect("parse");
        assert_eq!(parsed, state, "{text}");
    }

    #[test]
    fn unknown_keys_are_ignored_and_broken_lines_are_reported() {
        let state = parse("version = 1\nfuture-key = 7\nwindow-x = 10\nwindow-y = 20\nwindow-width = 800\nwindow-height = 600\n")
            .expect("parse");
        assert_eq!(
            state.window,
            Some(WindowGeometry {
                x: 10,
                y: 20,
                width: 800,
                height: 600,
                maximized: false,
            })
        );
        assert!(parse("version = 9\n").is_err());
        assert!(parse("not a key value line\n").is_err());
        assert!(parse("version = 1\ntab = 0 [H 0.5 leaf \"x\"]\n").is_err());
        assert!(parse("version = 1\ntab = 5 leaf \"x\"\n").is_err());
        assert!(parse("version = 1\ntab = 0 leaf \"unterminated\n").is_err());
    }

    #[test]
    fn extension_leaves_parse_and_bad_ones_are_rejected() {
        let state =
            parse("version = 1\ntab = 1 [H 0.5 leaf \"C:/work\" ext \"echo.echo\" leaf \"\"]\n")
                .expect("parse");
        let tab = &state.workspace.expect("workspace").tabs[0];
        assert_eq!(
            tab.kinds,
            vec![
                SurfaceRef::Extension {
                    id: "echo".to_owned(),
                    surface: "echo".to_owned(),
                },
                SurfaceRef::Shell,
            ]
        );
        assert_eq!(tab.cwds, vec![Some("C:/work".to_owned()), None]);
        assert!(parse("version = 1\ntab = 0 leaf \"x\" ext \"echo\"\n").is_err());
        assert!(parse("version = 1\ntab = 0 leaf \"x\" ext \"Echo.echo\"\n").is_err());
        assert!(parse("version = 1\ntab = 0 leaf \"x\" ext echo.echo\n").is_err());
    }

    #[test]
    fn fit_to_work_area_clamps_and_rejects_off_screen() {
        let work = WorkArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let saved = WindowGeometry {
            x: 2500,
            y: 100,
            width: 1200,
            height: 800,
            maximized: false,
        };
        assert!(fit_to_work_area(&saved, work, 100, 80).is_none());

        let inside = WindowGeometry {
            x: 100,
            y: 50,
            width: 1200,
            height: 800,
            maximized: true,
        };
        let fitted = fit_to_work_area(&inside, work, 100, 80).expect("fits");
        assert_eq!(fitted, inside);

        let too_small = WindowGeometry {
            x: 10,
            y: 10,
            width: 20,
            height: 10,
            maximized: false,
        };
        let fitted = fit_to_work_area(&too_small, work, 100, 80).expect("fits");
        assert_eq!((fitted.width, fitted.height), (100, 80));

        let hanging = WindowGeometry {
            x: 1500,
            y: 900,
            width: 1200,
            height: 800,
            maximized: false,
        };
        let fitted = fit_to_work_area(&hanging, work, 100, 80).expect("overlaps");
        assert_eq!(fitted.x, 720);
        assert_eq!(fitted.y, 240);

        let too_big = WindowGeometry {
            x: 0,
            y: 0,
            width: 4000,
            height: 3000,
            maximized: false,
        };
        let fitted = fit_to_work_area(&too_big, work, 100, 80).expect("fits");
        assert_eq!((fitted.width, fitted.height), (1920, 1040));
        assert_eq!((fitted.x, fitted.y), (0, 0));
    }

    #[test]
    fn save_and_load_round_trip_and_a_missing_file_is_none() {
        let dir = std::env::temp_dir().join(format!("tking-state-test-{}", std::process::id()));
        let path = dir.join("state");
        let _ = fs::remove_dir_all(&dir);
        assert!(load(&path).is_none());
        let state = sample();
        save(&path, &state).expect("save");
        assert_eq!(load(&path), Some(state));
        let _ = fs::remove_dir_all(&dir);
    }
}
