# Demo constellation

Everything under `demo/` is **fictional and for demonstration**: the stores and the printer
are not affiliated with any real company, no payment is taken, nothing is printed, secrets
are public and all data lives in memory. Every page of the stores says so.

| Crate | What it is | Binary | Default port |
|---|---|---|---|
| `demo/stores` (`ebc-demo-stores`) | Two fictional eBook stores offering the "eBook cadeau" option at checkout | `ebc-demo-stores` | 8101, 8102 |
| `demo/printer` (`ebc-demo-printer`) | "Imprimerie du Dos Carré", a fictional print-on-demand API that preflights card PDFs (`docs/api.md` §5) | `ebc-demo-printer` | 8103 |
| `demo/ereaders` (`ebc-demo-ereaders`) | Simulated e-readers: script-less browsers per device profile, OPDS client, mail-to-device SMTP sink, account sync, simulated LCP reader | `ebc-ereader` (CLI) | — |
| `crates/ebc-shelf` (`ebc-shelf`, not a demo crate) | "Étagère des autrices": the **real** shelf, hosting rights holders' own files, registered with the server as a partner | `ebc-shelf` | 8104 |
| `demo/integration` (`ebc-demo-integration`) | The whole constellation in one process (plus a demo webmail for the shelf's mail), and the end-to-end journeys | `ebc-demo` | 8080 + the above, webmail 8105 |

The two stores model two *kinds* of reseller (the archetypes are named here only, never in
the user interface):

* **Septante** — an independent store selling DRM-free, watermarked EPUBs with direct
  downloads (the way stores of the 7switch kind work). Gifts are `partner_file`: the store
  serves the file itself. When the recipient claims the gift, eBook Cadeau asks the store's
  endpoint `GET /cadeau/fichier?ebc_gift=…&ebc_order=…&ebc_claim=…`, signed in its headers for
  this purpose only (`crates/ebc-partner`, ±60 s, single use); the store stamps a copy for the
  recipient **at that moment** with the order reference, keeps it in memory behind a random token
  for five minutes and answers the JSON download link of `docs/api.md` §4.5
  (`/cadeau/telechargement/{token}/{file}`). The recipient needs no account and the book
  passes through eBook Cadeau only for Send to Kindle. File delivery and Send to Kindle are
  **off by default**: Septante's entry in the server's registry enables them
  (`partner_file = true`, `send_to_device = true`, `max_claims = 10`).
* **Grande Enseigne** — a large cultural retailer whose eBooks live in an e-reader
  ecosystem account (the way a Fnac/Kobo-like pairing works). Gifts are `reseller_redirect`:
  the recipient adds the book to their store account and their e-reader syncs it. This is the
  default lane: its registry entry enables nothing.

The **shelf** "Étagère des autrices (démo)" is not a demo crate but the real `ebc-shelf`
(`crates/ebc-shelf/README.md`) in `multi` mode: authors sign in by an e-mail link, upload
their own EPUB with a rights declaration and make gifts; it registers with the server as
partner `etagere` (`partner_file`, download links on its own host). Its mail (sign-in
links, acknowledgements, decisions) goes to a mail sink where **every `…@exemple.fr`
address is a demo mailbox**, readable on the demo webmail; `moderation@exemple.fr` is its
operator (the moderation pages).

## The whole thing at once: `ebc-demo`

```sh
cargo run -p ebc-demo-integration --bin ebc-demo
```

starts the **real** `ebc-server`, both stores, the printer and a Send-to-Kindle mail sink,
wired to each other (signed partner API, webhooks, redemption redirects, print orders,
SMTP), and prints where everything listens:

```text
  eBook Cadeau (server)           http://127.0.0.1:8080  code form at /, help at /aide, pairing at /e
  Septante (démo)                 http://127.0.0.1:8101  fictional DRM-free store — gifts as partner_file (it serves the file)
  Grande Enseigne (démo)          http://127.0.0.1:8102  fictional ecosystem store — gifts as reseller_redirect
  Imprimerie du Dos Carré (démo)  http://127.0.0.1:8103  fictional printer — GET /v1/products, /__test/orders
  Étagère des autrices (démo)     http://127.0.0.1:8104  fictional shelf — hosts authors' own books, gifts as partner_file; operator moderation@exemple.fr
  Webmail (démo)                  http://127.0.0.1:8105  demo mailboxes @exemple.fr — the shelf's sign-in links
  Mail-to-device gateway          smtp://127.0.0.1:…     SMTP sink for demo@kindle.com
```

| Variable | Default | Meaning |
|---|---|---|
| `EBC_DEMO_SERVER_PORT` | `8080` | eBook Cadeau server (also its public URL) |
| `EBC_DEMO_SEPTANTE_PORT` | `8101` | Septante |
| `EBC_DEMO_GRANDE_ENSEIGNE_PORT` | `8102` | Grande Enseigne |
| `EBC_DEMO_PRINTER_PORT` | `8103` | printer |
| `EBC_DEMO_SHELF_PORT` | `8104` | the shelf |
| `EBC_DEMO_WEBMAIL_PORT` | `8105` | the demo webmail of the shelf's mail |
| `EBC_DEMO_KINDLE_ADDRESS` | `demo@kindle.com` | device address the mail sink answers for (the sender is pre-approved) |
| `EBC_DEMO_PRINTER_TICK_MS` | `2000` | time between two steps of a print order (`0`: only `POST /__test/advance` moves orders) |

A port set to `0` is picked by the operating system. Test hooks are on: `GET {store}/__test/state`
(orders, gifts, accounts, received webhooks as JSON) and `GET {printer}/__test/orders`.

A walk-through:

1. Open Septante, put a book in the cart, check out, tick **"Offrir cet ebook"** (under the heading "C'est pour offrir ?"), pay
   (any e-mail address; no card is asked for).
2. The order page shows the claim URL, the code (`XXXX-XXXX-XXXX`) and the printable card
   (PDF, composed by the server with the store's cover): print it duplex at 100 %, flip
   on the short edge, cut and fold. Choosing **"Carte imprimée et envoyée par la poste"** instead sends
   the professional variant of the same card to the printer, whose status then shows on
   the order page.
3. Redeem it as an e-reader without a phone would — by typing the code on the home page:

   ```sh
   cargo run -p ebc-demo-ereaders --bin ebc-ereader -- --profile kobo open http://127.0.0.1:8080/ --code XXXX-XXXX-XXXX
   ```

   or as a Kindle, which is not offered the EPUB and goes through Send to Kindle:

   ```sh
   cargo run -p ebc-demo-ereaders --bin ebc-ereader -- --profile kindle open http://127.0.0.1:8080/k/XXXXXXXXXXXX --device-email demo@kindle.com
   ```

   `ebc-ereader profiles` lists the simulated devices, `ebc-ereader lint URL` checks a page
   the way an old e-reader browser would. A real browser works too, of course: open the
   claim URL, try the device chooser, ask for a pair code and type it at `/e`.
4. Do the same at Grande Enseigne: the gift page sends you to the store, where you create
   an account and accept the book; the order page of the buyer then says it is in the
   recipient's library, and the device API (`POST /api/device/link`, `GET /api/device/library`)
   serves it to a linked reader.
5. On an order page, **"Obtenir un nouveau code"** replaces a lost card's code (the old one
   answers `410`), **"Annuler le cadeau"** refunds an unused gift.
6. **Host your own book** at the shelf (`http://127.0.0.1:8104`): "Se connecter" with any
   `…@exemple.fr` address, open the link on the webmail (`http://127.0.0.1:8105`), fill in
   the identification, upload an EPUB **you wrote** with the rights declaration, then
   "Créer" a gift: the answer shows the code (the shelf does not keep it; "Afficher le code" asks
   the server again), the card PDFs (rendered by the server)
   and a link to the card designer with the code filled in. Redeem it as in step 3. To see
   notice and action: report it at "Signaler un contenu" (the code printed on the card is a
   valid location), sign in as `moderation@exemple.fr` and decide at "Modération".

For browser-driven tests (Playwright): the ports are fixed, the pages carry stable element
ids (`docs/api.md` §2 for the server; `demo/stores/src/views.rs` for the stores), nothing
needs JavaScript, and the test hooks above expose the state.

## Running the pieces separately

```sh
EBC_DEV_MODE=1 EBC_PARTNERS=crates/ebc-server/partners.dev.toml EBC_PRINTER_URL=http://127.0.0.1:8103 cargo run -p ebc-server
# the shelf: crates/ebc-shelf/README.md, "Run it" (needs an SMTP sink of your own)
DEMO_TEST_HOOKS=1 EBC_PRINTER_URL=http://127.0.0.1:8103 cargo run -p ebc-demo-stores    # both stores
DEMO_TEST_HOOKS=1 cargo run -p ebc-demo-printer
```

The stores' and the shelf's default partner identifiers and secrets (`septante` /
`grande-enseigne` / `etagere`, `dev-secret-…`) are those of `crates/ebc-server/partners.dev.toml`, whose `redirect_hosts`
and webhook URLs are the stores' default addresses — so the commands above work
together unchanged. The secrets are published: `EBC_DEV_MODE=1` is what makes the server accept them. The stores read `EBC_URL` (default `http://127.0.0.1:8080`),
`EBC_PRINTER_URL`, `DEMO_{SEPTANTE,GRANDE_ENSEIGNE}_{BIND,PUBLIC_URL,PARTNER_ID,PARTNER_SECRET,DELIVERY}`
(`DELIVERY`: `partner_file` or `reseller_redirect`)
and `DEMO_TEST_HOOKS`; the printer reads `DEMO_PRINTER_BIND`, `DEMO_PRINTER_TICK_MS` and
`DEMO_TEST_HOOKS`.

## End-to-end tests

```sh
cargo test -p ebc-demo-integration        # about 25 s (cards are rendered in a debug build); offline, loopback only
```

Each test starts its own constellation on ephemeral ports with a shared manual clock
(`ebc_demo_integration::World`) and drives complete journeys over real HTTP and SMTP —
none of our own components is mocked:

| Journey | Test module |
|---|---|
| Septante: browse → cart → gift checkout → signed partner API (`partner_file`) → a Kobo with **no phone** types the printed code; the server asks the store for a link and redirects the Kobo to the copy the store stamps at claim time (page lint, keystroke cost, `Referer` only towards the store) | `tests/it/septante.rs` |
| Phone + pair code to a PocketBook (the copy stamped at each claim); reuse and expiry refused | `septante.rs` |
| Kindle: no EPUB download offered; Send to Kindle by SMTP (the server fetches the store's link into memory and attaches it), parked until the sender is approved | `septante.rs` |
| OPDS 1.2 and 2.0 feeds of a download session (acquisition link = the server's session URL, redirected to the store) | `septante.rs` |
| Every device profile gets the book or is told why; download limit → `exhausted`; two books, two gifts | `septante.rs` |
| Grande Enseigne: signed redirect → account → fulfilment confirmed → account sync; second account refused | `tests/it/grande_enseigne.rs` |
| `reseller_licence` with an in-test licence endpoint and the simulated LCP reader | `tests/it/licence.rs` |
| The printed card: the order page's PDF is rendered (`pdftoppm`), its QR code decoded (`zbarimg`) and compared with the upper-cased claim URL, the printed code and address read back (`pdftotext`) and used to redeem on a simulated Kobo; reissued card; reseller card; formats and profiles | `tests/it/card.rs` |
| "Printed and posted": the store sends the server's card to the printer, which accepts it; status callbacks; printer verdicts on a card with and without bleed (via a store's client and via the server's partner print orders, `docs/api.md` §4.6); fallback of a server without card renderer | `tests/it/printing.rs` |
| A non-store partner standing in for the shelf (`partner_file` from its own file server): reveal date, status, reissue, cancel through the partner API; a download link on an undeclared host is refused, no claim counted, the device sent nowhere | `tests/it/shelf.rs` |
| The real shelf: an author signs in with the link from the mail sink, identifies herself, uploads her EPUB with a declaration, makes a gift (card PDF from the server); a Kobo types the code, a PocketBook takes a pair code, both get the file byte for byte; a DRM'd EPUB is refused; a book with a trade ISBN waits for the operator's review; an upheld notice suspends the gifts (the page says so without a reason) and keeps the hash and the ISBN out; two upheld notices suspend; `own` mode refuses a second account; the §4.5 endpoint refuses forged, stale and foreign requests | `tests/it/etagere.rs` |
| Typos, unknown codes and the rate limit, cancelled and reissued codes, tampered signatures, hostile text, misleading `User-Agent` + device chooser | `tests/it/negative.rs` |

Keystroke costs of the device journeys are written to `target/tmp/keystrokes-*.txt`.
`demo/stores` additionally tests itself against a strict mock of the partner API
(`cargo test -p ebc-demo-stores`), `demo/ereaders` and `demo/printer` have their own unit
and API tests.

## Limits (what is stubbed or unverified)

* **The card is checked by tools, not by a press.** `tests/it/card.rs` needs `pdftoppm`,
  `pdftotext` (poppler) and `zbarimg`; where one is missing the check is skipped with a
  note. The demo printer's preflight accepts the card; no real printer has seen it.
  The demo stores declare `cover_rights=print_licence` for their own fictional covers —
  a real reseller must declare what its contracts say (a cover without a declared basis
  is never printed: the card is then typographic).
* A server built without the `card` feature answers `501` on `card.pdf`; the stores then
  show the claim URL and code only, and a posted-card order reports that nothing was sent
  to the printer (covered in `tests/it/printing.rs`).
* **LCP is simulated**: the licence flow has the right shape but no cryptography
  (`ebc_demo_ereaders::lcp`). Neither store issues licence files; the `reseller_licence`
  journey uses an in-test partner.
* **Device profiles are hypotheses**, built from `docs/research/` and never validated on
  hardware; each capability carries its source or says it is an assumption
  (`ebc-ereader profiles --claims`). Send to Kindle's EPUB conversion is only labelled.
* The demo runs on `127.0.0.1` with ports; a real deployment needs a short, port-less host
  (the Kobo browser is reported to struggle with non-standard ports, and the QR code
  carries the URL in upper case).
