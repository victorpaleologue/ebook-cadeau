//! Traces that stores and delivery systems leave in the files they sell.
//!
//! **A heuristic**: the list holds a few traces described in public documentation and
//! tools. It was not checked against files of the stores concerned, many watermarks are
//! invisible on purpose, and a rights holder's own file may contain one (a book prepared
//! with a store's converter, a novel that quotes a licence notice). A trace is a reason for
//! a person to look, never a verdict; no trace proves nothing.

use std::io::Read;

use serde::{Deserialize, Serialize};

/// One trace found in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetailerMark {
    /// What it looks like: `adobe_delivery`, `apple_books`, `tolino_mark`, `kobo_format`,
    /// `booxtream`, `lemonink`, `personal_copy_notice`, `gift_copy`.
    pub kind: String,
    /// The archive entry it was found in.
    pub entry: String,
}

/// Archive entries that are themselves a trace (lower case).
const ENTRY_NAMES: [(&str, &str); 2] =
    [("itunesmetadata.plist", "apple_books"), ("meta-inf/cdp.info", "tolino_mark")];

/// Texts looked for in the package document and the pages (lower case).
const TEXTS: [(&str, &str); 15] = [
    ("adept.expected.resource", "adobe_delivery"),
    ("adept.resource", "adobe_delivery"),
    ("kobospan", "kobo_format"),
    ("booxtream", "booxtream"),
    ("lemonink", "lemonink"),
    (crate::mark::MARK_ID, "gift_copy"),
    ("this ebook is licensed to ", "personal_copy_notice"),
    ("this copy is licensed to ", "personal_copy_notice"),
    ("digital watermark", "personal_copy_notice"),
    ("ce livre numérique a été acheté par", "personal_copy_notice"),
    ("cet exemplaire est strictement réservé à", "personal_copy_notice"),
    ("ce fichier a été personnalisé pour", "personal_copy_notice"),
    ("tatouage numérique", "personal_copy_notice"),
    ("filigrane numérique", "personal_copy_notice"),
    ("digitales wasserzeichen", "personal_copy_notice"),
];

/// Most bytes read out of all entries together.
const MAX_TOTAL_BYTES: u64 = 32 << 20;

/// Looks for the traces listed above in an EPUB's entry names, package document and
/// pages: one per kind, in the order found. Empty for a PDF (not examined) or an
/// unreadable archive. Reads at most 1 MiB of any entry and 32 MiB in all.
#[must_use]
pub fn retailer_marks(bytes: &[u8]) -> Vec<RetailerMark> {
    let mut found: Vec<RetailerMark> = Vec::new();
    if !crate::looks_like_epub(bytes) {
        return found;
    }
    let Ok(mut archive) = crate::open_archive(bytes) else { return found };
    let mut add = |kind: &str, entry: &str| {
        if !found.iter().any(|m| m.kind == kind) {
            let entry = entry.chars().filter(|c| !c.is_control()).take(120).collect();
            found.push(RetailerMark { kind: kind.to_owned(), entry });
        }
    };
    let mut budget = MAX_TOTAL_BYTES;
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index(index) else { continue };
        let name = String::from_utf8_lossy(entry.name_raw()).into_owned();
        let lower = name.to_lowercase();
        for (wanted, kind) in ENTRY_NAMES {
            if lower == wanted {
                add(kind, &name);
            }
        }
        if ![".opf", ".xhtml", ".html", ".htm"].iter().any(|ext| lower.ends_with(ext)) {
            continue;
        }
        let mut content = Vec::new();
        if entry.take(crate::MAX_META_BYTES.min(budget)).read_to_end(&mut content).is_err() {
            continue;
        }
        budget = budget.saturating_sub(u64::try_from(content.len()).unwrap_or(u64::MAX));
        let text = String::from_utf8_lossy(&content).to_lowercase();
        for (wanted, kind) in TEXTS {
            if text.contains(wanted) {
                add(kind, &name);
            }
        }
        if budget == 0 {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{epub, epub_with, pdf};

    #[test]
    fn known_traces_are_found_once_each_and_a_plain_book_has_none() {
        assert!(retailer_marks(&epub()).is_empty());
        assert!(retailer_marks(&pdf()).is_empty());
        assert!(retailer_marks(b"PK\x03\x04 garbage").is_empty());
        let sold = epub_with(&[
            ("iTunesMetadata.plist", b"<plist/>"),
            (
                "OEBPS/c2.xhtml",
                br#"<html><head><meta name="Adept.expected.resource" content="urn:uuid:0"/></head></html>"#,
            ),
            ("OEBPS/c3.xhtml", "<p>Ce livre numérique a été acheté par X.</p>".as_bytes()),
            ("OEBPS/c4.xhtml", b"<meta name=\"Adept.resource\"/>"),
        ]);
        let kinds: Vec<String> = retailer_marks(&sold).into_iter().map(|m| m.kind).collect();
        assert_eq!(kinds, ["apple_books", "adobe_delivery", "personal_copy_notice"]);
    }
}
