# SAP HANA Client Helpers — Node.js, Go, Python & Rust

[![REUSE status](https://api.reuse.software/badge/github.com/SAP-samples/hana-hdbext-promisfied-example)](https://api.reuse.software/info/github.com/SAP-samples/hana-hdbext-promisfied-example)

## Description

This repository contains high-level wrappers for SAP HANA client libraries, simplifying connection management, query execution, and stored procedure invocation in Node.js, Go, Python, and Rust:

| Package | Language | Wraps | Runtime |
| --- | --- | --- | --- |
| [`hdb/`](hdb/README.md) | Node.js | `hdb` | `^20 \|\| ^22 \|\| ^24` |
| [`hdbext/`](hdbext/README.md) | Node.js | `@sap/hdbext` | `>=18.18.0` |
| [`hdbhelper/`](hdbhelper/README.md) | Go | `SAP/go-hdb` | Go 1.26+ |
| [`hdbhelper-py/`](hdbhelper-py/README.md) | Python | `hdbcli` | Python 3.12+ |
| [`hdbhelper-rs/`](hdbhelper-rs/README.md) | Rust | `hdbconnect` / `hdbconnect_async` | Rust 1.88+ (Edition 2024) |

The Node.js packages expose an ES6 class API (`dbClass`) with dual ESM/CJS entry points (`index.js` / `index.cjs`). The Go package provides an equivalent API surface using idiomatic Go patterns. The Python package wraps `hdbcli` with the same connection-from-environment and stored procedure patterns. The Rust crate wraps the pure-Rust `hdbconnect` and `hdbconnect_async` drivers with both synchronous and native Tokio asynchronous APIs.

## Motivation

With the standard `@sap/hdbext` you use nested callbacks like this:

```JavaScript
let client = req.db;
client.prepare(
 `SELECT SESSION_USER, CURRENT_SCHEMA FROM "DUMMY"`,
 (err, statement) => {
  if (err) return res.status(500).send(`ERROR: ${err.toString()}`);
  statement.exec([], (err, results) => {
   if (err) return res.status(500).send(`ERROR: ${err.toString()}`);
   return res.status(200).json({ Objects: results });
  });
 });
```

With `sap-hdbext-promisfied` the same code becomes:

```JavaScript
try {
 const dbClass = require("sap-hdbext-promisfied")
 let db = new dbClass(req.db);
 const statement = await db.preparePromisified(`SELECT SESSION_USER, CURRENT_SCHEMA FROM "DUMMY"`)
 const results = await db.statementExecPromisified(statement, [])
 return res.status(200).json({ Objects: results })
} catch (e) {
 return res.status(500).send(`ERROR: ${e.toString()}`)
}
```

## Installation

```shell
# hdbext variant
npm install sap-hdbext-promisfied

# hdb variant (no @sap/hana-client dependency)
npm install sap-hdb-promisfied
```

Both packages are published to the default npm registry (`https://registry.npmjs.org`).

> **Note:** If you previously configured a custom `@sap:registry`, remove it:
>
> ```shell
> npm config delete @sap:registry
> ```

## Usage

### Creating a connection

Pass an existing HANA client instance directly:

```JavaScript
import dbClass from 'sap-hdbext-promisfied'
const db = new dbClass(req.db)           // req.db from Express middleware
```

Or let the class create and manage the connection from environment configuration:

```JavaScript
import dbClass from 'sap-hdbext-promisfied'
const db = new dbClass(await dbClass.createConnectionFromEnv(dbClass.resolveEnv(null)))
```

For `sap-hdb-promisfied`, call `db.destroyClient()` when done to close the connection:

```JavaScript
import dbClass from 'sap-hdb-promisfied'
const db = new dbClass(await dbClass.createConnectionFromEnv(dbClass.resolveEnv(null)))
try {
    const results = await db.execSQL(`SELECT CURRENT_USER FROM DUMMY`)
    console.table(results)
} finally {
    db.destroyClient()
}
```

### Querying

```JavaScript
// Convenience: prepare + exec in one call
const results = await db.execSQL(`SELECT SESSION_USER, CURRENT_SCHEMA FROM "DUMMY"`)

// Or step by step for parameterised queries
const statement = await db.preparePromisified(`SELECT * FROM "MY_TABLE" WHERE ID = ?`)
const results = await db.statementExecPromisified(statement, [42])

// Batch execution
await db.statementExecBatchPromisified(statement, [[1], [2], [3]])
```

### Stored procedures

**`hdbext` package** — uses `hdbext.loadProcedure`:

```JavaScript
import * as hdbext from '@sap/hdbext'
const sp = await db.loadProcedurePromisified(hdbext, 'SYS', 'IS_VALID_PASSWORD')
const { outputScalar, results } = await db.callProcedurePromisified(sp, { PASSWORD: 'MyPass1234' })
```

**`hdb` package** — resolves procedure metadata via SQL, no `hdbext` dependency:

```JavaScript
const sp = await db.loadProcedurePromisified('SYS', 'IS_VALID_PASSWORD')
const { outputScalar, results } = await db.callProcedurePromisified(sp, [])
```

**Procedure output shape:**

- Single result set → `{ outputScalar, results }`
- Multiple result sets → `{ outputScalar, results0, results1, ... }`

## API Reference

### Instance methods

| Method | Description |
| --- | --- |
| `preparePromisified(query)` | Prepare a SQL statement; returns a statement object |
| `statementExecPromisified(statement, params)` | Execute a prepared statement |
| `statementExecBatchPromisified(statement, params)` | Execute a prepared statement in batch |
| `loadProcedurePromisified(...)` | Load a stored procedure (signature differs by package — see above) |
| `callProcedurePromisified(storedProc, inputParams)` | Call a loaded stored procedure |
| `execSQL(sql)` | Prepare + execute a statement and return the result set |
| `destroyClient()` | *(hdb only)* Close the underlying connection |
| `validateClient()` | *(hdb only)* Returns `true` if the connection is open and healthy |

### Static helpers

| Method | Description |
| --- | --- |
| `createConnectionFromEnv(envFile)` | Load connection config from env files and open a connection |
| `createConnection(options)` | Open a connection with explicit options |
| `resolveEnv(options)` | Resolve path to `default-env.json`; pass `{ admin: true }` for `default-env-admin.json` |
| `schemaCalc(options, db)` | Resolve schema: `**CURRENT_SCHEMA**` → live value, `*` → `%` |
| `objectName(name)` | Expand `*` / `null` / `undefined` → `%`; otherwise append `%` |
| `fetchSPMetadata(db, procInfo)` | *(hdb only)* Fetch stored procedure parameter metadata from `SYS.PROCEDURE_PARAMETERS` |

## Environment Configuration

Connection credentials are never stored in code. Create a `default-env.json` file in the working directory (git-ignored):

```json
{
  "VCAP_SERVICES": {
    "hana": [{
      "name": "my-hana-service",
      "tags": ["hana"],
      "credentials": {
        "host": "...",
        "port": 443,
        "user": "...",
        "password": "...",
        "encrypt": true
      }
    }]
  }
}
```

- Use `default-env-admin.json` for admin-level connections (pass `{ admin: true }` to `resolveEnv`).
- Set `TARGET_CONTAINER` environment variable to select a specific service binding by name rather than by tag.
- The `hdb` package automatically enables TLS (`useTLS: true`) when `encrypt: true` is present in the credentials.

## CI / CD

### Continuous Integration

Every push to `main` and every pull request runs five parallel jobs via GitHub Actions ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)):

| Job | What it checks | Matrix |
| --- | --- | --- |
| **test-hdb** | `npm install` → `npm test` → `npm run types` | Node.js 20, 22, 24, 26 |
| **test-hdbext** | `npm install` → `npm test` → `npm run types` | Node.js 20, 22, 24, 26 |
| **test-hdbhelper** | `go build` → `go vet` → `go test -v` | Go 1.26 |
| **test-hdbhelper-py** | `pip install` → `pytest -v` | Python 3.12, 3.13 |
| **test-hdbhelper-rs** | `cargo fmt --check` → `cargo clippy` → `cargo test --all-features` → `cargo check --no-default-features --features sync` & `--features async` | Rust stable |

All test suites include integration tests that require a live SAP HANA instance. When HANA is unreachable (as in CI), these tests **auto-skip** — the suite still passes. Unit tests always run.

### Releasing the Go module

Go modules are distributed directly from the Git repository — there is no registry to publish to. The Go module proxy (`proxy.golang.org`) caches modules automatically when users run `go get`.

To release a new version of `hdbhelper`:

1. Go to **Actions → Release Go Module → Run workflow**
2. Enter a semver version (e.g. `0.1.0`)
3. The workflow validates, builds, tests, then creates a `hdbhelper/v0.1.0` tag and pushes it

The subdirectory prefix on the tag (`hdbhelper/v...`) is required by Go for modules that live in a subdirectory of a repository. After the tag is pushed, anyone can install the module:

```shell
go get github.com/SAP-samples/hana-hdbext-promisfied-example/hdbhelper@v0.1.0
```

### Releasing the Python package

The Python package (`sap-hdbhelper-py`) is published to [PyPI](https://pypi.org/) using GitHub Actions with trusted publishers (OIDC — no stored API tokens).

To release a new version of `hdbhelper-py`:

1. Go to **Actions → Release Python Package → Run workflow**
2. Enter a semver version (e.g. `0.1.0`)
3. The workflow validates, tests, bumps `pyproject.toml`, builds sdist + wheel, commits, creates a `hdbhelper-py/v0.1.0` tag, and publishes to PyPI

After publishing, anyone can install the package:

```shell
pip install sap-hdbhelper-py
```

> **First-time setup:** Before the first release, configure a [pending trusted publisher](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/) on PyPI for project `sap-hdbhelper-py`, owner `SAP-samples`, repo `hana-hdbext-promisfied-example`, workflow `release-python.yml`, environment `pypi`. Also create a GitHub Environment named `pypi` in repo Settings → Environments.

### Releasing the Rust crate

The Rust crate (`sap-hdbhelper-rs`) is published to [crates.io](https://crates.io/) using GitHub Actions with OIDC Trusted Publishing (`rust-lang/crates-io-auth-action@v1` — no stored API tokens).

To release a new version of `hdbhelper-rs`:

1. Go to **Actions → Release Rust Crate → Run workflow**
2. Enter a semver version (e.g. `0.1.0`)
3. The workflow runs `cargo fmt --check`, `cargo clippy`, `cargo test --all-features`, bumps `Cargo.toml` + `Cargo.lock`, publishes to crates.io, pushes a `hdbhelper-rs/v0.1.0` tag, and opens a version-bump PR to `main`

After publishing, anyone can add the crate:

```shell
cargo add sap-hdbhelper-rs
```

> **First-time setup:** Before the first release, configure a [Trusted Publisher](https://crates.io/docs/trusted-publishing) on crates.io for crate `sap-hdbhelper-rs`, owner `SAP-samples`, repo `hana-hdbext-promisfied-example`, workflow `release-rust.yml`, environment `crates-io`. Also create a GitHub Environment named `crates-io` in repo Settings → Environments.

### Releasing the Node.js packages

The Node.js packages (`sap-hdb-promisfied`, `sap-hdbext-promisfied`) are published to npm using GitHub Actions with [provenance](https://docs.npmjs.com/generating-provenance-statements) attestation.

To release:

1. Go to **Actions → Release Node.js Package → Run workflow**
2. Select a package (`hdb`, `hdbext`, or `both`)
3. Enter a semver version (e.g. `2.202604.1`)
4. The workflow tests, generates type declarations, bumps `package.json` + `npm-shrinkwrap.json`, publishes with provenance, commits, creates `hdb/vX.Y.Z` and/or `hdbext/vX.Y.Z` tags, and pushes

> **Setup:** Add an npm [automation access token](https://docs.npmjs.com/creating-and-viewing-access-tokens) as the `NPM_TOKEN` secret in repo Settings → Secrets and variables → Actions.

## Known Issues

None

## How to obtain support

This project is provided "as-is": there is no guarantee that raised issues will be answered or addressed in future releases.

## License

Copyright (c) 2026 SAP SE or an SAP affiliate company. All rights reserved. This project is licensed under the Apache Software License, version 2.0 except as noted otherwise in the [LICENSE](LICENSES/Apache-2.0.txt) file.
