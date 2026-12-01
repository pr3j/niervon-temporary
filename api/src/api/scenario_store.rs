//! Scenario sidecar persistence.
//!
//! `niervon-storage` deliberately has no scenarios table — a scenario is a
//! hypothetical copy of ledger *state*, not a real accounting fact, and the
//! storage crate's schema only persists facts. But a mobile app restarting
//! between two sessions must not lose its saved what-if plans, so this
//! module keeps them in a small JSON sidecar file next to each entity's
//! own SQLite database (`<db_filename>.scenarios.json`).
//!
//! What is persisted is deliberately *not* a serialized `Ledger` clone —
//! that would freeze the baseline forever, growing staler with every real
//! transaction the user records. Each scenario stores only the list of
//! hypothetical transactions applied on top of the baseline; every read
//! (`getScenarioPosition`, `getScenarioAccountDiff`) rebuilds the scenario
//! fresh from the *current* real ledger plus those stored hypothetical
//! transactions, so a scenario always answers "what would today's books
//! look like if these things had happened," not "what did the books look
//! like the day I made this scenario."

use serde::{Deserialize, Serialize};

/// One hypothetical transaction applied to a scenario. Shape mirrors the
/// bridge surface `apply_transaction_to_scenario` takes — flat fields, a
/// signed `amountMinorUnits` (negative = outflow, same convention as
/// `niervon_core::Transaction`), and dates as "YYYY-MM-DD" strings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioTransactionRecord {
    pub id: String,
    pub date: String,
    pub description: String,
    pub amountMinorUnits: i64,
    pub accountId: String,
    pub categoryAccountId: String,
}

/// One saved scenario: its display name and the hypothetical
/// transactions applied on top of the *live* ledger baseline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub transactions: Vec<ScenarioTransactionRecord>,
}

/// The whole sidecar file. `default` on `scenarios` keeps an empty file
/// (`{}`) loadable — the same forward-safe shape the entity registry uses.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScenarioFile {
    #[serde(default)]
    pub scenarios: Vec<ScenarioRecord>,
}

/// Sits next to each entity's own database file: `personal.db` →
/// `personal.db.scenarios.json`. Same directory, so backing up or deleting
/// an entity's data folder carries the scenarios with it — no separate,
/// easy-to-orphan storage location.
pub fn scenario_path(baseDir: &str, dbFilename: &str) -> String {
    format!("{baseDir}/{dbFilename}.scenarios.json")
}

/// `Ok(default)` on a missing file (first ever scenario) — but any
/// *malformed* existing file is an error, not silently discarded data.
pub fn load(path: &str) -> Result<ScenarioFile, std::io::Error> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ScenarioFile::default()),
        Err(e) => Err(e),
    }
}

/// Rewrites the whole sidecar from the freshly-modified in-memory scenario
/// list — small data, atomic-enough failure mode (a half-written file fails
/// the next `load` loudly rather than silently corrupting a "real" record,
/// which is exactly where the sidecar's risk belongs).
pub fn save(path: &str, file: &ScenarioFile) -> Result<(), std::io::Error> {
    std::fs::write(path, serde_json::to_string_pretty(file)?)
}
