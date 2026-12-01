use crate::error::LedgerError;
use crate::money::Money;
use crate::report::{FinancialPosition, IncomeStatement};

/// This crate's engine version for calculation traceability, per
/// master-prompt §50 ("calculation_id, engine_version, ... formula/version").
/// If a health formula ever changes, bump this, a stored `HealthMetric`
/// from before the change stays honestly labeled with the version that
/// produced it, rather than silently being reinterpreted under new math.
pub const HEALTH_ENGINE_VERSION: &str = "niervon-health-v1";

/// One explainable health dimension. Per master-prompt §12: "Do NOT make
/// the score arbitrary... every metric should have: explicit formula, data
/// inputs, calculation version, explanation." `formula` and `inputs` exist
/// specifically so a UI can answer "why did this score change?" by
/// literally showing this struct, not by the engine trying to narrate
/// itself after the fact.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthMetric {
    pub name: &'static str,
    pub formula: &'static str,
    /// Named, human-readable inputs that actually went into `value`:
    /// traceability, not decoration. An AI explanation layer consuming
    /// this can quote these directly instead of inventing a justification.
    pub inputs: Vec<(&'static str, String)>,
    pub value: f64,
    pub engine_version: &'static str,
}

/// Ratio of total liabilities to total assets, a point-in-time balance
/// sheet fact with no period ambiguity, unlike the two metrics below.
/// Lower is generally healthier. Undefined (not silently zero or NaN) when
/// total assets are zero, there is no meaningful ratio to report, and this
/// says so with an error rather than a fabricated number.
pub fn debt_to_asset_ratio(position: &FinancialPosition) -> Result<HealthMetric, LedgerError> {
    if position.total_assets.is_zero() {
        return Err(LedgerError::InvalidAmount(
            "debt-to-asset ratio is undefined when total assets are zero".into(),
        ));
    }
    let value = position.total_liabilities.minor_units() as f64 / position.total_assets.minor_units() as f64;
    Ok(HealthMetric {
        name: "debt_to_asset_ratio",
        formula: "total_liabilities / total_assets",
        inputs: vec![
            ("total_liabilities", position.total_liabilities.to_string()),
            ("total_assets", position.total_assets.to_string()),
        ],
        value,
        engine_version: HEALTH_ENGINE_VERSION,
    })
}

/// Fraction of revenue retained as net income:
/// `(total_revenue - total_expenses) / total_revenue`. This crate has no
/// period-scoping of its own yet (an already-flagged open item in the
/// architecture notes), `statement` reflects whatever entries the caller
/// included when they built it, not necessarily "this month." That's the
/// caller's period to define, not an assumption this function makes for
/// them. Undefined, not silently reported as 0 or 100%, when revenue is
/// zero.
pub fn savings_rate(statement: &IncomeStatement) -> Result<HealthMetric, LedgerError> {
    if statement.total_revenue.is_zero() {
        return Err(LedgerError::InvalidAmount(
            "savings rate is undefined when total revenue is zero".into(),
        ));
    }
    let net = statement.net_income.minor_units() as f64;
    let revenue = statement.total_revenue.minor_units() as f64;
    Ok(HealthMetric {
        name: "savings_rate",
        formula: "(total_revenue - total_expenses) / total_revenue",
        inputs: vec![
            ("total_revenue", statement.total_revenue.to_string()),
            ("total_expenses", statement.total_expenses.to_string()),
            ("net_income", statement.net_income.to_string()),
        ],
        value: net / revenue,
        engine_version: HEALTH_ENGINE_VERSION,
    })
}

/// How many months `liquid_assets` would cover at `monthly_expense`.
/// Deliberately takes both as explicit `Money` arguments rather than
/// deriving "monthly" from a ledger internally, same reasoning as
/// `savings_rate` above: this crate doesn't have real period-scoping, so
/// it never pretends to know what "a month" means on the caller's behalf.
/// Both must share a currency (never silently comparing unrelated
/// numbers), and `monthly_expense` must be positive, a zero or negative
/// figure isn't "infinite runway," it's a nonsensical input.
pub fn liquidity_months(liquid_assets: Money, monthly_expense: Money) -> Result<HealthMetric, LedgerError> {
    if liquid_assets.currency() != monthly_expense.currency() {
        return Err(LedgerError::CurrencyMismatch {
            expected: liquid_assets.currency(),
            found: monthly_expense.currency(),
        });
    }
    if monthly_expense.minor_units() <= 0 {
        return Err(LedgerError::InvalidAmount("monthly expense must be positive to compute a runway".into()));
    }
    let value = liquid_assets.minor_units() as f64 / monthly_expense.minor_units() as f64;
    Ok(HealthMetric {
        name: "liquidity_months",
        formula: "liquid_assets / monthly_expense",
        inputs: vec![
            ("liquid_assets", liquid_assets.to_string()),
            ("monthly_expense", monthly_expense.to_string()),
        ],
        value,
        engine_version: HEALTH_ENGINE_VERSION,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountId, AccountType};
    use crate::currency::Currency;
    use crate::ledger::Ledger;
    use crate::transaction::Transaction;
    use chrono::NaiveDate;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn ledger_with_debt_and_assets() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("loan_payable", "2100", "Loan Payable", AccountType::Liability)).unwrap();
        ledger.add_account(Account::new("owner_equity", "3000", "Owner's Equity", AccountType::Equity)).unwrap();

        let invest = Transaction::new(
            "invest", d(2026, 1, 1), "Owner investment", Money::from_decimal_str("2000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("owner_equity".into()),
        ).unwrap();
        ledger.post(invest.into_balanced_entry().unwrap()).unwrap();

        let loan_amount = Money::from_decimal_str("8000.00", usd()).unwrap();
        let entry = crate::ledger::BalancedEntry::try_new(
            "loan-entry", d(2026, 1, 2), "Loan proceeds", None,
            vec![
                crate::ledger::JournalLine { account_id: AccountId("checking".into()), side: crate::ledger::EntrySide::Debit(loan_amount) },
                crate::ledger::JournalLine { account_id: AccountId("loan_payable".into()), side: crate::ledger::EntrySide::Credit(loan_amount) },
            ],
        ).unwrap();
        ledger.post(entry).unwrap();
        ledger
    }

    #[test]
    fn debt_to_asset_ratio_computes_correctly() {
        let ledger = ledger_with_debt_and_assets();
        let position = ledger.financial_position(usd());
        let metric = debt_to_asset_ratio(&position).unwrap();

        // 8000 liabilities / 10000 assets = 0.8
        assert!((metric.value - 0.8).abs() < 1e-9);
        assert_eq!(metric.formula, "total_liabilities / total_assets");
        assert_eq!(metric.engine_version, HEALTH_ENGINE_VERSION);
        assert_eq!(metric.inputs.len(), 2);
    }

    #[test]
    fn debt_to_asset_ratio_is_undefined_not_fabricated_when_assets_are_zero() {
        let ledger = Ledger::new();
        let position = ledger.financial_position(usd());
        assert!(debt_to_asset_ratio(&position).is_err());
    }

    #[test]
    fn savings_rate_computes_correctly() {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("salary", "4010", "Salary", AccountType::Revenue)).unwrap();
        ledger.add_account(Account::new("rent", "5010", "Rent", AccountType::Expense)).unwrap();

        let income = Transaction::new(
            "income", d(2026, 8, 1), "Paycheck", Money::from_decimal_str("4000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let expense = Transaction::new(
            "expense", d(2026, 8, 2), "Rent", Money::from_decimal_str("-1000.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent".into()),
        ).unwrap();
        ledger.post(income.into_balanced_entry().unwrap()).unwrap();
        ledger.post(expense.into_balanced_entry().unwrap()).unwrap();

        let statement = ledger.income_statement(usd());
        let metric = savings_rate(&statement).unwrap();
        // (4000 - 1000) / 4000 = 0.75
        assert!((metric.value - 0.75).abs() < 1e-9);
    }

    #[test]
    fn savings_rate_is_undefined_not_fabricated_when_revenue_is_zero() {
        let statement = IncomeStatement {
            currency: usd(),
            revenue: vec![],
            expenses: vec![],
            total_revenue: Money::zero(usd()),
            total_expenses: Money::zero(usd()),
            net_income: Money::zero(usd()),
        };
        assert!(savings_rate(&statement).is_err());
    }

    #[test]
    fn liquidity_months_computes_correctly() {
        let liquid = Money::from_decimal_str("6000.00", usd()).unwrap();
        let monthly_expense = Money::from_decimal_str("1500.00", usd()).unwrap();
        let metric = liquidity_months(liquid, monthly_expense).unwrap();
        assert!((metric.value - 4.0).abs() < 1e-9);
    }

    #[test]
    fn liquidity_months_rejects_currency_mismatch() {
        let liquid = Money::from_decimal_str("6000.00", usd()).unwrap();
        let eur_expense = Money::from_decimal_str("1500.00", Currency::new("EUR").unwrap()).unwrap();
        assert!(liquidity_months(liquid, eur_expense).is_err());
    }

    #[test]
    fn liquidity_months_rejects_zero_or_negative_monthly_expense() {
        let liquid = Money::from_decimal_str("6000.00", usd()).unwrap();
        assert!(liquidity_months(liquid, Money::zero(usd())).is_err());
        let negative = Money::from_decimal_str("-100.00", usd()).unwrap();
        assert!(liquidity_months(liquid, negative).is_err());
    }
}
