//! Synchronous SAP HANA database helper wrapping `hdbconnect::Connection`.

use std::path::Path;

use hdbconnect::{Connection, HdbResponse, HdbReturnValue};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::env::{
    ConnectionConfig, EnvOptions, load_config_from_env, load_config_from_env_file, quote_identifier,
};
use crate::error::Result;
use crate::procedure::{ProcParam, ProcParamRow, Procedure, SQL_PROCEDURE_METADATA};
use crate::value::{RowMap, result_set_to_maps};

/// Synchronous SAP HANA connection wrapper with convenience helpers.
#[derive(Debug)]
pub struct Db {
    conn: Connection,
    schema: String,
}

impl Db {
    /// Wrap an existing `hdbconnect::Connection`.
    #[must_use]
    pub fn from_connection(conn: Connection, schema: impl Into<String>) -> Self {
        Self {
            conn,
            schema: schema.into(),
        }
    }

    /// Borrow the underlying `hdbconnect::Connection` for advanced driver operations.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Consume this helper and return the underlying `hdbconnect::Connection`.
    #[must_use]
    pub fn into_connection(self) -> Connection {
        self.conn
    }

    /// Return the last configured default schema (may be empty if not set explicitly).
    #[must_use]
    pub fn schema(&self) -> &str {
        &self.schema
    }

    /// Verify that the database connection is alive (`SELECT 1 FROM DUMMY`).
    #[must_use]
    pub fn ping(&self) -> bool {
        self.conn
            .query("SELECT 1 FROM DUMMY")
            .and_then(|rs| rs.try_into::<i32>())
            .is_ok()
    }

    /// Execute a SQL statement and return all rows as `Vec<RowMap>`.
    /// Statements without a result set (DDL/DML) return an empty `Vec`.
    pub fn exec_sql(&self, query: &str) -> Result<Vec<RowMap>> {
        log::debug!("exec_sql: {query}");
        let response = self.conn.statement(query)?;
        response_to_maps(response)
    }

    /// Execute a parameterized SQL statement and return all rows as `Vec<RowMap>`.
    pub fn exec_sql_params<P: Serialize>(&self, query: &str, params: &P) -> Result<Vec<RowMap>> {
        log::debug!("exec_sql_params: {query}");
        let mut stmt = self.conn.prepare(query)?;
        let response = stmt.execute(params)?;
        response_to_maps(response)
    }

    /// Execute a SQL query and deserialize rows directly into `Vec<T>` via `serde`.
    pub fn exec_sql_typed<T: DeserializeOwned>(&self, query: &str) -> Result<Vec<T>> {
        log::debug!("exec_sql_typed: {query}");
        let rs = self.conn.query(query)?;
        Ok(rs.try_into()?)
    }

    /// Execute a parameterized SQL query and deserialize rows directly into `Vec<T>` via `serde`.
    pub fn exec_sql_params_typed<P: Serialize, T: DeserializeOwned>(
        &self,
        query: &str,
        params: &P,
    ) -> Result<Vec<T>> {
        log::debug!("exec_sql_params_typed: {query}");
        let mut stmt = self.conn.prepare(query)?;
        let rs = stmt.execute(params)?.into_result_set()?;
        Ok(rs.try_into()?)
    }

    /// Execute `SET SCHEMA "<schema>"` on the active connection.
    pub fn set_schema(&mut self, schema: &str) -> Result<()> {
        let sql = format!("SET SCHEMA {}", quote_identifier(schema));
        log::debug!("{sql}");
        self.conn.exec(&sql)?;
        self.schema = schema.to_string();
        Ok(())
    }

    /// Return the active schema (`SELECT CURRENT_SCHEMA FROM DUMMY`).
    pub fn current_schema(&self) -> Result<String> {
        let schema: String = self
            .conn
            .query("SELECT CURRENT_SCHEMA FROM DUMMY")?
            .try_into()?;
        Ok(schema)
    }

    /// Resolve schema wildcards:
    /// - `"**CURRENT_SCHEMA**"` → queries [`Db::current_schema`]
    /// - `"*"` → `"%"`
    /// - anything else → returned as-is
    pub fn schema_calc(&self, schema: &str) -> Result<String> {
        if let Some(resolved) = resolve_schema_wildcard(schema) {
            return Ok(resolved);
        }
        self.current_schema()
    }

    /// Fetch stored procedure parameter metadata from `SYS.PROCEDURE_PARAMETERS`
    /// and return a [`Procedure`] handle. If `schema` is empty, uses [`Db::current_schema`].
    pub fn load_procedure(&self, schema: &str, name: &str) -> Result<Procedure<'_>> {
        let resolved_schema = if schema.is_empty() {
            self.current_schema()?
        } else {
            schema.to_string()
        };

        let raw_params: Vec<ProcParamRow> =
            self.exec_sql_params_typed(SQL_PROCEDURE_METADATA, &(&resolved_schema, name))?;
        let params: Vec<ProcParam> = raw_params.into_iter().map(Into::into).collect();

        Ok(Procedure::new(
            resolved_schema,
            name.to_string(),
            params,
            self,
        ))
    }
}

/// Resolve non-database schema wildcards (`*` → `%`, literal → literal).
/// Returns `None` for `"**CURRENT_SCHEMA**"` which requires a live database query.
#[must_use]
pub(crate) fn resolve_schema_wildcard(schema: &str) -> Option<String> {
    match schema {
        "**CURRENT_SCHEMA**" => None,
        "*" => Some("%".to_string()),
        other => Some(other.to_string()),
    }
}

fn response_to_maps(response: HdbResponse) -> Result<Vec<RowMap>> {
    for ret_val in response {
        if let HdbReturnValue::ResultSet(rs) = ret_val {
            return result_set_to_maps(rs);
        }
    }
    Ok(Vec::new())
}

/// Open a synchronous SAP HANA connection with explicit [`ConnectionConfig`].
pub fn open(cfg: &ConnectionConfig) -> Result<Db> {
    log::debug!("connecting to {}:{}", cfg.host, cfg.port);
    let params = cfg.to_connect_params()?;
    let conn = Connection::new(params)?;
    let mut db = Db::from_connection(conn, "");
    if !cfg.schema.is_empty() {
        db.set_schema(&cfg.schema)?;
    }
    Ok(db)
}

/// Open a synchronous SAP HANA connection from `VCAP_SERVICES` env var or `default-env.json`.
pub fn open_from_env() -> Result<Db> {
    open_from_env_with_options(&EnvOptions::new())
}

/// Open a synchronous SAP HANA connection from environment with custom [`EnvOptions`].
pub fn open_from_env_with_options(opts: &EnvOptions) -> Result<Db> {
    let cfg = load_config_from_env(opts)?;
    open(&cfg)
}

/// Open a synchronous SAP HANA connection from a specific JSON environment file.
pub fn open_from_env_file(path: impl AsRef<Path>) -> Result<Db> {
    open_from_env_file_with_options(path, &EnvOptions::new())
}

/// Open a synchronous SAP HANA connection from a specific JSON environment file with [`EnvOptions`].
pub fn open_from_env_file_with_options(path: impl AsRef<Path>, opts: &EnvOptions) -> Result<Db> {
    let cfg = load_config_from_env_file(path, opts)?;
    open(&cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_schema_wildcard() {
        assert_eq!(resolve_schema_wildcard("**CURRENT_SCHEMA**"), None);
        assert_eq!(resolve_schema_wildcard("*"), Some("%".to_string()));
        assert_eq!(
            resolve_schema_wildcard("MY_SCHEMA"),
            Some("MY_SCHEMA".to_string())
        );
    }
}
