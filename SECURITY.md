# Security policy

## Reporting a vulnerability

Report it privately through GitHub:
<https://github.com/Sentrix-Group/srsendd/security/advisories/new>

Do not open a public issue or pull request for a suspected vulnerability.

What to include: the srsendd version (`srsendd --version`) and operating system,
the steps to reproduce, and what you saw. Never send a real ticket or a file you
care about; a test file and a throwaway ticket are enough.

## What to expect

You get an answer through the same advisory. The advisory stays private until a
fix exists. You are named in the fix unless you ask not to be.

## Scope

In scope: the `srsendd` program, the protocol in
[docs/protocol.md](docs/protocol.md), the relays' configuration in this
repository and the website in `web/`.

Out of scope: weaknesses in an operating system, in a browser or in a
dependency that srsendd does not make worse (report those to their own
projects), and anything that needs a person to give an attacker their ticket.
A ticket is a bearer secret; the [threat model](docs/threat-model.md) says what
holding one allows.

## Supported versions

The latest release gets fixes. Older releases do not: update to the latest one.

The intended protections are described in
[docs/threat-model.md](docs/threat-model.md). The same file says which test covers each one and where the protection ends.
