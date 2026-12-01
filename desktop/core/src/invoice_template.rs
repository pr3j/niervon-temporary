use crate::account::AccountId;
use crate::error::LedgerError;
use crate::invoice::Invoice;
use crate::money::Money;
use crate::recurring::{add_months_clamped, Frequency};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// A recurring-invoice schedule, the same idea `RecurringRule` already
/// implements for plain transactions, generating [`Invoice`]s instead.
///
/// Unlike several other legacy features this crate has migrated
/// (`lockedPeriods`, `payBill`, bank account "sync"), the real
/// `generateRecurringInvoices` in the old app is genuine, functioning
/// logic, confirmed called both on mount and on a 24-hour interval
/// (`App.tsx` line 2916). This type is a faithful, *correctly*
/// implemented port of it, not a fix for something fake: it reuses
/// `Frequency` and the same clamped calendar-month arithmetic
/// `RecurringRule` already uses, rather than the legacy version's
/// "add 30 days"-style date math and its dependency on the app actually
/// being open to notice a due date had passed.
///
/// `next_invoice_date`/`last_generated` from the legacy shape aren't
/// modeled as stored fields, see `occurrences_through`'s doc comment
/// for why, the same reasoning `RecurringRule` already established:
/// "next occurrence" is a pure function of the schedule, not a value
/// that needs its own mutable, drift-prone field.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceTemplate {
    pub id: String,
    pub customer_id: String,
    pub amount: Money,
    pub receivable_account_id: AccountId,
    pub frequency: Frequency,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
}

impl InvoiceTemplate {
    pub fn new(
        id: impl Into<String>,
        customer_id: impl Into<String>,
        amount: Money,
        receivable_account_id: AccountId,
        frequency: Frequency,
        start_date: NaiveDate,
    ) -> Result<Self, LedgerError> {
        if amount.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("invoice template amount must be positive".into()));
        }
        Ok(InvoiceTemplate {
            id: id.into(),
            customer_id: customer_id.into(),
            amount,
            receivable_account_id,
            frequency,
            start_date,
            end_date: None,
        })
    }

    pub fn with_end_date(mut self, end_date: NaiveDate) -> Result<Self, LedgerError> {
        if end_date < self.start_date {
            return Err(LedgerError::InvalidAmount("end date cannot be before start date".into()));
        }
        self.end_date = Some(end_date);
        Ok(self)
    }

    /// Every occurrence date from `start_date` through `through`
    /// inclusive, bounded by `end_date` if set, identical in shape to
    /// `RecurringRule::occurrences_through`. The loop itself is
    /// duplicated rather than shared (only the underlying
    /// `add_months_clamped` calendar math is), a conscious trade-off:
    /// extracting a common `Schedule` abstraction both types could share
    /// would be a real improvement, but a bigger structural change than
    /// this migration pass, so it's named here rather than done
    /// silently or skipped without comment.
    pub fn occurrences_through(&self, through: NaiveDate) -> Vec<NaiveDate> {
        let effective_end = match self.end_date {
            Some(end) => through.min(end),
            None => through,
        };

        let mut dates = Vec::new();
        let mut current = self.start_date;
        let mut guard = 0;
        while current <= effective_end && guard < 10_000 {
            dates.push(current);
            current = self.next_date(current);
            guard += 1;
        }
        dates
    }

    fn next_date(&self, from: NaiveDate) -> NaiveDate {
        match self.frequency {
            Frequency::Weekly => from + chrono::Duration::days(7),
            Frequency::Monthly => add_months_clamped(from, 1),
            Frequency::Yearly => add_months_clamped(from, 12),
        }
    }

    /// Materializes every occurrence through `through` as an actual
    /// [`Invoice`], with a deterministic id (`{template_id}-{date}`) so
    /// re-generating the same range never produces duplicates;
    /// it is idempotent by construction, the same guarantee
    /// `RecurringRule::generate_transactions_through` makes.
    pub fn generate_invoices_through(&self, through: NaiveDate) -> Result<Vec<Invoice>, LedgerError> {
        self.occurrences_through(through)
            .into_iter()
            .map(|date| {
                Invoice::new(
                    format!("{}-{}", self.id, date),
                    self.customer_id.clone(),
                    self.amount,
                    date,
                    self.receivable_account_id.clone(),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::Currency;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn monthly_template_clamps_at_month_end_like_recurring_rule_does() {
        let template = InvoiceTemplate::new(
            "tmpl-1", "cust-1", Money::from_decimal_str("500.00", usd()).unwrap(),
            AccountId("ar".into()), Frequency::Monthly, d(2027, 1, 31),
        ).unwrap();

        let occurrences = template.occurrences_through(d(2027, 3, 31));
        assert_eq!(occurrences, vec![d(2027, 1, 31), d(2027, 2, 28), d(2027, 3, 28)]);
    }

    #[test]
    fn generates_invoices_idempotently_with_deterministic_ids() {
        let template = InvoiceTemplate::new(
            "tmpl-1", "cust-1", Money::from_decimal_str("500.00", usd()).unwrap(),
            AccountId("ar".into()), Frequency::Monthly, d(2026, 1, 15),
        ).unwrap();

        let first = template.generate_invoices_through(d(2026, 4, 15)).unwrap();
        let second = template.generate_invoices_through(d(2026, 4, 15)).unwrap();
        let ids_first: Vec<_> = first.iter().map(|i| i.id.clone()).collect();
        let ids_second: Vec<_> = second.iter().map(|i| i.id.clone()).collect();
        assert_eq!(ids_first, ids_second);
        assert_eq!(ids_first.len(), 4);
        assert_eq!(first[0].customer_id, "cust-1");
        assert_eq!(first[0].amount.minor_units(), 50000);
    }

    #[test]
    fn end_date_stops_generation_even_if_horizon_is_later() {
        let template = InvoiceTemplate::new(
            "tmpl-1", "cust-1", Money::from_decimal_str("100.00", usd()).unwrap(),
            AccountId("ar".into()), Frequency::Weekly, d(2026, 8, 1),
        ).unwrap().with_end_date(d(2026, 8, 15)).unwrap();

        let occurrences = template.occurrences_through(d(2026, 12, 31));
        assert_eq!(occurrences, vec![d(2026, 8, 1), d(2026, 8, 8), d(2026, 8, 15)]);
    }

    #[test]
    fn rejects_zero_or_negative_amount() {
        assert!(InvoiceTemplate::new(
            "bad", "cust-1", Money::zero(usd()), AccountId("ar".into()), Frequency::Monthly, d(2026, 1, 1),
        ).is_err());
        let negative = Money::from_decimal_str("-10.00", usd()).unwrap();
        assert!(InvoiceTemplate::new(
            "bad2", "cust-1", negative, AccountId("ar".into()), Frequency::Monthly, d(2026, 1, 1),
        ).is_err());
    }

    #[test]
    fn rejects_end_date_before_start_date() {
        let template = InvoiceTemplate::new(
            "tmpl-1", "cust-1", Money::from_decimal_str("100.00", usd()).unwrap(),
            AccountId("ar".into()), Frequency::Monthly, d(2026, 6, 1),
        ).unwrap();
        assert!(template.with_end_date(d(2026, 1, 1)).is_err());
    }
}
