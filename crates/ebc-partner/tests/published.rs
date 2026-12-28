//! A key that can be read in this repository is known to everybody. Whatever the documents,
//! samples, configurations and tests show must be refused in production.
#![allow(clippy::unwrap_used, missing_docs)]

use std::path::{Path, PathBuf};

use ebc_partner::{KeyError, PublicKey, Secret, SecretPolicy, SigningKey};

/// Built or downloaded things, and prose about the law and the market (full of long links).
const SKIPPED: [&str; 8] =
    ["target", "node_modules", ".git", "pkg", "artifacts", "fixtures", "research", "business"];
const TEXT: [&str; 17] = [
    "md", "rs", "toml", "php", "mjs", "js", "ts", "sh", "py", "yml", "yaml", "json", "txt", "html",
    "service", "env", "example",
];

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !SKIPPED.contains(&name.as_str()) {
                files(&path, found);
            }
        } else if path.extension().is_some_and(|e| TEXT.contains(&&*e.to_string_lossy())) {
            found.push(path);
        }
    }
}

/// The words of a line, cut at everything that cannot be part of a key.
fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !(c.is_ascii_alphanumeric() || "_-+".contains(c)))
        .filter(|word| !word.is_empty())
}

fn is_hex_key(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

#[test]
fn every_key_written_in_the_repository_is_refused_in_production() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = Vec::new();
    files(&root, &mut paths);
    assert!(paths.len() > 100, "the repository is not around this crate");
    let production = SecretPolicy::Production;
    let (mut keys, mut accepted) = (0, Vec::new());
    for path in &paths {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for (number, line) in text.lines().enumerate() {
            let speaks_of_keys = {
                let lower = line.to_ascii_lowercase();
                ["secret", "seed", "private"].iter().any(|word| lower.contains(word))
            };
            for word in words(line) {
                let refused = if let Some(digits) = word.strip_prefix("ebc_pk_") {
                    !is_hex_key(digits) || PublicKey::parse(word).is_err()
                } else if let Some(digits) = word.strip_prefix("ebc_ed_") {
                    !is_hex_key(digits)
                        || SigningKey::parse(word)
                            .is_ok_and(|key| key.check(production) == Err(KeyError::Published))
                } else if word.starts_with("ebc_sk_")
                    || (speaks_of_keys && word.bytes().any(|b| b.is_ascii_digit()))
                {
                    Secret::parse(word, production).is_err()
                } else {
                    continue;
                };
                keys += usize::from(is_hex_key(word.get(7..).unwrap_or("")));
                if !refused {
                    accepted.push(format!("{}:{}", path.display(), number + 1));
                }
            }
        }
    }
    assert!(keys >= 4, "the published vectors were not found: {keys}");
    assert!(
        accepted.is_empty(),
        "add these keys to PUBLISHED_KEYS (crates/ebc-partner/src/keys.rs): {accepted:#?}"
    );
}
