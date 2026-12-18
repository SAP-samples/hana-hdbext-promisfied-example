//! Native Rust helper for SAP HANA wrapping `hdbconnect` (sync) and `hdbconnect_async` (async).
//!
//! Provides the same high-level API surface as the Node.js (`hdb`, `hdbext`), Go (`hdbhelper`),
//! and Python (`hdbhelper-py`) packages in this repository:
//! - Automatic `VCAP_SERVICES` / `default-env.json` credential discovery
//! - Dynamic (`Vec<RowMap>`) and typed (`serde`) SQL execution
//! - Two-phase stored procedure loading (`SYS.PROCEDURE_PARAMETERS`) and invocation
//! - Both synchronous (`Db`, behind the `sync` feature) and native Tokio asynchronous (`AsyncDb`,
//!   behind the `async` feature) clients

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(not(any(feature = "sync", feature = "async")))]
compile_error!(
    "sap-hdbhelper-rs requires at least one of the `sync` or `async` features to be enabled"
);

pub(crate) mod driver {
    #[cfg(feature = "sync")]
    pub(crate) use hdbconnect::{ConnectParams, HdbError, HdbValue, ServerCerts};

    #[cfg(all(not(feature = "sync"), feature = "async"))]
    pub(crate) use hdbconnect_async::{ConnectParams, HdbError, HdbValue, ServerCerts};
}

#[cfg(feature = "sync")]
pub mod db;
pub mod env;
pub mod error;
pub mod procedure;
pub mod value;

#[cfg(feature = "async")]
pub mod async_db;

#[cfg(feature = "sync")]
pub use db::{
    Db, open, open_from_env, open_from_env_file, open_from_env_file_with_options,
    open_from_env_with_options,
};
pub use env::{
    ConnectionConfig, DEFAULT_PORT, EnvOptions, load_config_from_env, load_config_from_env_file,
    object_name, resolve_env_path,
};
pub use error::{HdbHelperError, Result};
#[cfg(feature = "sync")]
pub use procedure::Procedure;
pub use procedure::{ProcParam, ProcedureResult, TypedProcedureResult};
pub use value::RowMap;
#[cfg(feature = "sync")]
pub use value::hdb_value_to_json;

#[cfg(feature = "async")]
pub use async_db::{
    AsyncDb, AsyncProcedure, async_open, async_open_from_env, async_open_from_env_file,
    async_open_from_env_file_with_options, async_open_from_env_with_options,
};
#[cfg(feature = "async")]
pub use value::async_hdb_value_to_json;

#[cfg(feature = "sync")]
pub use hdbconnect;
#[cfg(feature = "async")]
pub use hdbconnect_async;
