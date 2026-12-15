//! Command suggestions: per-context history, built-in commands, frequencies
//! and ranking.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// The context used by terminal panes.
pub const TERMINAL_CONTEXT: &str = "terminal";
/// The format version written by [`Suggestions::render`].
pub const FILE_VERSION: u32 = 1;

/// The most recent commands kept per context.
const MAX_RECENT: usize = 200;

/// One command suggestion shown in the popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub text: String,
    /// Where the entry came from: `history` or `builtin`.
    pub detail: String,
}

/// Commands offered in a terminal pane before the user has history for them.
pub const TERMINAL_BUILTINS: &[&str] = &[
    "ls",
    "dir",
    "cd",
    "pwd",
    "cls",
    "clear",
    "echo",
    "cat",
    "type",
    "mkdir",
    "rm",
    "del",
    "copy",
    "move",
    "ren",
    "git",
    "git status",
    "git log",
    "git diff",
    "git add",
    "git commit",
    "git push",
    "git pull",
    "git checkout",
    "git switch",
    "git branch",
    "cargo",
    "cargo build",
    "cargo test",
    "cargo run",
    "cargo check",
    "cargo fmt",
    "cargo clippy",
    "npm",
    "npx",
    "node",
    "python",
    "pip",
    "code",
    "winget",
    "ping",
    "curl",
    "ssh",
    "ipconfig",
    "tasklist",
    "taskkill",
    "where",
    "Get-ChildItem",
    "Get-Content",
    "Set-Location",
    "Get-Location",
    "Select-String",
    "Remove-Item",
    "Copy-Item",
    "Move-Item",
    "New-Item",
    "Get-Process",
    "Stop-Process",
    "Test-Path",
    "Invoke-WebRequest",
    "tking",
];

/// Frequency and recency of executed commands per context.
///
/// Counts are global per context, not per project. A context is an arbitrary
/// key (`terminal` today, `agent` and others later) so every surface can have
/// its own suggestion set while sharing the same ranking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Suggestions {
    counts: BTreeMap<String, BTreeMap<String, u64>>,
    recent: BTreeMap<String, Vec<String>>,
}

impl Suggestions {
    /// Count an executed command and mark it as the most recent.
    pub fn record(&mut self, context: &str, command: &str) {
        let command = command.trim();
        if command.is_empty() {
            return;
        }
        let count = self
            .counts
            .entry(context.to_owned())
            .or_default()
            .entry(command.to_owned())
            .or_insert(0);
        *count = count.saturating_add(1);
        let recent = self.recent.entry(context.to_owned()).or_default();
        recent.retain(|entry| entry != command);
        recent.push(command.to_owned());
        if recent.len() > MAX_RECENT {
            let excess = recent.len() - MAX_RECENT;
            recent.drain(..excess);
        }
    }

    /// How many times `command` was executed in `context`.
    pub fn count(&self, context: &str, command: &str) -> u64 {
        self.counts
            .get(context)
            .and_then(|commands| commands.get(command))
            .copied()
            .unwrap_or(0)
    }

    /// Candidates for `query`, most frequent first.
    ///
    /// Only commands starting with `query` (case-insensitively) are offered,
    /// and a command equal to the query is left out. History entries come
    /// before built-ins at equal frequency, and recency breaks ties.
    pub fn suggest(&self, context: &str, query: &str) -> Vec<Suggestion> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        let needle = query.to_lowercase();
        let recent = self.recent.get(context);
        let counts = self.counts.get(context);
        // text -> (count, recent rank (1-based), built-in rank, from history)
        let mut entries: BTreeMap<String, (u64, usize, Option<usize>, bool)> = BTreeMap::new();
        if let Some(counts) = counts {
            for (command, &count) in counts {
                let rank = recent
                    .and_then(|list| list.iter().position(|entry| entry == command))
                    .map_or(0, |index| index + 1);
                entries.insert(command.clone(), (count, rank, None, true));
            }
        }
        if let Some(list) = recent {
            for (index, command) in list.iter().enumerate() {
                entries
                    .entry(command.clone())
                    .or_insert((0, index + 1, None, true));
            }
        }
        if context == TERMINAL_CONTEXT {
            for (index, command) in TERMINAL_BUILTINS.iter().enumerate() {
                entries
                    .entry((*command).to_owned())
                    .and_modify(|entry| entry.2 = Some(index))
                    .or_insert((0, 0, Some(index), false));
            }
        }
        let mut ranked: Vec<(u64, usize, usize, String, bool)> = entries
            .into_iter()
            .filter_map(|(text, (count, recent_rank, builtin_rank, history))| {
                if text == query || !text.to_lowercase().starts_with(&needle) {
                    return None;
                }
                Some((
                    count,
                    recent_rank,
                    builtin_rank.unwrap_or(usize::MAX),
                    text,
                    history,
                ))
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.to_lowercase().cmp(&b.3.to_lowercase()))
                .then_with(|| a.3.cmp(&b.3))
        });
        ranked
            .into_iter()
            .map(|(_, _, _, text, history)| Suggestion {
                text,
                detail: if history { "history" } else { "builtin" }.to_owned(),
            })
            .collect()
    }

    /// Render the file written by [`Suggestions::save`].
    pub fn render(&self) -> String {
        let mut text = String::new();
        let _ = writeln!(text, "version = {FILE_VERSION}");
        for (context, commands) in &self.counts {
            for (command, count) in commands {
                let _ = writeln!(
                    text,
                    "count\t{}\t{}\t{}",
                    escape(context),
                    count,
                    escape(command)
                );
            }
        }
        for (context, commands) in &self.recent {
            for command in commands {
                let _ = writeln!(text, "recent\t{}\t{}", escape(context), escape(command));
            }
        }
        text
    }

    /// Parse a suggestions file; an empty or missing version is tolerated.
    pub fn parse(text: &str) -> Result<Suggestions, String> {
        let mut suggestions = Suggestions::default();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            if let Some(value) = line.strip_prefix("version") {
                let value = value.trim_start_matches([' ', '=']).trim();
                if value != FILE_VERSION.to_string() {
                    return Err(format!(
                        "line {}: unsupported suggestions version {value}",
                        index + 1
                    ));
                }
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["count", context, count, command] => {
                    let count: u64 = count
                        .parse()
                        .map_err(|_| format!("line {}: invalid count", index + 1))?;
                    let context = unescape(context)?;
                    let command = unescape(command)?;
                    if command.is_empty() {
                        continue;
                    }
                    suggestions
                        .counts
                        .entry(context)
                        .or_default()
                        .entry(command)
                        .and_modify(|old| *old = old.saturating_add(count))
                        .or_insert(count);
                }
                ["recent", context, command] => {
                    let context = unescape(context)?;
                    let command = unescape(command)?;
                    if command.is_empty() {
                        continue;
                    }
                    let recent = suggestions.recent.entry(context).or_default();
                    recent.retain(|entry| entry != &command);
                    recent.push(command);
                }
                _ => return Err(format!("line {}: expected count or recent", index + 1)),
            }
        }
        for recent in suggestions.recent.values_mut() {
            if recent.len() > MAX_RECENT {
                let excess = recent.len() - MAX_RECENT;
                recent.drain(..excess);
            }
        }
        Ok(suggestions)
    }

    /// Load a suggestions file; a missing or broken file yields `None`.
    pub fn load(path: &Path) -> Option<Suggestions> {
        let text = fs::read_to_string(path).ok()?;
        match Suggestions::parse(&text) {
            Ok(suggestions) => Some(suggestions),
            Err(err) => {
                eprintln!("tking: {}: {err}", path.display());
                None
            }
        }
    }

    /// Write the file atomically: a temporary sibling then a rename.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, self.render())?;
        fs::rename(&temp, path)
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => return Err(format!("unknown escape \\{other}")),
            None => return Err("trailing backslash".to_owned()),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequent_prefix_matches_come_first() {
        let mut suggestions = Suggestions::default();
        for command in ["git status", "git log", "git status", "git status"] {
            suggestions.record(TERMINAL_CONTEXT, command);
        }
        let items = suggestions.suggest(TERMINAL_CONTEXT, "git");
        assert_eq!(items[0].text, "git status");
        assert_eq!(items[0].detail, "history");
        assert_eq!(items[1].text, "git log");
        let builtin = items
            .iter()
            .find(|item| item.text == "git commit")
            .expect("builtin git command");
        assert_eq!(builtin.detail, "builtin");
        assert!(items.iter().all(|item| item.text != "git"));
    }

    #[test]
    fn builtins_are_offered_and_recent_breaks_frequency_ties() {
        let mut suggestions = Suggestions::default();
        suggestions.record(TERMINAL_CONTEXT, "cargo test");
        suggestions.record(TERMINAL_CONTEXT, "cargo build");
        suggestions.record(TERMINAL_CONTEXT, "cargo test");
        let items = suggestions.suggest(TERMINAL_CONTEXT, "cargo");
        assert_eq!(items[0].text, "cargo test");
        assert_eq!(items[1].text, "cargo build");
        assert!(items.iter().any(|item| item.text == "cargo clippy"));
        assert!(suggestions.suggest(TERMINAL_CONTEXT, "   ").is_empty());
        assert!(suggestions.suggest("agent", "cargo").is_empty());
    }

    #[test]
    fn round_trips_counts_and_recent() {
        let mut suggestions = Suggestions::default();
        suggestions.record(TERMINAL_CONTEXT, "git status");
        suggestions.record(TERMINAL_CONTEXT, "echo\twith\nlines");
        suggestions.record(TERMINAL_CONTEXT, "git status");
        let text = suggestions.render();
        let parsed = Suggestions::parse(&text).expect("parse");
        assert_eq!(parsed, suggestions);
        assert_eq!(parsed.count(TERMINAL_CONTEXT, "git status"), 2);
    }
}
