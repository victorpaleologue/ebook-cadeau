# Security of eBook Cadeau — what was reviewed, and what remains

**This is not a third-party audit.** Between 27 and 28 December 2026 the authors of this software reviewed it
themselves, with AI assistants playing the parts of attacker, cryptographer, rights holder and operator. No
outside firm has tested it, nobody independent has read the protocol, and nothing is certified. It has never
run in production: what follows is about the code, not about a service. A test by a third party before opening is on
the [list of conditions](../juridique/contrats/05-annexe-securite.md).

For the details of each mechanism: [`crates/ebc-server/README.md`](../../crates/ebc-server/README.md),
[`crates/ebc-shelf/README.md`](../../crates/ebc-shelf/README.md) ("Security notes", "Known limits"),
[`docs/api.md`](../api.md) §4.1.

## Scope

| In | Out |
|---|---|
| The core service `ebc-server`; the partner protocol `ebc-partner` with its PHP and Node samples; the shelf `ebc-shelf` and its file checks `ebc-epub`; what the card prints about the service; dependencies and the continuous integration; the deployment kit `deploy/` (backup, restore and proxy tried on a development machine) | A real server, TLS, DNS, mail relay; real stores, DRM servers, printers and e-readers; the web designer beyond its headers; load; the fictional stores and devices in `demo/`; the law (see `docs/juridique/`, not reviewed by counsel) |

## Method

1. Three reviews from different seats — cryptography and protocol, application security, a rights holder's
   due diligence — each reading the sources in full and writing tests that showed the problem.
2. Rework of the protocol and both services; nothing was deployed, so nothing had to stay compatible.
3. A second look at the result by a reviewer who tried the first findings again and looked for new ones, with
   tests and with the real binaries.
4. A last round of fixes. The findings of step 3 that a test can show each have one, which failed before and passes
   now; they are part of the ordinary test suite (`crates/ebc-server/tests/it`, `crates/ebc-shelf/tests`, `crates/ebc-partner/tests`).

The last round was checked by its own tests only: nobody has looked at it a third time.

## Whom we defend against

| Who | What they want | What stands in the way |
|---|---|---|
| Somebody without a card | Guess a code | 47.5 bits; budgets per network, per IPv6 allocation and for everybody; typed errors are recognised without a look-up |
| Somebody who found or photographed a card | The book | Nothing, by design: the card is the key. A limited number of claims, all visible; the store can replace the code or suspend the gift |
| A reader who passes copies on | — | Nothing after the download, without DRM. The store may refuse, limit its links, mark its copies |
| A stranger on the internet | Stop the service, use it as a mail relay, or make it call private addresses | Nothing large is read before a signature is verified; limits per network, gift and address; outbound requests only to declared hosts at public addresses |
| A dishonest or broken partner | Other stores' gifts, codes or volumes; deny its orders | Every request is limited to its own gifts, rate and share of memory; with an Ed25519 key its orders are evidence |
| Somebody who captured a message or a log | Use it again | One key per purpose, bound to host, method, path, body, time and a single-use number; logs hold no code or link |
| An uploader without rights (shelf) | Publish somebody else's book | A person accepts the first upload, foreign ISBNs and suspicious files; no catalogue; notices, reversible decisions, a complaint that works without signing in |
| Somebody who reports to do harm | Have a rival's book removed | Only the reported copy goes, a person decides, and the decision can be undone |
| A stolen backup | Codes and names | The code key is not in it, and it is encrypted; **with** the key, every live code is readable |
| Whoever controls the server | Everything | **Not defended**: see below |

Accidents count as much: a full disk, a power cut, a wrong clock, a restored backup, an old file put back by
mistake must neither revive a refunded code nor delete what should stay.

## What was found and fixed, by kind

The first reviews left 67 findings, the second look 22 more. None is known to be open as a defect; what cannot be
fixed in code is under "What remains".

- **Protocol**: one signature could serve two purposes; messages were not bound to host and partner; captured
  requests could be used again; published, weak or degenerate keys were accepted. → A new protocol
  (`ebc-partner`), checked against common vectors by the Rust, PHP and Node versions; a test looks for keys written in
  the repository.
- **Limits**: routes and request bodies that strangers or a single partner could use to keep the service busy; limits
  that could be turned against genuine users. → Verification first; budgets per gift, network and partner; genuine
  requests are not punished for their neighbours.
- **Requests forged for the server** through a partner's or a file's address. → Declared hosts only, every resolved
  address checked, no redirect followed.
- **State**: changes that were not durable; two processes on one directory; a restore that revived cancelled gifts or
  forgot an urgent block; a wrong clock that deleted for good; a claim that outlived the code it was made with; an
  older database that erased newer books. → Flushed and locked storage, a chained event log replayed after a restore,
  deletions that wait seven days after any clock jump, no deletion of unknown books at start.
- **Moderation** (shelf): decisions that could be misused, sanctions without redress, a review that could be
  avoided. → Reversible decisions limited to the reported copy; an explicit acceptance by a person.
- **Personal data**: codes and names kept longer or in more places than needed; incomplete notice. → Codes no longer
  stored by the shelf, retention periods for every record, a complete notice, erasure without cancelling the gift.
- **Rights holders' controls**: no way to stop a title, a cover or one gift at once, or to know what happened. →
  Blocks, suspension, withdrawal, an export and an extract per publisher, an event log that also records the operator
  and every reading of a code.
- **Exports** that a spreadsheet could take for formulas. → Neutralised for comma, semicolon and tab separated reading.
- **Supply chain**: known advisories in dependencies, automatic merging of major updates, a tool downloaded without
  a check. → Updated, a human for majors, a verified build.

## What holds, as far as we could tell

Attempts that failed on the reworked code: ambiguous or repeated parameters and headers; confusing key types; second
forms of a signature; replays, also across a restart; reaching another partner's gifts, blocks, exports or cursors;
exceeding the number of claims or links with simultaneous requests; passing a book as a licence; private addresses in
IPv6 wrappings; hostile JSON, EPUB and PDF files; forged or moved complaint links; signing somebody in from another
site.

## What remains

Say these to anybody who asks; none is a surprise to us.

**By nature**
- Whoever holds the card can use it. Whoever has a DRM-free file can copy it. Nobody can promise "one device".
- Whoever controls the running server can compute every live code, ask partners for files in the core's name until they
  change their secrets, and rewrite the event log as far as nobody noted its head. The log is an audit trail, not a
  notary.
- Without a recent copy of the event log, a restored backup revives what was cancelled since. The service cannot
  notice; `deploy/INCIDENTS.md` says what to do.
- A gift created without an ISBN escapes blocks by title. A link that a partner already gave to a device lives as long
  as the partner decided.

**In the software today**
- Data are one JSON file rewritten at each change, by one process: a pilot with thousands of gifts, not a large shop. A
  crowd, or an attacker with very many networks, can slow it down. Limits live in memory and start again with the
  service.
- From core to partner the protocol always uses the shared secret; the Ed25519 option covers the other direction only.
- The disk is not encrypted by the software, and it speaks plain HTTP behind a proxy that must be configured well: a
  proxy that logs addresses of pages logs codes.
- The operator's e-mail box is the key to the shelf: no second factor. Uploads are not scanned for malware; the search
  for store marks is a heuristic. A book stays available while a notice about it is examined. `multi` mode is by invitation only and not meant for the public.
- E-readers that ignore `Referrer-Policy` may send the page's address, with the code, to the partner's download host.
- GitHub Actions are pinned by tag, not by commit, until `scripts/pin-actions.sh` has been run; repository settings
  (branch protection, private reporting, secret scanning) are the owner's to switch on.

**Around it**: no production, no monitoring, no backup in service, no outside test, no insurance, no lawyer's review of the
legal texts, seven languages not checked by native speakers.

## Reporting a vulnerability

Privately, as [SECURITY.md](../../SECURITY.md) says. Not in a public issue.
