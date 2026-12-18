//! Stored procedure metadata loading and execution for SAP HANA.

use std::collections::HashMap;

#[cfg(feature = "sync")]
use hdbconnect::{HdbResponse, HdbReturnValue, OutputParameters};
use serde::Deserialize;
#[cfg(feature = "sync")]
use serde::Serialize;
#[cfg(feature = "sync")]
use serde::de::DeserializeOwned;
use serde_json::Value;

#[cfg(feature = "sync")]
use crate::db::Db;
use crate::env::quote_identifier;
#[cfg(any(feature = "sync", test))]
use crate::error::Result;
use crate::value::RowMap;
#[cfg(feature = "sync")]
use crate::value::{hdb_value_to_json, result_set_to_maps};

/// Metadata query against `SYS.PROCEDURE_PARAMETERS` with `SYS.SYNONYMS` join,
/// matching the Node.js (`hdb`) and Python (`hdbhelper-py`) implementations.
pub(crate) const SQL_PROCEDURE_METADATA: &str = r#"SELECT
    PARAMS.PARAMETER_NAME,
    PARAMS.DATA_TYPE_NAME,
    PARAMS.PARAMETER_TYPE,
    PARAMS.HAS_DEFAULT_VALUE,
    PARAMS.IS_INPLACE_TYPE,
    IFNULL(PARAMS.TABLE_TYPE_SCHEMA, '') AS TABLE_TYPE_SCHEMA,
    IFNULL(PARAMS.TABLE_TYPE_NAME, '') AS TABLE_TYPE_NAME,
    CASE WHEN SYNONYMS.OBJECT_NAME IS NULL THEN 'FALSE'
         ELSE 'TRUE' END AS IS_TABLE_TYPE_SYNONYM,
    IFNULL(SYNONYMS.OBJECT_SCHEMA, '') AS OBJECT_SCHEMA,
    IFNULL(SYNONYMS.OBJECT_NAME, '') AS OBJECT_NAME
FROM SYS.PROCEDURE_PARAMETERS AS PARAMS
LEFT JOIN SYS.SYNONYMS AS SYNONYMS
    ON SYNONYMS.SCHEMA_NAME = PARAMS.TABLE_TYPE_SCHEMA
    AND SYNONYMS.SYNONYM_NAME = PARAMS.TABLE_TYPE_NAME
WHERE PARAMS.SCHEMA_NAME = ? AND PARAMS.PROCEDURE_NAME = ?
ORDER BY PARAMS.POSITION"#;

/// Raw deserialization row for [`SQL_PROCEDURE_METADATA`].
#[derive(Debug, Deserialize)]
pub(crate) struct ProcParamRow {
    #[serde(rename = "PARAMETER_NAME")]
    parameter_name: Option<String>,
    #[serde(rename = "DATA_TYPE_NAME")]
    data_type_name: Option<String>,
    #[serde(rename = "PARAMETER_TYPE")]
    parameter_type: Option<String>,
    #[serde(rename = "HAS_DEFAULT_VALUE")]
    has_default_value: Option<String>,
    #[serde(rename = "IS_INPLACE_TYPE")]
    is_inplace_type: Option<String>,
    #[serde(rename = "TABLE_TYPE_SCHEMA")]
    table_type_schema: Option<String>,
    #[serde(rename = "TABLE_TYPE_NAME")]
    table_type_name: Option<String>,
    #[serde(rename = "IS_TABLE_TYPE_SYNONYM")]
    is_table_type_synonym: Option<String>,
    #[serde(rename = "OBJECT_SCHEMA")]
    object_schema: Option<String>,
    #[serde(rename = "OBJECT_NAME")]
    object_name: Option<String>,
}

impl From<ProcParamRow> for ProcParam {
    fn from(row: ProcParamRow) -> Self {
        Self {
            name: row.parameter_name.unwrap_or_default(),
            data_type: row.data_type_name.unwrap_or_default(),
            parameter_type: row.parameter_type.unwrap_or_default(),
            has_default: row.has_default_value.unwrap_or_default(),
            is_inplace: row.is_inplace_type.unwrap_or_default(),
            table_type_schema: row.table_type_schema.unwrap_or_default(),
            table_type_name: row.table_type_name.unwrap_or_default(),
            is_table_type_synonym: row.is_table_type_synonym.unwrap_or_default(),
            object_schema: row.object_schema.unwrap_or_default(),
            object_name: row.object_name.unwrap_or_default(),
        }
    }
}

/// Metadata describing a single stored procedure parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcParam {
    /// Parameter name.
    pub name: String,
    /// HANA SQL data type name (e.g., `NVARCHAR`, `INTEGER`, `TABLE_TYPE`).
    pub data_type: String,
    /// Direction: `"IN"`, `"OUT"`, or `"INOUT"`.
    pub parameter_type: String,
    /// `"TRUE"` or `"FALSE"` as reported by HANA.
    pub has_default: String,
    /// `"TRUE"` or `"FALSE"` as reported by HANA.
    pub is_inplace: String,
    /// Schema of the table type (empty for scalar parameters).
    pub table_type_schema: String,
    /// Name of the table type (empty for scalar parameters).
    pub table_type_name: String,
    /// `"TRUE"` if the table type is resolved through a synonym, else `"FALSE"`.
    pub is_table_type_synonym: String,
    /// Underlying synonym target schema (empty if not a synonym).
    pub object_schema: String,
    /// Underlying synonym target name (empty if not a synonym).
    pub object_name: String,
}

/// Dynamic output of a stored procedure call.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcedureResult {
    /// Scalar `OUT` and `INOUT` parameter values keyed by parameter name.
    pub output_scalar: HashMap<String, Value>,
    /// Table `OUT` parameters and implicit result sets as rows of column maps.
    pub result_sets: Vec<Vec<RowMap>>,
}

/// Strongly-typed output of a stored procedure call (parity with Go's `TypedProcedureResult[T]`).
#[derive(Debug, Clone, PartialEq)]
pub struct TypedProcedureResult<T> {
    /// Scalar `OUT` and `INOUT` parameter values keyed by parameter name.
    pub output_scalar: HashMap<String, Value>,
    /// Table `OUT` parameters and implicit result sets deserialized into `Vec<T>`.
    pub result_sets: Vec<Vec<T>>,
}

/// Handle to a loaded synchronous stored procedure.
#[cfg(feature = "sync")]
#[derive(Debug)]
pub struct Procedure<'a> {
    schema: String,
    name: String,
    params: Vec<ProcParam>,
    db: &'a Db,
}

#[cfg(feature = "sync")]
impl<'a> Procedure<'a> {
    pub(crate) fn new(schema: String, name: String, params: Vec<ProcParam>, db: &'a Db) -> Self {
        Self {
            schema,
            name,
            params,
            db,
        }
    }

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

    /// Execute the stored procedure with input parameters (pass `&()` when there are no `IN`/`INOUT`
    /// parameters, `&val` for one, or `&(a, b, ...)` / a `Serialize` struct for multiple).
    pub fn call<P: Serialize>(&self, input_params: &P) -> Result<ProcedureResult> {
        let response = self.execute_call(input_params)?;
        collect_sync_response(response)
    }

    /// Execute the stored procedure and deserialize each table result set into `Vec<T>`.
    pub fn call_typed<P: Serialize, T: DeserializeOwned>(
        &self,
        input_params: &P,
    ) -> Result<TypedProcedureResult<T>> {
        let response = self.execute_call(input_params)?;
        collect_sync_typed_response(response)
    }

    fn execute_call<P: Serialize>(&self, input_params: &P) -> Result<HdbResponse> {
        let call_sql = build_call_sql(&self.schema, &self.name, self.params.len());
        log::debug!("calling procedure: {call_sql}");
        let mut stmt = self.db.connection().prepare(&call_sql)?;
        Ok(stmt.execute(input_params)?)
    }
}

/// Build `CALL "SCHEMA"."PROC"(?, ?, ...)` SQL string with properly escaped identifiers.
#[must_use]
pub(crate) fn build_call_sql(schema: &str, name: &str, param_count: usize) -> String {
    let placeholders = vec!["?"; param_count].join(",");
    format!(
        "CALL {}.{}({placeholders})",
        quote_identifier(schema),
        quote_identifier(name)
    )
}

/// Map `hdbconnect::OutputParameters` into a `HashMap<String, Value>` (sync).
#[cfg(feature = "sync")]
pub(crate) fn output_params_to_map(out_params: OutputParameters) -> Result<HashMap<String, Value>> {
    let (descriptors, values) = out_params.into_descriptors_and_values();
    let mut map = HashMap::with_capacity(values.len());
    for (idx, (desc, val)) in descriptors.into_iter().zip(values).enumerate() {
        let key = desc
            .name()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("OUT_{idx}"));
        map.insert(key, hdb_value_to_json(val)?);
    }
    Ok(map)
}

/// Collect a synchronous `HdbResponse` into a dynamic [`ProcedureResult`].
#[cfg(feature = "sync")]
pub(crate) fn collect_sync_response(response: HdbResponse) -> Result<ProcedureResult> {
    let mut output_scalar = HashMap::new();
    let mut result_sets = Vec::new();

    for ret_val in response {
        match ret_val {
            HdbReturnValue::OutputParameters(out_params) => {
                output_scalar.extend(output_params_to_map(out_params)?);
            }
            HdbReturnValue::ResultSet(rs) => {
                result_sets.push(result_set_to_maps(rs)?);
            }
            HdbReturnValue::Success | HdbReturnValue::AffectedRows(_) => {}
        }
    }

    Ok(ProcedureResult {
        output_scalar,
        result_sets,
    })
}

/// Collect a synchronous `HdbResponse` into a [`TypedProcedureResult<T>`].
#[cfg(feature = "sync")]
pub(crate) fn collect_sync_typed_response<T: DeserializeOwned>(
    response: HdbResponse,
) -> Result<TypedProcedureResult<T>> {
    let mut output_scalar = HashMap::new();
    let mut result_sets = Vec::new();

    for ret_val in response {
        match ret_val {
            HdbReturnValue::OutputParameters(out_params) => {
                output_scalar.extend(output_params_to_map(out_params)?);
            }
            HdbReturnValue::ResultSet(rs) => {
                let typed_rows: Vec<T> = rs.try_into()?;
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

/// Merge scalar output pairs and table result sets into a [`ProcedureResult`].
#[cfg(test)]
pub(crate) fn assemble_procedure_result(
    scalars: Vec<(Option<String>, crate::driver::HdbValue<'_>)>,
    result_sets: Vec<Vec<RowMap>>,
) -> Result<ProcedureResult> {
    let mut output_scalar = HashMap::with_capacity(scalars.len());
    for (idx, (name, val)) in scalars.into_iter().enumerate() {
        let key = name.unwrap_or_else(|| format!("OUT_{idx}"));
        output_scalar.insert(key, crate::value::hdb_value_to_json_primitives(val)?);
    }
    Ok(ProcedureResult {
        output_scalar,
        result_sets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::HdbValue;
    use serde_json::json;

    #[test]
    fn test_build_call_sql() {
        assert_eq!(
            build_call_sql("SYS", "MY_PROC", 0),
            r#"CALL "SYS"."MY_PROC"()"#
        );
        assert_eq!(
            build_call_sql("SYS", "IS_VALID_PASSWORD", 1),
            r#"CALL "SYS"."IS_VALID_PASSWORD"(?)"#
        );
        assert_eq!(
            build_call_sql("MY_SCHEMA", "CALC", 3),
            r#"CALL "MY_SCHEMA"."CALC"(?,?,?)"#
        );
        assert_eq!(
            build_call_sql("A\"B", "C\"D", 1),
            r#"CALL "A""B"."C""D"(?)"#
        );
    }

    #[test]
    fn test_assemble_procedure_result() {
        let mut row1 = RowMap::new();
        row1.insert("ID".to_string(), json!(1));
        row1.insert("NAME".to_string(), json!("Alice"));

        let mut row2 = RowMap::new();
        row2.insert("ID".to_string(), json!(2));
        row2.insert("NAME".to_string(), json!("Bob"));

        let res = assemble_procedure_result(
            vec![
                (Some("OUT_CODE".to_string()), HdbValue::INT(42)),
                (None, HdbValue::STRING("fallback".to_string())),
            ],
            vec![vec![row1.clone(), row2.clone()]],
        )
        .unwrap();

        assert_eq!(res.output_scalar.get("OUT_CODE"), Some(&json!(42)));
        assert_eq!(res.output_scalar.get("OUT_1"), Some(&json!("fallback")));
        assert_eq!(res.result_sets.len(), 1);
        assert_eq!(res.result_sets[0], vec![row1, row2]);
    }
}
