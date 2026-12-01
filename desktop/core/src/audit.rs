use crate::error::LedgerError;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::str::FromStr;

/// Per master-prompt §33: "Track: creation, modification, deletion,
/// approval, reconciliation, categorization, rule execution, important
/// configuration changes. For important records, preserve before/after
/// values." Each variant here corresponds to a shape of before/after state
/// that actually makes sense, enforced at construction in
/// [`AuditEntry::record`], not left to the caller to get right by
/// convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditAction {
    Created,
    Modified,
    Deleted,
    Approved,
    Reconciled,
    Categorized,
    RuleExecuted,
    ConfigChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unrecognized audit action: {0:?}")]
pub struct ParseAuditActionError(String);

impl AuditAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuditAction::Created => "created",
            AuditAction::Modified => "modified",
            AuditAction::Deleted => "deleted",
            AuditAction::Approved => "approved",
            AuditAction::Reconciled => "reconciled",
            AuditAction::Categorized => "categorized",
            AuditAction::RuleExecuted => "rule_executed",
            AuditAction::ConfigChanged => "config_changed",
        }
    }
}

impl FromStr for AuditAction {
    type Err = ParseAuditActionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "created" => Ok(AuditAction::Created),
            "modified" => Ok(AuditAction::Modified),
            "deleted" => Ok(AuditAction::Deleted),
            "approved" => Ok(AuditAction::Approved),
            "reconciled" => Ok(AuditAction::Reconciled),
            "categorized" => Ok(AuditAction::Categorized),
            "rule_executed" => Ok(AuditAction::RuleExecuted),
            "config_changed" => Ok(AuditAction::ConfigChanged),
            _ => Err(ParseAuditActionError(s.to_string())),
        }
    }
}

/// One audit record. `before`/`after` are JSON, deliberately generic
/// rather than a per-entity-type audit struct for every domain type in
/// this crate, since every domain type here already derives `Serialize`.
/// This trades a small amount of type safety (a `before` blob isn't
/// statically known to be a `Transaction` vs an `Account`) for genuinely
/// not needing a parallel audit variant hand-written for every present
/// and future entity type.
#[derive(Debug, Clone)]
pub struct AuditEntry {
    pub id: String,
    /// A real timestamp, not a `NaiveDate`, an audit trail needs to
    /// order same-day events and record *when*, in a precise sense,
    /// something happened, which is a different concern from the
    /// financial-event dates (`NaiveDate`) used everywhere else in this
    /// crate. Deliberately not reusing that type here.
    pub timestamp: DateTime<Utc>,
    /// Owned, not `&'static str`, an early version of this type used
    /// `&'static str`, which reads fine until you try to load a stored
    /// entry back from a database: a `String` read at runtime can never
    /// become `&'static str` without leaking memory. Found immediately
    /// while building storage persistence for this type, fixed at the
    /// source rather than worked around at the storage layer.
    pub entity_type: String,
    pub entity_id: String,
    pub action: AuditAction,
    pub actor: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub reason: Option<String>,
}

/// Validates that a before/after pair's *presence* (not their content, 
/// that's opaque JSON at this point) matches what `action` means. Shared
/// by [`AuditEntry::record`] (building a fresh entry, serializing a
/// concrete `T`) and [`AuditEntry::from_raw_parts`] (reconstructing an
/// entry from already-serialized JSON read back from storage) so the
/// rule is defined in exactly one place regardless of which path an
/// entry came from.
fn validate_action_shape(action: AuditAction, has_before: bool, has_after: bool) -> Result<(), LedgerError> {
    match action {
        AuditAction::Created if has_before => {
            Err(LedgerError::InvalidAmount("a Created entry cannot have a before-state".into()))
        }
        AuditAction::Deleted if has_after => {
            Err(LedgerError::InvalidAmount("a Deleted entry cannot have an after-state".into()))
        }
        AuditAction::Created if !has_after => {
            Err(LedgerError::InvalidAmount("a Created entry must have an after-state".into()))
        }
        AuditAction::Deleted if !has_before => {
            Err(LedgerError::InvalidAmount("a Deleted entry must have a before-state".into()))
        }
        AuditAction::Modified
        | AuditAction::Approved
        | AuditAction::Reconciled
        | AuditAction::Categorized
        | AuditAction::RuleExecuted
        | AuditAction::ConfigChanged
            if !has_before || !has_after =>
        {
            Err(LedgerError::InvalidAmount(format!(
                "a {:?} entry requires both a before-state and an after-state",
                action.as_str()
            )))
        }
        _ => Ok(()),
    }
}

impl AuditEntry {
    /// Records a change, validating that `before`/`after` actually match
    /// what `action` means: a `Created` entry has no meaningful "before"
    /// state, a `Deleted` entry has no meaningful "after" state, and
    /// everything else needs both, so the audit trail itself can't be
    /// constructed into a self-contradictory shape (a "Created" entry
    /// that also claims a prior state, for instance).
    #[allow(clippy::too_many_arguments)]
    pub fn record<T: Serialize>(
        id: impl Into<String>,
        timestamp: DateTime<Utc>,
        entity_type: impl Into<String>,
        entity_id: impl Into<String>,
        action: AuditAction,
        actor: impl Into<String>,
        before: Option<&T>,
        after: Option<&T>,
        reason: Option<String>,
    ) -> Result<Self, LedgerError> {
        validate_action_shape(action, before.is_some(), after.is_some())?;

        let to_json = |v: Option<&T>| -> Result<Option<String>, LedgerError> {
            v.map(serde_json::to_string).transpose().map_err(|e| LedgerError::InvalidAmount(format!("failed to serialize audit state: {e}")))
        };

        Ok(AuditEntry {
            id: id.into(),
            timestamp,
            entity_type: entity_type.into(),
            entity_id: entity_id.into(),
            action,
            actor: actor.into(),
            before: to_json(before)?,
            after: to_json(after)?,
            reason,
        })
    }

    /// Reconstructs an entry from already-serialized JSON, what storage
    /// loading needs, since the original concrete type behind a stored
    /// `before`/`after` blob isn't statically known at the storage layer
    /// (that's the whole trade-off of making these generic JSON in the
    /// first place). Applies the exact same shape validation `record`
    /// does, via the shared `validate_action_shape`, so a hand-corrupted
    /// row, say, a `Created` entry with a `before` value someone added
    /// directly via SQL, fails to load with a clear error instead of
    /// silently reconstructing a self-contradictory entry.
    #[allow(clippy::too_many_arguments)]
    pub fn from_raw_parts(
        id: impl Into<String>,
        timestamp: DateTime<Utc>,
        entity_type: impl Into<String>,
        entity_id: impl Into<String>,
        action: AuditAction,
        actor: impl Into<String>,
        before: Option<String>,
        after: Option<String>,
        reason: Option<String>,
    ) -> Result<Self, LedgerError> {
        validate_action_shape(action, before.is_some(), after.is_some())?;
        Ok(AuditEntry {
            id: id.into(),
            timestamp,
            entity_type: entity_type.into(),
            entity_id: entity_id.into(),
            action,
            actor: actor.into(),
            before,
            after,
            reason,
        })
    }
}

/// An append-only sequence of audit entries. "Append-only" isn't a
/// convention here, there is deliberately no `remove` or `modify` method
/// on this type. An audit trail that can be edited after the fact isn't
/// one; per §33's own closing line, "the audit system should itself be
/// trustworthy."
#[derive(Debug, Clone, Default)]
pub struct AuditLog {
    entries: Vec<AuditEntry>,
}

impl AuditLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, entry: AuditEntry) {
        self.entries.push(entry);
    }

    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }

    /// The full history for one specific record, "what happened to this
    /// transaction, in order", which is the actual shape an audit trail
    /// needs to answer, not just a flat undifferentiated log.
    pub fn history_for(&self, entity_type: &str, entity_id: &str) -> Vec<&AuditEntry> {
        self.entries
            .iter()
            .filter(|e| e.entity_type == entity_type && e.entity_id == entity_id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct DummyTransaction {
        amount_cents: i64,
        category: String,
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc)
    }

    #[test]
    fn created_entry_has_after_state_only_and_it_deserializes_back_exactly() {
        let tx = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        let entry = AuditEntry::record(
            "audit-1", now(), "Transaction", "tx-1", AuditAction::Created, "user-1",
            None, Some(&tx), None,
        ).unwrap();

        assert!(entry.before.is_none());
        let after: DummyTransaction = serde_json::from_str(entry.after.as_ref().unwrap()).unwrap();
        assert_eq!(after, tx);
    }

    #[test]
    fn modified_entry_preserves_both_before_and_after_exactly() {
        let before = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        let after = DummyTransaction { amount_cents: 6000, category: "Dining".into() };
        let entry = AuditEntry::record(
            "audit-2", now(), "Transaction", "tx-1", AuditAction::Modified, "user-1",
            Some(&before), Some(&after), Some("corrected miscategorized dining expense".into()),
        ).unwrap();

        let deserialized_before: DummyTransaction = serde_json::from_str(entry.before.as_ref().unwrap()).unwrap();
        let deserialized_after: DummyTransaction = serde_json::from_str(entry.after.as_ref().unwrap()).unwrap();
        assert_eq!(deserialized_before, before);
        assert_eq!(deserialized_after, after);
        assert_eq!(entry.reason.as_deref(), Some("corrected miscategorized dining expense"));
    }

    #[test]
    fn deleted_entry_has_before_state_only() {
        let tx = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        let entry = AuditEntry::record(
            "audit-3", now(), "Transaction", "tx-1", AuditAction::Deleted, "user-1",
            Some(&tx), None, Some("duplicate entry".into()),
        ).unwrap();
        assert!(entry.after.is_none());
        assert!(entry.before.is_some());
    }

    #[test]
    fn a_created_entry_claiming_a_before_state_is_rejected() {
        let tx = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        let result = AuditEntry::record(
            "bad", now(), "Transaction", "tx-1", AuditAction::Created, "user-1",
            Some(&tx), Some(&tx), None,
        );
        assert!(result.is_err());
    }

    #[test]
    fn a_deleted_entry_claiming_an_after_state_is_rejected() {
        let tx = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        let result = AuditEntry::record(
            "bad", now(), "Transaction", "tx-1", AuditAction::Deleted, "user-1",
            Some(&tx), Some(&tx), None,
        );
        assert!(result.is_err());
    }

    #[test]
    fn a_modified_entry_missing_either_side_is_rejected() {
        let tx = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        assert!(AuditEntry::record::<DummyTransaction>(
            "bad1", now(), "Transaction", "tx-1", AuditAction::Modified, "user-1", None, Some(&tx), None,
        ).is_err());
        assert!(AuditEntry::record::<DummyTransaction>(
            "bad2", now(), "Transaction", "tx-1", AuditAction::Modified, "user-1", Some(&tx), None, None,
        ).is_err());
    }

    #[test]
    fn audit_log_is_append_only_and_filters_history_per_entity() {
        let tx1_v1 = DummyTransaction { amount_cents: 5000, category: "Groceries".into() };
        let tx1_v2 = DummyTransaction { amount_cents: 5500, category: "Groceries".into() };
        let tx2 = DummyTransaction { amount_cents: 200, category: "Coffee".into() };

        let mut log = AuditLog::new();
        log.record(AuditEntry::record("a1", now(), "Transaction", "tx-1", AuditAction::Created, "user-1", None, Some(&tx1_v1), None).unwrap());
        log.record(AuditEntry::record("a2", now(), "Transaction", "tx-2", AuditAction::Created, "user-1", None, Some(&tx2), None).unwrap());
        log.record(AuditEntry::record("a3", now(), "Transaction", "tx-1", AuditAction::Modified, "user-1", Some(&tx1_v1), Some(&tx1_v2), Some("fixed amount".into())).unwrap());

        assert_eq!(log.entries().len(), 3);
        let tx1_history = log.history_for("Transaction", "tx-1");
        assert_eq!(tx1_history.len(), 2);
        assert_eq!(tx1_history[0].action, AuditAction::Created);
        assert_eq!(tx1_history[1].action, AuditAction::Modified);

        let tx2_history = log.history_for("Transaction", "tx-2");
        assert_eq!(tx2_history.len(), 1);
    }
}
