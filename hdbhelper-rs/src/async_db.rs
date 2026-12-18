//! Native asynchronous SAP HANA database helper wrapping `hdbconnect_async::Connection`.

use std::collections::HashMap;
use std::path::Path;

use hdbconnect_async::{Connection, HdbResponse, HdbReturnValue, OutputParameters};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::db::resolve_schema_wildcard;
use crate::env::{
    ConnectionConfig, EnvOptions, load_config_from_env, load_config_from_env_file, quote_identifier,
};
use crate::error::Result;
use crate::procedure::{
    ProcParam, ProcParamRow, ProcedureResult, SQL_PROCEDURE_METADATA, TypedProcedureResult,
    build_call_sql,
};
use crate::value::{RowMap, async_hdb_value_to_json, async_result_set_to_maps};

/// Native Tokio asynchronous SAP HANA connection wrapper.
#[derive(Debug)]
pub struct AsyncDb {
    conn: Connection,
    schema: String,
}

impl AsyncDb {
    /// Wrap an existing `hdbconnect_async::Connection`.
    #[must_use]
    pub fn from_connection(conn: Connection, schema: impl Into<String>) -> Self {
        Self {
            conn,
            schema: schema.into(),
        }
    }

    /// Borrow the underlying `hdbconnect_async::Connection`.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Consume this helper and return the underlying `hdbconnect_async::Connection`.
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
    pub async fn ping(&self) -> bool {
        match self.conn.query("SELECT 1 FROM DUMMY").await {
            Ok(rs) => rs.try_into::<i32>().await.is_ok(),
            Err(_) => false,
        }
    }

    /// Execute a SQL statement and return all rows as `Vec<RowMap>`.
    pub async fn exec_sql(&self, query: &str) -> Result<Vec<RowMap>> {
        log::debug!("async exec_sql: {query}");
        let response = self.conn.statement(query).await?;
        async_response_to_maps(response).await
    }

    /// Execute a parameterized SQL statement and return all rows as `Vec<RowMap>`.
    pub async fn exec_sql_params<P: Serialize>(
        &self,
        query: &str,
        params: &P,
    ) -> Result<Vec<RowMap>> {
        log::debug!("async exec_sql_params: {query}");
        let mut stmt = self.conn.prepare(query).await?;
        let response = stmt.execute(params).await?;
        async_response_to_maps(response).await
    }

    /// Execute a SQL query and deserialize rows directly into `Vec<T>` via `serde`.
    pub async fn exec_sql_typed<T: DeserializeOwned>(&self, query: &str) -> Result<Vec<T>> {
        log::debug!("async exec_sql_typed: {query}");
        let rs = self.conn.query(query).await?;
        Ok(rs.try_into().await?)
    }

    /// Execute a parameterized SQL query and deserialize rows directly into `Vec<T>` via `serde`.
    pub async fn exec_sql_params_typed<P: Serialize, T: DeserializeOwned>(
        &self,
        query: &str,
        params: &P,
    ) -> Result<Vec<T>> {
        log::debug!("async exec_sql_params_typed: {query}");
        let mut stmt = self.conn.prepare(query).await?;
        let rs = stmt.execute(params).await?.into_result_set()?;
        Ok(rs.try_into().await?)
    }

    /// Execute `SET SCHEMA "<schema>"` on the active connection.
    pub async fn set_schema(&mut self, schema: &str) -> Result<()> {
        let sql = format!("SET SCHEMA {}", quote_identifier(schema));
        log::debug!("async {sql}");
        self.conn.exec(&sql).await?;
        self.schema = schema.to_string();
        Ok(())
    }

    /// Return the active schema (`SELECT CURRENT_SCHEMA FROM DUMMY`).
    pub async fn current_schema(&self) -> Result<String> {
        let schema: String = self
            .conn
            .query("SELECT CURRENT_SCHEMA FROM DUMMY")
            .await?
            .try_into()
            .await?;
        Ok(schema)
    }

    /// Resolve schema wildcards (`**CURRENT_SCHEMA**`, `*`, or literal).
    pub async fn schema_calc(&self, schema: &str) -> Result<String> {
        if let Some(resolved) = resolve_schema_wildcard(schema) {
            return Ok(resolved);
        }
        self.current_schema().await
    }

    /// Fetch stored procedure parameter metadata and return an [`AsyncProcedure`] handle.
    pub async fn load_procedure(&self, schema: &str, name: &str) -> Result<AsyncProcedure<'_>> {
        let resolved_schema = if schema.is_empty() {
            self.current_schema().await?
        } else {
            schema.to_string()
        };

        let raw_params: Vec<ProcParamRow> = self
            .exec_sql_params_typed(SQL_PROCEDURE_METADATA, &(&resolved_schema, name))
            .await?;
        let params: Vec<ProcParam> = raw_params.into_iter().map(Into::into).collect();

        Ok(AsyncProcedure {
            schema: resolved_schema,
            name: name.to_string(),
            params,
            db: self,
        })
    }
}

/// Handle to a loaded asynchronous stored procedure.
#[derive(Debug)]
pub struct AsyncProcedure<'a> {
    schema: String,
    name: String,
    params: Vec<ProcParam>,
    db: &'a AsyncDb,
}

impl AsyncProcedure<'_> {
    /// Schema containing this procedure.
    #[must_use]
    pub fn schema(&self) -> &str {
        &self.schema
    }

    /// Procedure name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Loaded parameter metadata ordered by parameter position.
    #[must_use]
    pub fn params(&self) -> &[ProcParam] {
        &self.params
    }

    /// Execute the stored procedure asynchronously and return a dynamic [`ProcedureResult`].
    pub async fn call<P: Serialize>(&self, input_params: &P) -> Result<ProcedureResult> {
        let response = self.execute_call(input_params).await?;
        let mut output_scalar = HashMap::new();
        let mut result_sets = Vec::new();

        for ret_val in response {
            match ret_val {
                HdbReturnValue::OutputParameters(out_params) => {
                    output_scalar.extend(async_output_params_to_map(out_params).await?);
                }
                HdbReturnValue::ResultSet(rs) => {
                    result_sets.push(async_result_set_to_maps(rs).await?);
                }
                HdbReturnValue::Success | HdbReturnValue::AffectedRows(_) => {}
            }
        }

        Ok(ProcedureResult {
            output_scalar,
            result_sets,
        })
    }

    /// Execute the stored procedure asynchronously and deserialize table result sets into `Vec<T>`.
    pub async fn call_typed<P: Serialize, T: DeserializeOwned>(
        &self,
        input_params: &P,
    ) -> Result<TypedProcedureResult<T>> {
        let response = self.execute_call(input_params).await?;
        let mut output_scalar = HashMap::new();
        let mut result_sets = Vec::new();

        for ret_val in response {
            match ret_val {
                HdbReturnValue::OutputParameters(out_params) => {
                    output_scalar.extend(async_output_params_to_map(out_params).await?);
                }
                HdbReturnValue::ResultSet(rs) => {
                    let typed_rows: Vec<T> = rs.try_into().await?;
                    result_sets.push(typed_rows);
                }
                HdbReturnValue::Success | HdbReturnValue::AffectedRows(_) => {}
            }
        }

        Ok(TypedProcedureResult {
            output_scalar,
            result_sets,
        })
    }

    async fn execute_call<P: Serialize>(&self, input_params: &P) -> Result<HdbResponse> {
        let call_sql = build_call_sql(&self.schema, &self.name, self.params.len());
        log::debug!("async calling procedure: {call_sql}");
        let mut stmt = self.db.connection().prepare(&call_sql).await?;
        Ok(stmt.execute(input_params).await?)
    }
}

async fn async_response_to_maps(response: HdbResponse) -> Result<Vec<RowMap>> {
    for ret_val in response {
        if let HdbReturnValue::ResultSet(rs) = ret_val {
            return async_result_set_to_maps(rs).await;
        }
    }
    Ok(Vec::new())
}

async fn async_output_params_to_map(
    out_params: OutputParameters,
) -> Result<HashMap<String, Value>> {
    let (descriptors, values) = out_params.into_descriptors_and_values();
    let mut map = HashMap::with_capacity(values.len());
    for (idx, (desc, val)) in descriptors.into_iter().zip(values).enumerate() {
        let key = desc
            .name()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("OUT_{idx}"));
        map.insert(key, async_hdb_value_to_json(val).await?);
    }
    Ok(map)
}

/// Open an asynchronous SAP HANA connection with explicit [`ConnectionConfig`].
pub async fn async_open(cfg: &ConnectionConfig) -> Result<AsyncDb> {
    log::debug!("async connecting to {}:{}", cfg.host, cfg.port);
    let params = cfg.to_connect_params()?;
    let conn = Connection::new(params).await?;
    let mut db = AsyncDb::from_connection(conn, "");
    if !cfg.schema.is_empty() {
        db.set_schema(&cfg.schema).await?;
    }
    Ok(db)
}

/// Open an asynchronous SAP HANA connection from `VCAP_SERVICES` env var or `default-env.json`.
pub async fn async_open_from_env() -> Result<AsyncDb> {
    async_open_from_env_with_options(&EnvOptions::new()).await
}

/// Open an asynchronous SAP HANA connection from environment with custom [`EnvOptions`].
pub async fn async_open_from_env_with_options(opts: &EnvOptions) -> Result<AsyncDb> {
    let cfg = load_config_from_env(opts)?;
    async_open(&cfg).await
}

/// Open an asynchronous SAP HANA connection from a specific JSON environment file.
pub async fn async_open_from_env_file(path: impl AsRef<Path>) -> Result<AsyncDb> {
    async_open_from_env_file_with_options(path, &EnvOptions::new()).await
}

/// Open an asynchronous SAP HANA connection from a specific JSON environment file with [`EnvOptions`].
pub async fn async_open_from_env_file_with_options(
    path: impl AsRef<Path>,
    opts: &EnvOptions,
) -> Result<AsyncDb> {
    let cfg = load_config_from_env_file(path, opts)?;
    async_open(&cfg).await
}
