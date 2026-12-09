# Changelog

All notable dependency updates to this project are documented in this file.

## 2026-12-09

### Security

Updated `overrides` in `hdb/` and `hdbext/` for `mocha@12.0.3` dev-only transitives:
- `glob` overridden to `^15.0.2` (resolved to 15.0.2; addresses [GHSA-qxr8-q827-836c](https://github.com/advisories/GHSA-qxr8-q827-836c) and [GHSA-c6wh-w8c3-cv3g](https://github.com/advisories/GHSA-c6wh-w8c3-cv3g))
- `minimatch` overridden to `^11.0.11` (resolved to 11.0.11; addresses [GHSA-g3hv-75wg-m249](https://github.com/advisories/GHSA-g3hv-75wg-m249) and [GHSA-c859-jr93-m5j4](https://github.com/advisories/GHSA-c859-jr93-m5j4))
- Removed obsolete `serialize-javascript` and `diff` overrides (now satisfied directly by `mocha@12.0.3`: `serialize-javascript@^7.1.1`, `diff@^9.0.0`)

Post-fix `npm audit` reports `found 0 vulnerabilities` in both packages.

### Dependencies Updated

#### hdb/
- `@sap/xsenv` ^6.2.0 (6.2.1) -> ^6.2.2 (6.2.2)
- `dotenv` ^17.4.2 (17.4.2) -> ^18.0.10 (18.0.10)
- `hdb` 2.27.1 -> 2.30.1
- `@types/node` ^25.6.0 (25.9.5) -> ^26.6.11 (26.6.11)
- `mocha` 11.7.5 -> 12.0.3
- `typescript` ~6.0.0 (6.0.3) -> ~6.0.3 (6.0.3)

#### hdbext/
- `@sap/hdbext` ^8.1.13 (8.1.14) -> ^8.1.16 (8.1.16)
- `@sap/xsenv` ^6.2.0 (6.2.1) -> ^6.2.2 (6.2.2)
- `dotenv` ^17.4.2 (17.4.2) -> ^18.0.10 (18.0.10)
- `@types/node` ^25.6.0 (25.9.5) -> ^26.6.11 (26.6.11)
- `mocha` 11.7.5 -> 12.0.3
- `typescript` ~6.0.0 (6.0.3) -> ~6.0.3 (6.0.3)

#### hdbhelper/
- `go` 1.25.0 -> 1.26.0
- `github.com/SAP/go-hdb` v1.16.12 -> v1.23.2
- `golang.org/x/text` (indirect) v0.40.0 -> v0.44.0

#### hdbhelper-py/
- `setuptools` >=68.0 -> >=80.0
- `hdbcli` unpinned (2.28.20) -> >=2.30.0 (2.30.32)
- `pytest` >=8.0 -> >=9.0 (9.0.3)
- `pytest-asyncio` >=0.24 -> >=1.0 (1.3.0)

### Test Results
- hdb: passed (20 passing, 11s)
- hdbext: passed (20 passing, 12s)
- hdbhelper: build + vet passed locally; `go test` runs in Linux CI (Go 1.26)
- hdbhelper-py: passed (23 passed, 11 skipped in 4.40s)

## 2026-07-13

### Dependencies Updated

#### hdb/
- `@types/node` 25.9.4 -> 25.9.5

#### hdbext/
- `@sap/hdbext` 8.1.13 -> 8.1.14
- `@types/node` 25.9.4 -> 25.9.5

#### hdbhelper/
- `golang.org/x/text` (indirect) 0.38.0 -> 0.40.0

### Test Results
- hdb: passed (20 passing, 24s)
- hdbext: passed (20 passing, 18s)
- hdbhelper: passed (`go vet` clean, `go test` ok, 8s) — initial run hit a transient Windows "Access is denied" on the freshly-built test binary (AV/SmartScreen); a retry passed cleanly.
- hdbhelper-py: skipped (no active virtual environment — `$VIRTUAL_ENV` unset)

### Notes
- No open Dependabot alerts; `npm audit` reports 0 vulnerabilities in both Node packages.
- `@sap/hdbext@8.1.14` and `@sap/xsenv@6.2.1` emit EBADENGINE warnings under Node 26 (declared engines cap at Node 24). Harmless at runtime, but relevant on the `feat/node-26-support` branch.

## 2026-06-26

### Security

Resolved 3 `npm audit` findings in `hdb/` and `hdbext/`. All were dev-only transitives pulled in by `mocha` — production consumers of `sap-hdb-promisfied` and `sap-hdbext-promisfied` were never exposed. Fixed by pinning via the `overrides` field in each `package.json`.

- **high** — `serialize-javascript` <=7.0.4 RCE via `RegExp.flags` ([GHSA-5c6j-r48x-rmvq](https://github.com/advisories/GHSA-5c6j-r48x-rmvq)) — overridden to `^7.0.5` (resolved to 7.0.6)
- **low** — `diff` 6.0.0-8.0.2 DoS in `parsePatch`/`applyPatch` ([GHSA-73rr-hh4g-fpgx](https://github.com/advisories/GHSA-73rr-hh4g-fpgx)) — overridden to `^8.0.3` (resolved to 8.0.4)
- **moderate** — `mocha` (flagged solely because of the two transitives above) — cleared by the overrides

Post-fix `npm audit` reports `found 0 vulnerabilities` in both packages.

### Dependencies Updated

#### hdb/
- `@types/node` 25.9.3 -> 25.9.4

#### hdbext/
- `@types/node` 25.9.3 -> 25.9.4

### Test Results
- hdb: passed (20 passing, 8s)
- hdbext: passed (20 passing, 11s)
- hdbhelper: no version change; build + vet passed; `go test` blocked locally by Windows ("Access is denied" on test binary — AV/SmartScreen, not a code regression). CI runs cleanly on Linux.
- hdbhelper-py: skipped (no active virtual environment)

## 2026-06-12

### Dependencies Updated

#### hdb/
- `@sap/xsenv` 6.2.0 -> 6.2.1
- `@types/node` 25.6.0 -> 25.9.3

#### hdbext/
- `@sap/xsenv` 6.2.0 -> 6.2.1
- `@types/node` 25.6.0 -> 25.9.3

#### hdbhelper/
- `github.com/SAP/go-hdb` v1.16.6 -> v1.16.12
- `golang.org/x/text` (indirect) v0.36.0 -> v0.38.0

### Test Results
- hdb: passed (20 passing, 7s)
- hdbext: passed (20 passing, 11s)
- hdbhelper: build + vet passed; `go test` blocked locally by Windows ("Access is denied" on test binary — AV/SmartScreen, not a code regression). CI runs cleanly on Linux.
- hdbhelper-py: skipped (no active virtual environment)
