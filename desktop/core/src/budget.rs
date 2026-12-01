use crate::account::AccountId;
use crate::error::LedgerError;
use crate::health::{HealthMetric, HEALTH_ENGINE_VERSION};
use crate::ledger::Ledger;
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// A budget: a target ceiling on spending in one category account.
///
/// Confirmed from the real Finwise source (`App.tsx` line 923,
/// `budgets: Map<string, number>`; `addBudget`/`getBudgetProgress`,
/// lines ~1876, ~1887): the legacy version is real, correctly
/// implemented tracking, not a fake or buggy feature, worth building
/// as real behavior, not just restoring as inert data. Two things are
/// genuinely different here, both improvements rather than gaps:
/// - Legacy `getBudgetProgress` only ever scans the plain `transactions`
///   array for a matching `category` string. Here, `category_account_id`
///   is checked against the account's real ledger balance
///   ([`Ledger::balance`]), which reflects *every* posting to that
///   account regardless of source, a plain transaction, a manual
///   journal entry, a bill payment, not just one of several ways
///   spending can land in a category in the legacy data model.
/// - Legacy budgets have no period at all: `getBudgetProgress` sums
///   every matching transaction ever recorded, with no date range. This
///   type doesn't invent one either, see `savings_rate`'s doc comment
///   for the same reasoning: this crate has no real period-scoping yet
///   (a genuinely open, separate gap), so `progress` reflects the
///   account's *entire* balance, exactly as honest about its own scope
///   as the legacy version was, not silently assumed to mean "this
///   month."
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    pub id: String,
    pub category_account_id: AccountId,
    pub amount: Money,
}

impl Budget {
    pub fn new(id: impl Into<String>, category_account_id: AccountId, amount: Money) -> Result<Self, LedgerError> {
        if amount.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("budget amount must be positive".into()));
        }
        Ok(Budget { id: id.into(), category_account_id, amount })
    }

    /// How much of this budget has been used, as a [`HealthMetric`], the
    /// same traceable-calculation shape `debt_to_asset_ratio`/
    /// `savings_rate` already use, not a bespoke ad-hoc struct just for
    /// budgets. `value` is a plain ratio (`spent / budgeted`), matching
    /// those two, not a legacy-style pre-multiplied percentage. A
    /// caller decides how to display it.
    pub fn progress(&self, ledger: &Ledger) -> HealthMetric {
        let spent = ledger.balance(&self.category_account_id, self.amount.currency());
        let value = spent.minor_units() as f64 / self.amount.minor_units() as f64;
        HealthMetric {
            name: "budget_progress",
            formula: "spent / budgeted",
            inputs: vec![("budgeted", self.amount.to_string()), ("spent", spent.to_string())],
            value,
            engine_version: HEALTH_ENGINE_VERSION,
        }
    }

    /// Budgeted amount minus what's actually been spent. Genuinely
    /// negative when over budget, that's meaningful information (how
    /// far over), not clamped to zero the way e.g. `Bill::balance_due`
    /// clamps a fully-paid bill, because "over budget by $40" and
    /// "exactly on budget" are different facts a caller needs to tell
    /// apart.
    pub fn remaining(&self, ledger: &Ledger) -> Result<Money, LedgerError> {
        let spent = ledger.balance(&self.category_account_id, self.amount.currency());
        self.amount.checked_sub(&spent)
    }

    pub fn is_over_budget(&self, ledger: &Ledger) -> bool {
        let spent = ledger.balance(&self.category_account_id, self.amount.currency());
        spent.minor_units() > self.amount.minor_units()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountType};
    use crate::currency::Currency;
    use crate::transaction::Transaction;
    use chrono::NaiveDate;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn ledger_with_dining_budget_accounts() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("dining", "5200", "Dining", AccountType::Expense)).unwrap();
        ledger
    }

    #[test]
    fn rejects_zero_or_negative_budget_amount() {
        assert!(Budget::new("b1", AccountId("dining".into()), Money::zero(usd())).is_err());
        let negative = Money::from_decimal_str("-10.00", usd()).unwrap();
        assert!(Budget::new("b1", AccountId("dining".into()), negative).is_err());
    }

    #[test]
    fn progress_reflects_the_real_ledger_balance_not_a_separate_running_total() {
        let mut ledger = ledger_with_dining_budget_accounts();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("400.00", usd()).unwrap()).unwrap();

        let lunch = Transaction::new(
            "tx-1", d(2026, 8, 5), "Lunch",
            Money::from_decimal_str("-150.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(lunch.into_balanced_entry().unwrap()).unwrap();

        let progress = budget.progress(&ledger);
        assert_eq!(progress.value, 0.375); // 150/400
        assert!(!budget.is_over_budget(&ledger));
        assert_eq!(budget.remaining(&ledger).unwrap().minor_units(), 25000); // 400 - 150
    }

    #[test]
    fn over_budget_reports_a_genuinely_negative_remaining_amount() {
        let mut ledger = ledger_with_dining_budget_accounts();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("100.00", usd()).unwrap()).unwrap();

        let dinner = Transaction::new(
            "tx-1", d(2026, 8, 5), "Dinner",
            Money::from_decimal_str("-140.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(dinner.into_balanced_entry().unwrap()).unwrap();

        assert!(budget.is_over_budget(&ledger));
        assert_eq!(budget.remaining(&ledger).unwrap().minor_units(), -4000); // 100 - 140
        assert_eq!(budget.progress(&ledger).value, 1.4);
    }

    #[test]
    fn progress_counts_spending_from_any_posting_source_not_just_plain_transactions() {
        // The confirmed legacy limitation this improves on: a manual
        // journal entry categorized to the same account counts too,
        // where the old app's transactions-array-only scan would have
        // missed it entirely.
        use crate::ledger::{BalancedEntry, EntrySide, JournalLine};

        let mut ledger = ledger_with_dining_budget_accounts();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("200.00", usd()).unwrap()).unwrap();

        let amount = Money::from_decimal_str("75.00", usd()).unwrap();
        let manual_entry = BalancedEntry::try_new(
            "je-1", d(2026, 8, 10), "Manual dining correction", None,
            vec![
                JournalLine { account_id: AccountId("dining".into()), side: EntrySide::Debit(amount) },
                JournalLine { account_id: AccountId("checking".into()), side: EntrySide::Credit(amount) },
            ],
        ).unwrap();
        ledger.post(manual_entry).unwrap();

        assert_eq!(budget.remaining(&ledger).unwrap().minor_units(), 12500); // 200 - 75
    }

    #[test]
    fn zero_spending_shows_full_amount_remaining_and_zero_progress() {
        let ledger = ledger_with_dining_budget_accounts();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("300.00", usd()).unwrap()).unwrap();
        assert_eq!(budget.progress(&ledger).value, 0.0);
        assert_eq!(budget.remaining(&ledger).unwrap().minor_units(), 30000);
        assert!(!budget.is_over_budget(&ledger));
    }
}
