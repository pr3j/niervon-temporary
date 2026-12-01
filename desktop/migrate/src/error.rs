use thiserror::Error;

#[derive(Debug, Error)]
pub enum MigrateError {
    /// `section` names which part of the legacy export failed to parse
    /// (e.g. `"accounts"`, `"loans"`), one variant covering every legacy
    /// JSON blob rather than a near-identical `BadXJson` variant added
    /// each time a new entity type gets a migration path.
    #[error("could not parse legacy {section} JSON: {source}")]
    BadJson { section: &'static str, source: serde_json::Error },

    #[error(transparent)]
    Storage(#[from] niervon_storage::StorageError),
}
