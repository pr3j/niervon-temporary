use crate::error::LedgerError;
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// A savings goal: a named target amount and how much has accumulated
/// toward it so far.
///
/// Confirmed from the real Finwise source (`App.tsx` line 888,
/// `addSavingsGoal` line 1894): the legacy shape is genuinely just
/// `{ id, name, target, current }`, no deadline, no linked account,
/// nothing else. More importantly: `current` is *never updated by
/// anything* in the real app. There is no "contribute to goal" function
/// anywhere in the source; a goal is created at `current: 0` and stays
/// there permanently, every real legacy export will have `current: 0`
/// for every goal. This is a genuine gap in the old app, in the same
/// family as the cosmetic-only `lockedPeriods` check and the
/// never-posted bill payment journal entry.
///
/// Deliberately scoped narrow here as a result: this type restores the
/// legacy data field-for-field and adds `remaining()`/`is_reached()` as
/// pure read-only computation (the same kind of thing the old app's UI
/// would need regardless). It does *not* add a `contribute()`-style
/// method that posts against a real account, doing that well means
/// deciding how a contribution should interact with the ledger (a
/// transfer from which account? does it need its own account entirely,
/// the way `Invoice`/`Bill` use a receivable/payable account?), which is
/// new product design, not a migration decision. That's flagged here
/// rather than guessed at.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavingsGoal {
    pub id: String,
    pub name: String,
    pub target: Money,
    pub current: Money,
}

impl SavingsGoal {
    pub fn new(id: impl Into<String>, name: impl Into<String>, target: Money) -> Result<Self, LedgerError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("savings goal name cannot be empty".into()));
        }
        if target.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("savings goal target must be positive".into()));
        }
        Ok(SavingsGoal { id: id.into(), name, target, current: Money::zero(target.currency()) })
    }

    pub fn remaining(&self) -> Result<Money, LedgerError> {
        if self.current.minor_units() >= self.target.minor_units() {
            return Ok(Money::zero(self.target.currency()));
        }
        self.target.checked_sub(&self.current)
    }

    pub fn is_reached(&self) -> bool {
        self.current.minor_units() >= self.target.minor_units()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::Currency;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    #[test]
    fn rejects_blank_name_and_non_positive_target() {
        let target = Money::from_decimal_str("1000.00", usd()).unwrap();
        assert!(SavingsGoal::new("g1", "  ", target).is_err());
        assert!(SavingsGoal::new("g1", "Vacation", Money::zero(usd())).is_err());
    }

    #[test]
    fn starts_with_zero_current_and_full_amount_remaining() {
        let target = Money::from_decimal_str("1000.00", usd()).unwrap();
        let goal = SavingsGoal::new("g1", "Vacation", target).unwrap();
        assert!(goal.current.is_zero());
        assert_eq!(goal.remaining().unwrap().minor_units(), 100000);
        assert!(!goal.is_reached());
    }

    #[test]
    fn remaining_and_is_reached_reflect_current_progress() {
        let target = Money::from_decimal_str("1000.00", usd()).unwrap();
        let mut goal = SavingsGoal::new("g1", "Vacation", target).unwrap();
        goal.current = Money::from_decimal_str("400.00", usd()).unwrap();
        assert_eq!(goal.remaining().unwrap().minor_units(), 60000);
        assert!(!goal.is_reached());

        goal.current = Money::from_decimal_str("1000.00", usd()).unwrap();
        assert_eq!(goal.remaining().unwrap().minor_units(), 0);
        assert!(goal.is_reached());
    }

    #[test]
    fn overshooting_current_never_reports_negative_remaining() {
        let target = Money::from_decimal_str("1000.00", usd()).unwrap();
        let mut goal = SavingsGoal::new("g1", "Vacation", target).unwrap();
        goal.current = Money::from_decimal_str("1200.00", usd()).unwrap();
        assert_eq!(goal.remaining().unwrap().minor_units(), 0);
        assert!(goal.is_reached());
    }
}
