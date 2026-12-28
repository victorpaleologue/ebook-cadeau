//! A gift's identifier written into a copy of an EPUB: one Dublin Core element in the
//! package metadata, and one short page at the end of the book.
//!
//! The mark names a **gift**, never a person, and it hides nothing: it is a visible page,
//! easy to remove. It lets the service that delivered a copy find the gift again; it
//! prevents nothing and proves little.
//!
//! Marked copies of an EPUB 2, an EPUB 3 and a fixed-layout EPUB 3 passed EPUBCheck 5.4.0
//! without error or warning (2026-12-27, by hand: the tests here do not run it).

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// The manifest id of the added page.
pub(crate) const MARK_ID: &str = "ebc-gift-mark";
/// The file name of the added page, next to the package document.
pub const MARK_FILE: &str = "ebc-gift-mark.xhtml";

/// What to write into the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GiftMark<'a> {
    /// The gift's identifier (letters, digits, `_` and `-`).
    pub gift_id: &'a str,
    /// Heading of the added page.
    pub heading: &'a str,
    /// Paragraphs of the added page.
    pub paragraphs: &'a [String],
    /// Language of these texts (BCP 47).
    pub language: &'a str,
}

/// Why a file cannot be marked. The file itself may be perfectly good: a service then
/// delivers it unchanged and says so.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MarkError {
    /// Not an EPUB (a PDF, for example).
    #[error("not an EPUB")]
    NotEpub,
    /// The book carries a digital signature, which a change would break.
    #[error("the book is signed")]
    Signed,
    /// The book already carries a gift mark.
    #[error("the book already carries a gift mark")]
    AlreadyMarked,
    /// The identifier or the language is not in the accepted form.
    #[error("unusable mark")]
    InvalidMark,
    /// The package document has a form this function does not rewrite.
    #[error("the package document cannot be completed: {0}")]
    Package(String),
    /// The archive could not be read or written.
    #[error("archive: {0}")]
    Archive(String),
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn page(mark: &GiftMark<'_>, epub3: bool) -> String {
    let language = mark.language;
    let (doctype, attributes) = if epub3 {
        ("<!DOCTYPE html>", format!("xml:lang=\"{language}\" lang=\"{language}\""))
    } else {
        (
            "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.1//EN\" \
             \"http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd\">",
            format!("xml:lang=\"{language}\""),
        )
    };
    let heading = escape(mark.heading);
    let paragraphs: String =
        mark.paragraphs.iter().map(|p| format!("<p>{}</p>\n", escape(p))).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{doctype}\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" {attributes}>\n\
         <head><title>{heading}</title></head>\n<body>\n<h1>{heading}</h1>\n{paragraphs}</body>\n\
         </html>\n"
    )
}

/// Where to insert a child at the end of `node`, and the prefix its element names carry.
fn end_of<'t>(
    opf: &'t str,
    package: roxmltree::Node<'_, '_>,
    name: &str,
) -> Result<(usize, &'t str), MarkError> {
    let problem = |why: &str| MarkError::Package(format!("{name}: {why}"));
    let mut nodes = package.children().filter(|n| n.is_element() && n.tag_name().name() == name);
    let node = nodes.next().ok_or_else(|| problem("missing"))?;
    if nodes.next().is_some() {
        return Err(problem("repeated"));
    }
    let range = node.range();
    let source = opf.get(range.clone()).ok_or_else(|| problem("unreadable"))?;
    let close = source.rfind("</").ok_or_else(|| problem("empty"))?;
    let qualified = source[close + 2..].trim_end_matches('>').trim();
    if !qualified.ends_with(name) {
        return Err(problem("empty"));
    }
    let prefix = &qualified[..qualified.len() - name.len()];
    let prefix_start = range.start + close + 2;
    let prefix = &opf[prefix_start..prefix_start + prefix.len()];
    Ok((range.start + close, prefix))
}

/// The package document with the metadata element, the manifest item and the spine entry.
fn complete_package(opf: &str, mark: &GiftMark<'_>) -> Result<(String, bool), MarkError> {
    let document = crate::parse_xml(opf).map_err(|e| MarkError::Package(e.to_string()))?;
    let package = document.root_element();
    if package.tag_name().name() != "package" {
        return Err(MarkError::Package("not a package document".to_owned()));
    }
    if document.descendants().any(|n| n.attribute("id") == Some(MARK_ID)) {
        return Err(MarkError::AlreadyMarked);
    }
    if document.descendants().any(|n| n.is_element() && n.tag_name().name() == "dc-metadata") {
        return Err(MarkError::Package("metadata in the OEB 1 form".to_owned()));
    }
    let epub3 = package.attribute("version").is_some_and(|v| v.trim().starts_with('3'));
    let fixed_layout = epub3 && opf.contains("pre-paginated");
    let (metadata, _) = end_of(opf, package, "metadata")?;
    let (manifest, item_prefix) = end_of(opf, package, "manifest")?;
    let (spine, ref_prefix) = end_of(opf, package, "spine")?;
    // The page has no fixed size, so in a fixed-layout book it is declared reflowable.
    let properties = if fixed_layout { " properties=\"rendition:layout-reflowable\"" } else { "" };
    let mut insertions = [
        (
            metadata,
            format!(
                "<dc:relation xmlns:dc=\"http://purl.org/dc/elements/1.1/\">eBook Cadeau {}\
                 </dc:relation>\n",
                mark.gift_id
            ),
        ),
        (
            manifest,
            format!(
                "<{item_prefix}item id=\"{MARK_ID}\" href=\"{MARK_FILE}\" \
                 media-type=\"application/xhtml+xml\"/>\n"
            ),
        ),
        (spine, format!("<{ref_prefix}itemref idref=\"{MARK_ID}\"{properties}/>\n")),
    ];
    insertions.sort_by_key(|(at, _)| *at);
    let mut out = String::with_capacity(opf.len() + 512);
    let mut from = 0;
    for (at, text) in &insertions {
        out.push_str(&opf[from..*at]);
        out.push_str(text);
        from = *at;
    }
    out.push_str(&opf[from..]);
    crate::parse_xml(&out).map_err(|e| MarkError::Package(e.to_string()))?;
    Ok((out, epub3))
}

/// A copy of the EPUB `bytes` carrying `mark`: a `dc:relation` element
/// (`eBook Cadeau <gift id>`) and a last page. Every other entry is copied as it is,
/// compressed bytes included; the same input gives the same output.
///
/// Run [`crate::sniff`] on the file first. Never panics on hostile input.
///
/// # Errors
/// [`MarkError`]: the caller then delivers the file unchanged.
pub fn mark_epub(bytes: &[u8], mark: &GiftMark<'_>) -> Result<Vec<u8>, MarkError> {
    let plain = |text: &str, max: usize| {
        !text.is_empty()
            && text.len() <= max
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };
    if !plain(mark.gift_id, 64) || !plain(mark.language, 35) {
        return Err(MarkError::InvalidMark);
    }
    if !crate::looks_like_epub(bytes) {
        return Err(MarkError::NotEpub);
    }
    let failed = |e: zip::result::ZipError| MarkError::Archive(e.to_string());
    let mut archive = crate::open_archive(bytes).map_err(MarkError::Archive)?;
    if archive.file_names_raw().any(|n| n.eq_ignore_ascii_case(b"META-INF/signatures.xml")) {
        return Err(MarkError::Signed);
    }
    let package_error = |e: crate::PackageError| MarkError::Package(e.to_string());
    let path = crate::package_path(&mut archive).map_err(package_error)?;
    let opf = crate::read_entry(&mut archive, &path).map_err(package_error)?;
    if let Some(declared) = opf.split("?>").next().filter(|d| d.starts_with("<?xml"))
        && !declared.to_ascii_lowercase().contains("utf-8")
        && declared.contains("encoding")
    {
        return Err(MarkError::Package("not UTF-8".to_owned()));
    }
    let (opf, epub3) = complete_package(&opf, mark)?;
    let mark_path = match path.rsplit_once('/') {
        Some((directory, _)) => format!("{directory}/{MARK_FILE}"),
        None => MARK_FILE.to_owned(),
    };
    if archive.file_names_raw().any(|n| n.eq_ignore_ascii_case(mark_path.as_bytes())) {
        return Err(MarkError::AlreadyMarked);
    }
    let options = SimpleFileOptions::DEFAULT.compression_method(CompressionMethod::Deflated);
    let mut out = ZipWriter::new(Cursor::new(Vec::with_capacity(bytes.len() + 4_096)));
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(failed)?;
        if entry.name_raw() == path.as_bytes() {
            out.start_file(path.as_str(), options).map_err(failed)?;
            out.write_all(opf.as_bytes()).map_err(|e| MarkError::Archive(e.to_string()))?;
        } else {
            out.raw_copy_file(entry).map_err(failed)?;
        }
    }
    out.start_file(mark_path.as_str(), options).map_err(failed)?;
    out.write_all(page(mark, epub3).as_bytes()).map_err(|e| MarkError::Archive(e.to_string()))?;
    let marked = out.finish().map_err(failed)?.into_inner();
    // The result must pass the same gate as the original.
    crate::sniff(&marked).map_err(|e| MarkError::Archive(e.to_string()))?;
    Ok(marked)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::testing::{CONTAINER_XML, pdf, zip_of};

    const OPF3: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:1</dc:identifier><dc:title>L’Été</dc:title><dc:language>fr</dc:language></metadata>
<manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest>
<spine><itemref idref="c1"/></spine>
</package>"#;
    const OPF2: &str = r#"<?xml version="1.0"?><!DOCTYPE package PUBLIC "+//ISBN 0-9673008-1-9//DTD OEB 1.2 Package//EN" "http://openebook.org/dtds/oeb-1.2/oebpkg12.dtd">
<opf:package xmlns:opf="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><opf:metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Un</dc:title></opf:metadata><opf:manifest><opf:item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></opf:manifest><opf:spine toc="ncx"><opf:itemref idref="c1"/></opf:spine ></opf:package>"#;

    fn book(opf: &str, extra: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut entries: Vec<(&str, &[u8], bool)> = vec![
            ("mimetype", b"application/epub+zip", false),
            ("META-INF/container.xml", CONTAINER_XML.as_bytes(), true),
            ("OEBPS/package.opf", opf.as_bytes(), true),
            ("OEBPS/c1.xhtml", b"<html><body><p>Un.</p></body></html>", true),
            ("OEBPS/", b"", false),
            ("OEBPS/fonts/a.otf", &[7u8; 5_000], false),
        ];
        entries.extend_from_slice(extra);
        zip_of(&entries)
    }

    fn entry(bytes: &[u8], name: &str) -> String {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
        text
    }

    fn mark<'a>(paragraphs: &'a [String]) -> GiftMark<'a> {
        GiftMark {
            gift_id: "c_0123456789abcdef",
            heading: "Exemplaire <offert> & marqué",
            paragraphs,
            language: "fr",
        }
    }

    #[test]
    fn the_mark_is_in_the_metadata_and_on_a_last_page_and_nothing_else_changes() {
        let text = ["Cadeau c_0123456789abcdef".to_owned()];
        for (opf, doctype) in [(OPF3, "<!DOCTYPE html>"), (OPF2, "XHTML 1.1")] {
            let original = book(opf, &[]);
            let marked = mark_epub(&original, &mark(&text)).unwrap();
            assert_eq!(marked, mark_epub(&original, &mark(&text)).unwrap(), "deterministic");
            assert_eq!(crate::sniff(&marked), Ok(crate::FileKind::Epub));
            let package = entry(&marked, "OEBPS/package.opf");
            let document = crate::parse_xml(&package).unwrap();
            let relation =
                document.descendants().find(|n| n.tag_name().name() == "relation").unwrap();
            assert_eq!(relation.text(), Some("eBook Cadeau c_0123456789abcdef"));
            let opf_ns = Some("http://www.idpf.org/2007/opf");
            let spine: Vec<&str> = document
                .descendants()
                .filter(|n| n.tag_name().name() == "itemref" && n.tag_name().namespace() == opf_ns)
                .filter_map(|n| n.attribute("idref"))
                .collect();
            assert_eq!(spine, ["c1", MARK_ID], "the last page");
            assert!(document.descendants().any(|n| n.tag_name().name() == "item"
                && n.tag_name().namespace() == opf_ns
                && n.attribute("href") == Some(MARK_FILE)));
            let page = entry(&marked, "OEBPS/ebc-gift-mark.xhtml");
            assert!(page.contains(doctype), "{page}");
            assert!(page.contains("Exemplaire &lt;offert&gt; &amp; marqué"), "{page}");
            crate::parse_xml(&page).unwrap();
            // Every other entry is untouched, compressed bytes and order included.
            let raw = |bytes: &[u8]| {
                let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
                let mut all = Vec::new();
                for index in 0..archive.len() {
                    let mut entry = archive.by_index_raw(index).unwrap();
                    let mut data = Vec::new();
                    entry.read_to_end(&mut data).unwrap();
                    if !entry.name().unwrap().contains("package.opf") {
                        all.push((entry.name().unwrap().into_owned(), entry.crc32(), data));
                    }
                }
                all
            };
            let (before, after) = (raw(&original), raw(&marked));
            assert_eq!(before[..], after[..before.len()]);
            assert_eq!(after.len(), before.len() + 1);
            // Marking twice is refused, and the mark is recognised on an upload.
            assert_eq!(mark_epub(&marked, &mark(&text)), Err(MarkError::AlreadyMarked));
            assert_eq!(crate::retailer_marks(&marked)[0].kind, "gift_copy");
        }
        let fixed = OPF3.replace(
            "</metadata>",
            "<meta property=\"rendition:layout\">pre-paginated</meta></metadata>",
        );
        let marked = mark_epub(&book(&fixed, &[]), &mark(&text)).unwrap();
        assert!(entry(&marked, "OEBPS/package.opf").contains("rendition:layout-reflowable"));
    }

    #[test]
    fn files_that_cannot_be_marked_are_refused_not_damaged() {
        let text = ["x".to_owned()];
        assert_eq!(mark_epub(&pdf(), &mark(&text)), Err(MarkError::NotEpub));
        let signed = book(OPF3, &[("META-INF/signatures.xml", b"<signatures/>", true)]);
        assert_eq!(mark_epub(&signed, &mark(&text)), Err(MarkError::Signed));
        for broken in [
            OPF3.replace("<spine><itemref idref=\"c1\"/></spine>", "<spine/>"),
            OPF3.replace("<spine><itemref idref=\"c1\"/></spine>", ""),
            OPF3.replace("encoding=\"UTF-8\"", "encoding=\"ISO-8859-1\""),
            "<package/>".to_owned(),
            "not xml".to_owned(),
        ] {
            let result = mark_epub(&book(&broken, &[]), &mark(&text));
            assert!(matches!(result, Err(MarkError::Package(_))), "{result:?}\n{broken}");
        }
        for (gift_id, language) in [("", "fr"), ("a b", "fr"), ("a\"><x", "fr"), ("c_1", "f\"r")] {
            let bad = GiftMark { gift_id, language, ..mark(&text) };
            assert_eq!(mark_epub(&book(OPF3, &[]), &bad), Err(MarkError::InvalidMark));
        }
        let good = book(OPF3, &[]);
        for position in (0..good.len()).step_by(13) {
            let mut mutated = good.clone();
            mutated[position] ^= 0x55;
            let _ = mark_epub(&mutated, &mark(&text));
        }
    }
}
