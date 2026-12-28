//! The upload gate (`docs/research/09` §3.3): rights declaration, ISBN, type and DRM through
//! `ebc-epub`, blocklist, quotas; then either the book can be given, or it is **held for
//! review** and a person decides.

use ebc_epub::{FileKind, GiftMark, RightsBasis, UploadError};
use ebc_isbn::Isbn13;
use ebc_model::Locale;
use ebc_partner::sha256_hex;

use super::{Connection, MAX_SHORT, clean, locale_of, may_publish, parse_isbn, size_text};
use crate::clock::civil_date;
use crate::mail::OutgoingMail;
use crate::state::{AppState, WriteError};
use crate::store::{Account, BlockKind, Book, Db, Declaration, Marking, ReviewReason, StoreError};
use crate::text::{S, s, sf};

/// Version of the rights declaration text (`S::DeclarationText`), recorded with every
/// upload.
pub const DECLARATION_VERSION: &str = "2026-11-12";

/// Open licences accepted (research 09 §3.5): id and display name.
pub const LICENCES: [(&str, &str); 7] = [
    ("cc0", "CC0 1.0"),
    ("cc-by", "CC BY 4.0"),
    ("cc-by-sa", "CC BY-SA 4.0"),
    ("cc-by-nd", "CC BY-ND 4.0"),
    ("cc-by-nc", "CC BY-NC 4.0"),
    ("cc-by-nc-sa", "CC BY-NC-SA 4.0"),
    ("cc-by-nc-nd", "CC BY-NC-ND 4.0"),
];

/// The upload form.
#[derive(Debug, Clone, Default)]
pub(crate) struct UploadForm {
    pub(crate) title: String,
    pub(crate) author: String,
    pub(crate) isbn: String,
    pub(crate) language: String,
    pub(crate) basis: String,
    pub(crate) death_year: String,
    pub(crate) licence: String,
    pub(crate) licensor: String,
    pub(crate) declared: bool,
    pub(crate) mark: bool,
    pub(crate) file_name: String,
    pub(crate) bytes: Vec<u8>,
}

/// Why an upload is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UploadRefusal {
    CannotUpload,
    TooMany(i64),
    Title,
    Declaration,
    NotPublicDomain(i64),
    Licence,
    Licensor,
    Isbn,
    NoFile,
    TooLarge,
    Type,
    Damaged,
    Drm,
    BlockedFile,
    BlockedIsbn(String),
    QuotaAccount,
    QuotaTotal,
    Internal,
}

impl UploadRefusal {
    /// The sentence shown to the uploader.
    pub(crate) fn message(&self, state: &AppState, locale: Locale) -> String {
        let config = &state.config;
        match self {
            Self::CannotUpload => s(locale, S::ErrCannotUpload).to_owned(),
            Self::TooMany(wait) => {
                sf(locale, S::TooMany, &[("minutes", &(wait / 60 + 1).to_string())])
            }
            Self::Title => s(locale, S::ErrTitle).to_owned(),
            Self::Declaration => s(locale, S::ErrDeclaration).to_owned(),
            Self::NotPublicDomain(year) => {
                sf(locale, S::ErrNotPublicDomain, &[("year", &year.to_string())])
            }
            Self::Licence => s(locale, S::ErrLicence).to_owned(),
            Self::Licensor => s(locale, S::ErrLicensor).to_owned(),
            Self::Isbn => s(locale, S::ErrIsbn).to_owned(),
            Self::NoFile => s(locale, S::ErrNoFile).to_owned(),
            Self::TooLarge => {
                sf(locale, S::ErrTooLarge, &[("max", &size_text(locale, config.max_file_bytes))])
            }
            Self::Type => s(locale, S::ErrType).to_owned(),
            Self::Damaged => s(locale, S::ErrDamaged).to_owned(),
            Self::Drm => s(locale, S::ErrDrm).to_owned(),
            Self::BlockedFile => s(locale, S::ErrBlockedFile).to_owned(),
            Self::BlockedIsbn(isbn) => sf(locale, S::ErrBlockedIsbn, &[("isbn", isbn)]),
            Self::QuotaAccount => sf(
                locale,
                S::ErrQuotaAccount,
                &[("quota", &size_text(locale, config.account_quota_bytes))],
            ),
            Self::QuotaTotal => s(locale, S::ErrQuotaTotal).to_owned(),
            Self::Internal => s(locale, S::ServerError).to_owned(),
        }
    }

    /// The machine-readable code (logs and tests).
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::CannotUpload => "cannot_upload",
            Self::TooMany(_) => "too_many_requests",
            Self::Title => "title_required",
            Self::Declaration => "declaration_required",
            Self::NotPublicDomain(_) => "not_public_domain",
            Self::Licence => "licence_required",
            Self::Licensor => "licensor_required",
            Self::Isbn => "invalid_isbn",
            Self::NoFile => "file_required",
            Self::TooLarge => "file_too_large",
            Self::Type => "unsupported_type",
            Self::Damaged => "invalid_epub",
            Self::Drm => "drm_protected",
            Self::BlockedFile => "blocked_file",
            Self::BlockedIsbn(_) => "blocked_isbn",
            Self::QuotaAccount => "account_quota_exceeded",
            Self::QuotaTotal => "storage_full",
            Self::Internal => "internal",
        }
    }
}

/// The digits of an ISBN-13 up to its registrant (the publisher's prefix), when the range
/// table knows it.
pub(crate) fn prefix_of(isbn13: &str) -> Option<String> {
    let parts = Isbn13::parse(isbn13).ok()?.parts()?;
    Some(format!("{}{}{}", parts.gs1_prefix, parts.group, parts.registrant))
}

/// Whether `text` can stand as a publisher's ISBN prefix: 6 to 13 digits, 978 or 979
/// first (a language group alone, such as 9782, is not one).
pub(crate) fn is_isbn_prefix(text: &str) -> bool {
    (6..=13).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text.starts_with("978") || text.starts_with("979"))
}

/// Why `book` must be looked at, given the records.
fn reasons_for_review(
    db: &Db,
    account: &Account,
    book: &Book,
    marks: &[ebc_epub::RetailerMark],
    hold_first: bool,
) -> Vec<ReviewReason> {
    let mut reasons: Vec<ReviewReason> = Vec::new();
    for isbn in book.isbns() {
        let reason = ReviewReason::ForeignIsbn { isbn: isbn.to_owned() };
        if !account.owns_isbn(isbn) && !reasons.contains(&reason) {
            reasons.push(reason);
        }
    }
    let elsewhere = db.books.iter().filter(|b| b.is_live() && b.account_id != account.id);
    for other in elsewhere {
        let same_isbn = other.isbns().any(|i| book.isbns().any(|j| i == j));
        if other.sha256 == book.sha256 || same_isbn {
            reasons.push(ReviewReason::HostedByAnother { book_id: other.id.clone() });
        }
    }
    reasons.extend(
        marks
            .iter()
            .map(|m| ReviewReason::RetailerMark { kind: m.kind.clone(), entry: m.entry.clone() }),
    );
    if hold_first {
        if book.declaration.basis == RightsBasis::LicensedDistributor {
            reasons.push(ReviewReason::Distributor);
        }
        if account.accepted_at.is_none() {
            reasons.push(ReviewReason::FirstUpload);
        }
    }
    reasons
}

impl AppState {
    /// Counts an upload against the account's hourly limit, before its body is read.
    pub(crate) fn count_upload(&self, account_id: &str) -> Result<(), UploadRefusal> {
        self.counters
            .hit(
                &format!("upload:{account_id}"),
                self.config.rate_uploads_per_hour,
                3_600,
                self.now(),
            )
            .map_err(UploadRefusal::TooMany)
    }

    /// The gate. The account is read again when the book is recorded: one closed or
    /// suspended while the file was on its way gets nothing.
    pub(crate) fn upload(
        &self,
        account: &Account,
        form: UploadForm,
        connection: &Connection,
    ) -> Result<Book, UploadRefusal> {
        let now = self.now();
        let (Some(title), Some(author)) =
            (clean(&form.title, MAX_SHORT, false), clean(&form.author, MAX_SHORT, false))
        else {
            return Err(UploadRefusal::Title);
        };
        let basis = RightsBasis::parse(&form.basis).ok_or(UploadRefusal::Declaration)?;
        if !form.declared {
            return Err(UploadRefusal::Declaration);
        }
        let details = match basis {
            RightsBasis::OwnWork => String::new(),
            RightsBasis::PublicDomain => {
                let (year_now, _, _) = civil_date(now);
                // Life + 70 years, counted from 1 January after the death (CPI L123-1):
                // a work is free on 1 January of (death + 71).
                let latest = year_now - 71;
                let year = form.death_year.trim();
                let parsed = (year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| year.parse::<i64>().ok())
                    .flatten();
                match parsed {
                    Some(death) if death <= latest => format!("†{death}"),
                    _ => return Err(UploadRefusal::NotPublicDomain(latest + 1)),
                }
            }
            RightsBasis::OpenLicence => {
                let licence = LICENCES
                    .iter()
                    .find(|(id, _)| *id == form.licence.trim())
                    .ok_or(UploadRefusal::Licence)?;
                licence.1.to_owned()
            }
            RightsBasis::LicensedDistributor => {
                clean(&form.licensor, MAX_SHORT, false).ok_or(UploadRefusal::Licensor)?
            }
        };
        let isbn13 = match form.isbn.trim() {
            "" => None,
            text => Some(parse_isbn(text).ok_or(UploadRefusal::Isbn)?),
        };
        let language = clean(&form.language, 35, false)
            .filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            .map(|l| l.to_ascii_lowercase());
        if form.bytes.is_empty() {
            return Err(UploadRefusal::NoFile);
        }
        let kind =
            ebc_epub::check_upload(&form.bytes, self.config.max_file_bytes).map_err(|error| {
                match error {
                    UploadError::TooLarge { .. } => UploadRefusal::TooLarge,
                    UploadError::DrmProtected(_) => UploadRefusal::Drm,
                    UploadError::InvalidEpub(_) => UploadRefusal::Damaged,
                    UploadError::Empty => UploadRefusal::NoFile,
                    _ => UploadRefusal::Type,
                }
            })?;
        let sha256 = sha256_hex(&form.bytes);
        let mut embedded: Vec<String> = Vec::new();
        let mut marks = Vec::new();
        let mut marking = if form.mark { Marking::On } else { Marking::Off };
        if kind == FileKind::Epub {
            // Without its package document the file cannot be compared with the blocklist:
            // that is a refusal, not "no ISBN".
            let meta = ebc_epub::read_package(&form.bytes).map_err(|_| UploadRefusal::Damaged)?;
            for isbn in meta.identifiers.iter().flat_map(|i| ebc_isbn::extract_all(i)) {
                let plain = isbn.to_plain();
                if !embedded.contains(&plain) {
                    embedded.push(plain);
                }
            }
            marks = ebc_epub::retailer_marks(&form.bytes);
        }
        if marking == Marking::On {
            marking = try_marking(&form.bytes);
        }
        let size = u64::try_from(form.bytes.len()).unwrap_or(u64::MAX);
        let file_name = file_name(&form.file_name, &title, kind);
        let book_id = self.new_id("b_").map_err(|_| UploadRefusal::Internal)?;
        let identity = account.identity.as_ref().map_or(String::new(), |i| i.name.clone());
        let mut book = Book {
            id: book_id,
            account_id: account.id.clone(),
            sha256: sha256.clone(),
            size_bytes: size,
            kind,
            file_name,
            title,
            author,
            isbn13,
            embedded_isbns: embedded,
            language,
            declaration: Declaration {
                basis,
                details,
                text_version: DECLARATION_VERSION.to_owned(),
                declared_at: now,
                account_id: account.id.clone(),
                declarant: format!("{identity} <{}>", account.email),
            },
            created_at: now,
            removed: None,
            removed_at: None,
            erased_at: None,
            review: Vec::new(),
            marking,
        };
        // Checks against the records, then the file, then the record: everything is read
        // again inside the write, so that two uploads cannot both pass.
        let check = |db: &Db| -> Result<(), UploadRefusal> {
            if !db.account(&account.id).is_some_and(may_publish) {
                return Err(UploadRefusal::CannotUpload);
            }
            if db.blocked(BlockKind::Sha256, &sha256).is_some() {
                return Err(UploadRefusal::BlockedFile);
            }
            for isbn in book.isbns() {
                if db.blocked(BlockKind::Isbn, isbn).is_some() {
                    return Err(UploadRefusal::BlockedIsbn(isbn.to_owned()));
                }
            }
            if db.used_bytes(Some(&account.id)).saturating_add(size)
                > self.config.account_quota_bytes
            {
                return Err(UploadRefusal::QuotaAccount);
            }
            if db.used_bytes(None).saturating_add(size) > self.config.total_quota_bytes {
                return Err(UploadRefusal::QuotaTotal);
            }
            Ok(())
        };
        self.read(|db| check(db))?;
        let failed = |error: StoreError| {
            tracing::error!(%error, "cannot store an uploaded book");
            match error {
                StoreError::Full { .. } => UploadRefusal::QuotaTotal,
                _ => UploadRefusal::Internal,
            }
        };
        self.store.put_blob(&sha256, &form.bytes).map_err(failed)?;
        let event = connection.event(now, &account.id, &book.id, "upload");
        let hold_first = self.config.review_first_upload && !self.is_operator(account);
        let result = self.write(|db| {
            check(db)?;
            let current = db.account(&account.id).ok_or(UploadRefusal::CannotUpload)?;
            let review = reasons_for_review(db, current, &book, &marks, hold_first);
            let mut stored = book.clone();
            stored.review.clone_from(&review);
            db.books.push(stored);
            db.content_log.push(event);
            if !review.is_empty() {
                let path = format!("livres/{}", book.id);
                self.announce(db, now, S::MailReviewSubject, S::MailReviewBody, &book.id, &path);
            }
            Ok(review)
        });
        match result {
            Ok(review) => {
                book.review = review;
                Ok(book)
            }
            Err(WriteError::Refused(refusal)) => {
                self.delete_blob_if_unused(&sha256);
                Err(refusal)
            }
            Err(WriteError::Storage(error)) => {
                self.delete_blob_if_unused(&sha256);
                Err(failed(error))
            }
        }
    }

    /// Mails the operator that `id` waits for them at `path`.
    pub(crate) fn announce(
        &self,
        db: &mut Db,
        now: i64,
        subject: S,
        body: S,
        id: &str,
        path: &str,
    ) {
        let locale = db
            .accounts
            .iter()
            .find(|a| a.email == self.config.operator_email)
            .map_or_else(Locale::default, |a| locale_of(&a.locale));
        let link = format!("{}/{path}", self.config.public_url);
        let values = [("id", id), ("shelf", self.config.name.as_str()), ("link", &link)];
        let mail = OutgoingMail {
            to: self.config.operator_email.clone(),
            subject: sf(locale, subject, &values),
            text: sf(locale, body, &values),
        };
        db.push_mail(mail, now, None);
    }

    /// The operator approves a book held for review. (A refusal is a decision with a
    /// statement of reasons: [`AppState::refuse_review`].)
    pub(crate) async fn approve_review(
        &self,
        book_id: &str,
        own_prefixes: &[String],
    ) -> Result<(), super::DecideError> {
        use super::DecideError;
        let now = self.now();
        self.write(|db| {
            let book = db
                .books
                .iter_mut()
                .find(|b| b.id == book_id && b.is_live() && !b.review.is_empty())
                .ok_or(DecideError::Invalid)?;
            book.review.clear();
            let (owner, title) = (book.account_id.clone(), book.title.clone());
            // Only prefixes of this book's own ISBNs.
            let prefixes: Vec<String> = book
                .isbns()
                .filter_map(prefix_of)
                .filter(|p| is_isbn_prefix(p) && own_prefixes.contains(p))
                .collect();
            let account = db.account_mut(&owner).ok_or(DecideError::Invalid)?;
            account.accepted_at.get_or_insert(now);
            for prefix in prefixes {
                if !account.isbn_prefixes.contains(&prefix) {
                    account.isbn_prefixes.push(prefix);
                }
            }
            let (email, locale) = (account.email.clone(), locale_of(&account.locale));
            if !email.is_empty() && email != self.config.operator_email {
                let link = format!("{}/livres/{book_id}", self.config.public_url);
                let values =
                    [("title", title.as_str()), ("shelf", &self.config.name), ("link", &link)];
                let mail = OutgoingMail {
                    to: email,
                    subject: sf(locale, S::MailApprovedSubject, &values),
                    text: sf(locale, S::MailApprovedBody, &values),
                };
                db.push_mail(mail, now, None);
            }
            Ok(())
        })
        .map_err(|e| match e {
            WriteError::Refused(e) => e,
            WriteError::Storage(_) => DecideError::Internal,
        })?;
        self.settle().await;
        Ok(())
    }

    /// The rights holder chooses whether delivered copies carry the gift's identifier.
    pub(crate) fn set_marking(
        &self,
        account: &Account,
        book_id: &str,
        on: bool,
        connection: &Connection,
    ) -> Result<(), super::GiftError> {
        use super::GiftError;
        let sha256 = self
            .read(|db| {
                db.book(book_id)
                    .filter(|b| b.is_live() && b.account_id == account.id)
                    .map(|b| b.sha256.clone())
            })
            .ok_or(GiftError::Forbidden)?;
        let marking = if on {
            let blob = self.store.open_blob(&sha256).map_err(|_| GiftError::Internal)?;
            let bytes = blob.ok_or(GiftError::Internal)?.read().map_err(|_| GiftError::Internal)?;
            try_marking(&bytes)
        } else {
            Marking::Off
        };
        let event = connection.event(self.now(), &account.id, book_id, "modify");
        self.write(|db| {
            let book = db
                .books
                .iter_mut()
                .find(|b| b.id == book_id && b.is_live() && b.account_id == account.id)
                .ok_or(())?;
            book.marking = marking;
            db.content_log.push(event);
            Ok(())
        })
        .map_err(|e| match e {
            WriteError::Refused(()) => GiftError::Forbidden,
            WriteError::Storage(_) => GiftError::Internal,
        })
    }
}

/// Marks the file once to learn whether it can be marked.
fn try_marking(bytes: &[u8]) -> Marking {
    match mark_copy(bytes, "c_0000000000000000", Locale::default()) {
        Ok(_) => Marking::On,
        Err(error) => Marking::Impossible { reason: error.to_string() },
    }
}

/// A copy of an EPUB with the identifier of one gift, never a name.
pub(crate) fn mark_copy(
    bytes: &[u8],
    gift_id: &str,
    locale: Locale,
) -> Result<Vec<u8>, ebc_epub::MarkError> {
    let paragraphs =
        [sf(locale, S::MarkText, &[("gift", gift_id)]), s(locale, S::MarkExplanation).to_owned()];
    ebc_epub::mark_epub(
        bytes,
        &GiftMark {
            gift_id,
            heading: s(locale, S::MarkHeading),
            paragraphs: &paragraphs,
            language: locale.code(),
        },
    )
}

/// The file name offered to devices: the uploaded name made safe, or one from the title,
/// with the sniffed extension.
fn file_name(uploaded: &str, title: &str, kind: FileKind) -> String {
    let encoded =
        percent_encoding::utf8_percent_encode(uploaded, percent_encoding::NON_ALPHANUMERIC)
            .to_string();
    ebc_epub::decode_file_name(&encoded, kind)
        .or_else(|| {
            let encoded =
                percent_encoding::utf8_percent_encode(title, percent_encoding::NON_ALPHANUMERIC)
                    .to_string();
            ebc_epub::decode_file_name(&format!("{encoded}.x"), kind)
        })
        .unwrap_or_else(|| format!("livre.{}", kind.extension()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe() {
        assert_eq!(
            file_name("../../etc/Le Horla.EPUB", "Le Horla", FileKind::Epub),
            "Le Horla.epub"
        );
        assert_eq!(file_name("", "L'Étranger", FileKind::Pdf), "L'Étranger.pdf");
        assert_eq!(file_name("", "", FileKind::Epub), "livre.epub");
        assert_eq!(file_name("a\r\nb.pdf", "x", FileKind::Pdf), "ab.pdf");
    }

    #[test]
    fn isbn_prefixes_end_at_the_registrant() {
        assert_eq!(prefix_of("9782070360024").as_deref(), Some("978207"));
        assert_eq!(prefix_of("nonsense"), None);
        for (text, ok) in [("978207", true), ("9782070", true), ("9782", false), ("123456", false)]
        {
            assert_eq!(is_isbn_prefix(text), ok, "{text}");
        }
    }
}
