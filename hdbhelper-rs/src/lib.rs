//! Native Rust helper for SAP HANA wrapping [`hdbconnect`] and [`hdbconnect_async`].
//!
//! Provides the same high-level API surface as the Node.js (`hdb`, `hdbext`), Go (`hdbhelper`),
//! and Python (`hdbhelper-py`) packages in this repository:
//! - Automatic `VCAP_SERVICES` / `default-env.json` credential discovery
//! - Dynamic (`Vec<RowMap>`) and typed (`serde`) SQL execution
//! - Two-phase stored procedure loading (`SYS.PROCEDURE_PARAMETERS`) and invocation
//! - Both synchronous ([`Db`]) and native Tokio asynchronous ([`AsyncDb`]) clients

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod db;
pub mod env;
pub mod error;
pub mod procedure;
pub mod value;

#[cfg(feature = "async")]
pub mod async_db;

pub use db::{
    Db, open, open_from_env, open_from_env_file, open_from_env_file_with_options,
    open_from_env_with_options,
};
pub use env::{
    ConnectionConfig, DEFAULT_PORT, EnvOptions, load_config_from_env, load_config_from_env_file,
    object_name, resolve_env_path,
};
pub use error::{HdbHelperError, Result};
pub use procedure::{ProcParam, Procedure, ProcedureResult, TypedProcedureResult};
pub use value::{RowMap, hdb_value_to_json};

#[cfg(feature = "async")]
pub use async_db::{
    AsyncDb, AsyncProcedure, async_open, async_open_from_env, async_open_from_env_file,
    async_open_from_env_file_with_options, async_open_from_env_with_options,
};
#[cfg(feature = "async")]
pub use value::async_hdb_value_to_json;

pub use hdbconnect;
#[cfg(feature = "async")]
pub use hdbconnect_async;
