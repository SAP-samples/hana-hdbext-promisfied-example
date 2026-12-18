# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Repository Structure

This is a monorepo with **no root `package.json`**. It contains five independent packages:

- `hdb/` — Node.js promise wrapper around the `hdb` npm module (`sap-hdb-promisfied`, Node `^20 || ^22 || ^24`)
- `hdbext/` — Node.js promise wrapper around `@sap/hdbext` (`sap-hdbext-promisfied`, Node `>=18.18.0`)
- `hdbhelper/` — Go helper package wrapping `SAP/go-hdb` (Go 1.26+)
- `hdbhelper-py/` — Python helper wrapping `hdbcli` (`sap-hdbhelper-py`, Python >=3.12)
- `hdbhelper-rs/` — Rust helper crate wrapping `hdbconnect` / `hdbconnect_async` (`sap-hdbhelper-rs`, Rust 1.88+, Edition 2024)
- `scripts/` — Automation scripts (dependency updates)

Node.js `npm` commands must be run from inside `hdb/` or `hdbext/`. Go commands must be run from inside `hdbhelper/`. Python commands must be run from inside `hdbhelper-py/`. Rust `cargo` commands must be run from inside `hdbhelper-rs/`.

## Commands

### Node.js (run from inside `hdb/` or `hdbext/`)

```sh
npm test              # Mocha integration tests in tests/*.Test.js (parallel, 5s timeout)
npm run types         # Regenerate TypeScript declarations into @types/
npm start             # Run the manual example script (test.js / test.cjs)
npm run prodinstall   # Install only production dependencies (for packaging)
```

There is no lint script. There is no root-level `npm test` or `npm run types`.

### Go (run from inside `hdbhelper/`)

```sh
go test -v ./...      # Run all tests (integration tests auto-skip without HANA)
go build ./...        # Build
go vet ./...          # Static analysis
```

### Python (run from inside `hdbhelper-py/`)

```sh
pip install -e ".[dev]"  # Install with dev dependencies
pytest -v                 # Run tests (integration tests auto-skip without HANA)
```

### Rust (run from inside `hdbhelper-rs/`)

```sh
cargo test --all-features                                 # Run unit & auto-skipping integration tests (sync + async)
cargo check --no-default-features --features sync         # Verify sync-only build without async/Tokio
cargo check --no-default-features --features async        # Verify async-only build without sync hdbconnect
cargo clippy --all-targets --all-features -- -D warnings  # Lint
cargo fmt --all -- --check                                # Format check
```

### Dependency Updates

Run `/update-deps` in Claude Code to update all dependencies across all packages. This invokes `scripts/update-deps.sh` which:

1. Snapshots current versions
2. Runs `npm update` / `go get -u` / `pip install --upgrade`
3. Regenerates TypeScript declarations
4. Runs tests
5. Outputs a JSON report

The skill then updates `CHANGELOG.md` and commits with your approval.

Alternatively, run the script directly: `bash scripts/update-deps.sh`

## Architecture

Each package exposes a single default-export ES6 class (`dbClass`) with promise wrappers around callback-based HANA client methods.

### Entry Points (must remain behaviorally identical)

- `index.js` — ESM (native `import`), `"type": "module"` in package.json
- `index.cjs` — CJS (`require`)

The `exports` field in each package.json maps `import` to `index.js` and `require` to `index.cjs`. Do not introduce breaking export-map changes without updating both README and type outputs.

### Type Declarations

- Live in `@types/` — generated via `npm run types` (TypeScript `tsc --declaration --allowJs --emitDeclarationOnly`)
- Generated from JSDoc annotations in the JS source, not from TS source files
- `hdbext/` has a `shims.d.ts` declaring ambient modules for `debug`, `@sap/xsenv`, `@sap/hdbext`
- Output includes both `.d.ts` (ESM) and `.d.cts` (CJS) declarations
- After any runtime API change, regenerate with `npm run types` and verify the output

### Key API Differences Between Packages

Both packages share the same base API surface but differ in these areas:

| Feature | `hdb/` | `hdbext/` |
| --- | --- | --- |
| `loadProcedurePromisified` | `(schema, procedure)` — resolves metadata via SQL against `SYS.PROCEDURE_PARAMETERS` | `(hdbext, schema, procedure)` — delegates to `hdbext.loadProcedure` |
| `callProcedurePromisified` | Calls `storedProc.exec(inputParams, cb)` (prepared statement) | Calls `storedProc(inputParams, cb)` (proxy function from hdbext) |
| `destroyClient()` | Yes — closes underlying hdb connection | No |
| `validateClient()` | Yes — checks `readyState === 'connected'` | No |
| `fetchSPMetadata(db, procInfo)` | Static helper for procedure parameter lookup | No (handled by hdbext internally) |
| Connection setup | `hdb.createClient()` + TLS when `encrypt: true` | `hdbext.createConnection()` + `pooling: true` |
| `setSchema()` | Static helper called during connection | Not needed (hdbext handles it) |

### Tests

Test files: `hdb/tests/hdb.Test.js` and `hdbext/tests/hdbext.Test.js`.

Each test file exercises **both ESM and CJS** variants via a `moduleVariants` loop — the test imports `index.js` and `require`s `index.cjs`, running identical assertions against each. This pattern ensures the two entry points stay aligned.

Tests are organized in three groups:

1. **Static helper methods** — `resolveEnv`, `objectName`, `schemaCalc` — always run (no HANA needed)
2. **Procedure output mapping** — tests `callProcedurePromisified` with fake clients — always run
3. **Integration** — queries HANA; the `before` hook probes connectivity and calls `this.skip()` if unreachable

When HANA is unavailable, groups 1 and 2 still pass. Report this limitation clearly in results.

### Go Package (`hdbhelper/`)

Single Go module wrapping `SAP/go-hdb` with:

- **`env.go`** — `VCAP_SERVICES` parser, `OpenFromEnv`, `OpenFromEnvFile`, `Open`, `ResolveEnvPath`, functional options (`WithTargetContainer`, `WithSchema`)
- **`hdbhelper.go`** — `DB` struct (wraps `*sql.DB`), `ExecSQL`, `SchemaCalc`, `ObjectName`
- **`procedure.go`** — `LoadProcedure`, `Call` (returns `map[string]any`), `CallTyped[T]` (generic struct scanning via `db` tags)

Tests in `hdbhelper_test.go` follow the same auto-skip pattern: `mustConnect(t)` calls `t.Skipf()` when HANA is unreachable. Unit tests for `ObjectName`, `ResolveEnvPath`, `resolveService`, `parsePort`, `parseBool` always run.

### Python Package (`hdbhelper-py/`)

Flat single-module layout wrapping `hdbcli` (SAP's official Python DB-API 2.0 driver) with:

- **`hdbhelper.py`** — `ConnectionConfig`, `ProcParam`, `ProcedureResult` dataclasses, `DB` class (`exec_sql`, `ping`, `set_schema`, `current_schema`, `schema_calc`, `load_procedure`), `Procedure` class (`call` via `cursor.callproc()`), factory functions (`open`, `open_from_env`, `open_from_env_file`), pure helpers (`resolve_env_path`, `object_name`), VCAP_SERVICES resolution
- **`async_hdbhelper.py`** — `AsyncDB` and `AsyncProcedure` wrapping sync via `asyncio.to_thread()` with `threading.Lock` for connection serialization, async factory functions (`async_open`, `async_open_from_env`, `async_open_from_env_file`)

Tests in `tests/test_hdbhelper.py` use pytest + pytest-asyncio. Unit tests always run; integration tests auto-skip via fixtures that catch connection failures and call `pytest.skip()`.

### Rust Crate (`hdbhelper-rs/`)

Pure-Rust crate (`sap-hdbhelper-rs`, lib name `hdbhelper`) wrapping `hdbconnect` (sync) and `hdbconnect_async` (native Tokio async behind default `async` feature) with:

- **`src/error.rs`** — `HdbHelperError` (`thiserror`) and `Result<T>`
- **`src/env.rs`** — `ConnectionConfig`, `EnvOptions`, `VCAP_SERVICES` / `default-env.json` parser, `resolve_env_path`, `object_name`, automatic `rustls` `ring` provider initialization
- **`src/value.rs`** — `RowMap` (`HashMap<String, serde_json::Value>`) and `HdbValue` → `serde_json::Value` conversion (sync + async LOBs)
- **`src/db.rs`** — `Db` (`exec_sql`, `exec_sql_params`, `exec_sql_typed`, `exec_sql_params_typed`, `ping`, `set_schema`, `current_schema`, `schema_calc`, `load_procedure`) and sync factory functions (`open`, `open_from_env*`, `open_from_env_file*`)
- **`src/procedure.rs`** — `ProcParam` (10-column `SYS.PROCEDURE_PARAMETERS` + `SYS.SYNONYMS` metadata), `Procedure`, `ProcedureResult`, `TypedProcedureResult<T>` (`call`, `call_typed`)
- **`src/async_db.rs`** — `#[cfg(feature = "async")]` `AsyncDb` and `AsyncProcedure` mirroring `Db` / `Procedure` natively over `hdbconnect_async`

Tests in `src/*.rs` (unit) and `tests/integration_test.rs` follow the same auto-skip pattern: integration tests attempt `open_from_env()` / `async_open_from_env()` and return cleanly with a skip notice when HANA is unreachable.

## Code Style

- Source files use `// @ts-check` with JSDoc type annotations — no TypeScript source files.
- Maintain API parity between `hdb/` and `hdbext/` packages unless a dependency-specific difference is required (see table above).
- Maintain parity between `index.js` (ESM) and `index.cjs` (CJS) within each package.
- Preserve existing naming patterns: `*Promisified` suffix for promise wrappers, `createConnectionFromEnv`, `createConnection`, `resolveEnv`, `schemaCalc`, `objectName` for static helpers.
- Tests use Mocha + Node `assert` (`describe`/`it`, `assert.equal`, `assert.deepEqual`, `assert.rejects`).
- Debug logging uses the `debug` package with namespace `hdb-promisified` (hdb) or `hdbext-promisified` (hdbext).
- Keep public method signatures stable unless explicitly requested.
- The repo also has `.github/copilot-instructions.md`, `.github/prompts/`, and `.github/agents/` for GitHub Copilot. Keep these aligned with `.claude/` equivalents when updating AI-facing guidance.

## Environment

- `default-env.json` and `default-env-admin.json` are git-ignored; they hold HANA connection credentials.
- Set `TARGET_CONTAINER` env var to select a specific service binding by name instead of tag.
- The `hdbext` package enables connection pooling (`pooling: true`) automatically. The `hdb` package enables TLS (`useTLS: true`) when `encrypt: true` is present.

### default-env.json Structure

```json
{
  "VCAP_SERVICES": {
    "hana": [{
      "name": "hana-service",
      "tags": ["hana"],
      "credentials": {
        "host": "...", "port": 443,
        "user": "...", "password": "...",
        "schema": "...", "encrypt": true
      }
    }]
  }
}
```

## CI/CD

GitHub Actions workflows live in `.github/workflows/`:

- **`ci.yml`** — Runs on push/PR to `main`. Tests `hdb/` and `hdbext/` on Node 20/22/24/26 matrix (`npm install --include=dev`, `npm test`, `npm run types`). Tests `hdbhelper/` with Go 1.26 (`go build`, `go vet`, `go test`). Tests `hdbhelper-py/` on Python 3.12+3.13 matrix (`pip install -e ".[dev]"`, `pytest -v`). Tests `hdbhelper-rs/` on Rust stable (`cargo fmt --check`, `cargo clippy`, `cargo test --all-features`, `cargo check --no-default-features --features sync`, `cargo check --no-default-features --features async`). HANA integration tests auto-skip in CI.
- **`release-go.yml`** — Manual dispatch. Takes a semver version input, validates, builds/vets/tests hdbhelper, then creates tag `hdbhelper/vX.Y.Z` and pings the Go module proxy. The subdirectory-prefixed tag format is required for Go sub-modules.
- **`release-node.yml`** — Manual dispatch. Takes a package selector (`hdb`, `hdbext`, or `both`) and semver version input. Tests, generates types, bumps `package.json` + `npm-shrinkwrap.json`, publishes to npm with provenance, commits, and creates `hdb/vX.Y.Z` / `hdbext/vX.Y.Z` tags. Requires `NPM_TOKEN` secret.
- **`release-python.yml`** — Manual dispatch. Takes a semver version input, validates, tests, bumps `pyproject.toml` version, builds sdist+wheel, commits, creates tag `hdbhelper-py/vX.Y.Z`, and publishes to PyPI via OIDC trusted publishers. Requires a `pypi` GitHub Environment.
- **`release-rust.yml`** — Manual dispatch. Takes a semver version input, validates, runs fmt/clippy/tests, bumps `Cargo.toml` + `Cargo.lock`, publishes to crates.io via OIDC Trusted Publishing (`rust-lang/crates-io-auth-action@v1`), commits on a release branch, pushes tag `hdbhelper-rs/vX.Y.Z`, and opens a version-bump PR. Requires a `crates-io` GitHub Environment.

## Gotchas

- **`npm-shrinkwrap.json`** — Both packages ship shrinkwrap files, pinning exact dependency versions. Run `npm install` (not `npm ci`) in each package directory. If you update a dependency, the shrinkwrap updates automatically.
- **`@types/` includes test declarations** — `npm run types` generates `@types/tests/*.d.ts` and `@types/test.d.ts` as a side effect of `tsconfig.json` having `rootDir: "."`. These are harmless noise — don't delete them manually; they'll regenerate.
- **No TypeScript compiler installed globally** — `tsc` is resolved via the `typescript` package in `devDependencies`. If `npm run types` fails with "tsc not found", run `npm install` first.
