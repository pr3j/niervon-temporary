//! Property-based tests, per master-prompt §35: "Include property-based
//! testing where useful." Every other test file in this crate uses
//! hand-picked examples, a specific loan, a specific set of transactions.
//! These generate hundreds of random cases per property and check that an
//! invariant holds for all of them, which is a genuinely different kind of
//! evidence than an example test provides: it can find the input you
//! didn't think to write by hand.

use chrono::NaiveDate;
use niervon_core::{
    Account, AccountId, AccountType, Asset, BalancedEntry, Currency, EntrySide, JournalLine,
    Ledger, Loan, Money, RecurringRule, Frequency,
};
use proptest::prelude::*;

fn usd() -> Currency {
    Currency::new("USD").unwrap()
}

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

proptest! {
    /// For any valid loan (reasonable principal, 0-30% APR, 1 month to 40
    /// years), the amortization schedule's principal portions must sum to
    /// exactly the original principal, no rounding leftover, regardless
    /// of how the rate and term happen to interact.
    #[test]
    fn loan_schedule_principal_always_sums_exactly(
        principal_cents in 100i64..100_000_000i64,
        rate_bps in 0u32..3000u32,
        term_months in 1u32..480u32,
    ) {
        let principal = Money::from_minor_units(principal_cents, usd());
        let loan = Loan::new("prop-loan", principal, rate_bps, term_months).unwrap();
        let schedule = loan.amortization_schedule().unwrap();

        let total_principal: i64 = schedule.iter().map(|p| p.principal_portion.minor_units()).sum();
        prop_assert_eq!(total_principal, principal_cents);
        prop_assert_eq!(schedule.last().unwrap().remaining_balance.minor_units(), 0);
    }

    /// For any valid asset (cost, a salvage value that's some fraction of
    /// cost, any useful life), the depreciation schedule must reach the
    /// salvage value exactly.
    #[test]
    fn asset_schedule_always_reaches_salvage_value_exactly(
        cost_cents in 100i64..100_000_000i64,
        salvage_percent in 0u32..100u32,
        life_months in 1u32..480u32,
    ) {
        let salvage_cents = (cost_cents as i128 * salvage_percent as i128 / 100) as i64;
        let cost = Money::from_minor_units(cost_cents, usd());
        let salvage = Money::from_minor_units(salvage_cents, usd());
        let asset = Asset::new("prop-asset", "Test Asset", cost, salvage, life_months).unwrap();
        let schedule = asset.straight_line_schedule().unwrap();

        let total_expense: i64 = schedule.iter().map(|e| e.depreciation_expense.minor_units()).sum();
        prop_assert_eq!(total_expense, cost_cents - salvage_cents);
        prop_assert_eq!(schedule.last().unwrap().book_value.minor_units(), salvage_cents);
    }

    /// Any set of lines constructed to sum to exactly zero per currency
    /// (n debits of arbitrary amounts, one credit for their exact total)
    /// must be accepted by `BalancedEntry::try_new`, the balance check
    /// isn't tied to any specific hand-picked amount.
    #[test]
    fn any_line_set_summing_to_zero_is_accepted(
        amounts in prop::collection::vec(1i64..1_000_000i64, 1..12),
    ) {
        let total: i64 = amounts.iter().sum();
        let mut lines: Vec<JournalLine> = amounts.iter().enumerate().map(|(i, &amt)| {
            JournalLine { account_id: AccountId(format!("acct-{i}")), side: EntrySide::Debit(Money::from_minor_units(amt, usd())) }
        }).collect();
        lines.push(JournalLine { account_id: AccountId("total".into()), side: EntrySide::Credit(Money::from_minor_units(total, usd())) });

        let result = BalancedEntry::try_new("prop-entry", d(2026, 1, 1), "test", None, lines);
        prop_assert!(result.is_ok());
    }

    /// The same construction, perturbed by exactly one minor unit, must
    /// always be rejected, proving the check is exact, not "close
    /// enough."
    #[test]
    fn perturbing_by_one_minor_unit_always_causes_rejection(
        amounts in prop::collection::vec(1i64..1_000_000i64, 1..12),
    ) {
        let total: i64 = amounts.iter().sum();
        let mut lines: Vec<JournalLine> = amounts.iter().enumerate().map(|(i, &amt)| {
            JournalLine { account_id: AccountId(format!("acct-{i}")), side: EntrySide::Debit(Money::from_minor_units(amt, usd())) }
        }).collect();
        lines.push(JournalLine { account_id: AccountId("total".into()), side: EntrySide::Credit(Money::from_minor_units(total - 1, usd())) });

        let result = BalancedEntry::try_new("prop-entry-bad", d(2026, 1, 1), "test", None, lines);
        prop_assert!(result.is_err());
    }

    /// Posting any sequence of balanced transfer-style entries between two
    /// accounts must never desync the ledger from simple arithmetic: the
    /// asset account's balance must always equal the sum of every signed
    /// amount posted to it.
    #[test]
    fn ledger_balance_always_matches_the_sum_of_posted_amounts(
        amounts in prop::collection::vec(-500_000i64..500_000i64, 1..15),
    ) {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("other", "3000", "Other", AccountType::Equity)).unwrap();

        let mut expected: i64 = 0;
        for (i, &amount) in amounts.iter().enumerate() {
            if amount == 0 { continue; } // zero-amount entries aren't meaningful facts
            let money = Money::from_minor_units(amount.abs(), usd());
            let (debit_acct, credit_acct) = if amount > 0 {
                ("checking", "other")
            } else {
                ("other", "checking")
            };
            let entry = BalancedEntry::try_new(
                format!("prop-tx-{i}"), d(2026, 1, 1), "test", None,
                vec![
                    JournalLine { account_id: AccountId(debit_acct.into()), side: EntrySide::Debit(money) },
                    JournalLine { account_id: AccountId(credit_acct.into()), side: EntrySide::Credit(money) },
                ],
            ).unwrap();
            ledger.post(entry).unwrap();
            expected += amount;
        }

        prop_assert_eq!(ledger.balance(&AccountId("checking".into()), usd()).minor_units(), expected);
    }

    /// A recurring rule's occurrence count over a fixed window must be
    /// deterministic and reproducible across arbitrary valid start dates, 
    /// calling it twice with the same inputs must always agree.
    #[test]
    fn recurring_occurrences_are_reproducible_for_any_start_date(
        year in 2020i32..2035i32,
        month in 1u32..13u32,
        day in 1u32..29u32, // stay within every month's valid range to keep the generator itself simple
    ) {
        let start = NaiveDate::from_ymd_opt(year, month, day).unwrap();
        let rule = RecurringRule::new(
            "prop-rule", "Test", Money::from_decimal_str("-10.00", usd()).unwrap(),
            AccountId("a".into()), AccountId("b".into()),
            Frequency::Monthly, start,
        ).unwrap();

        let horizon = start + chrono::Duration::days(400);
        let first = rule.occurrences_through(horizon);
        let second = rule.occurrences_through(horizon);
        prop_assert_eq!(first.clone(), second);
        prop_assert!(first.iter().all(|d| *d >= start && *d <= horizon));
        prop_assert!(first.windows(2).all(|w| w[1] > w[0])); // strictly increasing, no duplicates
    }

    /// Any amount, formatted via `Display` and parsed back via
    /// `from_decimal_str`, must reproduce the exact same minor-unit value.
    /// This includes negative amounts under one whole unit (e.g. -$0.05), 
    /// exactly the range a hand-picked example test is least likely to
    /// happen to cover, and exactly where sign-handling bugs like to hide.
    #[test]
    fn money_display_and_parse_round_trip_for_any_amount(
        cents in -100_000_000i64..100_000_000i64,
    ) {
        let money = Money::from_minor_units(cents, usd());
        let displayed = money.to_string();
        let numeric_part = displayed.split(' ').next().unwrap();
        let reparsed = Money::from_decimal_str(numeric_part, usd()).unwrap();
        prop_assert_eq!(reparsed.minor_units(), cents, "Display produced {:?} for {} cents", displayed, cents);
    }

    /// The same property, but with the input range narrowed specifically
    /// to "less than one whole unit in magnitude" (-99 to -1 cents). This
    /// exists because the broad version above passed 256/256 without ever
    /// exercising this band by chance, uniform sampling over ±100,000,000
    /// essentially never lands in a 99-wide window near zero. A property
    /// test is only as good as its input distribution; this is the fix for
    /// that, not a duplicate of the test above.
    #[test]
    fn money_display_and_parse_round_trip_for_small_negative_amounts(
        cents in -99i64..0i64,
    ) {
        let money = Money::from_minor_units(cents, usd());
        let displayed = money.to_string();
        let numeric_part = displayed.split(' ').next().unwrap();
        let reparsed = Money::from_decimal_str(numeric_part, usd()).unwrap();
        prop_assert_eq!(reparsed.minor_units(), cents, "Display produced {:?} for {} cents", displayed, cents);
    }
}
