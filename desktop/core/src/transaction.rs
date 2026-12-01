use crate::account::AccountId;
use crate::error::LedgerError;
use crate::ledger::{BalancedEntry, EntrySide, JournalLine};
use crate::money::Money;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// A `Transaction` is the everyday, single-account-perspective record a
/// person actually enters: "−$50.00 Groceries, from Checking". It is
/// deliberately *not* itself the authoritative ledger fact, it converts,
/// deterministically, into a [`BalancedEntry`] against a category account.
/// This resolves the open question from the Phase 2 notes: Transaction and
/// BalancedEntry are two representations of the same fact, not two
/// independent sources of truth. There is exactly one path from one to the
/// other, and it lives here rather than being reimplemented per client.
///
/// Sign convention matches what a person expects: negative = money leaving
/// the account (expense/outflow), positive = money arriving (income/inflow).
/// Zero-amount transactions are rejected, they aren't a fact about money
/// moving, so they don't get to become one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: String,
    pub date: NaiveDate,
    pub description: String,
    /// Signed: negative = outflow, positive = inflow.
    pub amount: Money,
    /// The account the money actually moved through (e.g. a checking account).
    pub account_id: AccountId,
    pub category_account_id: AccountId,
    pub notes: Option<String>,
}

impl Transaction {
    pub fn new(
        id: impl Into<String>,
        date: NaiveDate,
        description: impl Into<String>,
        amount: Money,
        account_id: AccountId,
        category_account_id: AccountId,
    ) -> Result<Self, LedgerError> {
        if amount.is_zero() {
            return Err(LedgerError::InvalidAmount("transaction amount cannot be zero".into()));
        }
        Ok(Transaction {
            id: id.into(),
            date,
            description: description.into(),
            amount,
            account_id,
            category_account_id,
            notes: None,
        })
    }

    /// Convert this transaction into the [`BalancedEntry`] it represents.
    ///
    /// Outflow (amount < 0): Debit category account, Credit source account;
    /// this is correct double-entry regardless of whether the category is
    /// typed as an Expense account (increasing an expense is a debit) or
    /// something else, because we're applying the same two-sided rule
    /// uniformly rather than special-casing account types here. Inflow
    /// mirrors it: Debit source account, Credit category account.
    pub fn into_balanced_entry(&self) -> Result<BalancedEntry, LedgerError> {
        let magnitude = if self.amount.minor_units() < 0 {
            Money::from_minor_units(-self.amount.minor_units(), self.amount.currency())
        } else {
            self.amount
        };

        let lines = if self.amount.minor_units() < 0 {
            vec![
                JournalLine { account_id: self.category_account_id.clone(), side: EntrySide::Debit(magnitude) },
                JournalLine { account_id: self.account_id.clone(), side: EntrySide::Credit(magnitude) },
            ]
        } else {
            vec![
                JournalLine { account_id: self.account_id.clone(), side: EntrySide::Debit(magnitude) },
                JournalLine { account_id: self.category_account_id.clone(), side: EntrySide::Credit(magnitude) },
            ]
        };

        BalancedEntry::try_new(self.id.clone(), self.date, self.description.clone(), None, lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountType};
    use crate::currency::Currency;
    use crate::ledger::Ledger;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn ledger_with_checking_and_groceries() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("groceries", "5010", "Groceries", AccountType::Expense)).unwrap();
        ledger.add_account(Account::new("salary", "4010", "Salary", AccountType::Revenue)).unwrap();
        ledger
    }

    #[test]
    fn expense_transaction_debits_expense_credits_checking() {
        let mut ledger = ledger_with_checking_and_groceries();
        let amount = Money::from_decimal_str("-52.30", usd()).unwrap();
        let tx = Transaction::new(
            "tx-1", d(2026, 8, 24), "Grocery run", amount,
            AccountId("checking".into()), AccountId("groceries".into()),
        ).unwrap();

        ledger.post(tx.into_balanced_entry().unwrap()).unwrap();

        assert_eq!(ledger.balance(&AccountId("checking".into()), usd()).minor_units(), -5230);
        assert_eq!(ledger.balance(&AccountId("groceries".into()), usd()).minor_units(), 5230);
    }

    #[test]
    fn income_transaction_debits_checking_credits_revenue() {
        let mut ledger = ledger_with_checking_and_groceries();
        let amount = Money::from_decimal_str("2000.00", usd()).unwrap();
        let tx = Transaction::new(
            "tx-2", d(2026, 8, 24), "Paycheck", amount,
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();

        ledger.post(tx.into_balanced_entry().unwrap()).unwrap();

        assert_eq!(ledger.balance(&AccountId("checking".into()), usd()).minor_units(), 200000);
        assert_eq!(ledger.balance(&AccountId("salary".into()), usd()).minor_units(), 200000);
    }

    #[test]
    fn zero_amount_transaction_is_rejected_at_construction() {
        let zero = Money::zero(usd());
        let result = Transaction::new(
            "tx-3", d(2026, 8, 24), "Nothing happened", zero,
            AccountId("checking".into()), AccountId("groceries".into()),
        );
        assert!(matches!(result, Err(LedgerError::InvalidAmount(_))));
    }

    #[test]
    fn mixed_income_and_expenses_still_balance_globally() {
        let mut ledger = ledger_with_checking_and_groceries();
        let paycheck = Transaction::new(
            "tx-a", d(2026, 8, 24), "Paycheck",
            Money::from_decimal_str("3000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let rent = Transaction::new(
            "tx-b", d(2026, 8, 25), "Rent",
            Money::from_decimal_str("-1200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("groceries".into()),
        ).unwrap();

        ledger.post(paycheck.into_balanced_entry().unwrap()).unwrap();
        ledger.post(rent.into_balanced_entry().unwrap()).unwrap();

        let (debits, credits) = ledger.trial_balance()[&usd()];
        assert_eq!(debits, credits);
        assert_eq!(ledger.balance(&AccountId("checking".into()), usd()).minor_units(), 180000);
    }
}
