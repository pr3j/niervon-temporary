use crate::account::AccountId;
use crate::currency::Currency;
use crate::ledger::Ledger;
use crate::money::Money;
use crate::recurring::RecurringRule;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The master prompt is explicit (§10) that actual, scheduled, and
/// projected data must never blur together into one undifferentiated
/// number. This is the smallest honest version of that: every point in a
/// forecast says which kind it is. There's no `Projected` variant yet
/// (that needs the scenario/assumption engine from §11, still open), only
/// `Actual` (what the ledger already knows) and `Scheduled` (what a
/// `RecurringRule` says will happen, which is a fact about a commitment,
/// not a guess).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionKind {
    Actual,
    Scheduled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedBalance {
    pub date: NaiveDate,
    pub balance: Money,
    pub kind: ProjectionKind,
}

#[derive(Debug, Clone)]
pub struct CashFlowForecast {
    pub account_id: AccountId,
    pub currency: Currency,
    /// Chronologically ordered. The first point is always `Actual`, at
    /// `as_of`; every point after it is `Scheduled`.
    pub points: Vec<ProjectedBalance>,
}

impl CashFlowForecast {
    /// The lowest the balance is projected to go, the thing a "can I
    /// afford this" or "what's my runway" question actually needs, per the
    /// master prompt's own example questions in §2.
    pub fn minimum_projected_balance(&self) -> Option<&ProjectedBalance> {
        self.points.iter().min_by_key(|p| p.balance.minor_units())
    }

    /// The first date the projected balance drops below `threshold`, if
    /// any, e.g. a reserve/minimum-balance warning.
    pub fn first_date_below(&self, threshold: Money) -> Option<NaiveDate> {
        self.points
            .iter()
            .find(|p| p.balance.minor_units() < threshold.minor_units())
            .map(|p| p.date)
    }
}

/// Projects `account_id`'s balance forward from `as_of` through `through`,
/// starting from the ledger's actual current balance and applying every
/// future occurrence of every rule that moves money through this specific
/// account. Rules affecting *other* accounts (even if they share a
/// category with this one) are correctly excluded, this function answers
/// "what happens to this account," not "what happens everywhere."
pub fn forecast_cash_flow(
    ledger: &Ledger,
    account_id: &AccountId,
    currency: Currency,
    rules: &[RecurringRule],
    as_of: NaiveDate,
    through: NaiveDate,
) -> CashFlowForecast {
    let starting_balance = ledger.balance(account_id, currency);

    let mut events: Vec<(NaiveDate, i64)> = Vec::new();
    for rule in rules {
        if rule.account_id != *account_id || rule.amount.currency() != currency {
            continue;
        }
        for date in rule.occurrences_through(through) {
            if date > as_of {
                events.push((date, rule.amount.minor_units()));
            }
        }
    }
    // Stable sort by date: multiple rules can land on the same day, and
    // their relative order doesn't matter for a running total, but the
    // overall sequence must be chronological regardless of what order the
    // rules were passed in.
    events.sort_by_key(|(date, _)| *date);

    let mut points = vec![ProjectedBalance { date: as_of, balance: starting_balance, kind: ProjectionKind::Actual }];
    let mut running = starting_balance.minor_units();
    for (date, delta) in events {
        running += delta;
        points.push(ProjectedBalance {
            date,
            balance: Money::from_minor_units(running, currency),
            kind: ProjectionKind::Scheduled,
        });
    }

    CashFlowForecast { account_id: account_id.clone(), currency, points }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountType};
    use crate::recurring::Frequency;
    use crate::transaction::Transaction;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn ledger_with_checking(starting_balance: &str) -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("opening", "3000", "Opening Balance Equity", AccountType::Equity)).unwrap();
        let amount = Money::from_decimal_str(starting_balance, usd()).unwrap();
        let tx = Transaction::new(
            "opening-tx", d(2026, 1, 1), "Opening balance", amount,
            AccountId("checking".into()), AccountId("opening".into()),
        ).unwrap();
        ledger.post(tx.into_balanced_entry().unwrap()).unwrap();
        ledger
    }

    #[test]
    fn with_no_rules_the_forecast_is_just_the_current_actual_balance() {
        let ledger = ledger_with_checking("1000.00");
        let forecast = forecast_cash_flow(&ledger, &AccountId("checking".into()), usd(), &[], d(2026, 8, 24), d(2026, 9, 24));

        assert_eq!(forecast.points.len(), 1);
        assert_eq!(forecast.points[0].kind, ProjectionKind::Actual);
        assert_eq!(forecast.points[0].balance.minor_units(), 100_000);
    }

    #[test]
    fn past_occurrences_of_a_rule_are_excluded_only_future_ones_are_scheduled() {
        let ledger = ledger_with_checking("500.00");
        let salary = RecurringRule::new(
            "salary", "Paycheck", Money::from_decimal_str("2000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary_cat".into()),
            Frequency::Monthly, d(2026, 1, 15),
        ).unwrap();

        let forecast = forecast_cash_flow(&ledger, &AccountId("checking".into()), usd(), &[salary], d(2026, 8, 24), d(2026, 10, 15));

        // Everything from Jan through Aug 15 is in the past relative to
        // as_of and must NOT appear as a scheduled point (it's presumably
        // already reflected in the ledger's actual balance).
        assert!(forecast.points.iter().all(|p| p.date > d(2026, 8, 24) || p.kind == ProjectionKind::Actual));
        let scheduled: Vec<_> = forecast.points.iter().filter(|p| p.kind == ProjectionKind::Scheduled).collect();
        assert_eq!(scheduled.len(), 2); // Sep 15, Oct 15
        assert_eq!(scheduled[0].date, d(2026, 9, 15));
        assert_eq!(scheduled[1].date, d(2026, 10, 15));
    }

    #[test]
    fn interleaved_rules_accumulate_in_chronological_order_regardless_of_input_order() {
        let ledger = ledger_with_checking("1000.00");
        let rent = RecurringRule::new(
            "rent", "Rent", Money::from_decimal_str("-1500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent_cat".into()),
            Frequency::Monthly, d(2026, 9, 1),
        ).unwrap();
        let salary = RecurringRule::new(
            "salary", "Paycheck", Money::from_decimal_str("3000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary_cat".into()),
            Frequency::Monthly, d(2026, 8, 30),
        ).unwrap();

        // Pass rent before salary on purpose, to prove ordering is by
        // date, not by input order.
        let forecast = forecast_cash_flow(&ledger, &AccountId("checking".into()), usd(), &[rent, salary], d(2026, 8, 24), d(2026, 9, 5));

        let dates: Vec<_> = forecast.points.iter().map(|p| p.date).collect();
        assert_eq!(dates, vec![d(2026, 8, 24), d(2026, 8, 30), d(2026, 9, 1)]);
        // 1000 (actual) + 3000 (salary Aug 30) - 1500 (rent Sep 1) = 2500
        assert_eq!(forecast.points.last().unwrap().balance.minor_units(), 250_000);
    }

    #[test]
    fn minimum_projected_balance_finds_the_dip_between_a_bill_and_the_next_paycheck() {
        let ledger = ledger_with_checking("800.00");
        let rent = RecurringRule::new(
            "rent", "Rent", Money::from_decimal_str("-1200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent_cat".into()),
            Frequency::Monthly, d(2026, 9, 1),
        ).unwrap();
        let salary = RecurringRule::new(
            "salary", "Paycheck", Money::from_decimal_str("2500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary_cat".into()),
            Frequency::Monthly, d(2026, 9, 15),
        ).unwrap();

        let forecast = forecast_cash_flow(&ledger, &AccountId("checking".into()), usd(), &[rent, salary], d(2026, 8, 24), d(2026, 9, 20));

        let minimum = forecast.minimum_projected_balance().unwrap();
        // 800 - 1200 = -400, the dip right after rent and before the next paycheck.
        assert_eq!(minimum.date, d(2026, 9, 1));
        assert_eq!(minimum.balance.minor_units(), -40_000);
    }

    #[test]
    fn first_date_below_finds_when_a_reserve_threshold_is_breached() {
        let ledger = ledger_with_checking("800.00");
        let rent = RecurringRule::new(
            "rent", "Rent", Money::from_decimal_str("-1200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent_cat".into()),
            Frequency::Monthly, d(2026, 9, 1),
        ).unwrap();

        let forecast = forecast_cash_flow(&ledger, &AccountId("checking".into()), usd(), &[rent], d(2026, 8, 24), d(2026, 9, 5));
        let reserve = Money::zero(usd());
        assert_eq!(forecast.first_date_below(reserve), Some(d(2026, 9, 1)));
    }

    #[test]
    fn a_rule_on_a_different_account_is_correctly_excluded() {
        let ledger = ledger_with_checking("1000.00");
        let savings_transfer = RecurringRule::new(
            "save", "Auto-save", Money::from_decimal_str("-200.00", usd()).unwrap(),
            AccountId("savings".into()), // NOT the account we're forecasting
            AccountId("transfer_cat".into()),
            Frequency::Monthly, d(2026, 9, 1),
        ).unwrap();

        let forecast = forecast_cash_flow(&ledger, &AccountId("checking".into()), usd(), &[savings_transfer], d(2026, 8, 24), d(2026, 10, 1));
        assert_eq!(forecast.points.len(), 1); // only the actual starting point, the rule doesn't touch this account
    }
}
