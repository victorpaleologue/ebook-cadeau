# ebc-server

The eBook Cadeau web service — the **core**: gift codes, cards, redemption pages that work
in e-reader browsers, and the partner API. The HTTP contract, the partner protocol and every
setting are in [`docs/api.md`](../../docs/api.md) v0.5 (§2, §4, §6); this page is for the
person who runs the service.

**The core never holds a book file.** Every gift belongs to a registered partner — a store,
or a separate "shelf" service that hosts files for their rights holders
([`crates/ebc-shelf`](../ebc-shelf)) — and a file is only ever served by that partner. Two
things pass through its memory and never reach its disk: a file mailed to a device (Send to
Kindle), when the partner may use it, and a licence document of at most 64 KiB, for the 15
minutes of its session. Why: `docs/research/09-legal-gifting-and-commerce.md` §2.6 and §3.3.

It is a library plus a thin binary. Tests and demos mount it in-process:

```rust
let state = ebc_server::AppState::for_tests();   // in memory, public dev secret
let router: axum::Router = ebc_server::app(state);
// Or serve it as the binary does, with time-outs, a connection cap and the maintenance:
// ebc_server::serve(listener, state, shutdown_future).await?;
```

## Run it

```sh
# Development: published secrets, plain http on this machine. A code secret is generated.
EBC_DEV_MODE=1 EBC_PARTNERS=crates/ebc-server/partners.dev.toml cargo run -p ebc-server
# Then: http://127.0.0.1:8080/  (code form)   /aide   /signaler   /healthz
```

| Command | |
|---|---|
| `ebc-server` | serves |
| `ebc-server genkey` | prints a secret (32 random bytes), for `EBC_CODE_SECRET` or a partner |
| `ebc-server genkey ed25519` | prints a key pair for a partner that signs with its own key |
| `ebc-server init` | makes `EBC_DATA_DIR` the directory of a new, empty service — once |
| `ebc-server check` | opens the data without serving, says what is in them and what would prevent the start: for a restored copy, or before an update |
| `ebc-server accept-gap` | declares a stop of more than a day normal, see "Backup and restore" |
| `ebc-server verify-log [<line> <hash>]` | checks the chain of the event log, says which lines are no longer here, and whether a head noted earlier is still in it |
| `ebc-server log-for <partner>` | prints the log as this partner may see it: its own lines whole, of the others only the place in the chain |

### Operator commands

Given while the service runs, **as its own account**, with `EBC_DATA_DIR` set:

| Command | |
|---|---|
| `ebc-server notices` | prints the notices received, as JSON lines |
| `ebc-server remove-notice n_…` | deletes one that was dealt with |
| `ebc-server suspend g_…`, `resume g_…` | stops one gift, and lets it work again. Its partner sees `suspended_by: "operator"` and cannot lift it |
| `ebc-server withdraw-cover <ISBN or g_…>` | deletes a cover and refuses it from now on: of an ISBN for every partner, or of one gift |
| `ebc-server restore-cover <ISBN>` | accepts covers of the ISBN again |
| `ebc-server extract <partner> <ISBN prefix>` | prints a store's gifts of one publisher as CSV, without order references. Only if the store agreed |

They are orders put in `commands/` under the data directory; the service carries them out within a second or
two, notes them in the event log and answers. There is no network interface and no password: whoever may write
in the data directory may do everything anyway. An order given while the service is stopped waits for its next
start. To stop a title or a publisher, use `EBC_BLOCKLIST`.

## In production

[`deploy/`](../../deploy) holds unit files, a proxy configuration, backup and restore scripts and the runbooks
(in French). The service has never been in production. What a deployment needs:

1. `ebc-server genkey` for the code secret and for each partner; `ebc-server init` on the data
   directory. **Keep a copy of the code secret offline**: without it every printed card is dead.
   Keep it apart from the backups of the data: both together reveal every code.
2. A reverse proxy that terminates TLS, slow-reader limits, and access logs **without paths**: paths contain
   codes. The service redacts its own logs, not the proxy's. It sends `Strict-Transport-Security` itself.
   `EBC_TRUST_PROXY=1` when the proxy writes `X-Forwarded-For` (Caddy, nginx, Traefik; with or without
   the port: `203.0.113.9`, `203.0.113.9:40001`, `[2001:db8::1]:40001`); `EBC_TRUST_PROXY=forwarded` when it
   writes `Forwarded` (RFC 7239) instead. Only the last entry of that one header counts: the proxy must
   append to it or replace it, never pass on what the client sent as it is. An `ERROR` in the log says that the
   header is missing or cannot be read; until then all visitors share one limit.
3. One process per data directory (a second one is refused), its own system account, an encrypted
   disk. Files are written 0600 and directories 0700 whatever the umask.
4. A clock on NTP. Alarms on `/healthz` (`503` while data cannot be stored), disk space, restarts,
   and on `ERROR` log lines: a clock jump, a dropped webhook, a missing proxy setting, an event log
   that does not match.
5. `EBC_OPERATOR`, `EBC_CONTACT_EMAIL`, and a `customer_contact` and `postal_address` for every partner; the service says
   at start-up what is missing. Somebody who reads the notices (`ebc-server notices`) every day.
6. Outbound requests ignore the proxy variables of the environment (the service checks the resolved
   address itself and connects to it); an egress firewall is a second line, not a replacement.

`SIGTERM` and Ctrl-C stop it after the running requests (30 s at most).

### Keys

| Key | Rotate | If it leaks |
|---|---|---|
| `EBC_CODE_SECRET` | set the new one, move the old one to `EBC_CODE_SECRET_PREVIOUS`, restart. Cards already printed keep working; new codes use the new key. The start-up log counts the gifts that still need the old one: remove it when there are none. The service refuses to start while a live gift needs a key it does not have | alone it reveals nothing. **With a copy of `db.json` it reveals every live code**: reissue the gifts not yet claimed and have their cards printed again (partners: `POST …/reissue`), after rotating |
| A partner's `secret` | the three steps of `docs/api.md` §4.1 | whoever has it can order, cancel, reissue and read codes as this partner (unless it registered an Ed25519 key), and ask its file endpoint for links. Replace it at once on both sides, set `new_gifts = false` meanwhile, and go through the partner's list and the event log since the leak: `gift.code_read` and `gift.card_read` say which codes were read |
| The whole partners file | — | the same for every partner. Partners with a `public_key` cannot be impersonated towards the core |
| A partner's Ed25519 key | `public_key` = new, `previous_public_key` = old, then remove it | remove it from the file at once and restart |

What a partner's key cannot protect against: somebody who controls the running core can still ask the
partners' endpoints for files, with the shared secrets, until the partners replace them.

### Backup and restore

The data directory holds `db.json` (everything), `audit.log` and `audit-*.log` (the event log and its archived
months), `files/` (covers, card PDFs awaiting an order), `commands/`, `initialised` and `lock`. Every change is appended to the log and flushed, then
the snapshot is written to a temporary file, flushed, renamed, and the directory flushed: after a power cut
the file is the old one or the new one. A change that cannot be stored did not happen: the partner gets
`503 storage_unavailable`.

- **Back up `db.json` and `files/` at least every night, and copy `audit*.log` elsewhere as it grows** — it is
  only ever appended to, and it is what makes an old backup safe. `db.json` can be copied while the service
  runs. Copy the log **after** `db.json`. `deploy/backup.sh` does all of it, encrypted.
- **Restore**: stop the service, put the backup of `db.json` in place **next to the newest `audit.log` you
  have**, start. The events that are newer than the snapshot are applied again: cancellations, suspensions,
  blocks with their urgency, withdrawn covers, erasures and claims; a code replaced since stays void, and its partner must
  reissue. The start-up log lists the gifts created after the backup: they are lost and their partners must
  create them again.
- **Without a newer log** nothing can tell what happened since the backup, and refunded codes would work
  again. The service refuses to start on data last written more than a day ago; after a longer stop or such a
  restore, decide, then run `ebc-server accept-gap`. That lets the service start; it says nothing about the
  clock, and what is deleted by age still waits seven days. For a more recent backup **it cannot know**: ask the
  partners to compare the list (`docs/api.md` §4.8) with their refunds before opening.
- `db.json` missing where there was one, damaged data, a changed log: refused at start-up, with what to do.
  A directory that was never initialised is refused too, so that a wrong mount does not turn every card into
  an "unknown code".

### The event log

One JSON line per creation, claim, sending, redirection, reissue, suspension, cancellation, erasure, print
order, block, cover withdrawal, reading of a code or a card, export, notice, and act of the operator: time, gift, partner, ISBN, number of the claim, class of
device, and the partner's signed request. No code, name, message, order reference, e-mail or IP address. Each
line carries the hash of the previous one; partners receive the last hash with every list, so a log rewritten
after that point does not match what they hold. Somebody who can write the file and whom nobody checks can
still forge a whole chain: this is an audit trail, not a notary.

It answers what a rights holder asks after a leak: when each claim was made, with what kind of device, and
under which number the partner delivered it. It cannot say who the person was. Every 30 days the file is archived as
`audit-<first>-<last>-<time>.log` next to it; archives whose last line is older than `EBC_RETENTION_LOG_DAYS`
(six years unless set otherwise: gift ids with times are pseudonymous data) are deleted. The first line of
each file carries the hash of the last one before it, so what remains still verifies and still matches every
head noted since. If something else takes `audit.log` away, the service starts a new one that says so
(`log.restarted`), with an `ERROR` in its own log.

A partner that kept the `log_head` of a list checks it with `ebc-server log-for <partner>`: the operator hands
over that extract, not the log, which shows what others sell. The extract still tells how many lines there are
in all.

### Legal pages

`/confidentialite` (GDPR art. 14, reached from every gift page, naming the partner as controller), `/conditions`
(terms, operator, how content is moderated) and `/signaler` (notices, DSA art. 16) exist in the seven locales.
**They are drafts**: they describe what the software does, no lawyer has read them, and no native speaker has
checked the translations. Notices are kept 12 months with the sender's name and address; card codes typed in
them are masked before storage. The page and, with SMTP, a mail acknowledge them (200 letters a day at most); **answering, deciding and
giving reasons is the operator's work and has no tool here**. To act: `ebc-server suspend`, the partner, or the
ISBN in `EBC_BLOCKLIST`. The form keeps at most 2,000 notices about gifts, 2,000 with an address and 1,000
anonymous ones, then gives the contact address: delete what was dealt with.

## What is deleted, and when

The table is in `docs/api.md` §2, "Retention". A task runs every minute, traffic or not. After the clock jumps
by more than two days ahead or an hour back, while the service runs or while it was stopped, nothing is
deleted for 7 days, and the log says so: a wrong clock can be put right, a deletion cannot. `accept-gap`
changes nothing to that. Smaller corrections back are ignored. Pages stop showing names at the due date all the
same.

## Routes beyond the contract

`GET /{CODE}` redirects to `/k/{CODE}`; `/static/eink.css` (the one style sheet); `/o/{session}/cover` (the
partner's cover, for OPDS clients); the form field `opds=1` on `POST /k/{code}/download` redirects to the OPDS
feed instead of the file.

## The card (`card.pdf`)

`GET /api/partner/v1/gifts/{id}/card.pdf?format=poche|a6|digest|a5&profile=pro|home-a4|home-letter`
returns the print-ready card composed by `ebc-card` (cargo feature `card`, default on;
defaults: `poche`, `pro`). The same gift always gives the same bytes.

| `profile` | Output |
|---|---|
| `pro` | trim + 3 mm bleed, no marks, PDF/X-4, every colour built under 240 % total ink (the composer's `upload_eu` profile: what web-to-print and print-on-demand portals accept) |
| `home-a4`, `home-letter` | the card centred on the sheet with cut and fold guides, plain PDF, to print duplex at 100 % |

**Covers and rights.** The cover a partner uploads with `PUT …/cover` is printed only
under a rights basis the partner *declares*: `"cover_rights"` in the gift creation body,
or `PUT …/cover?cover_rights=…` (the query string is part of the request signature).
Values: `none` (default), `print_licence`, `promo_all_media`, `rights_holder_declared`,
`public_domain`. Without a declaration the cover is stored but never enters a print
file — the card is typographic (title and author as text). `cover_credit` (same places) is
printed with the cover; a withdrawn cover (`docs/api.md` §4.9) is deleted and refused. `promo_all_media` only allows
the reduced-size layout of home-printed cards.

| Answer | When |
|---|---|
| `200 application/pdf` | the card; when the composer has something to say about it, `X-EBC-Card-Warnings: code, code, …` lists its warning codes (e.g. `dark_across_creases`: order matt or soft-touch lamination, grain parallel to the spine — see `docs/api.md` §4.2) |
| `400 invalid_parameter` | unknown `format` / `profile` |
| `422 invalid_cover_rights` | an unknown `cover_rights` value (creation or cover upload) |
| `422 cover_rights_refused` | the declared basis does not allow this print route (e.g. `promo_all_media` with `profile=pro`) |
| `422 card_unprocessable` | the card cannot be laid out as asked: it does not fit the sheet (`a5` on A4), the declared cover is not a decodable JPEG/PNG/WebP image, … |
| `409 gift_cancelled`, `409 code_unavailable` | the gift is cancelled, or its code cannot be reproduced |
| `501 not_implemented` | the server was built without the `card` feature |

## Security notes

- Codes, pair codes and download tokens are stored only as HMAC/SHA-256. Gifts keep a random nonce from which
  the code is computed again with the code secret (needed for `card.pdf`); without the secret it reveals
  nothing.
- Partner messages: the signature is checked before the body is read, so a stranger holds no memory; a genuine
  request is answered whatever its network's neighbours do; requests are limited per partner. One key per purpose, bound to host, method, path, body and time, good for one use
  (`crates/ebc-partner`). What a recipient's browser sees opens the store's activation page and nothing else.
- Every outbound request goes to `https` on an allow-listed host whose resolved addresses are all public, and
  connects to the address that was checked; no redirect is followed; the size of every answer is bounded.
- Unknown codes are budgeted per client network and globally; typos (wrong check letter, wrong length, digits)
  are answered `400` without a look-up and never counted. IPv6: a /56 is one client, and the /48 and /32
  around it have four and sixteen times its budget, so that one allocation cannot spend the global budget.
  Rate-limit state is in memory: a restart forgets it.
- **When the global budget is spent** (500 unknown codes in 10 minutes from everywhere) every further wrong
  guess gets `429`, and the two kinds of code are treated differently: *pair codes* (6 letters, 15 minutes) are
  not looked up at all, for anybody; *gift codes* (47.5 bits) stay budgeted per network, since refusing them
  all would let anybody lock every recipient out with 500 requests. The price: an attacker with 65,000 networks
  of their own, guessing all year against 100,000 live codes, would find about two; with 16 million networks,
  about 430.
- A claim is reserved before the partner is asked and counted when it answered, so simultaneous requests cannot
  exceed `max_claims`, and failures cost nothing. Failures of one gift are limited (10 in 10 minutes). A claim
  belongs to the code it was made with: a reissue ends it while the partner is still answering.
- The buttons that write (`redeem`, `pair`) are one claim or one code when pressed again within a minute, and
  limited to 30 presses per gift and 120 per client network in 10 minutes.
- A partner's refusal (`4xx`) counts against the gift, its time-outs and errors against the partner too: three
  in a row within the hour put a warning on its pages.
- A session's address works for whoever has it, on any device, for 15 minutes; it obtains two partner links at
  most.
- Request logs never contain a code or a token (paths are redacted), nor a request to a partner or its answer.
- `Content-Security-Policy: form-action` of a file gift's page lists the partner's `redirect_hosts` (browsers
  check the whole redirect chain of a form against it); `/e` lists every partner's, which tells the list of
  partners; `/` lists those with a `successor_url`.
- E-reader browsers that ignore `Referrer-Policy` may send the gift page's address (with the code) as `Referer`
  to the partner's download host: partners must not log it (`docs/api.md` §4.5).
- The binary applies header, request and body time-outs and a connection cap. It speaks plain HTTP/1.1.

## Known limits

- Storage is one JSON snapshot rewritten and flushed on every change: thousands of gifts, not millions.
- A creation and the memory of its `Idempotency-Key` are two writes: a crash exactly between them can leave a
  gift whose code nobody received. It shows in the partner's list under the same `order_ref`.
- The partners file is read at start-up only.
- The limits of Send to Kindle per address, network and partner live in memory: a restart starts them again.
- The cache of partner links and the licences are in memory: after a restart a session asks the partner once
  more, or is over (licences).
- Request bodies (covers ≤ 20 MB, card PDFs ≤ 64 MB) are buffered in memory while they are checked: those of
  genuine partners only, half of `EBC_MAX_INFLIGHT_BODY_MB` for one partner. Forms and JSON are at most 64 KiB
  per connection.
- Changes are written on the thread that answers, one at a time: about 15 ms each with 2,000 gifts, 70 ms with
  10,000 (measured 2026-12-27, release build, this repository's test machine). Beyond that, a real database.
- An urgent block ends the sessions here; a link the partner already gave to a device lives as long as the
  partner decided.
- Cards are composed with the composer's bundled fonts and FOGRA39 output intent.
- Page strings (`src/text.rs`, `src/legal.rs`) are not reviewed by native speakers.

## Tests

```sh
cargo test -p ebc-server -p ebc-partner            # offline; uses loopback sockets only
cargo clippy -p ebc-server --all-targets -- -D warnings
```

`tests/it/security.rs` (protocol and keys), `limits.rs`, `durability.rs`, `control.rs` (what partners can stop
and see) and `legal.rs` pin the promises of this page.
