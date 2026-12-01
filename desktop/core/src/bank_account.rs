use crate::error::LedgerError;
use crate::money::Money;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A manually-tracked reference to an external bank account's balance, 
/// "what I believe my bank says my balance is," not a synced or
/// integrated account.
///
/// Confirmed from the real Finwise source: `syncBankAccount` (`App.tsx`,
/// ~line 2216) does nothing but show a "Syncing with bank..." toast,
/// wait two seconds, then show "Bank sync complete!", no data changes
/// at all. `startBankFeed` is the same kind of thing: a comment right in
/// the code reads "In real app, this would fetch from bank API," and
/// what it actually does is post a "No new transactions" notification
/// every sixty seconds, forever, regardless of anything real. Neither is
/// genuine functionality, so neither is ported here, building a "sync"
/// method that still doesn't talk to a real bank would just be the same
/// fakeness with better prose (master-prompt §47: no mock functionality
/// presented as real).
///
/// `balance` is instead exactly the kind of number
/// [`crate::reconciliation::reconcile`]'s `statement_ending_balance`
/// parameter already expects, a manually-entered reference point to
/// check the ledger against, not a value the ledger derives anything
/// from or that derives anything on its own.
///
/// `last_updated` deliberately doesn't keep the legacy field's name
/// (`lastSynced`), nothing here ever syncs, so calling it that would
/// carry the same misleading implication forward. It only ever records
/// when the balance was last hand-edited.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankAccount {
    pub id: String,
    pub name: String,
    pub balance: Money,
    pub last_updated: DateTime<Utc>,
}

impl BankAccount {
    /// No validation on `balance`'s sign, unlike `Bill`/`Invoice`/
    /// `SavingsGoal`, this isn't a claim or a target, it's a plain fact,
    /// and a real bank balance can legitimately be negative (overdraft)
    /// or zero.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        balance: Money,
        last_updated: DateTime<Utc>,
    ) -> Result<Self, LedgerError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("bank account name cannot be empty".into()));
        }
        Ok(BankAccount { id: id.into(), name, balance, last_updated })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::Currency;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc)
    }

    #[test]
    fn rejects_blank_name() {
        let balance = Money::from_decimal_str("100.00", usd()).unwrap();
        assert!(BankAccount::new("b1", "   ", balance, now()).is_err());
    }

    #[test]
    fn accepts_zero_balance() {
        let account = BankAccount::new("b1", "Checking", Money::zero(usd()), now()).unwrap();
        assert!(account.balance.is_zero());
    }

    #[test]
    fn accepts_negative_balance_for_overdrafts() {
        let overdrawn = Money::from_decimal_str("-45.00", usd()).unwrap();
        let account = BankAccount::new("b1", "Checking", overdrawn, now()).unwrap();
        assert_eq!(account.balance.minor_units(), -4500);
    }
}
