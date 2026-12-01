use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("stored data failed a core invariant on load: {0}")]
    CoreRejected(#[from] niervon_core::LedgerError),

    #[error("stored currency code is invalid: {0}")]
    BadCurrency(String),

    #[error("stored account type is unrecognized: {0}")]
    BadAccountType(String),

    #[error("stored entry side is unrecognized: {0}")]
    BadEntrySide(String),

    #[error("stored date is not valid ISO format (YYYY-MM-DD): {0}")]
    BadDate(String),

    #[error("stored frequency is unrecognized: {0}")]
    BadFrequency(String),

    #[error("stored audit action is unrecognized: {0}")]
    BadAuditAction(String),

    #[error("stored document type is unrecognized: {0}")]
    BadDocumentType(String),

    #[error("stored inbox priority is unrecognized: {0}")]
    BadInboxPriority(String),

    #[error("stored JSON could not be parsed: {0}")]
    BadJson(#[from] serde_json::Error),
}
