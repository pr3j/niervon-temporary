use crate::account::AccountId;
use crate::error::LedgerError;
use crate::money::Money;
use crate::transaction::Transaction;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// A bill: an obligation owed *to* a vendor, tracked against an Accounts
/// Payable account, the liability-side mirror of [`crate::invoice::Invoice`].
///
/// Where paying down an invoice increases cash (a customer pays you),
/// paying down a bill decreases cash (you pay a vendor). `record_payment`
/// reuses the exact same [`Transaction`] primitive `Invoice` does, rather
/// than hand-assembling ledger lines here, it just negates the amount to
/// match `Transaction`'s existing "negative = outflow" convention. Paying
/// a vendor is, from the cash account's own perspective, an ordinary
/// outflow, just categorized against a liability account instead of an
/// Expense account. If that composition didn't work cleanly, it would be
/// a sign `Transaction` needed a payable-specific case; the fact that it
/// does is the actual evidence the shape is right (same reasoning
/// `Invoice`'s own doc comment makes for the receivable side).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bill {
    pub id: String,
    pub vendor_id: String,
    pub amount: Money,
    pub amount_paid: Money,
    pub issue_date: NaiveDate,
    pub payable_account_id: AccountId,
    pub due_date: Option<NaiveDate>,
}

impl Bill {
    pub fn new(
        id: impl Into<String>,
        vendor_id: impl Into<String>,
        amount: Money,
        issue_date: NaiveDate,
        payable_account_id: AccountId,
    ) -> Result<Self, LedgerError> {
        if amount.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("bill amount must be positive".into()));
        }
        Ok(Bill {
            id: id.into(),
            vendor_id: vendor_id.into(),
            amount,
            amount_paid: Money::zero(amount.currency()),
            issue_date,
            payable_account_id,
            due_date: None,
        })
    }

    pub fn balance_due(&self) -> Result<Money, LedgerError> {
        self.amount.checked_sub(&self.amount_paid)
    }

    pub fn is_fully_paid(&self) -> Result<bool, LedgerError> {
        Ok(self.balance_due()?.is_zero())
    }

    /// Records a payment *against* this bill, money leaving the business
    /// to a vendor. Updates the bill's own running total *and* returns
    /// the [`Transaction`] that represents the cash movement, the same
    /// both-at-once discipline `Invoice::record_payment` follows. Rejects
    /// overpayment and non-positive amounts; the bill is left unmodified
    /// if this returns an error.
    pub fn record_payment(
        &mut self,
        payment_id: impl Into<String>,
        date: NaiveDate,
        amount: Money,
        cash_account_id: AccountId,
    ) -> Result<Transaction, LedgerError> {
        if amount.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("payment amount must be positive".into()));
        }
        let remaining = self.balance_due()?; // also catches currency mismatch on amount_paid vs amount, though both are always same-currency by construction
        if amount.currency() != remaining.currency() {
            return Err(LedgerError::CurrencyMismatch { expected: remaining.currency(), found: amount.currency() });
        }
        if amount.minor_units() > remaining.minor_units() {
            return Err(LedgerError::InvalidAmount(format!(
                "payment of {amount} exceeds remaining balance of {remaining} on bill {}",
                self.id
            )));
        }

        let outflow = Money::from_minor_units(-amount.minor_units(), amount.currency());
        let transaction = Transaction::new(
            payment_id,
            date,
            format!("Payment sent for bill {}", self.id),
            outflow, // negative = outflow: debits payable (decreases the liability), credits cash
            cash_account_id,
            self.payable_account_id.clone(),
        )?;

        // Only commit the bill's own state once the Transaction
        // construction above has already succeeded, same
        // validate-then-mutate discipline as everywhere else in this
        // crate.
        self.amount_paid = self.amount_paid.checked_add(&amount)?;

        Ok(transaction)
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

    fn ledger_with_ap_and_cash() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("cash", "1000", "Cash", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("ap", "2000", "Accounts Payable", AccountType::Liability)).unwrap();
        ledger
    }

    #[test]
    fn full_payment_marks_bill_paid_and_posts_correct_ledger_fact() {
        let mut ledger = ledger_with_ap_and_cash();
        let amount = Money::from_decimal_str("500.00", usd()).unwrap();
        let mut bill = Bill::new("bill-1", "vendor-1", amount, d(2026, 8, 1), AccountId("ap".into())).unwrap();

        let tx = bill
            .record_payment("pay-1", d(2026, 8, 24), amount, AccountId("cash".into()))
            .unwrap();

        assert!(bill.is_fully_paid().unwrap());
        assert_eq!(bill.balance_due().unwrap().minor_units(), 0);

        ledger.post(tx.into_balanced_entry().unwrap()).unwrap();
        // Cash decreased, AP decreased, exactly as a real vendor payment should.
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), -50000);
        assert_eq!(ledger.balance(&AccountId("ap".into()), usd()).minor_units(), -50000);
    }

    #[test]
    fn partial_payments_accumulate_correctly() {
        let mut ledger = ledger_with_ap_and_cash();
        let total = Money::from_decimal_str("1000.00", usd()).unwrap();
        let mut bill = Bill::new("bill-2", "vendor-1", total, d(2026, 8, 1), AccountId("ap".into())).unwrap();

        let first = Money::from_decimal_str("400.00", usd()).unwrap();
        let tx1 = bill.record_payment("pay-1", d(2026, 8, 10), first, AccountId("cash".into())).unwrap();
        ledger.post(tx1.into_balanced_entry().unwrap()).unwrap();

        assert!(!bill.is_fully_paid().unwrap());
        assert_eq!(bill.balance_due().unwrap().minor_units(), 60000);

        let second = Money::from_decimal_str("600.00", usd()).unwrap();
        let tx2 = bill.record_payment("pay-2", d(2026, 8, 20), second, AccountId("cash".into())).unwrap();
        ledger.post(tx2.into_balanced_entry().unwrap()).unwrap();

        assert!(bill.is_fully_paid().unwrap());
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), -100000);
        assert_eq!(ledger.balance(&AccountId("ap".into()), usd()).minor_units(), -100000);
    }

    #[test]
    fn overpayment_is_rejected_and_bill_state_is_untouched() {
        let total = Money::from_decimal_str("200.00", usd()).unwrap();
        let mut bill = Bill::new("bill-3", "vendor-1", total, d(2026, 8, 1), AccountId("ap".into())).unwrap();

        let too_much = Money::from_decimal_str("250.00", usd()).unwrap();
        let result = bill.record_payment("pay-1", d(2026, 8, 24), too_much, AccountId("cash".into()));

        assert!(result.is_err());
        assert_eq!(bill.amount_paid.minor_units(), 0);
        assert_eq!(bill.balance_due().unwrap().minor_units(), 20000);
    }

    #[test]
    fn zero_and_negative_payments_are_rejected() {
        let total = Money::from_decimal_str("100.00", usd()).unwrap();
        let mut bill = Bill::new("bill-4", "vendor-1", total, d(2026, 8, 1), AccountId("ap".into())).unwrap();

        assert!(bill.record_payment("p", d(2026, 8, 24), Money::zero(usd()), AccountId("cash".into())).is_err());
        let negative = Money::from_decimal_str("-10.00", usd()).unwrap();
        assert!(bill.record_payment("p", d(2026, 8, 24), negative, AccountId("cash".into())).is_err());
    }

    #[test]
    fn rejects_zero_or_negative_bill_amount() {
        assert!(Bill::new("bad", "vendor-1", Money::zero(usd()), d(2026, 8, 1), AccountId("ap".into())).is_err());
        let negative = Money::from_decimal_str("-50.00", usd()).unwrap();
        assert!(Bill::new("bad2", "vendor-1", negative, d(2026, 8, 1), AccountId("ap".into())).is_err());
    }
}
