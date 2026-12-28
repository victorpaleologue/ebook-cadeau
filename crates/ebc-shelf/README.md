# ebc-shelf — the shelf

The service that **hosts rights holders' eBook files** and gives them with eBook Cadeau
cards. eBook Cadeau is two services (owner decision, `docs/api.md`):

- the **core** (`crates/ebc-server`) holds gifts, codes, cards and redemption pages and
  **never stores a book file**;
- the **shelf** (this crate) stores the files of their rights holders and registers with
  the core **as a partner, exactly like a store** (`EBC_PARTNERS`, the signed partner API,
  crate `ebc-partner`). It creates `partner_file` gifts and, on each claim, answers the
  core's signed request with a short-lived download link on its own host.

> **Legal status of this crate**: the duties below follow the French study
> (`docs/juridique/01-etude-droit-francais.md` §7) and the earlier research
> (`docs/research/09`). Both are material to brief a lawyer, **not legal advice**. Nothing
> here has been reviewed by counsel: the terms, legal notice, statements of reasons and
> retention periods are **drafts**.

## Two ways to run it

**`own` (default, the only mode meant for real use today).** One account: the author or
publisher who runs the shelf hosts **their own** books. They are then the provider of that
content rather than a host in the sense of the DSA (study §7.2); the legal notice is still
due. The person who uploads is also the person who receives notices: nobody else looks. The
pages say so.

**`multi`: several rights holders, by invitation. Not ready for open sign-up**, which the
shelf does not offer. The operator becomes the host of other people's files, with the duties
listed below. It starts only with

- `EBC_SHELF_MULTI_ACKNOWLEDGE=i-review-uploads-and-notices-every-day`, which is a promise
  about people, not a setting: the software holds doubtful uploads and mails every notice,
  but somebody has to read them;
- `EBC_SHELF_INVITED`, the e-mail addresses that may open an account.

It is also the way to run a shelf **for one author who is not the operator**: invite that one
address, and notices are handled outside the author's account.

Before inviting strangers, at least: terms reviewed by counsel, a person every working day, a
check of who the uploader is (the form is only a statement), and the "Known limits" below.

## Run it

Development, on one machine (short published secrets and plain http are accepted only with
the `DEV_MODE` variables, and only on a private address):

```sh
# 1. The core knows the shelf as a partner (crates/ebc-server/partners.dev.toml: the entry
#    "etagere", with partner_file = true and redirect_hosts = ["127.0.0.1:8104"]).
EBC_DEV_MODE=1 EBC_PARTNERS=crates/ebc-server/partners.dev.toml cargo run -p ebc-server

# 2. The shelf, with a local SMTP sink:
EBC_SHELF_DEV_MODE=1 \
EBC_SHELF_OPERATOR_EMAIL=autrice@exemple.fr \
EBC_SHELF_PARTNER_SECRET=dev-secret-etagere-0123456789 \
EBC_SMTP_URL=smtp://127.0.0.1:2525 \
cargo run -p ebc-shelf
# → http://127.0.0.1:8104/  (sign in with the operator address; the link arrives by mail)
```

For real:

```sh
ebc-shelf genkey          # prints EBC_SHELF_SECRET, EBC_SHELF_PARTNER_SECRET, an optional signing key
EBC_SHELF_PUBLIC_URL=https://etagere.example EBC_CORE_URL=https://ebk.example \
EBC_SHELF_OPERATOR_EMAIL=… EBC_SMTP_URL=smtps://… EBC_SHELF_TRUST_PROXY=1 \
EBC_SHELF_SECRET_FILE=/run/secrets/shelf EBC_SHELF_PARTNER_SECRET_FILE=/run/secrets/partner \
EBC_SHELF_INIT=1 ebc-shelf   # EBC_SHELF_INIT only the first time
```

As a library (tests and demos mount it in-process, as the core does):

```rust
let (state, outbox) = ebc_shelf::AppState::for_tests();   // in memory, test secrets
let router: axum::Router = ebc_shelf::app(state.clone());
```

### Deploying: what the code requires, what remains yours

The shelf **refuses to start** with a secret that is short, regular or published in this
repository, a public address or a remote core without https, a second process on the same
data directory, records that are missing or damaged, or an empty data directory without
`EBC_SHELF_INIT=1` (usually a wrong path or an unmounted disk).

Yours:

- **A TLS reverse proxy** in front (the shelf speaks plain HTTP/1.1), with
  `EBC_SHELF_TRUST_PROXY=1`, slow-reader limits, and access logs **without paths**: paths
  hold sign-in, download and decision links; the shelf redacts them in its own log, the proxy
  does not. Make it write the client's address **and port**, which the law's connection log
  needs behind shared addresses — nginx:
  `proxy_set_header X-Forwarded-For "$remote_addr:$remote_port";` (`[$remote_addr]:$remote_port`
  for IPv6 clients), Caddy: see `deploy/Caddyfile`. The core understands the same forms. With a
  proxy that writes `Forwarded` (RFC 7239) instead, set `EBC_SHELF_TRUST_PROXY=forwarded`.
- **At the core**: one `[[partners]]` entry with `partner_file = true` (off by default),
  `redirect_hosts = ["<shelf host>"]`, `secret`, and optionally `public_key` for the signing
  key. `max_claims` is set there.
- **An encrypted disk** and a separate system user: the shelf writes 0600 files in 0700
  directories, unencrypted. `deploy/` has unit files, proxy, backup and restore.
- **Backups** of the data directory, encrypted, with a stated lifetime (a book erased here
  lives in them until they expire). After a restore, look at `/moderation`: decisions and
  cancellations made since the backup are gone from the shelf, although cancelled gifts stay
  cancelled at the core.
- **A real SMTP relay** with TLS. Without mail nobody can sign in or be told a decision.
- **Monitoring** of `GET /healthz` (`503` when the disk is full or read-only) and of the log
  (`ERROR` lines: storage, clock, proxy, files no record names). Periodic work runs every five
  minutes. If the clock is more than two days ahead of the last time noted, or an hour behind it
  — also at a start — nothing is erased for good during seven days.
- **Somebody who reads** the operator's mailbox and the contact address every working day.
- Key rotation: put the new partner secret in `EBC_SHELF_PARTNER_PREVIOUS_SECRET` here and in
  `previous_secret` at the core, swap both, then remove the old one. Changing
  `EBC_SHELF_SECRET` breaks open forms and **the complaint links already mailed**.

### Coming from an older version

Earlier versions stored the gift codes in clear, and asked for a telephone number, a date and
a place of birth. The first start of this version removes all of them from `db.json`, masks
the codes quoted in notices and complaints and moves the download log to its own file. **Old backups and copies still hold these data: destroy them**,
or keep them as secrets until they expire. If a copy may have leaked, reissue the gifts it
lists.

## Configuration

| Variable | Default | Meaning |
|---|---|---|
| `EBC_SHELF_DEV_MODE` | `0` | `1`: plain http, short and published secrets accepted; refused with a public address |
| `EBC_SHELF_INIT` | — | `1` once, to create the data directory's records |
| `EBC_SHELF_BIND` | `127.0.0.1:8104` | listen address |
| `EBC_SHELF_PUBLIC_URL` | — (required) | `https://host[:port]`, no path. Download links and the core's link requests are for this host |
| `EBC_SHELF_DATA_DIR` | `./var-shelf` | see "The data directory" |
| `EBC_SHELF_NAME` | `Étagère eBook Cadeau` | name shown on every page and in mails |
| `EBC_SHELF_MODE` | `own` | `own` or `multi`, above |
| `EBC_SHELF_MULTI_ACKNOWLEDGE`, `EBC_SHELF_INVITED` | — | required in `multi` mode, above (addresses separated by commas or spaces) |
| `EBC_SHELF_REVIEW_FIRST_UPLOAD` | `1` | hold for review the uploads of an account until the operator has accepted one (deleting a held one, or having it refused, changes nothing), and every upload by a distributor (the operator's own excepted) |
| `EBC_SHELF_OPERATOR_EMAIL` | — (required) | the operator's account: moderates; in `own` mode the only one. Read on every request: change it and the former operator loses the moderation pages |
| `EBC_SHELF_SECRET` | — (required; generated in development) | key of form tokens, decision links and pseudonyms |
| `EBC_CORE_URL` | — (required) | where the shelf connects to the core; http only on the same machine |
| `EBC_CORE_PUBLIC_URL` | `EBC_CORE_URL` | the core's public address: designer link, and the host requests are signed for |
| `EBC_SHELF_PARTNER_ID` | `etagere` | the shelf's id at the core |
| `EBC_SHELF_PARTNER_SECRET` | — (required) | the secret shared with the core |
| `EBC_SHELF_PARTNER_PREVIOUS_SECRET` | — | also accepted from the core, during a rotation |
| `EBC_SHELF_PARTNER_SIGNING_KEY` | — | `ebc_ed_…`: sign the shelf's requests with Ed25519 instead of the shared secret |
| `EBC_SMTP_URL` | — | `smtps://…` or `smtp://…?tls=required` |
| `EBC_SHELF_MAIL_FROM` | `etagere@localhost` | sender of every mail |
| `EBC_SHELF_CONTACT_EMAIL` | — | the point of contact (DSA arts 11–12). **Set it** |
| `EBC_SHELF_LEGAL_OPERATOR_NAME`, `…_OPERATOR_ADDRESS`, `…_OPERATOR_REGISTRATION`, `…_PUBLICATION_DIRECTOR`, `…_HOST_NAME`, `…_HOST_ADDRESS`, `…_HOST_PHONE` | — | the legal notice (LCEN art. 1-1); unset values show "[à compléter]" |
| `EBC_SHELF_MAX_FILE_MB`, `…_QUOTA_ACCOUNT_MB`, `…_QUOTA_TOTAL_MB` | `50`, `200`, `5120` | sizes |
| `EBC_SHELF_MAX_CONCURRENT_UPLOADS` | `4` | uploads read and checked at once, each held in memory; an account has one at a time |
| `EBC_SHELF_LOGIN_TTL_MIN`, `EBC_SHELF_SESSION_DAYS` | `15`, `7` | sign-in links, sessions |
| `EBC_SHELF_LINK_TTL_SECS` | `300` | lifetime of a download link (≤ 3600) |
| `EBC_SHELF_SUSPEND_AFTER_UPHELD`, `…_AFTER_FALSE_DECLARATIONS` | `2`, `1` | repeat-infringer policy |
| `EBC_SHELF_APPEAL_DAYS` | `182` | time to contest a decision; files are kept, out of reach, as long |
| `EBC_SHELF_MAX_GIFTS_PER_REQUEST`, `…_PER_DAY`, `…_PER_BOOK` | `50`, `200`, `2000` | gifts at once, per account in 24 h, not cancelled per book |
| `EBC_SHELF_RATE_LOGIN_PER_HOUR` | `5` | sign-in requests per client network |
| `EBC_SHELF_RATE_LOGIN_ADDRESS_PER_HOUR` | `20` | sign-in links to one address asked from networks it never signed in from (silent beyond) |
| `EBC_SHELF_RATE_STRANGER_MAILS_PER_HOUR` | `200` | mails strangers can cause to all addresses together: sign-in links from unknown networks, and as many acknowledgements of notices |
| `EBC_SHELF_RATE_NOTICES_PER_HOUR` | `10` | notices per client network |
| `EBC_SHELF_RATE_UPLOADS_PER_HOUR`, `EBC_SHELF_RATE_CARDS_PER_HOUR` | `30`, `120` | per account; cards and codes asked from the core |
| `EBC_SHELF_RATE_FAIL_PER_10MIN` | `30` | **invalid** link requests, and invalid download links, per client network; valid ones are never limited |
| `EBC_SHELF_RETAIN_*_DAYS`, `EBC_SHELF_IDLE_FILE_DAYS`, `EBC_SHELF_INACTIVE_ACCOUNT_DAYS` | see "Retention" | |
| `EBC_SHELF_HEADER_TIMEOUT_SECS`, `…_REQUEST_TIMEOUT_SECS`, `…_BODY_IDLE_TIMEOUT_SECS`, `…_MAX_CONNECTIONS` | `30`, `300`, `30`, `1024` | |
| `EBC_SHELF_TRUST_PROXY` | `0` | `1`: identify clients by the last `X-Forwarded-For` entry; `forwarded`: by the last `Forwarded` one. **Required behind a proxy**: without it all visitors are one client |

The five variables that hold secrets (`EBC_SHELF_SECRET`, the three `EBC_SHELF_PARTNER_…` keys
and `EBC_SMTP_URL`) can be read from a file: `<NAME>_FILE=/path` (not both; an empty file is an
error).

## What it does

### Gift codes are not kept

A gift is known here by its identifiers. The core derives the code again and renders the card
each time the rights holder asks, and the shelf passes the answer on: the code to one page
(after creating, after "new code", or with "show the code"), the PDF as a stream. Neither is
written to the disk, a log or a mail. The link to the core's card designer exists only on the
page that shows the code (the code is in the URL fragment, which browsers do not send).

Consequences to know: whoever is signed in to the account can still see the codes of its
active gifts, and the core can always compute them. Names and message go to the core and are
then deleted here, except the recipient's name, kept to tell the cards apart. "Erase the names
and the message" on a gift deletes them here and at the core, and the gift keeps working.

### Uploads

Refused: anything but EPUB and PDF (sniffed), DRM (Adobe, Readium LCP, any encryption beyond
font obfuscation, encrypted PDF), a package document that cannot be read (the ISBN could not
be checked), more than 20 000 archive entries, too large, a file or ISBN on the blocklist, no
rights declaration. Accepted with a declaration recorded with its time, account, text version
and file hash.

**Held for a person**, and impossible to give until the operator accepts, when

- an ISBN, declared or in the file, has a publisher's prefix not confirmed as the account's
  own — whatever the declared basis, "my own work" included. The operator can confirm the
  prefix once for all;
- another account hosts the same file or ISBN;
- the file carries a trace of a store or delivery system. **A heuristic**: it knows a few
  traces described publicly (Adobe delivery tags, iTunes metadata, Tolino's `cdp.info`, Kobo's
  span markup, BooXtream, LemonInk, common licence phrases, our own gift mark). It was not
  checked against real files of these stores, does not look into PDFs, misses invisible
  watermarks, and can be wrong about an author's own file;
- it is a first upload, or a distributor's (`EBC_SHELF_REVIEW_FIRST_UPLOAD`).

In `own` mode the operator confirms their own ISBN with the same button: a second look, not an
independent check. A refusal is a decision with a statement of reasons, like a removal.

**The blocklist is simple.** It recognises the identical file (SHA-256), the exact ISBN and,
if the operator added one, a publisher's prefix. A changed character, a removed ISBN or a new
e-mail address gets past it; only review and notices catch that. The mails and terms say so.

### Notices, decisions, complaints

1. **Notice** (`/signaler`, no account). The operator is mailed at once, one mail per notice
   up to 20 an hour, then one mail for the rest. Codes in the text are looked up at the core,
   then masked; if the core cannot be asked, the form asks for the title. The acknowledgement
   holds the reference only, and at most three a day go to one address.
2. **Decision** (`/moderation`). The page shows every other hosted book with the same file or
   ISBN, with its owner and gifts. **Only the noticed book is removed** unless the operator
   ticks others: the same book can be lawful with its real owner, and a notice can be about a
   copy uploaded to harm them. ISBNs are blocked only if ticked.
3. **Effect, at once and whatever the core or the mail server does**: no new download link,
   links in flight dropped, cards suspended, file kept but out of reach. The core, the owner
   and the notifier are told in the background and again until it works; `/moderation` shows
   what is still waiting.
4. **Complaint**. Each affected owner gets a statement of reasons with a link of their own that
   works **without signing in**, also after a suspension, a ban or a closed account. The time
   runs from the sending of that mail. A complaint that succeeds brings back the book and its
   cards, lifts the blocks and the sanction. A book that was still held for review when it was
   removed is held again.
5. **End**. When nobody can contest any more (time over, or complaint dismissed), the file is
   erased and the cards are cancelled at the core. The operator can choose to erase at once,
   for content that must not be kept.

Sanctions: suspension (no upload, no new gift; other books keep working) after
`EBC_SHELF_SUSPEND_AFTER_*`; a further upheld notice bans (all books stop). The operator's own
account is never suspended, banned or closed: nobody could moderate any more.

### Identifying copies

Off by default. If the rights holder asks for it, book by book, each delivered EPUB carries
the identifier of its **gift**: a `dc:relation` in the metadata and a last page that says what
it is. No name, no code. The rest of the file is copied byte for byte, and marked copies
passed EPUBCheck. It helps to find which gift a leaked copy came from. It prevents nothing, is
easy to remove, and does not say who made the copy. PDFs, signed EPUBs and unusual package
documents cannot be marked: they are delivered unchanged, and the book's page says so.

Every download is logged once per link and client network, whatever the reader asks for first
(`GET`, `HEAD`, a `Range`), with the gift, the claim number, a pseudonym of the network, and
whether the copy was marked.

## Routes

No page needs JavaScript; every form is plain HTML. French by default; `?lang=en|de|es|it|nl|pt`
(remembered in a cookie), else `Accept-Language`. Element ids used by the tests in brackets.

| Route | What |
|---|---|
| `GET /` | what the shelf is (no catalogue, no search), the purchased-book warning (`intro`, `not-purchases`) |
| `GET\|POST /connexion`, `/connexion/{token}` | sign-in by e-mail link (`signin-form`, `email`, `link-sent`, `confirm-signin`). A `GET` never uses a link up. The forms carry a token bound to a cookie of their own. `own` mode: another address gets `403`; `multi` mode: the same answer for everybody |
| `POST /deconnexion` | sign out |
| `GET /compte`, `POST /compte/fermer`, `GET /compte/donnees.json` | account, books, decisions, storage; close (not the operator's: `operator-account`); everything the shelf holds about the account and its gifts, as JSON (`export-link`) |
| `GET\|POST /compte/identite` | identification: person or organisation, name, who acts for it, postal address |
| `GET\|POST /compte/decisions/{notice}`, `GET\|POST /decisions/{notice}/{account}/{key}` | a decision and the complaint (`appeal-form`, `appeal-status`), signed in or from the mail |
| `GET /livres/nouveau`, `POST /livres` | the upload gate (multipart: `file`, `title`, `author`, `isbn`, `language`, `basis`, `death_year`, `licence`, `licensor`, `declared`, `mark`, `csrf`). A refusal answers the form with `error` and the header `X-EBC-Refusal: <code>` |
| `GET /livres/{id}` | the book (`book-status` with `data-state` `live`/`review`/`removed`, `review-status`, `review-form` for the operator, `gifts`, `gift-form`, `mark-form`, `delete-form`). **No code** |
| `POST /livres/{id}/cadeaux` | makes 1–50 gifts and answers `200` with the codes (`issued`, `code-{id}`, `claim-{id}`, `card-home-{id}`, `card-pro-{id}`, `designer-{id}`, `back-to-book`) |
| `POST /cadeaux/{id}/code`, `…/nouveau-code`, `…/reessayer` | shows the code, a new code (lost card), a creation the core did not confirm: the same page |
| `POST /cadeaux/{id}/oublier` | erases the names and the message of a gift, which keeps working |
| `POST /cadeaux/{id}/annuler`, `POST /livres/{id}/supprimer`, `POST /livres/{id}/exemplaires` | cancel, delete the book, choose the mark |
| `GET /cadeaux/{id}/carte.pdf?profile=home-a4\|home-letter\|pro&format=poche\|a6\|digest\|a5` | the card, streamed from the core (warnings in `X-EBC-Card-Warnings`) |
| `GET\|POST /signaler` | the notice form (`notice-form`; `notice-id`) |
| `GET /moderation`, `GET\|POST /moderation/signalements/{id}`, `POST /moderation/reclamations/{id}`, `…/livres/{id}`, `…/blocage` | operator only: uploads to review, notices (`decision-form`, `also-{book}`, `block-{isbn}`, `erase_now`), complaints, blocklist, what waits to be sent |
| `GET /conditions`, `/mentions-legales`, `/contact` | terms, legal notice, point of contact — **drafts** |
| `GET /api/ebc/link?ebc_gift&ebc_order&ebc_claim` | the core's link request, signed in its headers (`ebc-partner`), ±60 s, valid once |
| `GET\|HEAD /f/{token}/{name}` | the download link |
| `GET /healthz`, `GET /robots.txt`, `GET /.well-known/tdmrep.json`, `GET /static/shelf.css` | — |

The link endpoint answers `200` with `download_url`, `file_name`, `media_type`, `size_bytes`,
`sha256` (of the bytes delivered) and `expires_at`, or: `400 malformed_signature`,
`401 stale_timestamp` / `replayed`, `403 bad_signature` / `wrong_signature_type`,
`404 unknown_gift` (the core's id and the order reference must both match), `410 gift_gone`,
`410 gift_suspended`, `429` for a network that keeps sending invalid ones.

## Legal duties: what the code does, what remains

| Duty | Implemented | Remains for the operator / counsel |
|---|---|---|
| Keep the data that identify who put content online (LCEN art. 6, V since the SREN law of 21 May 2024; décret 2021-1362) | Verified e-mail; name, postal address and who acts for an organisation before the first upload. **No telephone, no date or place of birth**: the decree obliges to keep what is collected, not to collect. For each upload, change, deletion, gift, cancellation, reissue and identity change: account, content, time, IP address, source port, protocol | Article numbers and the decree's text to be read on Légifrance. Nothing is verified but the e-mail address. The proxy must pass address and port |
| Upload gate (`docs/research/09` §3.3) | "Uploads" above | The translator's year of death and "mort pour la France" are not asked; NC licences are accepted |
| Notice and action (DSA art. 16, all hosts) | "Notices" above; art. 16(2) elements, the art. 16(2)(c) exception | Somebody must decide, and watch the contact address. No delay is promised |
| Statement of reasons (DSA art. 17, all hosts) | Mailed and shown: decision, facts, ground, no automated decision, redress: a complaint here, the courts. **Out-of-court bodies (art. 21) are not mentioned**: they exist for online platforms | Wording |
| Complaint (DSA art. 20, platforms only) | Offered as good practice | Whether six months is wanted |
| Repeat infringers (art. 23, platforms only) | As above | The thresholds |
| Terms, points of contact, legal notice (DSA arts 11, 12, 14; LCEN art. 1-1, formerly art. 6 III) | `/conditions` (from the configuration), `/contact`, `/mentions-legales` | **Drafts**; fill in the operator, the director and the technical host |
| Not a platform (study §7.2) | No catalogue, no search, no public book page, `noindex`; files only through 128-bit links of five minutes | To be confirmed; an uploader who publishes codes changes the picture |
| No text and data mining | Header `tdm-reservation: 1`, a sentence in the terms; the code does none | A contract with the technical host and the mail relay |

## Retention

| Data | Kept | Basis | Variable (default) |
|---|---|---|---|
| Sign-in links, sessions | until they expire | — | `EBC_SHELF_LOGIN_TTL_MIN`, `EBC_SHELF_SESSION_DAYS` |
| Identity and e-mail | while the account exists, then five years | décret 2021-1362, art. 2 | `EBC_SHELF_RETAIN_IDENTITY_DAYS` (1 826) |
| An account without a sign-in | closed after two years, warned a month before, unless one of its cards can still be used (the core is asked once a day which are used up or expired) | our choice, so that "the end of the contract" comes one day | `EBC_SHELF_INACTIVE_ACCOUNT_DAYS` (730) |
| IP address, port, protocol of content operations | one year | décret 2021-1362, art. 5 | `EBC_SHELF_RETAIN_CONNECTION_DAYS` (365) |
| Those operations without the connection; rights declarations after the file is erased | five years | our choice: limitation period, Code civil art. 2224 | `EBC_SHELF_RETAIN_DECLARATION_DAYS` (1 826) |
| Notices, decisions, complaints | five years | our choice, same reason | `EBC_SHELF_RETAIN_NOTICE_DAYS` (1 826) |
| Client pseudonym of a download | six months | CNIL: six months to one year for logs | `EBC_SHELF_RETAIN_SECURITY_LOG_DAYS` (180) |
| Download log without it | five years | our choice, same reason as above | `EBC_SHELF_RETAIN_DELIVERY_DAYS` (1 826) |
| Recipient's name in the gift list | one year, or until the gift is cancelled | our choice | `EBC_SHELF_RETAIN_RECIPIENT_DAYS` (365) |
| Giver's name and message | until the core has confirmed the gift (seconds) | — | — |
| Files | erased on deletion, on closing the account, when a decision is final, or after an idle period once every gift is cancelled | our choice | `EBC_SHELF_IDLE_FILE_DAYS` (30) |
| Pseudonyms of the last five networks an account signed in from | while the account exists | our choice: a stranger cannot lock its holder out | — |
| Mails that cannot be sent | tried for a week, shown to the operator for a month | — | — |

### Record of processing (GDPR art. 30) — template

| Item | Content (to complete) |
|---|---|
| Controller | ‹operator name, address, contact›; DPO: probably not required at this scale (study §6.6) |
| Purposes | hosting files for their rights holders and delivering them to card holders; identification of content providers; notices and complaints; security |
| Legal bases | contract with the uploader (art. 6(1)(b)); legal obligation for keeping identification and connection data (6(1)(c)); legitimate interest for security logs, notices and proof (6(1)(f)) |
| Data subjects and data | uploaders: e-mail, name, postal address, declarations, IP address and port of content operations; notifiers: name, e-mail (except art. 16(2)(c)); recipients: a name typed by the uploader; card holders: a pseudonym of their network at download; any personal data inside uploaded files |
| Recipients | the core (gift id, title, author, ISBN, language, names and message typed for the card); the mail relay; authorities on legal request |
| Processors | technical host ‹name, country›, mail relay ‹name›; art. 28 contracts |
| Transfers outside the EEA | ‹none if both are in the EEA› |
| Retention | the table above |
| Security | the section below |

## The data directory

`db.json` (one snapshot, written to a new file, flushed, then renamed over the old one, so a
crash or a power cut leaves the old or the new one), `deliveries.jsonl` (the download log,
appended), `files/<sha256>` (books), `copies/` (marked copies while a link to them lives; emptied at
each start), `shelf.lock`, `health`. A change that cannot be written is refused as a whole.

**A start deletes no book.** Files that no record names are left where they are, with an `ERROR` in the log:
they are what an older `db.json` put in place by mistake, or restored, makes of newer books. Put the right
`db.json` back. If the present one is right (an upload cut off by a crash leaves such a file too), stop the
shelf and run `ebc-shelf orphans` to list them, `ebc-shelf delete-orphans` to delete them for good.

## Security notes

- Partner protocol v2 (`ebc-partner`): purpose-separated keys, key ids, host and partner id
  in every signature, single-use nonces. A link request seen in a log is useless.
- Sign-in links: 256-bit, single-use, 15 minutes, stored as SHA-256; using one ends the
  others. Sessions: 256-bit cookies (`HttpOnly`, `SameSite=Strict`, `Secure` and `__Host-`
  over https) stored as SHA-256. No second factor: **the operator's mailbox is the key to the
  shelf**; protect it.
- Every form carries a token; a `POST` from another site is refused (`Sec-Fetch-Site`,
  `Origin`, `null` included).
- Limits are spent only by those who fail them. Requests signed by the core and valid
  download links are never limited; a network an account knows can always ask for its link.
- Every page: `Content-Security-Policy: default-src 'none'; …`, `nosniff`, `DENY`, `no-store`,
  `noindex`, `Referrer-Policy: same-origin`, HSTS over https. Templates escape every value.
- Logs hold no code, token, signed request, e-mail address or `Referer`; secrets do not appear
  in `Debug` output.

## Known limits

- The records are one JSON snapshot rewritten on every change except downloads, by one
  process: right for an author or a small publisher, not for a large catalogue. Rate limits,
  download links and used nonces are in memory (a restart forgets them).
- Uploads are held in memory while checked; marking a copy holds it twice.
- Files are not scanned for malware, and nothing checks that a declaration is true.
- An invited account can take one of the shared upload places for up to five minutes at a
  time. Somebody with hundreds of networks can fill the queue of vague notices; notices that
  name a book, and the contact address, stay open.
- After an outage longer than 24 hours at the very moment a gift was created, the core may
  have forgotten the request's key: a cancelled gift could then remain there, unused, until
  the core's own retention removes its names.
- The account's export says how often the shelf delivered each gift, not what the core knows
  (`GET /api/partner/v1/gifts.csv` gives that for the whole shelf). No print orders. No webhooks.
- Strings (`src/text.rs`, seven languages) are **not reviewed by native speakers**; legal
  wording is **not reviewed by counsel**.

## Tests

```sh
cargo test -p ebc-shelf      # unit tests; tests/http.rs (journeys), tests/abuse.rs, tests/data.rs,
                             # over HTTP against a mock core that checks every signature
cargo test -p ebc-epub
cargo test -p ebc-demo-integration --test it etagere   # with the real core and simulated readers
bash e2e/run.sh tests/shelf.test.mjs                    # Chromium, JavaScript off
```
