# eBook Cadeau — HTTP contract (server, partner API, redemption pages)

_Status: v0.5 — the contract the server, the shelf, the demo stores, the simulated e-readers
and the end-to-end tests are all built against. A store developer starts with §4.0, "Integrate
in an hour". The redemption UX is justified in `docs/research/05-ereader-distribution-ux.md`._

_Changes in v0.5 (v0.4 was never deployed):_

- _Every signed request carries **`X-EBC-Content-SHA256`** (§4.1): the core checks the signature before
  it reads the body. The samples send it._
- _`reseller_licence` gifts must be enabled for the partner, like file gifts (§4.2, §6.1); requests are
  limited per partner and minute; `suspended_by` says who can lift a suspension (§4.2)._
- _An extract of the export for one publisher (§4.8); reading a code or a card leaves a line in the event
  log; the log has a retention period; the operator's commands (`crates/ebc-server/README.md`)._
- _The order reference stays until the end of the validity (§2, "Retention"), and in the end the whole
  record is deleted._

_Changes in v0.4 (a new partner protocol; no compatibility with v0.3, which nobody deployed):_

- _**Signatures** (§4.1): one key per purpose, derived from the shared secret; the signed text
  names the partner, the host, the path, the body, the time and a nonce; every request is good
  for one use. Requests for a file or a licence are signed in headers and valid 60 s: the
  parameters a browser sees open nothing but the activation page. A partner can sign with an
  Ed25519 key instead, which makes its orders evidence. Secrets rotate without interruption._
- _**What the partner controls**: `max_claims`, `partner_file` and Send to Kindle switched on
  partner by partner, suspension, ISBN and publisher blocks, withdrawal of covers, erasure of
  names, validity in days (§4.2, §4.9)._
- _**What it can take away**: list and CSV export of its gifts (§4.8), and a `successor_url` to
  serve its cards itself (§6.1)._
- _**What is deleted, and when** (§2, "Retention"), whether the service is visited or not._
- _`https` everywhere outside the explicit development mode; legal pages and a notice form._

_Since v0.3 the core — this contract — **never holds a book file**. A file is only ever served by
a registered **partner**: a store, or a separate "shelf" that hosts files for their rights holders
and is registered here exactly like a store (`docs/research/09-legal-gifting-and-commerce.md` §2.6,
§3)._

Conventions: JSON bodies are UTF-8; timestamps are Unix seconds; errors are
`{"error": {"code": "snake_case", "message": "…"}}` with a matching HTTP status. HTML pages
work **without JavaScript** and carry stable element `id`s (listed below) used by tests.

## 1. Actors and vocabulary

| Term | Meaning |
|---|---|
| **Gift** | One gifted eBook: metadata, a redemption **code**, and a **delivery** method |
| **Code** | `GiftCode`: 12 symbols from the 20-consonant alphabet `BCDFGHJKLMNPQRSTVWXZ` (11 random + 1 check, 47.5 bits), shown as `XXXX-XXXX-XXXX`. Letters only: no keyboard layer switch on e-ink or phone keyboards, no 0/O or 1/I confusion, no vowels so no accidental words. Input is case-insensitive and ignores spaces, hyphens, dots and underscores |
| **Claim URL** | `{PUBLIC_URL}/k/{CODE}` — printed in clear on the card (lower-case host). The QR code encodes the same URL fully upper-cased (`HTTPS://HOST/K/CODE`) to stay in QR alphanumeric mode, so the server treats `/K/` and `/k/` alike and `PUBLIC_URL` must have a letters-only path-less host |
| **Giver / recipient** | The buyer and the person who receives the card |
| **Partner** | A registered service that creates gifts through the signed partner API (§4): an eBook reseller integrating the "eBook cadeau" option, or a **shelf** — a separate service hosting files for their rights holders (authors, publishers, public-domain and openly licensed works). Every gift belongs to a partner |
| **Delivery** | `reseller_redirect` (the reseller adds the book to the recipient's account), `partner_file` (the partner serves the file; the core redirects the device to a short-lived link the partner issues, §4.5 — must be enabled for the partner), `reseller_licence` (the core hands over a `.lcpl` or `.acsm` licence issued by the reseller). The core never stores a book |
| **Claim** | One presentation of the code that led somewhere: a download session opened, a file mailed to a device, a browser sent to the store. A gift allows `max_claims` of them per code |
| **Download session** | A random 128-bit URL token minted after a successful claim, short-lived (15 minutes). For `partner_file` its URL redirects to the partner's link, at most two of them per session; for `reseller_licence` it serves the licence, held in memory only |
| **Pair code** | 6 letters from the same alphabet, shown as `XXX-XXX`: links a phone that scanned the QR to an e-reader's browser. Single use, 15 minutes |

## 2. Redemption pages (recipient side, no JavaScript required)

All gift pages send `Cache-Control: no-store`, `Referrer-Policy: no-referrer`,
`X-Robots-Tag: noindex, nofollow`, `X-Content-Type-Options: nosniff` and a
`Content-Security-Policy` without inline script. No cookies are needed.
Pages are served in the gift's locale (fallback: `Accept-Language`, then French).
HTML must render in decade-old WebKit (no flexbox/grid dependence, no web fonts, page
weight < 30 kB excluding the optional cover thumbnail).

| Route | Purpose | Key element ids |
|---|---|---|
| `GET /` | Home with the code form (for people typing the short URL on an e-reader) | `code-form`, `code-input` (name `code`), `code-submit` |
| `GET /k?code=…` | Normalises the typed code — or a pasted claim URL, with or without its scheme (`ebk.example/k/…`, `/k/…`; `GiftCode::parse_typed`, the rule the web app's code field shares) — and 303-redirects to `/k/{CODE}` | — |
| `GET /confidentialite?lang=&p=` | Privacy notice for recipients (GDPR art. 14), naming the partner `p` as controller; linked from every gift page and printed on the card | `privacy`, `privacy-object` (the right to object, first), `privacy-controller`, `privacy-address`, `privacy-officer`, `privacy-operator`, `privacy-logs`, `privacy-recipients`, `privacy-rest`, `privacy-contact` |
| `GET /conditions?lang=` | Terms and legal notice (`EBC_OPERATOR`, `EBC_CONTACT_EMAIL`) | `terms`, `operator` |
| `GET /signaler?lang=`, `POST /signaler` | Notice form (DSA art. 16), no account needed. A gift code or gift id anywhere in the text finds the gift; codes are then masked and not stored. 3 per client network and 10 minutes, 10 a day; when too many wait, the page gives the contact address instead | `notice-form`, `notice-location`, `notice-explanation`, `notice-received` |
| `GET /aide` | Help page: the three ways to get the book, per device; the contact point when `EBC_CONTACT_EMAIL` is set | `help`, `contact-point` |
| `GET /k/{code}` (`/K/` too; optional `?device=`) | The gift page: title, author, giver, message, the primary action for this device, the device chooser, how many times the gift was already claimed, until when it is valid | `gift-title`, `gift-author`, `gift-from`, `gift-message`, `primary-action`, `other-ways`, `device-chooser` (links `device-kobo`, `device-kindle`, `device-pocketbook`, `device-tolino`, `device-phone`, `device-computer`), `claim-count`, `valid-until`, `privacy-link`; instead of the actions `suspended` or `partner-unavailable`; above them `partner-failing` |
| `POST /k/{code}/download` | `partner_file` only. Asks the partner for a download link (§4.5), mints a download session and 303-redirects to `/d/{session}/{file-name}`. When the partner gives no usable link: `502`, the gift page naming the partner and its customer service, **no claim counted**. After 10 failures of one gift in 10 minutes: `429`, the partner is not asked | form id `download-form`, button id `download` |
| `GET\|HEAD /d/{session}/{file-name}` | `partner_file`: `303 See Other` to the partner's link (the one obtained at the claim while it has ≥ 10 s left, else **one** fresh one; the core never relays the bytes); `410` page beyond two links; `502` page when the partner gives none. `reseller_licence`: the licence file — `Content-Type` per format, `Content-Disposition: attachment` with ASCII fallback + `filename*`, `Content-Length`, `Accept-Ranges`, `Range` | — |
| `POST /k/{code}/pair` | From a phone: creates a pair code and shows it with the e-reader instructions and its expiry time. Pressed again within a minute: the same code. 30 presses per gift and 120 per client network in 10 minutes (`429`), `redeem` included | `pair-code`, `pair-url`, `pair-expires` |
| `GET /e` | On the e-reader: form asking for the pair code | `pair-form`, `pair-input` (name `p`), `pair-submit` |
| `POST /e` | Validates the pair code, mints a session (as `download`) and 303-redirects to `/d/{session}/{file-name}`. Wrong codes count against a per-client **and a global** failure budget (`429` + `Retry-After`); while the global budget is spent no pair code is looked up (`429` for everybody) | — |
| `POST /k/{code}/send` | `partner_file`, when the partner may use it (`send_to_device`, §6.1) and the gift does not exclude it: sends the file to a device address (`device_email`), e.g. Send-to-Kindle; allowed domains are configured. The core obtains a link (§4.5), downloads the file **into memory only** (at most `EBC_SEND_MAX_MB`, default 50 MB — Send to Kindle's own limit; the announced size and SHA-256 are checked) and attaches it; nothing is written to disk. Too large: `502` "download it instead"; partner failure: `502`; neither counts a claim. Limits per 24 hours: 3 per gift, 5 per device address, 20 per client network, 200 per partner, 1 000 in all (`429`); 2 files at a time (`503`) | form id `send-form`, input id `device-email`, result id `send-result` |
| `POST /k/{code}/redeem` | `reseller_redirect`: 303 to the partner URL with signed parameters (§4.3); pressed again within a minute it is the same claim. `reseller_licence`: 303 to a download session serving the licence file | button id `redeem` |
| `GET /o/{session}/catalog.xml` | OPDS 1.2 acquisition feed containing the one publication. The acquisition link is the core's session URL `/d/{session}/{file-name}` (which redirects to the partner's link); `length` only when the partner announced the size | — |
| `GET /o/{session}/catalog.json` | OPDS 2.0 feed, same acquisition link | — |
| `GET /healthz` | `200 ok`; `503` while data cannot be stored | — |
| `GET /robots.txt`, `GET /.well-known/tdmrep.json` | no robots; text and data mining reserved, as the header `tdm-reservation: 1` of every answer says | — |

Status codes on `/k/{code}`: `200`; `400` malformed code (bad check symbol — the page says it
looks like a typo and **does not** count as an attempt); `404` well-formed but unknown (counts
towards the rate limit); `303` to the partner's `successor_url` when it serves its cards itself (§6.1); `410` cancelled or expired; `429` too many unknown codes from this
client (`Retry-After`). Error pages say how many attempts remain and how long to wait.
Before an optional reveal date (`reveal_at`) the gift page shows the date and no action.

### Device classes

The server classifies the request into `kobo`, `kindle`, `pocketbook`, `tolino`,
`eink_other`, `mobile`, `desktop`. **User-agent sniffing is a hint, never the only way**: it
broke twice between 2024 and 2026 (newer Kobo and Kobo-based tolino firmware report `eReader`;
some recent Kindle firmware no longer says `Kindle`). So every gift page carries a device
chooser, and `?device=kobo|kindle|pocketbook|tolino|phone|computer` overrides the detection
(the choice is carried in links and forms; no cookie).

| Class | Primary action for `partner_file` | Then |
|---|---|---|
| `kobo`, `pocketbook`, `tolino`, `eink_other` | Direct **download** button | the built-in browser saves EPUB to the library |
| `kindle` | If the file is in a format the Kindle browser saves (AZW3/MOBI/TXT): download. For EPUB: instructions to use **Send to Kindle** — from a phone via the Kindle app share sheet, or the e-mail form (explain the approved-sender step) | — |
| `mobile` | **Read on this phone or send to an app** (download; the OS share sheet reaches the Kindle, Kobo or Books apps) | "On your e-reader": open `{host}` in its browser and type the code printed on the card (the default e-reader path, no phone needed) → pair code (shorter to type) → Send to Kindle by e-mail |
| `desktop` | Download | e-reader instructions, pairing, e-mail, USB copy hint |

For `reseller_redirect` gifts the primary action on every class is "add to my {store} library"
(nothing is typed on the e-reader: the phone signs in, the e-reader syncs).

### Claim semantics

- States: `created` → `redeemed` (first claim) → `exhausted` (all claims used) or `fulfilled`
  (reseller confirmed); plus `cancelled` and `expired`. Next to its status a gift may be
  **suspended**: its page says that the book cannot be handed over at the moment, without a
  reason, and gives the partner's customer service.
- A file or licence gift allows `max_claims` claims (1 to 10; the partner's setting, 5 by
  default; the gift may ask for less). Every route counts: typed code, pair code, Send to
  Kindle, OPDS. The page shows "claimed n times, last on …", so misuse is visible.
- **What one claim gives, exactly.** The partner is asked for a link before the claim is
  counted, and may refuse. The claim opens a session of 15 minutes, during which the core
  obtains **at most two** links from the partner: the first with the claim, a second only when
  the first is about to expire. What a link allows is the partner's decision (its lifetime, how
  many downloads, a mark in the copy). The session is **not** bound to a device: whoever holds
  its address during those 15 minutes can use it, on another device too. The core does not
  pretend otherwise: browsers of e-readers give no reliable identity.
- **Reissue**: the partner can replace the code (lost card, or a code used up by strangers), at
  most 5 times. The old code answers `410`, every session and pair code opened with it ends, and
  the new code has all its claims. A claim under way — the partner is preparing the link — ends too.
- **Validity**: none by default. `valid_days` or `expires_at` at creation sets one; it is printed
  on the card and shown on the page; afterwards the code answers `410` and the status is
  `expired`.
- No account, e-mail address or cookie is needed for file gifts: holding the card is the
  credential. `reseller_redirect` gifts end in one account: once the partner confirms (§4.4) the
  page only says the book is already in an account and links to the store.
- Codes are stored hashed (HMAC-SHA-256 with a server secret). The clear code is in the creation
  answer and on the card; the core can compute it again for its partner (`GET …/code`,
  `card.pdf`) from a random number kept with the gift **and** the server secret.

### Retention

| Data | Deleted | Setting |
|---|---|---|
| Names and message | 12 months after the first claim; 24 months after the creation if never claimed; at once on `cancel` or `forget` | `EBC_RETENTION_AFTER_CLAIM_DAYS`, `EBC_RETENTION_UNCLAIMED_DAYS` |
| Card PDF uploaded for a print order (code, names, message) | when the printer accepts the order; 30 days after the upload otherwise | `EBC_RETENTION_CARD_PDF_DAYS` |
| Cover image | 30 days after cancellation or expiry; at once on `cancel` or withdrawal | `EBC_RETENTION_DAYS` |
| Order reference | 24 months after the gift can no longer be claimed, and never before the end of its validity (`valid_days`, `expires_at`; five years after the creation for a gift without one). At a cancellation only the 24 months count. The gift still answers by its id | `EBC_RETENTION_ORDER_REF_DAYS` |
| The rest of the record (id, title, dates, hashes; no name) | six years after the gift can no longer be claimed, not before the order reference. Its code is then an unknown one. A gift that can be claimed for ever is kept for ever | `EBC_RETENTION_LOG_DAYS` |
| Event log | six years, by whole monthly files; what remains still verifies | `EBC_RETENTION_LOG_DAYS` |
| Device addresses (Send to Kindle), postal addresses (print orders) | never stored | — |
| Client addresses | in memory only, as networks, for the rate limits | — |
| Notices | 12 months | — |

The gift keeps working without the names. A background task deletes every minute, visited or
not; pages stop showing expired names at once. After a clock jump of more than two days (or more than an
hour back), also across a restart, deletions wait 7 days: they cannot be undone, a wrong clock can.

## 3. Standalone mode: a shelf service, registered as a partner

_The creator API of v0.2 (`POST /api/v1/uploads`, `POST /api/v1/gifts` with a manage
token, `GET|DELETE /api/v1/gifts/{id}`, `…/reissue`, `…/card.pdf`, `…/print-orders`) and
`POST /api/partner/v1/uploads` are **removed**: they answer `404 not_found`. There is no
unsigned way to create a gift._

Standalone gifts (an author's own work, a public-domain or openly licensed book) are
created by a **shelf**: a separate service that stores the files of their rights holders,
carries the hosting duties (uploader identity and declaration, DRM refusal, notice and
action under DSA art. 16, statements of reasons, repeat-infringer policy —
`docs/research/09-legal-gifting-and-commerce.md` §3.3), and is registered with the core
in `EBC_PARTNERS` exactly like a store. It creates `partner_file` gifts on behalf of its
users (§4.2), serves the files through its own signed download endpoint (§4.5), and may
order printed cards (§4.6). The reusable checks for uploaded files (EPUB/PDF sniffing,
DRM detection, rights declaration, safe file names) are the library `crates/ebc-epub`.

What a shelf must implement to be a partner: the signed requests of §4.1 (as client), a
`partner_file` endpoint answering §4.5 (as server), and, optionally, webhooks (§4.4).

### 3.1 The reference shelf (`crates/ebc-shelf`)

The repository's shelf is a separate binary (`ebc-shelf`) registered in `EBC_PARTNERS`
like any store: `id` = its `EBC_SHELF_PARTNER_ID`, `redirect_hosts` = its own public host,
no webhook. What it sends and answers, in contract terms:

| Direction | Request | Shelf specifics |
|---|---|---|
| shelf → core | `POST /api/partner/v1/gifts` (§4.2) | `order_ref` and `Idempotency-Key` = the shelf's gift id (`c_…`); `book` = declared title, author, ISBN-13 and language; `delivery = {"type": "partner_file", "format": "epub"\|"pdf", "url": "{shelf}/api/ebc/link"}`; optional names, message, `reveal_at` |
| shelf → core | `…/reissue`, `…/suspend`, `…/resume`, `…/cancel`, `GET …/code`, `GET …/card.pdf`, `POST …/lookup` | the shelf stores no code: it asks for it again, and resolves a code typed in a notice with `lookup`. An upheld notice **suspends** the book's gifts while the decision can be contested, then cancels them |
| core → shelf | `GET {shelf}/api/ebc/link?ebc_gift&ebc_order&ebc_claim` with signed headers (§4.5) | `200` JSON link `{shelf}/f/{128-bit token}/{file}` valid 300 s, with `file_name`, `media_type`, `size_bytes`, `sha256`, `expires_at`; `400`, `401`, `403` for a request that is not genuine, `404 unknown_gift`, `410 gift_gone` |
| device → shelf | `GET\|HEAD {shelf}/f/{token}/{file}` | `Content-Disposition: attachment`, `Content-Length`, `Accept-Ranges`, single `Range`; neither the link nor `Referer` is logged |

The shelf's entry in `EBC_PARTNERS` needs `partner_file = true`. Its own pages (accounts, upload
gate, review, notice and action, retention) are not part of this contract; they are described in
`crates/ebc-shelf/README.md`.

## 4. Partner API (stores and shelves)

### 4.0 Integrate in an hour

What a store that delivers into its customers' accounts has to build — one outgoing call, one
page, one confirmation:

1. **Register.** You get a partner id and a secret (`ebc_sk_…`, made by `ebc-server genkey`). You
   give the host of your site, the name and customer service to show to recipients, and
   optionally a webhook URL.
2. **Take the sample** in your language: [`ebc-partner.php`](../crates/ebc-partner/samples/ebc-partner.php)
   (PHP ≥ 8.1) or [`ebc-partner.mjs`](../crates/ebc-partner/samples/ebc-partner.mjs) (Node ≥ 18): one file, no
   dependency, checked against the vectors of §4.7 with `--check`. Rust: the crate `ebc-partner`.
3. **After payment, create the gift** (§4.2) with your order line as `order_ref` and
   `Idempotency-Key`. **Keep the code** you receive: it is what lets you honour your cards without
   us.

   ```php
   $ebc = new EbcPartner('my-store', [$secret], 'store.example', 'ebk.example');
   $path = '/api/partner/v1/gifts';
   $body = json_encode(['order_ref' => 'ORD-2026-000123-1',
     'book' => ['title' => 'Candide', 'isbn13' => '9782070360024', 'contributors' => [['name' => 'Voltaire']]],
     'giver_name' => 'Camille', 'recipient_name' => 'Sacha', 'message' => 'Bonne lecture !', 'locale' => 'fr',
     'valid_days' => 1826, 'price_cents' => 999, 'currency' => 'EUR', 'territory' => 'FR',
     'delivery' => ['type' => 'reseller_redirect', 'url' => 'https://store.example/cadeau']]);
   $headers = ['Content-Type: application/json', 'Idempotency-Key: ORD-2026-000123-1'];
   foreach ($ebc->sign('POST', $path, $body) as $name => $value) { $headers[] = "$name: $value"; }
   $curl = curl_init("https://ebk.example$path");
   curl_setopt_array($curl, [CURLOPT_POST => true, CURLOPT_POSTFIELDS => $body,
     CURLOPT_HTTPHEADER => $headers, CURLOPT_RETURNTRANSFER => true, CURLOPT_TIMEOUT => 15]);
   $gift = json_decode(curl_exec($curl), true);   // id, code, code_display, claim_url
   ```

   ```js
   const ebc = new EbcPartner({ partnerId: 'my-store', secrets: [secret], myHost: 'store.example', coreHost: 'ebk.example' });
   const path = '/api/partner/v1/gifts';
   const body = JSON.stringify(gift);
   const headers = { 'Content-Type': 'application/json', 'Idempotency-Key': gift.order_ref, ...ebc.sign('POST', path, body) };
   const created = await (await fetch(`https://ebk.example${path}`, { method: 'POST', headers, body })).json();
   ```

4. **Fetch the card** `GET …/gifts/{id}/card.pdf` (signed) and give it to the buyer.
5. **Build the activation page** at your `delivery.url` (§4.3): `verifyRedirect($_GET)`, let the
   visitor sign in, check that `ebc_gift` and `ebc_order` are **both** those of one gift you sold and
   did not refund, add the book, then `POST …/gifts/{id}/fulfilled` (§4.4).
6. **On a refund**, `POST …/gifts/{id}/cancel`.

A store that hands out files instead of using accounts asks for `partner_file` to be enabled, and
builds the endpoint of §4.5 rather than the activation page. Try everything against `ebc-demo`
(`demo/README.md`): two fictional stores in `demo/stores` do exactly this.

### 4.1 Authentication

Both sides hold one secret and derive a key per purpose from it. Everything below is what the
samples do.

```
key(purpose) = HMAC-SHA-256(secret, "ebc-key-v2:" + purpose)          32 bytes
key id       = first 16 hex digits of HMAC-SHA-256(secret, "ebc-key-id-v2")
```

The secret is used as text exactly as given, `ebc_sk_` included. The purposes are
`partner-request`, `redirect`, `link-request`, `licence-request` and `webhook`. A request carries:

```
X-EBC-Partner:   <partner id>
X-EBC-Key:       <key id>
X-EBC-Timestamp: <unix seconds, decimal>
X-EBC-Nonce:     <16 to 64 characters of A-Z a-z 0-9 - _, new for every request>
X-EBC-Signature: hmac-sha256=<hex HMAC-SHA-256(key(purpose), text)>
X-EBC-Content-SHA256: <hex SHA-256 of the body, lower case>
```

where `text` is ten lines joined by a line feed, without one at the end:

```
ebc-sign-v2
{purpose}
{key id}
{partner id}
{host the request is sent to: lower case, with :port when it is not the default}
{METHOD}
{path with query, exactly as on the request line}
{hex SHA-256 of the body}
{timestamp}
{nonce}
```

For a partner's request the purpose is `partner-request` and the host is that of the service's
public URL. The timestamp may differ from the server's clock by 300 s (keep yours on NTP). None of
the lines can contain a line break, so no two requests share a text.

`X-EBC-Content-SHA256` repeats the eighth line. It is **required** on requests to the core (without a body
too: the hash of nothing, `e3b0c442…b855`): the core checks the signature before it reads the body, and the
body against the hash afterwards. The core sends it as well; a receiver that hashes the body itself may
ignore it.

**Ed25519 instead of the secret.** A partner may register a public key (`ebc-server genkey ed25519`:
the private half `ebc_ed_…` stays with the partner). Its requests are then signed over the same text
with `X-EBC-Signature: ed25519=<128 hex>` and `X-EBC-Key` = the first 16 hex digits of
`SHA-256("ebc-key-id-v2:" + "ebc_pk_…")`. The core **refuses the shared secret for this partner's
requests** from then on: nothing the core stores can be used to order in its name, and each creation
request (method, path, host, body hash, time, key id, signature) is kept with the gift as evidence of
who ordered it. The body itself is not kept: keep yours if you may need to show it. What the core
sends (redirects, link requests, webhooks) stays signed with the shared secret.

**Single use.** A nonce is good for one request. The very same `POST` or `PUT` again — an exact retry,
or a replay by whoever captured it — gets the first answer, success or error, with
`Idempotent-Replayed: true`, and never acts twice. The same nonce with anything else, and a repeated
`GET` or `HEAD`, is `401 replayed`. To retry, sign again with a new nonce.

`Idempotency-Key` (optional, recommended on creation) covers retries signed anew: the same key with
the same body returns the original *successful* answer; with a different body,
`409 idempotency_conflict`. Keys are remembered 24 h.

| Answer | When |
|---|---|
| `401 malformed_signature` | a header is missing or not of the shape above |
| `401 bad_signature` | wrong signature, unknown key id, unknown partner, or a body that is not the one announced |
| `401 wrong_signature_type` | this partner registered an Ed25519 key, or did not |
| `401 stale_timestamp` | more than 300 s from the server clock |
| `401 replayed` | the nonce was used |
| `429 rate_limited` | 30 failed authentications from this network in 10 minutes, and this one failed too: a genuine request is answered whatever its neighbours do |
| `429 quota_exceeded` | a quota of §6.1, named in `error.quota` |
| `408 request_timeout` | the body stalls 30 s, or arrives at less than 4 kB/s on average after 20 s |
| `503 server_busy`, `503 storage_unavailable` | with `Retry-After`; nothing was changed. Bodies over 64 KiB share a budget, of which one partner gets half |

**Rotating a secret** takes three steps, each in any order between the two sides, without a moment of
failure: (1) both add the new secret as the *second accepted* one (`previous_secret` at the core, the
second element of `secrets` in the samples); (2) both make the new one the signing secret and keep the
old one as the second; (3) both remove the old one. **After a leak**, do the same at once with a single
cut-over, then read the gift list (§4.8) since the leak: created, reissued and cancelled gifts that
are not yours are visible there. A partner with an Ed25519 key only has to worry about the direction
core → partner.

### 4.2 Gifts

`POST /api/partner/v1/gifts`

```json
{
  "order_ref": "ORD-2026-000123",
  "book": { "title": "…", "isbn13": "…", "contributors": [{"name": "…"}], "publisher": "…", "language": "fr" },
  "giver_name": "…", "recipient_name": "…", "message": "…", "locale": "fr",
  "delivery": { "type": "reseller_redirect", "url": "https://store.example/gift/redeem" },
  "valid_days": 1826, "price_cents": 999, "currency": "EUR", "territory": "FR"
}
```

`delivery` is one of:

| `delivery` | Meaning |
|---|---|
| `{"type": "reseller_redirect", "url": "https://…"}` | The store adds the book to the recipient's account (§4.3) |
| `{"type": "partner_file", "format": "epub" \| "pdf", "url": "https://…"}` | The partner serves the file; `url` is its signed file endpoint (§4.5). Off unless `partner_file = true` for the partner (`422 delivery_not_enabled`) |
| `{"type": "reseller_licence", "format": "lcpl" \| "acsm", "url": "https://…"}` | The store issues a licence file, fetched as §4.5 says and served through a session. Off unless `reseller_licence = true` for the partner (`422 delivery_not_enabled`) |

Every `url` must be an `https` URL on one of the partner's `redirect_hosts`
(`422 redirect_host_not_allowed`); an unknown `format` is `422 invalid_delivery`. Everything but `book`
and `delivery` is optional:

| Member | Meaning |
|---|---|
| `order_ref` | your reference, at most 128 characters without spaces; echoed in every list. Use something that means nothing to others (not an e-mail address) |
| `max_claims` | claims allowed per code, 1 to the partner's own `max_claims` (`422 invalid_max_claims`) |
| `valid_days` / `expires_at` | validity from now (1–3660 days), or a Unix time. One of them (`422 invalid_validity`) |
| `reveal_at` | Unix time before which the page shows the date only |
| `send_to_device` | `false` refuses Send to Kindle for this gift |
| `cover_rights`, `cover_credit` | the rights basis of the cover, and the credit to print with it (illustrator, photographer; at most 200 characters) |
| `price_cents` + `currency`, `territory` | what you say about the sale, echoed in your lists; not checked, not shown to recipients |

Refusals of a creation besides malformed bodies: `403 new_gifts_stopped` (§6.1), `422 isbn_blocked`
(§4.9), `429 quota_exceeded`.

→ `201 {"id", "code", "code_display", "claim_url", "status": "created"}`

`PUT /api/partner/v1/gifts/{id}/cover` — body: the cover image the partner is entitled to
print (JPEG/PNG/WebP, ≤ 20 MB); optional signed query `cover_rights=…&cover_credit=…`. The server
never fetches third-party URLs itself. Without a declared basis the image is neither printed nor shown to
e-readers as a thumbnail. `409 cover_withdrawn` when the cover of this ISBN, or of this gift, was withdrawn,
by the partner (§4.9) or by the operator.

`GET /api/partner/v1/gifts/{id}/card.pdf?format=poche|a6|digest|a5&profile=pro|home-a4|home-letter`
→ the print-ready card rendered server-side with the same library the browser uses. `pro`
is the upload profile: PDF/X-4, FOGRA39, every colour built under **240 % total ink** (dark
colours rebuilt with more black and less colour ink, not lightened).

When the composer has something to say about the card, the response carries
`X-EBC-Card-Warnings: <code>, <code>, …` — stable `snake_case` codes, in the order they were
raised, each once (absent when there is nothing to say). The card is printable either way;
the codes are the `CardWarning::code` values of `ebc-card`, e.g.:

| Code | Meaning, what to do |
|---|---|
| `dark_across_creases` | Dark or heavy ink (above 180 % or darker than L\* 35) lies within 2 mm of a crease: order **matt or soft-touch lamination** and the **paper grain parallel to the spine**, or the folds may crack |
| `cover_credit_missing` | No credit line for the cover and no publisher: a generic credit is printed |
| `low_resolution` | The cover prints below 250 ppi (a cover below 150 ppi is refused with `422 card_unprocessable`) |
| `cover_downsampled`, `heavy_crop`, `text_clamped`, `missing_glyphs`, `steps_reduced`, `code_reduced`, `qr_version_high`, … | See `crates/ebc-card/src/error.rs` |

`GET /api/partner/v1/gifts/{id}` → the gift's line, the same as in the list (§4.8): `id`,
`order_ref`, `isbn13`, `publisher`, `delivery`, `status`
(`created|redeemed|exhausted|fulfilled|cancelled|expired`), `suspended`, `suspended_by` (`partner`,
`operator`, `block` or null: `resume` lifts the first only), `created_at`, `expires_at`,
`redeemed_at` (first claim), `last_claim_at`, `downloads` (claims so far, all codes together),
`max_claims`, `claims_left`, `reissues`, `cancelled_at`, `personal_data_deleted_at`, `cover_credit`,
and `price_cents`, `currency`, `territory` when given. Never a name, a message or a code.

| `POST /api/partner/v1/gifts/{id}/…` | Effect |
|---|---|
| `cancel` | voids the code **for good** (refund). A gift already claimed can be cancelled: the answer shows `downloads`, the list flags `cancelled_after_claim`; a file already downloaded cannot be called back |
| `suspend`, `resume` | a reversible stop: unpaid invoice, dispute, notice. Open sessions end; nothing is lost |
| `reissue` | `200 {"code", "code_display", "claim_url"}`; the previous code answers `410`. Also for an exhausted gift; `409 not_reissuable` (cancelled, expired, fulfilled), `409 reissue_limit` (5) |
| `forget` | deletes the giver's name, the recipient's name and the message without touching the gift (a person objects or asks for erasure, GDPR arts 17 and 21) |

`GET /api/partner/v1/gifts/{id}/code` → `{"code", "code_display", "claim_url"}` again, for a partner
that lost it or does not store it. Each reading of a code or a card is a line in the event log.
`POST /api/partner/v1/lookup` `{"code": "what somebody typed or pasted"}` → the line of **your** gift
with this code, or `404`; 30 unknown codes per 10 minutes (`429`).

### 4.3 Redemption redirect (`reseller_redirect`)

When the recipient presses `redeem`, the browser is sent to

```
{delivery.url}?ebc_gift={id}&ebc_order={order_ref}&ebc_ts={unix}&ebc_key={key id}&ebc_sig={hex}
```

`ebc_sig` is the HMAC-SHA-256, under the key of the purpose `redirect`, of eight lines joined by a line
feed:

```
ebc-sign-v2
redirect
{key id}
{partner id}
{host of delivery.url}
{ebc_gift}
{ebc_order}
{ebc_ts}
```

The store checks it with its **own** configured host (not the `Host` header), refuses repeated
parameters and a time more than 900 s old, lets the recipient sign in or create an account, checks that
the gift and the order belong together, adds the book to that account, then confirms. The recipient sees
these parameters, and may reload the page: they say "this visitor holds the card" and must open nothing
but this page.

### 4.4 Fulfilment confirmation and webhooks

`POST /api/partner/v1/gifts/{id}/fulfilled` `{"account_ref": "opaque"}` → `200`. A second
confirmation with a different `account_ref` is `409 already_fulfilled`.

If the partner registered a webhook URL, the server POSTs signed events
(the headers of §4.1, purpose `webhook`, your host; single use, ±300 s):
`{"event": "gift.redeemed" | "gift.downloaded" | "gift.cancelled", "gift_id", "order_ref", "at"}`.
with an `id`. Deliveries are retried with backoff for about 10 minutes, each attempt signed anew;
receivers must be idempotent (same `id`). After that, or beyond 1 000 waiting events, they are dropped:
the list of §4.8 is the way to catch up.

### 4.5 File delivery (`partner_file`)

The partner serves the file; the core never stores or relays it. On **each claim**, and at most once
more during its session, the core asks the partner for a short-lived download link.

**Request** (core → partner):

```
GET {delivery.url}?ebc_gift={id}&ebc_order={order_ref}&ebc_claim={n}
Accept: application/json
X-EBC-Partner, X-EBC-Key, X-EBC-Timestamp, X-EBC-Nonce, X-EBC-Signature      (§4.1, purpose link-request)
```

`ebc_claim` is the number of the claim, from 1, never reused: apply your own rule to it, or write it in the
copy. The parameters are no credential; the headers are. The partner verifies them for its own host,
accepts ±60 s, **uses each nonce once** (a cache or a unique key: the samples take a callback), checks that
the gift is its own and still to be delivered, then answers within 15 s with **either**

- `200` and a JSON **download link** (at most 64 KiB):

  ```json
  { "download_url": "https://files.partner.example/dl/7f3a…/candide.epub",
    "file_name": "candide.epub", "media_type": "application/epub+zip",
    "size_bytes": 345678, "sha256": "9f86…0a08", "expires_at": 1794441900 }
  ```

  | Member | Rule |
  |---|---|
  | `download_url` | required; absolute `https`; its host must be one of the partner's `redirect_hosts`; short-lived and unguessable (it is a bearer link handed to the device) |
  | `file_name` | optional; a plain name (no path, no control character, ≤ 255 bytes); offered to phones and computers |
  | `media_type` | optional; must be the one of `format` (`application/epub+zip`, `application/pdf`) |
  | `size_bytes` | optional; ≥ 1; shown as the OPDS `length`, checked by Send to Kindle |
  | `sha256` | optional; 64 hex digits; checked by Send to Kindle |
  | `expires_at` | optional; Unix seconds, in the future. Without it the core assumes 60 s |

- or `303 See Other` with the download link in `Location` (no metadata).

Anything else is "no link": the recipient sees a `502` page naming the partner and its customer service,
and **no claim is counted**. The core never follows a partner's redirect, connects only to public addresses
(checked after the name is resolved), and logs neither the request nor the link.

**Licences** (`reseller_licence`): the same request with the purpose `licence-request`. The answer is `200`
with the licence itself: a JSON LCP licence (`lcpl`) or a `fulfillmentToken` document (`acsm`), at most
64 KiB. Anything that is not such a document is refused, so that a book cannot pass this way. Each claim
asks again: return **the same licence for the same gift**, or a gift is worth as many licences as claims.

**`form-action`**: browsers check every hop of a form's redirect chain against the
page's `Content-Security-Policy: form-action`. The gift page of a `partner_file` gift
therefore allows `'self'` plus `https://` on each of the partner's
`redirect_hosts` (and `http://`, any port, in development); the pair form at `/e`, which
does not know the gift yet, allows those of every partner. Other pages keep
`form-action 'self'`.

**Redirect** (core → device): the claim mints a download session and answers `303` to
`/d/{session}/{file-name}`, which answers `303` to `download_url` (`Cache-Control:
no-store`, `Referrer-Policy: no-referrer`). The link obtained at the claim is reused for
the session while it has at least 10 s left (kept in memory only, never in the database);
then one fresh one is requested, and no more. `HEAD` gets the same `303`. The partner should serve the
file with `Content-Type`, `Content-Length` and `Content-Disposition: attachment` and accept
`GET` and `HEAD`.

**Send to Kindle**: the core requests a link, then `GET`s it itself (no redirects
followed, `200` required), reads at most `EBC_SEND_MAX_MB` (default 50 MB) into memory,
checks `size_bytes` and `sha256` when given, attaches the bytes to the mail and drops
them. Nothing is written to disk. Off unless `send_to_device = true` for the partner.

**Watermarks**: a DRM-free store typically stamps the copy at this request (claim time)
with the order reference (and `ebc_claim`), as the demo store "Septante" does. The core applies no
mark and does not check that a store does.

**What the partner learns, and the Referer caveat**: the gift id, its order reference and
the time of each claim — never the recipient's identity. E-reader browsers that ignore
`Referrer-Policy` (several old Kobo and PocketBook firmwares) may send the gift page's URL,
which contains the code, as `Referer` when they follow the redirect to `download_url`.
That host is the partner's own (`redirect_hosts`), which issued the code; partners must
not log or forward `Referer` on their download hosts.

### 4.6 Print orders

`PUT /api/partner/v1/gifts/{id}/card.pdf` — body: a card PDF the partner composed itself
(e.g. in the card designer), at most 64 MB, starting with `%PDF-` → `200 {"sha256",
"size_bytes"}`. (`GET` on the same path renders the card server-side, §4.2.)

`POST /api/partner/v1/gifts/{id}/print-orders` — body
`{"product": "card-poche", "pdf_sha256": "…", "address": {…}, "quantity": 1}`
(`quantity` optional, 1 to the partner's `print_copies_per_order`, 10 unless set otherwise, default 1). The server forwards the uploaded PDF to the
configured print provider (`EBC_PRINTER_URL`, §5) and returns
`201 {"order_id", "status", "price_cents", "currency"}`. Both requests are signed (§4.1)
and single-use like every request. **An accepted order deletes the uploaded PDF** (it shows the code and
the names): upload it again to order again. At most 3 orders per gift (`409 print_order_limit`), and the
partner's daily quotas (`429 quota_exceeded`).

The **postal address** (`address`, the same object the print provider takes in §5):

```json
{ "name": "Sacha Martin", "line1": "12 rue des Lilas", "line2": "Bâtiment B",
  "postal_code": "69003", "city": "Lyon", "country": "FR" }
```

| Member | Rule |
|---|---|
| `name` | required, the addressee, 1–80 characters |
| `line1` | required, street and number, 1–120 characters |
| `line2` | optional, at most 120 characters; empty or `null` is omitted |
| `postal_code` | required, 1–12 characters |
| `city` | required, 1–80 characters |
| `country` | optional, ISO 3166-1 alpha-2 (case-insensitive, sent upper-cased); default `FR` |

Every member is a string; text is trimmed, characters are counted (not bytes), control
characters and any other member are refused. The server forwards the normalised object.
Whether the printer posts to the country is the printer's answer (`unsupported_country`
below), not the server's.

Errors of these routes:

| Status / code | When |
|---|---|
| `400 invalid_address` | the address is not an object, misses a required member, has a member of the wrong type, too long, with a control character, unknown (e.g. `postcode`), or `country` is not two letters; `error.field` names it (`"address"`, `"address.postal_code"`, …) |
| `422 invalid_request` | `product` is not a product id, or `quantity` is out of range |
| `409 card_pdf_missing`, `409 pdf_mismatch` | no card uploaded, or `pdf_sha256` is not the uploaded card's |
| `409 gift_gone` | the gift is cancelled or expired |
| `415 unsupported_media_type` | the uploaded card is not a PDF |
| `503 printing_not_configured` | no `EBC_PRINTER_URL` |
| `422 preflight_failed` | the printer's preflight refused the PDF (§5); `error.findings` are the printer's |
| `422 printer_rejected` | the printer refused the order with any other `4xx` (`unsupported_country`, `unknown_product`, `invalid_quantity`, `invalid_address`, `duplicate_reference`, …) |
| `502 printer_unavailable` | the printer did not answer, answered `5xx`, or answered `2xx` without an `order_id` |

Both `422` refusals carry the printer's answer: `error.printer_status` (its HTTP status),
`error.printer_code` (its `error.code`, or `http_<status>` when it gave none usable),
`error.printer_message` (its message, at most 300 characters, when given) and
`error.findings` (its findings, or `[]`). Nothing is recorded on the gift unless the
printer accepted the order.

### 4.7 Test vectors

`crates/ebc-partner/tests/vectors.txt`; `php ebc-partner.php --check` and `node ebc-partner.mjs --check`
verify an implementation against them. Secret
`ebc_sk_8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01` (published: the services refuse it), partner
`septante`, `POST https://ebk.example/api/partner/v1/gifts`, body `{"order_ref":"ORD-1"}`, timestamp
`1800000000`, nonce `3f2a9c5e7b1d4860a1b2c3d4e5f60718`:

```
X-EBC-Key:            e8e9248f1224b094
X-EBC-Signature:      hmac-sha256=bfd3eb652a49f9581aa0aa8a698316c9f8c77c09933ff42aa1c1ffe51a3a3406
X-EBC-Content-SHA256: 7b908a31d0fa01185e755aa7cf88c5c222855394c3cb1e1dc7299064a5fbc7a3
```

The redirect of gift `g_1`, order `ORD-1`, at the same time to `https://store.example/activer`:

```
https://store.example/activer?ebc_gift=g_1&ebc_order=ORD-1&ebc_ts=1800000000&ebc_key=e8e9248f1224b094&ebc_sig=69f698385de64a8b18d1b8900da8107d16b46d9863eb4389aa0de12ae8dba156
```

### 4.8 Lists and export

`GET /api/partner/v1/gifts?since=&until=&after=&limit=` → `{"gifts": [...], "next": "…"|null, "log_head":
{"seq", "hash"}}`: the partner's gifts, oldest first, created from `since` (included) to `until` (excluded),
100 per page (at most 500); pass `next` back as `after`. Each line is the status document of §4.2 plus
`print_copies` and `cancelled_after_claim`.

`GET /api/partner/v1/gifts.csv?since=&until=` → the same lines as one CSV file (UTF-8, times in Unix seconds;
a `'` stands before every sign that a spreadsheet would take for the beginning of a formula, also where a
French Excel cuts a field at its semicolons).

**For a publisher**: `isbn_prefix=978-2-07` (or a whole ISBN) on either request gives the lines of these books
only, without `order_ref`, `print_copies` and `personal_data_deleted_at`: an extract to hand over as it is.

This is the material of a statement to a publisher, not a statement of account: the core knows that a gift was
created, claimed and cancelled, and when; it does not know that anybody paid, and echoes prices as given.
`log_head` is the end of the event log at that moment: whoever keeps it can later tell whether the log was
rewritten before that point: the operator gives it `ebc-server log-for <partner>`, in which its own lines are
whole and of the others only the place in the chain is shown.

**Taking the gifts over.** The export and **the codes you received at creation** are all it takes to serve your
cards yourself (`id`, `order_ref`, `isbn13`, `status`, claims used). The core's hashes of the codes would be of
no use without its secret, so they are not exported. If you lost codes, `GET …/code` returns them one by one.
Then ask for `successor_url` to be set (§6.1): scanned and typed codes of your gifts go to your page.

### 4.9 Stopping a title, a publisher, a cover

| Request | Effect |
|---|---|
| `POST /api/partner/v1/blocks` `{"isbn": "978…"}` or `{"isbn_prefix": "978-2-07"}`, optional `"urgent": true`, `"reason"` | from the next request on, no new gift of this partner for the ISBN, or for every ISBN that starts with the digits (4 to 12: a publisher's prefix). With `urgent`, existing gifts are suspended as long as the block exists. `201 {"id", …, "existing_gifts": n}`. The reason is a note to yourself; recipients see none. Sent again for the same digits, it changes the block |
| `GET /api/partner/v1/blocks` | the partner's blocks |
| `POST /api/partner/v1/blocks/{id}/remove` | lifts it: suspended gifts work again |
| `POST /api/partner/v1/cover-withdrawals` `{"isbn": "978…"}` | the cover of the ISBN may no longer be printed: stored images and uploaded card PDFs of its gifts are deleted at once, cards rendered from now on are typographic, new uploads are refused. Cards already printed are not affected. `"lift": true` ends it |

A gift created without an ISBN cannot be matched: always send the ISBN when the book has one. The operator
has its own list for all partners (`EBC_BLOCKLIST`), and can suspend one gift or withdraw a cover by itself
(`crates/ebc-server/README.md`, "Operator commands"); `status` then says `suspended_by: "operator"`.

## 5. Print provider interface (what the fictional printer implements)

| Route | Purpose |
|---|---|
| `GET /v1/products` | Catalogue: `[{ "id": "card-poche", "trim_mm": [230, 178], "bleed_mm": 3, "spine_mm": 10, "paper": "350 g/m² …", "price_cents": {"1": 390, "10": 1900} }]` |
| `POST /v1/orders` | `multipart/form-data`: part `order` (JSON: `product`, `quantity`, `address`, `reference`, optional `callback_url`) and part `file` (the PDF). `address` is the object of §4.6 — `{name, line1, line2?, postal_code, city, country}`, `country` an ISO 3166-1 alpha-2 code. The printer **preflights** the PDF against the product: `201 {"order_id", "status": "accepted", "price_cents", "currency"}` or `422 {"error": {"code": "preflight_failed", "findings": [...]}}`. Other refusals are `{"error": {"code", "message"}}` with a `4xx`: `400 invalid_order` / `invalid_multipart` / `missing_part` (unreadable request, e.g. an address member missing), `422 unknown_product`, `invalid_quantity`, `invalid_reference`, `invalid_address`, `unsupported_country`, `invalid_callback_url`, `409 duplicate_reference`, `413` too large. The eBook Cadeau server passes them on as `422 printer_rejected` (§4.6) |
| `GET /v1/orders/{id}` | `{"status": "accepted|printing|shipped|cancelled", "tracking": …}` |
| Webhook | Optional `callback_url` in the order: status changes are POSTed there |

## 6. Configuration (server)

Outside `EBC_DEV_MODE=1` the server refuses to start with a public URL, a webhook, a printer or a
successor that is not `https` on a public host, with a missing, short, regular or published secret (the
ones of §4.7 included), with one secret used twice, and with a partners file that has an unknown member.
`NAME_FILE` may replace `NAME` (not both) for `EBC_CODE_SECRET`,
`EBC_CODE_SECRET_PREVIOUS` and `EBC_SMTP_URL` (the content of a file).

| Variable | Default | Meaning |
|---|---|---|
| `EBC_BIND` | `127.0.0.1:8080` | listen address |
| `EBC_PUBLIC_URL` | `http://127.0.0.1:8080` | base of claim URLs (keep it short: it is typed by hand), and the host partners sign for |
| `EBC_DEV_MODE` | `0` | `1`: development. Accepts short and published secrets, and `http` and private addresses for hosts of this machine or network. Refused when `EBC_PUBLIC_URL` is a public host |
| `EBC_DATA_DIR` | `./var` | database, event log, partners' covers, card PDFs awaiting an order — never a book, never a licence. Locked by one process; must have been initialised (`ebc-server init`) outside development |
| `EBC_CODE_SECRET` | — | HMAC key of the gift codes, from `ebc-server genkey`. Required outside development. Losing it kills every printed card |
| `EBC_CODE_SECRET_PREVIOUS` | — | the outgoing key: codes issued under it keep working |
| `EBC_PARTNERS` | — | path to the partners file (§6.1) |
| `EBC_BLOCKLIST` | — | path to the operator's list of blocked ISBNs and prefixes, for all partners: one per line, `978-2-07*` for a prefix, `urgent` after it to suspend existing gifts and end their open sessions; read again every minute, changes are noted in the event log |
| `EBC_OPERATOR` | — | who operates the service (name, address, registration), shown on `/conditions` |
| `EBC_CONTACT_EMAIL` | — | single point of contact (DSA arts 11–12), on every page; receives a word when a notice arrives |
| `EBC_SMTP_URL` | — | `smtps://user:pass@host`, `smtp://host:port?tls=required`, or plain `smtp://` for a local relay; unset disables send-to-device and the mails about notices |
| `EBC_SEND_FROM` | `livraison@localhost` | sender address recipients must approve (Send to Kindle) |
| `EBC_SEND_DOMAINS` | `kindle.com,pbsync.com` | allowed device e-mail domains |
| `EBC_SEND_MAX_MB` | `50` | largest partner file fetched (into memory only) and attached to a send-to-device mail |
| `EBC_SEND_CONCURRENCY` | `2` | files held and mailed at the same time |
| `EBC_SEND_PER_ADDRESS_PER_DAY` | `5` | files mailed to one device address per 24 hours |
| `EBC_SEND_GLOBAL_PER_DAY` | `1000` | files mailed per 24 hours, all together |
| `EBC_PRINTER_URL` | — | print provider base URL |
| `EBC_RATE_UNKNOWN_PER_10MIN` | `10` | unknown-code attempts per client network (IPv4 /24, IPv6 /56; four times that per /48, sixteen times per /32) before `429` |
| `EBC_RATE_UNKNOWN_GLOBAL_PER_10MIN` | `500` | unknown gift or pair codes from all clients together before every further wrong guess gets `429`. While it is spent, **pair codes are not looked up at all**; gift codes stay budgeted per client network |
| `EBC_RATE_PARTNER_FAIL_PER_10MIN` | `30` | failed partner authentications per client network before `/api/partner/*` answers `429` (0 = off) |
| `EBC_RETENTION_AFTER_CLAIM_DAYS` | `365` | names and message, after the first claim |
| `EBC_RETENTION_UNCLAIMED_DAYS` | `730` | names and message of a gift nobody claimed, after its creation |
| `EBC_RETENTION_CARD_PDF_DAYS` | `30` | an uploaded card PDF for which no order was accepted |
| `EBC_RETENTION_DAYS` | `30` | a cancelled or expired gift is anonymised this many days later (names, message, cover and card files removed; id, status, dates and the code hash stay so that the code still answers `410`) |
| `EBC_RETENTION_ORDER_REF_DAYS` | `730` | the order reference, once the gift can no longer be claimed |
| `EBC_RETENTION_LOG_DAYS` | `2190` | lines of the event log, and records of gifts that can no longer be claimed |
| `EBC_ACCESS_LOG_DAYS` | `0` | how long the reverse proxy keeps its log with IP addresses; when set, the privacy page says so. It keeps nothing itself |
| `EBC_MAX_INFLIGHT_BODY_MB` | `256` | bytes of request bodies over 64 KiB held by all verified requests together (never less than one largest body, 64 MiB); one partner gets half; beyond, `503 server_busy` |
| `EBC_HEADER_TIMEOUT_SECS` | `30` | time to send the request line and headers (also closes idle keep-alive connections) |
| `EBC_REQUEST_TIMEOUT_SECS` | `300` | time until the response starts, body upload included (`408`) |
| `EBC_BODY_IDLE_TIMEOUT_SECS` | `30` | longest pause inside a request body (`408`) |
| `EBC_MAX_CONNECTIONS` | `1024` | connections served at once; more wait in the listen backlog |
| `EBC_WEB_DIR` | — | directory of the static web app, served at `/app/` (`.wasm` as `application/wasm`) |
| `EBC_TRUST_PROXY` | `0` | `1` behind a reverse proxy, **required** there: honour the last `X-Forwarded-For` entry, written `address`, `address:port` or `[IPv6]:port`. `forwarded`: the same with the `Forwarded` header (RFC 7239), for a proxy that writes that one and not the other. The server logs an error when it sees a proxy and this is not set, or cannot read the header |

### 6.1 Partners file

One `[[partners]]` table per store or shelf; read at start-up (a change needs a restart).

| Member | Default | Meaning |
|---|---|---|
| `id` | required | `X-EBC-Partner` |
| `name` | the id | shown to recipients; named as controller of their data on `/confidentialite` |
| `secret` | required | the shared secret (§4.1) |
| `previous_secret` | — | a second accepted secret, during a rotation |
| `public_key`, `previous_public_key` | — | Ed25519 keys `ebc_pk_…`: the shared secret is then refused for the partner's requests |
| `webhook_url` | — | where events are posted |
| `redirect_hosts` | `[]` | hosts of delivery URLs and download links; port 443 unless one is given |
| `customer_contact` | — | the partner's customer service (e-mail, telephone or URL): shown when it does not deliver, on suspended gifts and on `/confidentialite` |
| `postal_address`, `data_protection_officer` | — | the partner's address and, if it has one, its officer's contact: shown on `/confidentialite` (GDPR art. 14) |
| `partner_file` | `false` | may create gifts whose file goes to whoever holds the card. Asked at creation; existing gifts keep working |
| `reseller_licence` | `false` | may create gifts that hand over a licence file |
| `send_to_device` | `false` | recipients may have its files mailed to a reading device |
| `max_claims` | `5` | claims per code by default, and the most a gift may ask for (1–10) |
| `new_gifts` | `true` | `false`: no new gift (`403 new_gifts_stopped`), existing ones keep working — end of a contract, unpaid invoice |
| `unavailable` | `false` | `true`: the partner cannot deliver. Its gift pages say so and give its customer service; it is not asked and no claim is counted. The page also says so by itself after 3 failures in a row within the hour |
| `successor_url` | — | an `https` URL on one of the `redirect_hosts`: gift pages and typed codes of this partner's gifts redirect there, with the code in `ebc_code`. Suspended, cancelled and expired gifts do not |
| `requests_per_minute` | `600` | signed requests answered |
| `gifts_per_day` | `2000` | |
| `print_orders_per_day`, `print_copies_per_day`, `print_copies_per_order` | `50`, `100`, `10` | |
| `storage_mb` | `1024` | covers and card PDFs held |
| `sends_per_day` | `200` | files mailed to devices |
| `pending_webhooks` | `1000` | events waiting for delivery |
