use crate::account::AccountId;
use crate::error::LedgerError;
use crate::money::Money;
use crate::transaction::Transaction;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// The old app's recurring-transaction check (per Phase 1 discovery) only
/// ever actually evaluated `"monthly"` regardless of what the form offered,
/// and only fired if the app happened to be open on the matching day. This
/// module is the real thing: a pure function from a rule + a horizon date
/// to the exact set of occurrence dates, computed with actual calendar
/// arithmetic, not "add 30 days", so it's correct whether or not anyone
/// has the app open, and correct across month/year boundaries and leap
/// years, which the master prompt calls out by name (§35) as the class of
/// bug this kind of code is supposed to survive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frequency {
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unrecognized frequency: {0:?}")]
pub struct ParseFrequencyError(String);

impl Frequency {
    pub fn as_str(&self) -> &'static str {
        match self {
            Frequency::Weekly => "weekly",
            Frequency::Monthly => "monthly",
            Frequency::Yearly => "yearly",
        }
    }
}

impl FromStr for Frequency {
    type Err = ParseFrequencyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "weekly" => Ok(Frequency::Weekly),
            "monthly" => Ok(Frequency::Monthly),
            "yearly" => Ok(Frequency::Yearly),
            _ => Err(ParseFrequencyError(s.to_string())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringRule {
    pub id: String,
    pub description: String,
    /// Signed, same convention as [`Transaction`]: negative = outflow.
    pub amount: Money,
    pub account_id: AccountId,
    pub category_account_id: AccountId,
    pub frequency: Frequency,
    pub start_date: NaiveDate,
    /// `None` = recurs indefinitely; the caller always bounds generation
    /// with a horizon date regardless (see `occurrences_through`).
    pub end_date: Option<NaiveDate>,
}

impl RecurringRule {
    /// The recurring window's `end_date` isn't a constructor argument, 
    /// see [`RecurringRule::with_end_date`]. 15 of this type's 17 call
    /// sites across the workspace pass `None` for it; splitting it into an
    /// opt-in builder call is both what got this under clippy's
    /// `too_many_arguments` threshold and, independent of the lint, a
    /// better fit for a field that's the exception rather than the rule.
    pub fn new(
        id: impl Into<String>,
        description: impl Into<String>,
        amount: Money,
        account_id: AccountId,
        category_account_id: AccountId,
        frequency: Frequency,
        start_date: NaiveDate,
    ) -> Result<Self, LedgerError> {
        if amount.is_zero() {
            return Err(LedgerError::InvalidAmount("recurring rule amount cannot be zero".into()));
        }
        Ok(RecurringRule {
            id: id.into(),
            description: description.into(),
            amount,
            account_id,
            category_account_id,
            frequency,
            start_date,
            end_date: None,
        })
    }

    /// Opts a rule into ending on a specific date, instead of recurring
    /// indefinitely. Validates `end_date >= start_date` the same way the
    /// old all-in-one constructor did, moving this out of `new()` didn't
    /// relax the check, it just moved where it lives.
    pub fn with_end_date(mut self, end_date: NaiveDate) -> Result<Self, LedgerError> {
        if end_date < self.start_date {
            return Err(LedgerError::InvalidAmount("end date cannot be before start date".into()));
        }
        self.end_date = Some(end_date);
        Ok(self)
    }

    /// Every occurrence date from `start_date` through `through` inclusive,
    /// bounded by `end_date` if set. Calling this twice with the same
    /// `through` always returns the same dates, generation is a pure
    /// function of the rule and the horizon, not of when you happen to run
    /// it, which is what makes it safe to re-run a forecast without
    /// double-booking anything.
    pub fn occurrences_through(&self, through: NaiveDate) -> Vec<NaiveDate> {
        let effective_end = match self.end_date {
            Some(end) => through.min(end),
            None => through,
        };

        let mut dates = Vec::new();
        let mut current = self.start_date;
        // A generous iteration cap, not a magic number pretending to be a
        // real constraint: at weekly frequency this is ~192 years of
        // occurrences, far more than any realistic horizon. It exists so a
        // malformed rule can't spin forever, not to limit legitimate use.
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
    /// [`Transaction`], with a deterministic id (`{rule_id}-{date}`) so
    /// re-generating the same range never produces duplicates or drifts.
    /// It is idempotent by construction, not by a caller remembering to
    /// deduplicate afterward.
    pub fn generate_transactions_through(&self, through: NaiveDate) -> Result<Vec<Transaction>, LedgerError> {
        self.occurrences_through(through)
            .into_iter()
            .map(|date| {
                Transaction::new(
                    format!("{}-{}", self.id, date),
                    date,
                    self.description.clone(),
                    self.amount,
                    self.account_id.clone(),
                    self.category_account_id.clone(),
                )
            })
            .collect()
    }
}

/// Adds calendar months to a date, clamping the day-of-month into the
/// target month rather than overflowing into the month after (the classic
/// "Jan 31 + 1 month" bug: this returns Feb 28/29, never Mar 2/3).
///
/// `pub(crate)` rather than private: [`crate::invoice_template`] reuses
/// this exact function for its own monthly/yearly scheduling rather than
/// duplicating calendar-boundary math the codebase already got right
/// once, the class of bug master-prompt §35 calls out by name is
/// exactly what re-deriving this independently would risk.
pub(crate) fn add_months_clamped(date: NaiveDate, months: i32) -> NaiveDate {
    let total_months = date.month0() as i32 + months;
    let year = date.year() + total_months.div_euclid(12);
    let month = (total_months.rem_euclid(12)) as u32 + 1;
    let day = date.day().min(last_day_of_month(year, month));
    NaiveDate::from_ymd_opt(year, month, day).expect("clamped date must be valid")
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let next_month_first = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .expect("valid calendar month");
    (next_month_first - chrono::Duration::days(1)).day()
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
    fn frequency_as_str_and_from_str_round_trip() {
        for f in [Frequency::Weekly, Frequency::Monthly, Frequency::Yearly] {
            assert_eq!(f.as_str().parse::<Frequency>().unwrap(), f);
        }
        assert!("fortnightly".parse::<Frequency>().is_err());
    }

    #[test]
    fn month_end_clamps_instead_of_overflowing_into_the_next_month() {
        // Jan 31 + 1 month must land on Feb 28 (2027 is not a leap year),
        // not spill into March.
        let rule = RecurringRule::new(
            "rent", "Rent", Money::from_decimal_str("-1200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent".into()),
            Frequency::Monthly, d(2027, 1, 31),
        ).unwrap();

        let occurrences = rule.occurrences_through(d(2027, 3, 31));
        assert_eq!(occurrences, vec![d(2027, 1, 31), d(2027, 2, 28), d(2027, 3, 28)]);
    }

    #[test]
    fn month_end_clamps_to_feb_29_in_a_leap_year() {
        let rule = RecurringRule::new(
            "rent", "Rent", Money::from_decimal_str("-1200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent".into()),
            Frequency::Monthly, d(2028, 1, 31), // 2028 is a leap year
        ).unwrap();

        let occurrences = rule.occurrences_through(d(2028, 2, 29));
        assert_eq!(occurrences, vec![d(2028, 1, 31), d(2028, 2, 29)]);
    }

    #[test]
    fn monthly_rule_crosses_a_year_boundary_correctly() {
        let rule = RecurringRule::new(
            "sub", "Subscription", Money::from_decimal_str("-9.99", usd()).unwrap(),
            AccountId("checking".into()), AccountId("subs".into()),
            Frequency::Monthly, d(2026, 11, 15),
        ).unwrap();

        let occurrences = rule.occurrences_through(d(2027, 1, 15));
        assert_eq!(occurrences, vec![d(2026, 11, 15), d(2026, 12, 15), d(2027, 1, 15)]);
    }

    #[test]
    fn yearly_rule_on_leap_day_clamps_in_non_leap_years() {
        let rule = RecurringRule::new(
            "anniv", "Insurance renewal", Money::from_decimal_str("-500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("insurance".into()),
            Frequency::Yearly, d(2028, 2, 29), // 2028 leap year
        ).unwrap();

        let occurrences = rule.occurrences_through(d(2031, 3, 1));
        // 2029, 2030, 2031 are not leap years -> Feb 28 each time.
        assert_eq!(
            occurrences,
            vec![d(2028, 2, 29), d(2029, 2, 28), d(2030, 2, 28), d(2031, 2, 28)]
        );
    }

    #[test]
    fn end_date_stops_generation_even_if_horizon_is_later() {
        let rule = RecurringRule::new(
            "trial", "Free trial charge", Money::from_decimal_str("-15.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("subs".into()),
            Frequency::Weekly, d(2026, 8, 1),
        ).unwrap().with_end_date(d(2026, 8, 15)).unwrap();

        let occurrences = rule.occurrences_through(d(2026, 12, 31));
        assert_eq!(occurrences, vec![d(2026, 8, 1), d(2026, 8, 8), d(2026, 8, 15)]);
    }

    #[test]
    fn generation_is_idempotent_across_repeated_calls() {
        let rule = RecurringRule::new(
            "sub", "Subscription", Money::from_decimal_str("-9.99", usd()).unwrap(),
            AccountId("checking".into()), AccountId("subs".into()),
            Frequency::Monthly, d(2026, 1, 15),
        ).unwrap();

        let first = rule.generate_transactions_through(d(2026, 6, 15)).unwrap();
        let second = rule.generate_transactions_through(d(2026, 6, 15)).unwrap();
        let ids_first: Vec<_> = first.iter().map(|t| t.id.clone()).collect();
        let ids_second: Vec<_> = second.iter().map(|t| t.id.clone()).collect();
        assert_eq!(ids_first, ids_second);
        assert_eq!(ids_first.len(), 6);
    }

    #[test]
    fn rejects_zero_amount_and_end_before_start() {
        assert!(RecurringRule::new(
            "bad", "x", Money::zero(usd()), AccountId("a".into()), AccountId("b".into()),
            Frequency::Monthly, d(2026, 1, 1),
        ).is_err());

        let valid_rule = RecurringRule::new(
            "bad2", "x", Money::from_decimal_str("10.00", usd()).unwrap(),
            AccountId("a".into()), AccountId("b".into()),
            Frequency::Monthly, d(2026, 6, 1),
        ).unwrap();
        assert!(valid_rule.with_end_date(d(2026, 1, 1)).is_err());
    }
}
