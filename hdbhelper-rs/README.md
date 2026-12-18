# SAP HANA Helper for Rust (hdbhelper-rs)

[![REUSE status](https://api.reuse.software/badge/github.com/SAP-samples/hana-hdbext-promisfied-example)](https://api.reuse.software/info/github.com/SAP-samples/hana-hdbext-promisfied-example)

## Description

A native pure-Rust helper crate (`sap-hdbhelper-rs`, library name `hdbhelper`) wrapping [`hdbconnect`](https://crates.io/crates/hdbconnect) (synchronous) and [`hdbconnect_async`](https://crates.io/crates/hdbconnect_async) (native Tokio asynchronous). It provides the same high-level SAP HANA convenience surface as the Node.js (`hdb`, `hdbext`), Go (`hdbhelper`), and Python (`hdbhelper-py`) packages in this repository:

- Automatic `VCAP_SERVICES` / `default-env.json` credential discovery and TLS setup (including `rustls` crypto provider initialization)
- Dynamic (`Vec<RowMap>`) and strongly-typed (`serde`) SQL execution
- Two-phase stored procedure metadata loading (`SYS.PROCEDURE_PARAMETERS` + `SYS.SYNONYMS`) and invocation
- Both synchronous (`Db`) and native Tokio asynchronous (`AsyncDb`, default `async` feature) clients with zero C/FFI dependencies

With raw `hdbconnect`, connecting from `VCAP_SERVICES` / `default-env.json`, configuring TLS, activating the default schema, and collecting procedure outputs requires substantial boilerplate. With `sap-hdbhelper-rs`, the same code becomes:

```rust
use hdbhelper::open_from_env;

fn main() -> hdbhelper::Result<()> {
    let db = open_from_env()?;

    // Simple query
    let rows = db.exec_sql(r#"SELECT SESSION_USER, CURRENT_SCHEMA FROM DUMMY"#)?;
    println!("{rows:?}");

    // Stored procedure — automatic parameter metadata & result mapping
    let proc = db.load_procedure("MY_SCHEMA", "MY_PROC")?;
    let result = proc.call(&("input_value", 42))?;
    println!("{:?}", result.output_scalar);
    println!("{:?}", result.result_sets);
    Ok(())
}
```

## Installation

Add `sap-hdbhelper-rs` to your `Cargo.toml` (enables both `sync` and `async` features by default):

```toml
[dependencies]
sap-hdbhelper-rs = "1.0"
```

To use the asynchronous client only without pulling in the synchronous `hdbconnect` driver:

```toml
[dependencies]
sap-hdbhelper-rs = { version = "1.0", default-features = false, features = ["async"] }
```

To use the synchronous client only without pulling in `hdbconnect_async` or Tokio:

```toml
[dependencies]
sap-hdbhelper-rs = { version = "1.0", default-features = false, features = ["sync"] }
```

## Usage

### Creating a connection

Load credentials from the `VCAP_SERVICES` environment variable or `default-env.json` in the current working directory:

```rust
let db = hdbhelper::open_from_env()?;
```

From a specific env file:

```rust
let db = hdbhelper::open_from_env_file("/path/to/default-env.json")?;
```

Override the target service binding or default schema via `EnvOptions`:

```rust
use hdbhelper::{EnvOptions, open_from_env_with_options};

let opts = EnvOptions::new()
    .with_target_container("my-hdi-container")
    .with_schema("CUSTOM_SCHEMA");
let db = open_from_env_with_options(&opts)?;
```

With explicit configuration:

```rust
use hdbhelper::{ConnectionConfig, open};

let db = open(&ConnectionConfig {
    host: "my-hana.hanacloud.ondemand.com".into(),
    port: 443,
    user: "DBADMIN".into(),
    password: "secret".into(),
    schema: "MY_SCHEMA".into(),
    encrypt: true,
    ..Default::default()
})?;
```

### Querying

```rust
use serde::Deserialize;

// Dynamic rows as Vec<HashMap<String, serde_json::Value>>
let rows = db.exec_sql(r#"SELECT SESSION_USER, CURRENT_SCHEMA FROM DUMMY"#)?;

// Parameterized query
let rows = db.exec_sql_params("SELECT * FROM MY_TABLE WHERE ID = ?", &(42,))?;

// Typed query via serde
#[derive(Debug, Deserialize)]
struct DummyRow {
    #[serde(rename = "CURRENT_SCHEMA")]
    current_schema: String,
}
let typed: Vec<DummyRow> = db.exec_sql_typed("SELECT CURRENT_SCHEMA FROM DUMMY")?;

// Schema helpers
let schema = db.current_schema()?;
let resolved = db.schema_calc("**CURRENT_SCHEMA**")?;
let wildcard = db.schema_calc("*")?; // "%"
```

### Stored procedures

```rust
use serde::Deserialize;

let proc = db.load_procedure("MY_SCHEMA", "MY_PROC")?;

// Inspect loaded parameter metadata
for p in proc.params() {
    println!("{} ({}) : {}", p.name, p.parameter_type, p.data_type);
}

// Dynamic output (pass &() when there are no IN/INOUT parameters)
let result = proc.call(&("input_value_1", 42))?;
println!("{:?}", result.output_scalar); // HashMap<String, serde_json::Value>
println!("{:?}", result.result_sets);   // Vec<Vec<RowMap>>

// Strongly-typed table result sets
#[derive(Debug, Deserialize)]
struct Employee {
    #[serde(rename = "ID")]
    id: i32,
    #[serde(rename = "NAME")]
    name: String,
}
let typed = proc.call_typed::<_, Employee>(&("input_value_1",))?;
for emp in &typed.result_sets[0] {
    println!("{}: {}", emp.id, emp.name);
}
```

### Async usage (native Tokio via `hdbconnect_async`)

Enabled by default via the `async` Cargo feature:

```rust
use hdbhelper::async_open_from_env;

#[tokio::main]
async fn main() -> hdbhelper::Result<()> {
    let db = async_open_from_env().await?;

    let rows = db.exec_sql("SELECT SESSION_USER FROM DUMMY").await?;
    println!("{rows:?}");

    let proc = db.load_procedure("MY_SCHEMA", "MY_PROC").await?;
    let result = proc.call(&("input_value",)).await?;
    println!("{:?}", result.output_scalar);
    Ok(())
}
```

### Pure helpers

```rust
use hdbhelper::{object_name, resolve_env_path};

let env_path = resolve_env_path(false);       // <cwd>/default-env.json
let admin_path = resolve_env_path(true);      // <cwd>/default-env-admin.json

assert_eq!(object_name(Some("MY_TABLE")), "MY_TABLE%");
assert_eq!(object_name(Some("*")), "%");
assert_eq!(object_name(None), "%");
```

## API Reference

### Connection functions

| Function | Description |
| --- | --- |
| `open(cfg)` | Open sync connection with explicit `ConnectionConfig` |
| `open_from_env()` / `open_from_env_with_options(opts)` | Open sync connection from `VCAP_SERVICES` or `default-env.json` |
| `open_from_env_file(path)` / `open_from_env_file_with_options(path, opts)` | Open sync connection from a specific JSON env file |
| `async_open(cfg)` | Open async connection with explicit `ConnectionConfig` |
| `async_open_from_env()` / `async_open_from_env_with_options(opts)` | Open async connection from `VCAP_SERVICES` or `default-env.json` |
| `async_open_from_env_file(path)` / `async_open_from_env_file_with_options(path, opts)` | Open async connection from a specific JSON env file |
| `load_config_from_env(opts)` / `load_config_from_env_file(path, opts)` | Parse `ConnectionConfig` without connecting |
| `resolve_env_path(admin)` | Path to `default-env.json` or `default-env-admin.json` |
| `object_name(name)` | Expand `None` / `""` / `"*"` → `"%"`; otherwise append `"%"` |

### `Db` / `AsyncDb` methods

| Method | Description |
| --- | --- |
| `exec_sql(query)` | Execute SQL and return `Vec<RowMap>` |
| `exec_sql_params(query, params)` | Execute parameterized SQL and return `Vec<RowMap>` |
| `exec_sql_typed::<T>(query)` | Execute SQL and deserialize rows into `Vec<T>` |
| `exec_sql_params_typed::<P, T>(query, params)` | Execute parameterized SQL and deserialize rows into `Vec<T>` |
| `ping()` | Verify the connection is alive (`bool`) |
| `set_schema(schema)` | Execute `SET SCHEMA` on the active connection |
| `current_schema()` | Query `CURRENT_SCHEMA` from `DUMMY` |
| `schema_calc(schema)` | Resolve `**CURRENT_SCHEMA**` / `*` wildcards |
| `load_procedure(schema, name)` | Load stored procedure metadata (`Procedure` / `AsyncProcedure`) |
| `connection()` / `into_connection()` | Access the underlying `hdbconnect` / `hdbconnect_async` `Connection` |

### `Procedure` / `AsyncProcedure` methods

| Method | Description |
| --- | --- |
| `call(input_params)` | Invoke procedure and return `ProcedureResult` |
| `call_typed::<P, T>(input_params)` | Invoke procedure and deserialize table result sets into `TypedProcedureResult<T>` |
| `params()` | Loaded `&[ProcParam]` parameter metadata |
| `schema()` / `name()` | Resolved procedure schema and name |

## Environment Configuration

Connection credentials are loaded from `default-env.json` (same format as the Node.js, Go, and Python packages):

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
        "schema": "...",
        "encrypt": true
      }
    }]
  }
}
```

- Use `default-env-admin.json` for admin connections (`resolve_env_path(true)`).
- Set `TARGET_CONTAINER` or use `EnvOptions::with_target_container` to select a specific service binding by name.
- TLS is enabled automatically when `encrypt: true` is present, trusting Mozilla root certificates plus any `certificate` PEM provided in `credentials`.

## Requirements

- Rust 1.88 or higher (Edition 2024)
- Pure Rust (`hdbconnect` / `hdbconnect_async`) — no SAP HANA C/C++ client installation required
- SAP HANA Cloud or on-premise HANA instance (unit tests run without HANA; integration tests auto-skip)

## Known Issues

None

## How to obtain support

This project is provided "as-is": there is no guarantee that raised issues will be answered or addressed in future releases.

## License

Copyright (c) 2026 SAP SE or an SAP affiliate company. All rights reserved. This project is licensed under the Apache Software License, version 2.0 except as noted otherwise in the [LICENSE](../LICENSES/Apache-2.0.txt) file.
