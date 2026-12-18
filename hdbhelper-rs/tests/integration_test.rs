//! Public API and auto-skipping SAP HANA integration tests for `sap-hdbhelper-rs`.

use std::fs;

use hdbhelper::{ConnectionConfig, EnvOptions, HdbHelperError, object_name, resolve_env_path};
#[cfg(feature = "sync")]
use hdbhelper::{open_from_env, open_from_env_file};
#[cfg(feature = "sync")]
use serde::Deserialize;

// --- Group 1: Public helper & env file tests (always run, no HANA required) ---

#[test]
fn test_public_object_name_and_resolve_env() {
    assert_eq!(object_name(None), "%");
    assert_eq!(object_name(Some("")), "%");
    assert_eq!(object_name(Some("*")), "%");
    assert_eq!(object_name(Some("TABLES")), "TABLES%");

    let default_path = resolve_env_path(false);
    assert!(default_path.ends_with("default-env.json"));

    let admin_path = resolve_env_path(true);
    assert!(admin_path.ends_with("default-env-admin.json"));
}

#[test]
fn test_connection_config_to_connect_params() {
    let cfg = ConnectionConfig {
        host: "hana.example.com".to_string(),
        port: 443,
        user: "DBADMIN".to_string(),
        password: "secret".to_string(),
        schema: "MY_SCHEMA".to_string(),
        encrypt: true,
        certificate: None,
        validate_certificate: true,
    };

    let params = cfg.to_connect_params().expect("valid connect params");
    assert_eq!(params.host(), "hana.example.com");
    assert_eq!(params.addr(), "hana.example.com:443");
    assert_eq!(params.dbuser(), "DBADMIN");
    assert!(params.is_tls());
}

#[test]
fn test_connection_config_empty_host_errors() {
    let cfg = ConnectionConfig::default();
    let err = cfg.to_connect_params().unwrap_err();
    assert!(matches!(err, HdbHelperError::Config(_)));
}

#[cfg(feature = "sync")]
#[test]
fn test_open_from_env_file_missing() {
    let err = open_from_env_file("/nonexistent/default-env.json").unwrap_err();
    assert!(matches!(err, HdbHelperError::Io(_)));
}

#[cfg(feature = "sync")]
#[test]
fn test_open_from_env_file_no_vcap() {
    let dir = tempfile::tempdir().unwrap();
    let env_file = dir.path().join("default-env.json");
    fs::write(&env_file, r#"{"other": "data"}"#).unwrap();

    let err = open_from_env_file(&env_file).unwrap_err();
    assert!(matches!(err, HdbHelperError::Config(_)));
    assert!(err.to_string().contains("no VCAP_SERVICES"));
}

#[cfg(feature = "sync")]
#[test]
fn test_open_from_env_file_unreachable_host() {
    let dir = tempfile::tempdir().unwrap();
    let env_file = dir.path().join("default-env.json");
    fs::write(
        &env_file,
        r#"{
            "VCAP_SERVICES": {
                "hana": [{
                    "name": "test-hana",
                    "tags": ["hana"],
                    "credentials": {
                        "host": "127.0.0.1",
                        "port": 1,
                        "user": "SYSTEM",
                        "password": "secret",
                        "schema": "TEST_SCHEMA",
                        "encrypt": false
                    }
                }]
            }
        }"#,
    )
    .unwrap();

    let opts = EnvOptions::new().with_target_container("test-hana");
    let err = hdbhelper::open_from_env_file_with_options(&env_file, &opts).unwrap_err();
    assert!(matches!(err, HdbHelperError::Hdb(_)));
}

#[cfg(feature = "async")]
#[tokio::test]
async fn test_async_open_from_env_file_missing() {
    let err = hdbhelper::async_open_from_env_file("/nonexistent/default-env.json")
        .await
        .unwrap_err();
    assert!(matches!(err, HdbHelperError::Io(_)));
}

#[cfg(feature = "async")]
#[tokio::test]
async fn test_async_open_from_env_file_no_vcap() {
    let dir = tempfile::tempdir().unwrap();
    let env_file = dir.path().join("default-env.json");
    fs::write(&env_file, r#"{"other": "data"}"#).unwrap();

    let err = hdbhelper::async_open_from_env_file(&env_file)
        .await
        .unwrap_err();
    assert!(matches!(err, HdbHelperError::Config(_)));
    assert!(err.to_string().contains("no VCAP_SERVICES"));
}

#[cfg(feature = "async")]
#[tokio::test]
async fn test_async_open_from_env_file_unreachable_host() {
    let dir = tempfile::tempdir().unwrap();
    let env_file = dir.path().join("default-env.json");
    fs::write(
        &env_file,
        r#"{
            "VCAP_SERVICES": {
                "hana": [{
                    "name": "test-hana",
                    "tags": ["hana"],
                    "credentials": {
                        "host": "127.0.0.1",
                        "port": 1,
                        "user": "SYSTEM",
                        "password": "secret",
                        "schema": "TEST_SCHEMA",
                        "encrypt": false
                    }
                }]
            }
        }"#,
    )
    .unwrap();

    let opts = EnvOptions::new().with_target_container("test-hana");
    let err = hdbhelper::async_open_from_env_file_with_options(&env_file, &opts)
        .await
        .unwrap_err();
    assert!(matches!(err, HdbHelperError::Hdb(_)));
}

// --- Group 3: Live HANA integration tests (auto-skip when HANA is unreachable) ---

#[cfg(feature = "sync")]
fn try_connect() -> Option<hdbhelper::Db> {
    match open_from_env() {
        Ok(db) => Some(db),
        Err(err) => {
            eprintln!("HANA not reachable, skipping sync integration test: {err}");
            None
        }
    }
}

#[cfg(feature = "sync")]
#[test]
fn test_integration_sync() {
    let Some(db) = try_connect() else {
        return;
    };

    assert!(db.ping(), "expected ping() to succeed");

    let rows = db.exec_sql(r#"SELECT 1 AS "VAL" FROM DUMMY"#).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains_key("VAL"));

    #[derive(Debug, Deserialize)]
    struct DummyRow {
        #[serde(rename = "VAL")]
        val: i32,
    }
    let typed: Vec<DummyRow> = db
        .exec_sql_typed(r#"SELECT 1 AS "VAL" FROM DUMMY"#)
        .unwrap();
    assert_eq!(typed.len(), 1);
    assert_eq!(typed[0].val, 1);

    let schema = db.current_schema().unwrap();
    assert!(!schema.is_empty());

    assert_eq!(db.schema_calc("**CURRENT_SCHEMA**").unwrap(), schema);
    assert_eq!(db.schema_calc("*").unwrap(), "%");
    assert_eq!(db.schema_calc("MY_SCHEMA").unwrap(), "MY_SCHEMA");

    assert!(db.exec_sql("SELECT * FROM NONEXISTENT_TABLE_XYZ").is_err());

    if let Ok(proc) = db.load_procedure("SYS", "IS_VALID_PASSWORD") {
        let result = proc.call(&"TestPassword1!").unwrap();
        assert!(!result.output_scalar.is_empty() || !result.result_sets.is_empty());
    }
}

#[cfg(feature = "async")]
#[tokio::test]
async fn test_integration_async() {
    let db = match hdbhelper::async_open_from_env().await {
        Ok(db) => db,
        Err(err) => {
            eprintln!("HANA not reachable, skipping async integration test: {err}");
            return;
        }
    };

    assert!(db.ping().await, "expected async ping() to succeed");

    let rows = db
        .exec_sql(r#"SELECT 1 AS "VAL" FROM DUMMY"#)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].contains_key("VAL"));

    let schema = db.current_schema().await.unwrap();
    assert!(!schema.is_empty());
    assert_eq!(db.schema_calc("**CURRENT_SCHEMA**").await.unwrap(), schema);
    assert_eq!(db.schema_calc("*").await.unwrap(), "%");
}
