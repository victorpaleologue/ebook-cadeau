# Security policy

eBook Cadeau handles codes that open books people paid for, and first names and messages of
people who gave them. If you found a way around its protections, please tell us **before** you
tell anybody else.

## Reporting a vulnerability

**Privately**, by one of:

- GitHub: *Security → Report a vulnerability* in this repository, once the owner has switched it
  on;
- e-mail: **[TO COMPLETE — a monitored address of the operator, e.g. security@…]**.

Not in an issue, a pull request or a discussion: they are public. French or English.

Say what you found, on which version (commit), how to see it, and what somebody could do with it.
A few lines are enough. Do not include other people's codes, names or files; use the
development mode, which needs no real data.

What to expect — from one person, not a team:

| | |
|---|---|
| Acknowledgement | within 3 working days |
| First assessment | within 10 working days |
| Fix of a serious flaw | as soon as possible; the date is told to you, and to partners who are affected |
| Publication | together with the fix, naming you if you wish |

No reward is paid. Nobody will take legal action over research done in good faith within the scope
below, on your own installation.

## Scope

In scope: everything built from this repository — `ebc-server`, `ebc-shelf`, `ebc-partner` and its
PHP and Node samples, `ebc-epub`, the web app, the deployment kit in `deploy/`, the workflows in
`.github/`.

Out of scope: denial of service by sheer volume; findings that need the server's own account or a
partner's secret, unless they get further than `docs/security/README.md` says; missing "best
practice" headers without a consequence; the fictional stores, printer and e-readers in `demo/`.

**Do not test on somebody's running service**, on codes that are not yours, or on the stores and
devices this project talks to.

## Supported versions

The newest commit of the default branch. There is no release yet, and no service in production.

## What is known

[`docs/security/README.md`](docs/security/README.md) says what was reviewed, by whom, and which
limits remain.
