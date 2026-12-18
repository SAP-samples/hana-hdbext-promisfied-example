//! Error types for `hdbhelper`.

use thiserror::Error;

use crate::driver::HdbError;

/// Error type returned by all fallible `hdbhelper` operations.
#[derive(Debug, Error)]
pub enum HdbHelperError {
    /// Error from the underlying `hdbconnect` / `hdbconnect_async` driver.
    #[error("hdbhelper: HANA driver error: {0}")]
    Hdb(#[from] HdbError),

    /// Filesystem I/O error (e.g., reading `default-env.json`).
    #[error("hdbhelper: I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON parsing error (e.g., malformed `VCAP_SERVICES` or env file).
    #[error("hdbhelper: JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    /// Configuration or environment resolution error.
    #[error("hdbhelper: {0}")]
    Config(String),
}

/// Convenience result alias using [`HdbHelperError`].
pub type Result<T> = std::result::Result<T, HdbHelperError>;
