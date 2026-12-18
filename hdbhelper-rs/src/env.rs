//! Environment configuration, `VCAP_SERVICES` parsing, and pure helper functions.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::driver::{ConnectParams, ServerCerts};
use crate::error::{HdbHelperError, Result};

/// Default SAP HANA Cloud SQL port.
pub const DEFAULT_PORT: u16 = 443;

/// Explicit SAP HANA connection parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionConfig {
    /// HANA host name or IP address.
    pub host: String,
    /// HANA SQL port (defaults to `443`).
    pub port: u16,
    /// Database user name.
    pub user: String,
    /// Database user password.
    pub password: String,
    /// Optional default schema to activate after connecting (`SET SCHEMA`).
    pub schema: String,
    /// Enable TLS encryption (`true` for SAP HANA Cloud).
    pub encrypt: bool,
    /// Optional PEM-encoded server CA certificate from service credentials.
    pub certificate: Option<String>,
    /// Validate server TLS certificate when `encrypt` is `true` (defaults to `true`).
    pub validate_certificate: bool,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: DEFAULT_PORT,
            user: String::new(),
            password: String::new(),
            schema: String::new(),
            encrypt: false,
            certificate: None,
            validate_certificate: true,
        }
    }
}

impl ConnectionConfig {
    /// Build `hdbconnect::ConnectParams` from this configuration.
    pub fn to_connect_params(&self) -> Result<ConnectParams> {
        if self.host.is_empty() {
            return Err(HdbHelperError::Config(
                "connection host must not be empty".to_string(),
            ));
        }

        let mut builder = ConnectParams::builder();
        builder
            .hostname(&self.host)
            .port(self.port)
            .dbuser(&self.user)
            .password(&self.password);

        if self.encrypt {
            ensure_tls_provider();
            if self.validate_certificate {
                if let Some(cert) = &self.certificate
                    && !cert.trim().is_empty()
                {
                    builder.tls_with(ServerCerts::Direct(cert.clone()));
                }
                builder.tls_with(ServerCerts::RootCertificates);
            } else {
                builder.tls_without_server_verification();
            }
        }

        Ok(builder.build()?)
    }
}

/// Install `rustls`'s `ring` crypto provider once if no provider is active yet.
/// Uses `ring` (matching `hdbconnect`'s own tests) to avoid requiring `cmake`/`nasm`.
#[allow(deprecated)]
pub(crate) fn ensure_tls_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

/// Options for environment-based connection resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvOptions {
    /// Select a specific service binding by instance name instead of searching by tag.
    pub target_container: Option<String>,
    /// Override the default schema from connection credentials.
    pub schema: Option<String>,
}

impl EnvOptions {
    /// Create empty options (uses `TARGET_CONTAINER` env var if set, searches by tag `"hana"`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Select a specific service binding by instance name.
    #[must_use]
    pub fn with_target_container(mut self, name: impl Into<String>) -> Self {
        self.target_container = Some(name.into());
        self
    }

    /// Override the default schema from connection credentials.
    #[must_use]
    pub fn with_schema(mut self, schema: impl Into<String>) -> Self {
        self.schema = Some(schema.into());
        self
    }
}

/// Return the path to `default-env.json` (or `default-env-admin.json` when `admin` is `true`)
/// relative to the current working directory.
#[must_use]
pub fn resolve_env_path(admin: bool) -> PathBuf {
    let filename = if admin {
        "default-env-admin.json"
    } else {
        "default-env.json"
    };
    match env::current_dir() {
        Ok(cwd) => cwd.join(filename),
        Err(_) => PathBuf::from(filename),
    }
}

/// Expand wildcard object names for SQL `LIKE` patterns:
/// - `None`, `Some("")`, or `Some("*")` → `"%"`
/// - anything else → `"{name}%"`
#[must_use]
pub fn object_name(name: Option<&str>) -> String {
    match name {
        None | Some("") | Some("*") => "%".to_string(),
        Some(n) => format!("{n}%"),
    }
}

/// Quote a HANA SQL identifier by doubling embedded double quotes.
#[must_use]
pub(crate) fn quote_identifier(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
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

#[derive(Debug, Deserialize)]
pub(crate) struct VcapService {
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    #[serde(default)]
    pub(crate) plan: String,
    #[serde(default)]
    pub(crate) credentials: Value,
}

#[derive(Debug, Deserialize)]
struct EnvFileEnvelope {
    #[serde(rename = "VCAP_SERVICES")]
    vcap_services: Option<HashMap<String, Vec<VcapService>>>,
}

#[derive(Debug, Deserialize, Default)]
struct HanaCredentials {
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: Value,
    #[serde(default)]
    user: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    schema: String,
    #[serde(default)]
    encrypt: Value,
    #[serde(default)]
    certificate: Option<String>,
    #[serde(rename = "sslValidateCertificate", default)]
    ssl_validate_certificate: Value,
}

/// Resolve connection configuration from `VCAP_SERVICES` env var or `default-env.json`.
pub fn load_config_from_env(opts: &EnvOptions) -> Result<ConnectionConfig> {
    if let Ok(vcap_raw) = env::var("VCAP_SERVICES")
        && !vcap_raw.trim().is_empty()
    {
        let services: HashMap<String, Vec<VcapService>> = serde_json::from_str(&vcap_raw)?;
        let tc = effective_target_container(opts);
        return parse_vcap(&services, &tc, opts.schema.as_deref().unwrap_or(""));
    }

    let env_path = resolve_env_path(false);
    load_config_from_env_file(&env_path, opts)
}

/// Resolve connection configuration from a specific JSON environment file.
pub fn load_config_from_env_file(
    path: impl AsRef<Path>,
    opts: &EnvOptions,
) -> Result<ConnectionConfig> {
    let path = path.as_ref();
    let raw = fs::read_to_string(path)?;
    let envelope: EnvFileEnvelope = serde_json::from_str(&raw)?;
    let services = envelope.vcap_services.ok_or_else(|| {
        HdbHelperError::Config(format!("no VCAP_SERVICES key in {}", path.display()))
    })?;

    let tc = effective_target_container(opts);
    parse_vcap(&services, &tc, opts.schema.as_deref().unwrap_or(""))
}

fn effective_target_container(opts: &EnvOptions) -> String {
    if let Some(tc) = &opts.target_container
        && !tc.is_empty()
    {
        return tc.clone();
    }
    env::var("TARGET_CONTAINER").unwrap_or_default()
}

pub(crate) fn resolve_service<'a>(
    services: &'a HashMap<String, Vec<VcapService>>,
    target_container: &str,
) -> Result<&'a VcapService> {
    if !target_container.is_empty() {
        for svcs in services.values() {
            for svc in svcs {
                if svc.name == target_container {
                    return Ok(svc);
                }
            }
        }
        return Err(HdbHelperError::Config(format!(
            "no service with name {target_container:?} found in VCAP_SERVICES"
        )));
    }

    if let Some(svc) = find_by_tag(services, "hana", None) {
        return Ok(svc);
    }
    if let Some(svc) = find_by_tag(services, "hana", Some("hdi-shared")) {
        return Ok(svc);
    }

    Err(HdbHelperError::Config(
        "no HANA service found in VCAP_SERVICES (searched by tag 'hana')".to_string(),
    ))
}

fn find_by_tag<'a>(
    services: &'a HashMap<String, Vec<VcapService>>,
    tag: &str,
    plan: Option<&str>,
) -> Option<&'a VcapService> {
    for svcs in services.values() {
        for svc in svcs {
            if svc.tags.iter().any(|t| t == tag) && plan.is_none_or(|p| svc.plan == p) {
                return Some(svc);
            }
        }
    }
    None
}

pub(crate) fn parse_vcap(
    services: &HashMap<String, Vec<VcapService>>,
    target_container: &str,
    schema_override: &str,
) -> Result<ConnectionConfig> {
    let svc = resolve_service(services, target_container)?;
    let creds: HanaCredentials = serde_json::from_value(svc.credentials.clone())?;

    let port = parse_port(&creds.port);
    let has_cert = creds
        .certificate
        .as_deref()
        .is_some_and(|c| !c.trim().is_empty());
    // SAP HANA Cloud `hdi-shared` VCAP_SERVICES bindings omit `encrypt` while supplying
    // `certificate` and/or port 443. Enable TLS automatically when omitted, while still
    // honoring an explicit `"encrypt": false` override.
    let encrypt = if creds.encrypt.is_null() {
        port == DEFAULT_PORT || has_cert
    } else {
        parse_bool(&creds.encrypt)
    };

    let validate_certificate = if creds.ssl_validate_certificate.is_null() {
        true
    } else {
        parse_bool(&creds.ssl_validate_certificate)
    };

    let mut cfg = ConnectionConfig {
        host: creds.host,
        port,
        user: creds.user,
        password: creds.password,
        schema: creds.schema,
        encrypt,
        certificate: creds.certificate,
        validate_certificate,
    };

    if !schema_override.is_empty() {
        cfg.schema = schema_override.to_string();
    }

    Ok(cfg)
}

pub(crate) fn parse_port(value: &Value) -> u16 {
    match value {
        Value::Number(n) => n
            .as_u64()
            .and_then(|v| u16::try_from(v).ok())
            .unwrap_or(DEFAULT_PORT),
        Value::String(s) => s.trim().parse::<u16>().unwrap_or(DEFAULT_PORT),
        _ => DEFAULT_PORT,
    }
}

pub(crate) fn parse_bool(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::String(s) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_object_name() {
        assert_eq!(object_name(None), "%");
        assert_eq!(object_name(Some("")), "%");
        assert_eq!(object_name(Some("*")), "%");
        assert_eq!(object_name(Some("MY_TABLE")), "MY_TABLE%");
        assert_eq!(object_name(Some("SYS")), "SYS%");
    }

    #[test]
    fn test_resolve_env_path() {
        let cwd = env::current_dir().unwrap();
        assert_eq!(resolve_env_path(false), cwd.join("default-env.json"));
        assert_eq!(resolve_env_path(true), cwd.join("default-env-admin.json"));
    }

    #[test]
    fn test_quote_identifier() {
        assert_eq!(quote_identifier("MY_SCHEMA"), "\"MY_SCHEMA\"");
        assert_eq!(quote_identifier("BAD\"NAME"), "\"BAD\"\"NAME\"");
    }

    #[test]
    fn test_resolve_schema_wildcard() {
        assert_eq!(resolve_schema_wildcard("**CURRENT_SCHEMA**"), None);
        assert_eq!(resolve_schema_wildcard("*"), Some("%".to_string()));
        assert_eq!(
            resolve_schema_wildcard("MY_SCHEMA"),
            Some("MY_SCHEMA".to_string())
        );
    }

    #[test]
    fn test_parse_port() {
        assert_eq!(parse_port(&json!(443)), 443);
        assert_eq!(parse_port(&json!("30015")), 30015);
        assert_eq!(parse_port(&json!(null)), 443);
        assert_eq!(parse_port(&json!("invalid")), 443);
    }

    #[test]
    fn test_parse_bool() {
        assert!(parse_bool(&json!(true)));
        assert!(parse_bool(&json!("true")));
        assert!(parse_bool(&json!("TRUE")));
        assert!(!parse_bool(&json!(false)));
        assert!(!parse_bool(&json!("false")));
        assert!(!parse_bool(&json!(null)));
    }

    fn sample_vcap() -> HashMap<String, Vec<VcapService>> {
        serde_json::from_value(json!({
            "hana": [{
                "name": "my-hana",
                "tags": ["hana"],
                "plan": "hdi-shared",
                "credentials": {
                    "host": "hana.cloud.sap",
                    "port": 443,
                    "user": "DBADMIN",
                    "password": "secret",
                    "schema": "MY_SCHEMA",
                    "encrypt": true,
                    "certificate": "-----BEGIN CERTIFICATE-----\nTEST\n-----END CERTIFICATE-----"
                }
            }],
            "xsuaa": [{
                "name": "my-xsuaa",
                "tags": ["xsuaa"],
                "credentials": {"url": "https://auth"}
            }]
        }))
        .unwrap()
    }

    #[test]
    fn test_resolve_service_by_tag_and_name() {
        let services = sample_vcap();

        let by_tag = resolve_service(&services, "").unwrap();
        assert_eq!(by_tag.name, "my-hana");

        let by_name = resolve_service(&services, "my-hana").unwrap();
        assert_eq!(by_name.name, "my-hana");

        let err = resolve_service(&services, "nonexistent").unwrap_err();
        assert!(err.to_string().contains("no service with name"));
    }

    #[test]
    fn test_resolve_service_no_hana() {
        let services: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "xsuaa": [{
                "name": "my-xsuaa",
                "tags": ["xsuaa"],
                "credentials": {}
            }]
        }))
        .unwrap();

        let err = resolve_service(&services, "").unwrap_err();
        assert!(err.to_string().contains("no HANA service found"));
    }

    #[test]
    fn test_parse_vcap_and_overrides() {
        let services = sample_vcap();
        let cfg = parse_vcap(&services, "", "").unwrap();
        assert_eq!(cfg.host, "hana.cloud.sap");
        assert_eq!(cfg.port, 443);
        assert_eq!(cfg.user, "DBADMIN");
        assert_eq!(cfg.password, "secret");
        assert_eq!(cfg.schema, "MY_SCHEMA");
        assert!(cfg.encrypt);
        assert!(cfg.validate_certificate);
        assert!(cfg.certificate.is_some());

        let overridden = parse_vcap(&services, "", "CUSTOM_SCHEMA").unwrap();
        assert_eq!(overridden.schema, "CUSTOM_SCHEMA");
    }

    #[test]
    fn test_parse_vcap_string_port_and_default_port() {
        let str_port: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "hana": [{
                "name": "h",
                "tags": ["hana"],
                "credentials": { "host": "h", "port": "30015", "user": "u", "password": "p" }
            }]
        }))
        .unwrap();
        assert_eq!(parse_vcap(&str_port, "", "").unwrap().port, 30015);

        let no_port: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "hana": [{
                "name": "h",
                "tags": ["hana"],
                "credentials": { "host": "h", "user": "u", "password": "p" }
            }]
        }))
        .unwrap();
        assert_eq!(parse_vcap(&no_port, "", "").unwrap().port, 443);
    }

    #[test]
    fn test_parse_vcap_auto_enables_tls_for_hana_cloud_bindings() {
        // Real SAP HANA Cloud hdi-shared binding: port 443 + PEM certificate, no `encrypt` key.
        let hdi_cloud: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "hana": [{
                "name": "tutorials-hana",
                "tags": ["hana"],
                "plan": "hdi-shared",
                "credentials": {
                    "host": "hana.cloud.sap",
                    "port": "443",
                    "user": "RT_USER",
                    "password": "secret",
                    "certificate": "-----BEGIN CERTIFICATE-----\nCERT\n-----END CERTIFICATE-----"
                }
            }]
        }))
        .unwrap();
        assert!(parse_vcap(&hdi_cloud, "", "").unwrap().encrypt);

        // Non-443 port with certificate still enables TLS.
        let custom_port_cert: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "hana": [{
                "name": "h",
                "tags": ["hana"],
                "credentials": {
                    "host": "h",
                    "port": 30015,
                    "user": "u",
                    "password": "p",
                    "certificate": "-----BEGIN CERTIFICATE-----\nCERT\n-----END CERTIFICATE-----"
                }
            }]
        }))
        .unwrap();
        assert!(parse_vcap(&custom_port_cert, "", "").unwrap().encrypt);

        // Non-443 port without certificate and without `encrypt` stays unencrypted.
        let local_plain: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "hana": [{
                "name": "h",
                "tags": ["hana"],
                "credentials": { "host": "h", "port": 30015, "user": "u", "password": "p" }
            }]
        }))
        .unwrap();
        assert!(!parse_vcap(&local_plain, "", "").unwrap().encrypt);

        // Explicit `"encrypt": false` overrides the port-443 / certificate default.
        let explicit_false: HashMap<String, Vec<VcapService>> = serde_json::from_value(json!({
            "hana": [{
                "name": "h",
                "tags": ["hana"],
                "credentials": {
                    "host": "h",
                    "port": 443,
                    "user": "u",
                    "password": "p",
                    "encrypt": false,
                    "certificate": "-----BEGIN CERTIFICATE-----\nCERT\n-----END CERTIFICATE-----"
                }
            }]
        }))
        .unwrap();
        assert!(!parse_vcap(&explicit_false, "", "").unwrap().encrypt);
    }

    #[test]
    fn test_load_config_from_env_file_errors() {
        let missing =
            load_config_from_env_file("/nonexistent/default-env.json", &EnvOptions::new());
        assert!(matches!(missing, Err(HdbHelperError::Io(_))));

        let dir = tempfile::tempdir().unwrap();
        let env_file = dir.path().join("default-env.json");
        fs::write(&env_file, r#"{"other": "data"}"#).unwrap();

        let no_vcap = load_config_from_env_file(&env_file, &EnvOptions::new());
        assert!(matches!(no_vcap, Err(HdbHelperError::Config(_))));
        assert!(
            no_vcap
                .unwrap_err()
                .to_string()
                .contains("no VCAP_SERVICES")
        );
    }
}
