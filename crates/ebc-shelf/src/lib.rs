//! eBook Cadeau **shelf**: the service that hosts rights holders' eBook files and gives
//! them with eBook Cadeau cards.
//!
//! The core service (`ebc-server`) never holds a book. A shelf stores the files of their
//! rights holders — an author or publisher for their own books (`EBC_SHELF_MODE=own`), or
//! many rights holders (`multi`) — and registers with the core **as a partner**, exactly
//! like a store (`EBC_PARTNERS` at the core, the signed partner API of `docs/api.md` §4).
//! It creates `partner_file` gifts and answers the core's signed link requests on each
//! claim with a short-lived download link on its own host (§4.5).
//!
//! The shelf is the part that is a **host** in law when it stores other people's files (DSA
//! art. 6), so the hosting duties live here (`docs/juridique/01-etude-droit-francais.md`
//! §7, `docs/research/09-legal-gifting-and-commerce.md` §2–§3):
//!
//! * accounts by verified e-mail (sign-in links), by invitation, with identification;
//! * an upload gate through `ebc-epub` (sniffing, DRM refusal, size limit), a mandatory
//!   rights declaration recorded with time and account, a blocklist, quotas, and a review
//!   by a person for doubtful uploads;
//! * notice and action (DSA art. 16), decisions that can be undone until they are final,
//!   statements of reasons (art. 17), complaints without signing in, a repeat-infringer
//!   policy, terms, contact points and a legal notice;
//! * retention periods for every kind of record.
//!
//! **Gift codes are never stored**: cards and codes are asked from the core each time.
//!
//! Like the core it is a library plus a thin binary:
//!
//! ```
//! let (state, _outbox) = ebc_shelf::AppState::for_tests(); // in memory, test secrets
//! let router: axum::Router = ebc_shelf::app(state);
//! # let _ = router;
//! ```
//!
//! # Map
//!
//! * [`config`] — environment variables; [`store`] — records, [`MemoryStore`],
//!   [`FileStore`]; [`core`] — the signed client of the core's partner API (the protocol
//!   itself is the crate `ebc-partner`); [`mail`] — mail by SMTP; [`clock`] — injected time
//!   and randomness.
//! * [`app`] — the router; [`serve`] — serving it with time-outs and a connection cap.
//!
//! What the code does **not** settle (counsel, operator): see the crate's README.

#![forbid(unsafe_code)]

pub mod clock;
mod codes;
pub mod config;
pub mod core;
pub mod mail;
mod pages;
mod routes;
mod serve;
mod service;
mod state;
pub mod store;
mod text;

pub use clock::{Clock, Entropy, FnClock, ManualClock, OsEntropy, SystemClock};
pub use config::{Config, Invitations, LegalInfo, MULTI_ACKNOWLEDGEMENT, Mode, Retention};
pub use mail::{Mailer, MemoryMailer, OutgoingMail, SmtpMailer};
pub use routes::app;
pub use serve::serve;
pub use service::{DECLARATION_VERSION, LICENCES};
pub use state::{AppState, AppStateBuilder, Inner, ShelfError, orphans};
pub use store::{Db, FileStore, MemoryStore, Store, StoreError};
