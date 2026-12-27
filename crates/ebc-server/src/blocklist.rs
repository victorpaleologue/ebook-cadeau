//! The operator's own list of blocked ISBNs and publishers (`EBC_BLOCKLIST`), for all
//! partners: a text file with one ISBN or ISBN prefix per line, read again within a
//! minute of a change. Partners have their own blocks (`docs/api.md` §4.9).
//!
//! ```text
//! # a title
//! 978-2-07-036002-4
//! # a publisher: a prefix ends with *
//! 978-2-07*
//! # also suspends the gifts that already exist
//! 9782070360024 urgent
//! ```

use std::path::Path;

/// Shortest prefix accepted: `978` or `979` and at least the registration group.
const MIN_PREFIX_DIGITS: usize = 4;

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// 13 digits for one ISBN, fewer for a prefix.
    pub prefix: String,
    /// Whether existing gifts are suspended too.
    pub urgent: bool,
}

/// A line of the list that cannot be understood.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("EBC_BLOCKLIST: line {line}: {reason}")]
pub struct BadRule {
    /// Line number, from 1.
    pub line: usize,
    /// What is wrong.
    pub reason: &'static str,
}

/// Parses an ISBN (10 or 13 digits, checked) or, with `prefix`, the first digits of
/// ISBN-13s; hyphens and spaces are ignored. Returns digits only.
///
/// # Errors
/// What is wrong, in words.
pub fn parse_isbn_or_prefix(text: &str, prefix: bool) -> Result<String, &'static str> {
    if !prefix {
        return ebc_isbn::Isbn13::parse(text)
            .map(|isbn| isbn.to_plain())
            .map_err(|_| "not an ISBN");
    }
    let digits: String = text.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    let ok = digits.bytes().all(|b| b.is_ascii_digit())
        && (MIN_PREFIX_DIGITS..=12).contains(&digits.len())
        && (digits.starts_with("978") || digits.starts_with("979"));
    if ok { Ok(digits) } else { Err("an ISBN prefix is 4 to 12 digits starting with 978 or 979") }
}

/// Parses the file.
///
/// # Errors
/// [`BadRule`] at the first line that is not a rule.
pub fn parse(text: &str) -> Result<Vec<Rule>, BadRule> {
    let mut rules = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (body, urgent) =
            line.strip_suffix("urgent").map_or((line, false), |body| (body.trim(), true));
        let (body, prefix) = body.strip_suffix('*').map_or((body, false), |body| (body, true));
        let prefix = parse_isbn_or_prefix(body.trim(), prefix)
            .map_err(|reason| BadRule { line: index + 1, reason })?;
        rules.push(Rule { prefix, urgent });
    }
    Ok(rules)
}

/// Reads and parses the file.
///
/// # Errors
/// A message for the operator.
pub fn load(path: &Path) -> Result<Vec<Rule>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("EBC_BLOCKLIST ({}): {e}", path.display()))?;
    parse(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn titles_prefixes_and_urgency() {
        let text = "# a comment\n978-2-07-036002-4\n\n978-2-07*   # a publisher\n2070360024 urgent\n9782070* urgent\n";
        let rule = |prefix: &str, urgent| Rule { prefix: prefix.to_owned(), urgent };
        assert_eq!(
            parse(text).unwrap(),
            [
                rule("9782070360024", false),
                rule("978207", false),
                rule("9782070360024", true),
                rule("9782070", true)
            ]
        );
        for bad in ["978*", "9782070360025", "Gallimard", "123456*", "9782070360024*", "*"] {
            let error = parse(&format!("\n{bad}\n")).unwrap_err();
            assert_eq!(error.line, 2, "{bad}");
        }
    }
}
