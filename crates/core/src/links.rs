//! Finding a URL in a row of terminal cells.
//!
//! Output is untrusted, so only the three schemes [`openable`] accepts are
//! ever handed to the shell: `http`, `https` and `mailto`.

/// Longest URL the scanner returns.
pub const MAX_URL_LEN: usize = 2048;

const SCHEMES: [&str; 3] = ["https://", "http://", "mailto:"];

/// Whether `url` uses a scheme `tking` will open.
pub fn openable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    SCHEMES.iter().any(|scheme| lower.starts_with(scheme))
}

/// The URL covering `column` in one row of cells, if any.
///
/// `cells` is one entry per column, as [`crate::Session::line_cells`] returns
/// it. A run starts at a scheme and ends at whitespace, an angle bracket or
/// the end of the row, with trailing punctuation trimmed.
pub fn url_at(cells: &[char], column: usize) -> Option<String> {
    let mut index = 0;
    while index < cells.len() {
        let Some(scheme_len) = scheme_at(cells, index) else {
            index += 1;
            continue;
        };
        let start = index;
        let mut end = start + scheme_len;
        while end < cells.len() && is_url_char(cells[end]) {
            end += 1;
        }
        while end > start + scheme_len && is_trailing(cells[end - 1]) {
            end -= 1;
        }
        if column >= start && column < end {
            let text: String = cells[start..end].iter().collect();
            if text.len() <= MAX_URL_LEN {
                return Some(text);
            }
        }
        index = end.max(start + 1);
    }
    None
}

fn scheme_at(cells: &[char], index: usize) -> Option<usize> {
    SCHEMES.iter().find_map(|scheme| {
        let scheme_len = scheme.chars().count();
        if index + scheme_len > cells.len() {
            return None;
        }
        let matches = scheme
            .chars()
            .zip(&cells[index..index + scheme_len])
            .all(|(expected, found)| found.to_ascii_lowercase() == expected);
        matches.then_some(scheme_len)
    })
}

fn is_url_char(c: char) -> bool {
    !c.is_whitespace() && !c.is_control() && !matches!(c, '<' | '>')
}

fn is_trailing(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '"' | '\'' | '>'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn finds_a_url_under_the_column() {
        let row = cells("see https://example.com/a?b=1 for more");
        assert_eq!(
            url_at(&row, 10).as_deref(),
            Some("https://example.com/a?b=1")
        );
        assert_eq!(
            url_at(&row, 4).as_deref(),
            Some("https://example.com/a?b=1"),
            "the scheme start"
        );
        assert_eq!(url_at(&row, 34), None, "the space after the URL");
    }

    #[test]
    fn trims_sentence_punctuation_and_quotes() {
        assert_eq!(
            url_at(&cells("(http://a.test/x)."), 2).as_deref(),
            Some("http://a.test/x")
        );
        assert_eq!(
            url_at(&cells("\"https://a.test\""), 3).as_deref(),
            Some("https://a.test")
        );
        assert_eq!(
            url_at(&cells("<mailto:a@b.test>"), 2).as_deref(),
            Some("mailto:a@b.test")
        );
    }

    #[test]
    fn scheme_case_is_ignored() {
        assert_eq!(
            url_at(&cells("HTTPS://EXAMPLE.TEST"), 0).as_deref(),
            Some("HTTPS://EXAMPLE.TEST")
        );
    }

    #[test]
    fn refuses_other_schemes_and_bare_hosts() {
        assert_eq!(url_at(&cells("www.example.com"), 3), None);
        assert_eq!(url_at(&cells("file:///etc/passwd"), 2), None);
        assert_eq!(url_at(&cells("javascript:alert(1)"), 2), None);
        assert_eq!(url_at(&cells("ftp://example.com"), 2), None);
    }

    #[test]
    fn openable_accepts_only_three_schemes() {
        assert!(openable("https://example.com"));
        assert!(openable("HTTP://example.com"));
        assert!(openable("mailto:a@b.test"));
        assert!(!openable("file:///c:/windows"));
        assert!(!openable("javascript:alert(1)"));
        assert!(!openable("example.com"));
    }

    #[test]
    fn a_url_longer_than_the_cap_is_ignored() {
        let row = cells(&format!("https://a.test/{}", "x".repeat(MAX_URL_LEN)));
        assert_eq!(url_at(&row, 0), None);
    }
}
