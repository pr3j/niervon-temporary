use crate::account::AccountId;
use crate::error::LedgerError;
use crate::money::Money;
use crate::transaction::Transaction;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// An invoice: a claim on a customer for `amount`, tracked against an
/// Accounts Receivable account. Unlike `Customer`, an invoice is *not*
/// purely a plain record, recording a payment against it is a real
/// financial event, and it has to produce an actual ledger fact, not just
/// update a cached field.
///
/// The interesting design point this type settles: rather than inventing a
/// new ledger primitive for "invoice payment," `record_payment` just
/// constructs a [`Transaction`], the exact same type a person's everyday
/// bank transaction uses, with the invoice's receivable account standing
/// in as the "category." Cash increases (debit), receivable decreases
/// (credit). If this *didn't* compose cleanly with what already exists,
/// that would be a sign `Transaction` was designed too narrowly; the fact
/// that it does is the actual proof the core's shape is right, not an
/// assertion in a doc.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invoice {
    pub id: String,
    pub customer_id: String,
    pub amount: Money,
    pub amount_paid: Money,
    pub issue_date: NaiveDate,
    pub receivable_account_id: AccountId,
    pub due_date: Option<NaiveDate>,
}

impl Invoice {
    pub fn new(
        id: impl Into<String>,
        customer_id: impl Into<String>,
        amount: Money,
        issue_date: NaiveDate,
        receivable_account_id: AccountId,
    ) -> Result<Self, LedgerError> {
        if amount.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("invoice amount must be positive".into()));
        }
        Ok(Invoice {
            id: id.into(),
            customer_id: customer_id.into(),
            amount,
            amount_paid: Money::zero(amount.currency()),
            issue_date,
            receivable_account_id,
            due_date: None,
        })
    }

    pub fn balance_due(&self) -> Result<Money, LedgerError> {
        self.amount.checked_sub(&self.amount_paid)
    }

    pub fn is_fully_paid(&self) -> Result<bool, LedgerError> {
        Ok(self.balance_due()?.is_zero())
    }

    /// Records a payment against this invoice. Updates the invoice's own
    /// running total *and* returns the [`Transaction`] that represents the
    /// cash movement, deliberately both at once, in one call, rather than
    /// two independent steps a caller could apply one of and forget the
    /// other. Rejects overpayment and non-positive amounts; the invoice is
    /// left unmodified if this returns an error.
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
                "payment of {amount} exceeds remaining balance of {remaining} on invoice {}",
                self.id
            )));
        }

        let transaction = Transaction::new(
            payment_id,
            date,
            format!("Payment received for invoice {}", self.id),
            amount, // positive = inflow: debits cash, credits receivable
            cash_account_id,
            self.receivable_account_id.clone(),
        )?;

        // Only commit the invoice's own state once the Transaction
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

    fn ledger_with_ar_and_cash() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("cash", "1000", "Cash", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        ledger
    }

    #[test]
    fn full_payment_marks_invoice_paid_and_posts_correct_ledger_fact() {
        let mut ledger = ledger_with_ar_and_cash();
        let amount = Money::from_decimal_str("500.00", usd()).unwrap();
        let mut invoice = Invoice::new("inv-1", "cust-1", amount, d(2026, 8, 1), AccountId("ar".into())).unwrap();

        let tx = invoice
            .record_payment("pay-1", d(2026, 8, 24), amount, AccountId("cash".into()))
            .unwrap();

        assert!(invoice.is_fully_paid().unwrap());
        assert_eq!(invoice.balance_due().unwrap().minor_units(), 0);

        ledger.post(tx.into_balanced_entry().unwrap()).unwrap();
        // Cash increased, AR decreased, exactly as a real payment should.
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), 50000);
        assert_eq!(ledger.balance(&AccountId("ar".into()), usd()).minor_units(), -50000);
    }

    #[test]
    fn partial_payments_accumulate_correctly() {
        let mut ledger = ledger_with_ar_and_cash();
        let total = Money::from_decimal_str("1000.00", usd()).unwrap();
        let mut invoice = Invoice::new("inv-2", "cust-1", total, d(2026, 8, 1), AccountId("ar".into())).unwrap();

        let first = Money::from_decimal_str("400.00", usd()).unwrap();
        let tx1 = invoice.record_payment("pay-1", d(2026, 8, 10), first, AccountId("cash".into())).unwrap();
        ledger.post(tx1.into_balanced_entry().unwrap()).unwrap();

        assert!(!invoice.is_fully_paid().unwrap());
        assert_eq!(invoice.balance_due().unwrap().minor_units(), 60000);

        let second = Money::from_decimal_str("600.00", usd()).unwrap();
        let tx2 = invoice.record_payment("pay-2", d(2026, 8, 20), second, AccountId("cash".into())).unwrap();
        ledger.post(tx2.into_balanced_entry().unwrap()).unwrap();

        assert!(invoice.is_fully_paid().unwrap());
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), 100000);
        assert_eq!(ledger.balance(&AccountId("ar".into()), usd()).minor_units(), -100000);
    }

    #[test]
    fn overpayment_is_rejected_and_invoice_state_is_untouched() {
        let total = Money::from_decimal_str("200.00", usd()).unwrap();
        let mut invoice = Invoice::new("inv-3", "cust-1", total, d(2026, 8, 1), AccountId("ar".into())).unwrap();

        let too_much = Money::from_decimal_str("250.00", usd()).unwrap();
        let result = invoice.record_payment("pay-1", d(2026, 8, 24), too_much, AccountId("cash".into()));

        assert!(result.is_err());
        // Nothing should have been recorded, the invoice must be exactly
        // as it was before the failed call.
        assert_eq!(invoice.amount_paid.minor_units(), 0);
        assert_eq!(invoice.balance_due().unwrap().minor_units(), 20000);
    }

    #[test]
    fn zero_and_negative_payments_are_rejected() {
        let total = Money::from_decimal_str("100.00", usd()).unwrap();
        let mut invoice = Invoice::new("inv-4", "cust-1", total, d(2026, 8, 1), AccountId("ar".into())).unwrap();

        assert!(invoice.record_payment("p", d(2026, 8, 24), Money::zero(usd()), AccountId("cash".into())).is_err());
        let negative = Money::from_decimal_str("-10.00", usd()).unwrap();
        assert!(invoice.record_payment("p", d(2026, 8, 24), negative, AccountId("cash".into())).is_err());
    }

    #[test]
    fn rejects_zero_or_negative_invoice_amount() {
        assert!(Invoice::new("bad", "cust-1", Money::zero(usd()), d(2026, 8, 1), AccountId("ar".into())).is_err());
        let negative = Money::from_decimal_str("-50.00", usd()).unwrap();
        assert!(Invoice::new("bad2", "cust-1", negative, d(2026, 8, 1), AccountId("ar".into())).is_err());
    }
}
