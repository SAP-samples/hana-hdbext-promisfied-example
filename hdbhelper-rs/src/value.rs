//! Conversion helpers from `hdbconnect::HdbValue` to `serde_json::Value`.

use std::collections::HashMap;

use hdbconnect::{HdbValue, ResultSet, Row};
use serde_json::{Number, Value};

use crate::error::Result;

/// A single database row represented as column-name → JSON value map.
pub type RowMap = HashMap<String, Value>;

/// Convert a synchronous `hdbconnect::HdbValue` into a `serde_json::Value`.
pub fn hdb_value_to_json(val: HdbValue<'_>) -> Result<Value> {
    match val {
        HdbValue::NULL => Ok(Value::Null),
        HdbValue::BOOLEAN(b) => Ok(Value::Bool(b)),
        HdbValue::TINYINT(v) => Ok(Value::Number(Number::from(v))),
        HdbValue::SMALLINT(v) => Ok(Value::Number(Number::from(v))),
        HdbValue::INT(v) => Ok(Value::Number(Number::from(v))),
        HdbValue::BIGINT(v) => Ok(Value::Number(Number::from(v))),
        HdbValue::REAL(v) => Ok(Number::from_f64(f64::from(v))
            .map(Value::Number)
            .unwrap_or(Value::Null)),
        HdbValue::DOUBLE(v) => Ok(Number::from_f64(v)
            .map(Value::Number)
            .unwrap_or(Value::Null)),
        HdbValue::DECIMAL(d) => Ok(Value::String(d.to_string())),
        HdbValue::STRING(s) => Ok(Value::String(s)),
        HdbValue::STR(s) => Ok(Value::String(s.to_string())),
        HdbValue::DBSTRING(bytes) => {
            Ok(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        }
        HdbValue::BINARY(bytes) | HdbValue::GEOMETRY(bytes) | HdbValue::POINT(bytes) => {
            Ok(bytes_to_json(bytes))
        }
        HdbValue::LONGDATE(v) => Ok(Value::String(v.to_string())),
        HdbValue::SECONDDATE(v) => Ok(Value::String(v.to_string())),
        HdbValue::DAYDATE(v) => Ok(Value::String(v.to_string())),
        HdbValue::SECONDTIME(v) => Ok(Value::String(v.to_string())),
        HdbValue::ARRAY(items) => {
            let mut arr = Vec::with_capacity(items.len());
            for item in items {
                arr.push(hdb_value_to_json(item)?);
            }
            Ok(Value::Array(arr))
        }
        HdbValue::SYNC_CLOB(clob) => Ok(Value::String(clob.into_string()?)),
        HdbValue::SYNC_NCLOB(nclob) => Ok(Value::String(nclob.into_string()?)),
        HdbValue::SYNC_BLOB(blob) => Ok(bytes_to_json(blob.into_bytes()?)),
        HdbValue::SYNC_LOBSTREAM(_) => Ok(Value::Null),
        #[cfg(feature = "async")]
        HdbValue::ASYNC_CLOB(_)
        | HdbValue::ASYNC_NCLOB(_)
        | HdbValue::ASYNC_BLOB(_)
        | HdbValue::ASYNC_LOBSTREAM(_) => Ok(Value::Null),
    }
}

/// Convert an asynchronous `HdbValue` into a `serde_json::Value` (reading async LOBs).
#[cfg(feature = "async")]
pub async fn async_hdb_value_to_json(val: HdbValue<'_>) -> Result<Value> {
    match val {
        HdbValue::ASYNC_CLOB(clob) => Ok(Value::String(clob.into_string().await?)),
        HdbValue::ASYNC_NCLOB(nclob) => Ok(Value::String(nclob.into_string().await?)),
        HdbValue::ASYNC_BLOB(blob) => Ok(bytes_to_json(blob.into_bytes().await?)),
        HdbValue::ASYNC_LOBSTREAM(_) => Ok(Value::Null),
        HdbValue::ARRAY(items) => {
            let mut arr = Vec::with_capacity(items.len());
            for item in items {
                arr.push(Box::pin(async_hdb_value_to_json(item)).await?);
            }
            Ok(Value::Array(arr))
        }
        other => hdb_value_to_json(other),
    }
}

fn bytes_to_json(bytes: Vec<u8>) -> Value {
    Value::Array(
        bytes
            .into_iter()
            .map(|b| Value::Number(Number::from(b)))
            .collect(),
    )
}

/// Convert a single `hdbconnect::Row` into a [`RowMap`].
pub(crate) fn row_to_map(row: Row) -> Result<RowMap> {
    let col_names: Vec<String> = row
        .metadata()
        .iter()
        .map(|f| {
            let disp = f.displayname();
            if disp.is_empty() {
                f.columnname().to_string()
            } else {
                disp.to_string()
            }
        })
        .collect();

    let mut map = HashMap::with_capacity(col_names.len());
    for (col, val) in col_names.into_iter().zip(row) {
        map.insert(col, hdb_value_to_json(val)?);
    }
    Ok(map)
}

/// Convert a synchronous `hdbconnect::ResultSet` into a `Vec<RowMap>`.
pub(crate) fn result_set_to_maps(rs: ResultSet) -> Result<Vec<RowMap>> {
    let mut rows = Vec::new();
    for row in rs {
        rows.push(row_to_map(row?)?);
    }
    Ok(rows)
}

/// Convert an asynchronous `hdbconnect_async::Row` into a [`RowMap`].
#[cfg(feature = "async")]
pub(crate) async fn async_row_to_map(row: hdbconnect_async::Row) -> Result<RowMap> {
    let col_names: Vec<String> = row
        .metadata()
        .iter()
        .map(|f| {
            let disp = f.displayname();
            if disp.is_empty() {
                f.columnname().to_string()
            } else {
                disp.to_string()
            }
        })
        .collect();

    let mut map = HashMap::with_capacity(col_names.len());
    for (col, val) in col_names.into_iter().zip(row) {
        map.insert(col, async_hdb_value_to_json(val).await?);
    }
    Ok(map)
}

/// Convert an asynchronous `hdbconnect_async::ResultSet` into a `Vec<RowMap>`.
#[cfg(feature = "async")]
pub(crate) async fn async_result_set_to_maps(
    mut rs: hdbconnect_async::ResultSet,
) -> Result<Vec<RowMap>> {
    let mut rows = Vec::new();
    while let Some(row) = rs.next_row().await? {
        rows.push(async_row_to_map(row).await?);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_hdb_value_to_json_primitives() {
        assert_eq!(hdb_value_to_json(HdbValue::NULL).unwrap(), Value::Null);
        assert_eq!(
            hdb_value_to_json(HdbValue::BOOLEAN(true)).unwrap(),
            json!(true)
        );
        assert_eq!(hdb_value_to_json(HdbValue::TINYINT(7)).unwrap(), json!(7));
        assert_eq!(
            hdb_value_to_json(HdbValue::SMALLINT(-12)).unwrap(),
            json!(-12)
        );
        assert_eq!(hdb_value_to_json(HdbValue::INT(42)).unwrap(), json!(42));
        assert_eq!(
            hdb_value_to_json(HdbValue::BIGINT(9_000_000_000)).unwrap(),
            json!(9_000_000_000_i64)
        );
        assert_eq!(
            hdb_value_to_json(HdbValue::DOUBLE(3.5)).unwrap(),
            json!(3.5)
        );
        assert_eq!(
            hdb_value_to_json(HdbValue::DOUBLE(f64::NAN)).unwrap(),
            Value::Null
        );
        assert_eq!(
            hdb_value_to_json(HdbValue::STRING("hello".to_string())).unwrap(),
            json!("hello")
        );
        assert_eq!(
            hdb_value_to_json(HdbValue::STR("world")).unwrap(),
            json!("world")
        );
        assert_eq!(
            hdb_value_to_json(HdbValue::BINARY(vec![1, 2, 3])).unwrap(),
            json!([1, 2, 3])
        );
        assert_eq!(
            hdb_value_to_json(HdbValue::ARRAY(vec![
                HdbValue::INT(1),
                HdbValue::STRING("a".to_string()),
            ]))
            .unwrap(),
            json!([1, "a"])
        );
    }
}
