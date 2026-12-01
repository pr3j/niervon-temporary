use crate::account::AccountId;
use crate::currency::Currency;
use crate::error::LedgerError;
use crate::forecast::{forecast_cash_flow, CashFlowForecast};
use crate::ledger::Ledger;
use crate::money::Money;
use crate::recurring::RecurringRule;
use crate::transaction::Transaction;
use chrono::NaiveDate;

/// A hypothetical financial future, per master-prompt §11: "duplicate a
/// financial state and modify assumptions without altering actual data...
/// never mutate real accounting data simply to perform a simulation."
///
/// This isn't a policy this type follows, it's a fact about ownership.
/// `Scenario::from_ledger` clones the ledger's state exactly once, at
/// construction. From that point on a `Scenario` owns its own `Ledger`
/// value; it holds no reference to the original at all, so there is no
/// method on this type that *could* reach back and mutate it, whether or
/// not anyone remembered to write a safety check. The real ledger and the
/// scenario are two separate values in memory the moment this is
/// constructed.
pub struct Scenario {
    pub name: String,
    ledger: Ledger,
}

impl Scenario {
    pub fn from_ledger(name: impl Into<String>, baseline: &Ledger) -> Self {
        Scenario { name: name.into(), ledger: baseline.clone() }
    }

    /// Applies a hypothetical transaction, a one-time purchase, a "what if
    /// I took this loan" opening entry, anything, to this scenario only.
    /// Goes through the exact same `Transaction::into_balanced_entry` +
    /// `Ledger::post` path real transactions use, so a hypothetical entry
    /// is held to the same balance invariant a real one would be; a
    /// scenario is not a place where the rules get looser.
    pub fn apply_transaction(&mut self, transaction: &Transaction) -> Result<(), LedgerError> {
        self.ledger.post(transaction.into_balanced_entry()?)
    }

    pub fn balance(&self, account_id: &AccountId, currency: Currency) -> Money {
        self.ledger.balance(account_id, currency)
    }

    /// Forecasts within this scenario's isolated state, e.g. "what does
    /// my cash-flow forecast look like if I lose my income" is just: build
    /// a scenario, remove that recurring rule from the set passed in here,
    /// and compare against the baseline's own forecast.
    pub fn forecast(
        &self,
        account_id: &AccountId,
        currency: Currency,
        rules: &[RecurringRule],
        as_of: NaiveDate,
        through: NaiveDate,
    ) -> CashFlowForecast {
        forecast_cash_flow(&self.ledger, account_id, currency, rules, as_of, through)
    }

    /// The actual point of a scenario per the master prompt's own examples
    /// ("what if I buy a $1,000 laptop") isn't the hypothetical number in
    /// isolation, it's the difference it makes. Positive = this account
    /// would end up higher in the scenario than in `baseline`; negative =
    /// lower.
    pub fn diff_from(&self, baseline: &Ledger, account_id: &AccountId, currency: Currency) -> Result<Money, LedgerError> {
        self.balance(account_id, currency).checked_sub(&baseline.balance(account_id, currency))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountType};

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn ledger_with_checking(balance: &str) -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("opening", "3000", "Opening Balance Equity", AccountType::Equity)).unwrap();
        ledger.add_account(Account::new("electronics", "5500", "Electronics", AccountType::Expense)).unwrap();
        let tx = Transaction::new(
            "opening", d(2026, 1, 1), "Opening balance",
            Money::from_decimal_str(balance, usd()).unwrap(),
            AccountId("checking".into()), AccountId("opening".into()),
        ).unwrap();
        ledger.post(tx.into_balanced_entry().unwrap()).unwrap();
        ledger
    }

    #[test]
    fn applying_a_hypothetical_transaction_never_touches_the_real_ledger() {
        let baseline = ledger_with_checking("2000.00");
        let baseline_balance_before = baseline.balance(&AccountId("checking".into()), usd());

        let mut scenario = Scenario::from_ledger("Buy a laptop", &baseline);
        let purchase = Transaction::new(
            "hypothetical-laptop", d(2026, 9, 1), "New laptop",
            Money::from_decimal_str("-1000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("electronics".into()),
        ).unwrap();
        scenario.apply_transaction(&purchase).unwrap();

        // The scenario reflects the purchase...
        assert_eq!(scenario.balance(&AccountId("checking".into()), usd()).minor_units(), 100_000);
        // ...but the original, real ledger is completely untouched. This is
        // the property that actually matters, checked directly against
        // the same `baseline` value the scenario was built from, not a
        // second independent ledger.
        assert_eq!(baseline.balance(&AccountId("checking".into()), usd()), baseline_balance_before);
        assert_eq!(baseline.balance(&AccountId("checking".into()), usd()).minor_units(), 200_000);
    }

    #[test]
    fn what_if_i_buy_a_laptop_shows_the_exact_impact() {
        let baseline = ledger_with_checking("2000.00");
        let mut scenario = Scenario::from_ledger("Buy a laptop", &baseline);
        let purchase = Transaction::new(
            "laptop", d(2026, 9, 1), "New laptop",
            Money::from_decimal_str("-1299.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("electronics".into()),
        ).unwrap();
        scenario.apply_transaction(&purchase).unwrap();

        let diff = scenario.diff_from(&baseline, &AccountId("checking".into()), usd()).unwrap();
        assert_eq!(diff.minor_units(), -129_900);
    }

    #[test]
    fn two_scenarios_built_from_the_same_baseline_are_fully_independent() {
        let baseline = ledger_with_checking("1000.00");

        let mut scenario_a = Scenario::from_ledger("Scenario A", &baseline);
        let mut scenario_b = Scenario::from_ledger("Scenario B", &baseline);

        let spend_a = Transaction::new(
            "a", d(2026, 9, 1), "Scenario A purchase",
            Money::from_decimal_str("-500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("electronics".into()),
        ).unwrap();
        scenario_a.apply_transaction(&spend_a).unwrap();

        // Scenario B never had anything applied to it.
        assert_eq!(scenario_a.balance(&AccountId("checking".into()), usd()).minor_units(), 50_000);
        assert_eq!(scenario_b.balance(&AccountId("checking".into()), usd()).minor_units(), 100_000);
        assert_eq!(baseline.balance(&AccountId("checking".into()), usd()).minor_units(), 100_000);

        // Applying something to B now doesn't retroactively affect A or baseline either.
        let spend_b = Transaction::new(
            "b", d(2026, 9, 2), "Scenario B purchase",
            Money::from_decimal_str("-200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("electronics".into()),
        ).unwrap();
        scenario_b.apply_transaction(&spend_b).unwrap();

        assert_eq!(scenario_a.balance(&AccountId("checking".into()), usd()).minor_units(), 50_000);
        assert_eq!(scenario_b.balance(&AccountId("checking".into()), usd()).minor_units(), 80_000);
        assert_eq!(baseline.balance(&AccountId("checking".into()), usd()).minor_units(), 100_000);
    }

    #[test]
    fn a_hypothetical_transaction_is_still_held_to_the_balance_invariant() {
        // A scenario is not a place where BalancedEntry's guarantee gets
        // relaxed, Transaction::new itself already rejects a zero amount,
        // and that rejection must still apply inside a scenario.
        let baseline = ledger_with_checking("500.00");
        let scenario = Scenario::from_ledger("Invalid", &baseline);
        let result = Transaction::new(
            "bad", d(2026, 9, 1), "Nothing", Money::zero(usd()),
            AccountId("checking".into()), AccountId("electronics".into()),
        );
        assert!(result.is_err());
        // Nothing to apply, the scenario's state is untouched, same as baseline.
        assert_eq!(scenario.balance(&AccountId("checking".into()), usd()).minor_units(), 50_000);
    }
}
