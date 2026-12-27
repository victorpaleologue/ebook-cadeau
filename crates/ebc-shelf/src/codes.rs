//! Gift codes in texts typed by third parties (notices, complaints): found so that the
//! core can say which gift they belong to, and masked before anything is stored or mailed.

use ebc_model::GiftCode;

/// What replaces a code.
pub(crate) const MASK: &str = "••••-••••-••••";

/// A run of symbols that may be a code: byte range and letters.
fn candidates(text: &str) -> Vec<(usize, usize, String)> {
    let bytes = text.as_bytes();
    let symbol = |b: u8| GiftCode::ALPHABET.as_bytes().contains(&b.to_ascii_uppercase());
    let word = |b: u8| b.is_ascii_alphanumeric();
    // A separator inside a code: "-", " ", ".", "_", or their percent-encoded forms.
    let separator = |at: usize| -> usize {
        match bytes.get(at..) {
            Some([b'-' | b' ' | b'.' | b'_', ..]) => 1,
            Some([b'%', b'2', b'D' | b'd' | b'0' | b'E' | b'e', ..]) => 3,
            _ => 0,
        }
    };
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let starts = symbol(bytes[at])
            && (at == 0
                || !word(bytes[at - 1])
                || (at >= 3 && separator(at - 3) == 3)
                || (at >= 3 && bytes[at - 3..at].eq_ignore_ascii_case(b"%2f")));
        if !starts {
            at += 1;
            continue;
        }
        let (mut end, mut letters) = (at, String::new());
        while letters.len() < GiftCode::LEN {
            if end > at && letters.len().is_multiple_of(GiftCode::GROUP) {
                end += separator(end);
            }
            match bytes.get(end) {
                Some(b) if symbol(*b) => {
                    letters.push(char::from(b.to_ascii_uppercase()));
                    end += 1;
                }
                _ => break,
            }
        }
        let closed = bytes.get(end).is_none_or(|b| !word(*b));
        if letters.len() == GiftCode::LEN && closed {
            found.push((at, end, letters));
            at = end;
        } else {
            at += 1;
        }
    }
    found
}

/// The well-formed codes in `text`.
pub(crate) fn find(text: &str) -> Vec<GiftCode> {
    candidates(text).iter().filter_map(|(_, _, c)| GiftCode::parse(c).ok()).collect()
}

/// `text` with every code replaced by [`MASK`], whether or not its check letter is right
/// (a mistyped code is one letter away from the real one).
pub(crate) fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (start, end, _) in candidates(text) {
        out.push_str(&text[from..start]);
        out.push_str(MASK);
        from = end;
    }
    out.push_str(&text[from..]);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_found_and_masked_however_they_are_written() {
        let code = GiftCode::from_payload(123_456_789).unwrap();
        let (compact, grouped) = (code.compact(), code.grouped());
        for written in [
            compact.clone(),
            grouped.clone(),
            grouped.to_lowercase(),
            grouped.replace('-', " "),
            grouped.replace('-', "%2D"),
            format!("https://ebk.example/k/{compact}"),
            format!("https%3A%2F%2Febk.example%2Fk%2F{compact}"),
            format!("https://ebk.example/app/#code={}&title=x", grouped.replace('-', "%2D")),
            format!("Le code « {grouped} », merci."),
        ] {
            assert_eq!(find(&written), [code], "{written}");
            let masked = mask(&written);
            assert!(masked.contains(MASK), "{masked}");
            let left: String =
                masked.to_uppercase().chars().filter(char::is_ascii_alphabetic).collect();
            assert!(!left.contains(&compact), "{masked}");
            assert!(!masked.to_uppercase().contains(&compact[4..8]), "{masked}");
        }
        // A wrong check letter is masked but is not a code.
        let last = compact.chars().last().unwrap();
        let other = if last == 'B' { 'C' } else { 'B' };
        let typo = format!("{}{other}", &compact[..11]);
        assert!(find(&typo).is_empty());
        assert_eq!(mask(&typo), MASK);
        for plain in ["b_0123456789abcdef", "Un livre, https://etagere.example/livres/b_1", "", "é"]
        {
            assert_eq!(mask(plain), plain);
        }
    }
}
