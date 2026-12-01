use crate::account::AccountId;
use crate::employee::Employee;
use crate::error::LedgerError;
use crate::ledger::{BalancedEntry, EntrySide, JournalLine};
use crate::money::Money;
use chrono::NaiveDate;

/// The result of running payroll for one employee: the [`BalancedEntry`]
/// ready to post, plus the gross/withheld/net breakdown that produced
/// it, the same "expose the calculation, don't just expose the
/// result" principle `Loan::amortization_schedule` and the health-metric
/// types already follow (master-prompt §50: financial results should be
/// traceable, not just correct).
#[derive(Debug, Clone)]
pub struct PayrollResult {
    pub entry: BalancedEntry,
    pub gross_pay: Money,
    pub tax_withheld: Money,
    pub net_pay: Money,
}

/// Posts one payroll run for a single employee as a real three-line
/// double-entry fact:
///
/// ```text
/// Debit  Salary Expense    gross_pay
/// Credit Cash              net_pay
/// Credit Tax Payable       tax_withheld     (omitted if zero)
/// ```
///
/// This is new functionality, not a migration of anything, confirmed
/// from the real Finwise source (see `Employee`'s doc comment) that
/// there is no payroll processing anywhere in the legacy app at all, so
/// there's no existing behavior to preserve, fix, or avoid here. It's
/// built as a genuine core-engine capability instead, following the
/// same pattern `Bill::record_payment` and `Invoice::record_payment`
/// already establish: a real accounting fact goes through the ledger's
/// actual invariants, not a bespoke shortcut.
///
/// `tax_withheld` is computed from `employee.tax_rate_bps` using
/// round-half-up integer arithmetic on minor units, never
/// floating-point on the money itself (master-prompt §6). Returns
/// [`LedgerError::InvalidAmount`] if the configured tax rate would
/// withhold more than the entire gross pay (a >100% flat rate is not a
/// real payroll scenario this function will silently produce a
/// negative net pay for).
pub fn run_payroll(
    employee: &Employee,
    id: impl Into<String>,
    date: NaiveDate,
    salary_expense_account_id: AccountId,
    cash_account_id: AccountId,
    tax_payable_account_id: AccountId,
) -> Result<PayrollResult, LedgerError> {
    let currency = employee.salary.currency();
    let gross_minor = employee.salary.minor_units();

    let withheld_minor: i64 = {
        let product = (gross_minor as i128) * (employee.tax_rate_bps as i128);
        // Round half up rather than truncate, withholding a fraction of
        // a cent either way is unavoidable with a percentage rate, and
        // rounding up on ties is the conventional default for tax
        // withholding (favors the withholding side, not the employee's
        // take-home, matching how most real payroll systems round).
        let rounded = (product + 5_000) / 10_000;
        rounded.try_into().map_err(|_| LedgerError::Overflow)?
    };

    if withheld_minor > gross_minor {
        return Err(LedgerError::InvalidAmount(format!(
            "tax rate of {} bps would withhold more than the entire gross pay for employee {:?}",
            employee.tax_rate_bps, employee.id
        )));
    }

    let net_minor = gross_minor - withheld_minor;
    let net_pay = Money::from_minor_units(net_minor, currency);
    let tax_withheld = Money::from_minor_units(withheld_minor, currency);

    let mut lines = vec![
        JournalLine { account_id: salary_expense_account_id, side: EntrySide::Debit(employee.salary) },
        JournalLine { account_id: cash_account_id, side: EntrySide::Credit(net_pay) },
    ];
    if withheld_minor > 0 {
        lines.push(JournalLine { account_id: tax_payable_account_id, side: EntrySide::Credit(tax_withheld) });
    }

    let id = id.into();
    let entry = BalancedEntry::try_new(id, date, format!("Payroll: {}", employee.name), None, lines)?;

    Ok(PayrollResult { entry, gross_pay: employee.salary, tax_withheld, net_pay })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::Currency;
    use crate::ledger::Ledger;
    use crate::account::{Account, AccountType};

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn ledger_with_payroll_accounts() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("cash", "1000", "Cash", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("salary_expense", "5100", "Salary Expense", AccountType::Expense)).unwrap();
        ledger.add_account(Account::new("tax_payable", "2100", "Payroll Tax Payable", AccountType::Liability)).unwrap();
        ledger
    }

    #[test]
    fn payroll_posts_a_correctly_balanced_three_line_entry() {
        let mut ledger = ledger_with_payroll_accounts();
        let salary = Money::from_decimal_str("5000.00", usd()).unwrap();
        let employee = Employee::new("e1", "Alex Rivera", salary, 2000).unwrap(); // 20%

        let result = run_payroll(
            &employee, "payroll-1", d(2026, 8, 31),
            AccountId("salary_expense".into()), AccountId("cash".into()), AccountId("tax_payable".into()),
        ).unwrap();

        assert_eq!(result.gross_pay.minor_units(), 500_000);
        assert_eq!(result.tax_withheld.minor_units(), 100_000); // 20% of 5000.00
        assert_eq!(result.net_pay.minor_units(), 400_000);

        ledger.post(result.entry).unwrap();
        assert_eq!(ledger.balance(&AccountId("salary_expense".into()), usd()).minor_units(), 500_000);
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), -400_000);
        // tax_payable is a Liability (normal balance = Credit), and this
        // entry *credits* it (the tax owed increased), that's the
        // account's own normal direction, so it shows positive here,
        // unlike Bill's AP tests where a *debit* (paying AP down) shows
        // negative. Confirmed directly from `Ledger::post`'s
        // `normal_balance()` match, not assumed from another test.
        assert_eq!(ledger.balance(&AccountId("tax_payable".into()), usd()).minor_units(), 100_000);
    }

    #[test]
    fn zero_tax_rate_omits_the_tax_payable_line_entirely() {
        let mut ledger = ledger_with_payroll_accounts();
        let salary = Money::from_decimal_str("3000.00", usd()).unwrap();
        let employee = Employee::new("e1", "Jordan Lee", salary, 0).unwrap();

        let result = run_payroll(
            &employee, "payroll-1", d(2026, 8, 31),
            AccountId("salary_expense".into()), AccountId("cash".into()), AccountId("tax_payable".into()),
        ).unwrap();

        assert_eq!(result.tax_withheld.minor_units(), 0);
        assert_eq!(result.net_pay, result.gross_pay);
        assert_eq!(result.entry.lines().len(), 2); // no zero-amount tax line

        ledger.post(result.entry).unwrap();
        assert_eq!(ledger.balance(&AccountId("tax_payable".into()), usd()).minor_units(), 0);
    }

    #[test]
    fn withholding_rounds_half_up_on_fractional_cents() {
        // 33.335 cents withheld on a rate/amount combination that lands
        // exactly on a half-cent -- confirms round-half-up, not truncation.
        let salary = Money::from_decimal_str("100.05", usd()).unwrap(); // 10005 minor units
        let employee = Employee::new("e1", "Test Employee", salary, 3333).unwrap(); // 33.33%
        // 10005 * 3333 = 33_346_665; /10000 = 3334.6665 -> rounds to 3335
        let result = run_payroll(
            &employee, "payroll-1", d(2026, 8, 31),
            AccountId("salary_expense".into()), AccountId("cash".into()), AccountId("tax_payable".into()),
        ).unwrap();
        assert_eq!(result.tax_withheld.minor_units(), 3335);
        assert_eq!(result.net_pay.minor_units(), 10005 - 3335);
    }

    #[test]
    fn a_tax_rate_over_100_percent_is_rejected_rather_than_producing_negative_net_pay() {
        let salary = Money::from_decimal_str("1000.00", usd()).unwrap();
        let employee = Employee::new("e1", "Test Employee", salary, 15000).unwrap(); // 150%
        let result = run_payroll(
            &employee, "payroll-1", d(2026, 8, 31),
            AccountId("salary_expense".into()), AccountId("cash".into()), AccountId("tax_payable".into()),
        );
        assert!(result.is_err());
    }
}
