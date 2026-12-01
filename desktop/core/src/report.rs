use crate::account::{AccountId, AccountType};
use crate::currency::Currency;
use crate::error::LedgerError;
use crate::ledger::{BalancedEntry, EntrySide, JournalLine, Ledger};
use crate::money::Money;
use chrono::NaiveDate;

/// One line of a statement: an account and its balance on its own normal
/// side (so it always reads as a positive, intuitive number regardless of
/// whether the account is debit- or credit-normal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementLine {
    pub account_id: AccountId,
    pub balance: Money,
}

#[derive(Debug, Clone)]
pub struct IncomeStatement {
    pub currency: Currency,
    pub revenue: Vec<StatementLine>,
    pub expenses: Vec<StatementLine>,
    pub total_revenue: Money,
    pub total_expenses: Money,
    pub net_income: Money,
}

#[derive(Debug, Clone)]
pub struct FinancialPosition {
    pub currency: Currency,
    pub assets: Vec<StatementLine>,
    pub liabilities: Vec<StatementLine>,
    pub equity: Vec<StatementLine>,
    pub total_assets: Money,
    pub total_liabilities: Money,
    pub total_equity: Money,
    /// Revenue minus expenses, not yet closed into equity, see
    /// [`Ledger::close_period`] for the real closing operation that
    /// rolls this into a Retained Earnings account. This field exists
    /// so the accounting equation below can be checked *before*
    /// closing, which is the more useful thing to verify: closing
    /// entries are bookkeeping housekeeping, they shouldn't be required
    /// for the fundamental equation to hold.
    pub unclosed_net_income: Money,
}

impl Ledger {
    fn lines_for(&self, currency: Currency, types: &[AccountType]) -> (Vec<StatementLine>, Money) {
        let mut lines = Vec::new();
        let mut total = Money::zero(currency);
        for account in self.accounts() {
            if !types.contains(&account.account_type) {
                continue;
            }
            let balance = self.balance(&account.id, currency);
            if balance.is_zero() {
                continue;
            }
            total = total.checked_add(&balance).expect("statement total overflow");
            lines.push(StatementLine { account_id: account.id.clone(), balance });
        }
        (lines, total)
    }

    /// Revenue and expenses for the period, for every posted entry
    /// currently in the ledger (this crate has no period/date filtering
    /// yet, see the architecture notes for what's still open). Every
    /// balance is already on its account's normal side via `self.balance`,
    /// so revenue and expense totals both read as plain positive numbers.
    pub fn income_statement(&self, currency: Currency) -> IncomeStatement {
        let (revenue, total_revenue) = self.lines_for(currency, &[AccountType::Revenue]);
        let (expenses, total_expenses) = self.lines_for(currency, &[AccountType::Expense]);
        let net_income = total_revenue.checked_sub(&total_expenses).expect("net income overflow");
        IncomeStatement { currency, revenue, expenses, total_revenue, total_expenses, net_income }
    }

    /// Assets, liabilities, and equity as of the ledger's current state.
    ///
    /// The property worth actually checking (see the test below, not just
    /// this comment): `total_assets == total_liabilities + total_equity +
    /// unclosed_net_income`. This is the fundamental accounting equation,
    /// and nothing in this function enforces it; it falls out for free as
    /// a mathematical consequence of every posted entry already satisfying
    /// `BalancedEntry`'s debit==credit invariant. If this equation ever
    /// failed to hold, it would mean the ledger invariant itself had a bug,
    /// not that this reporting function needed a fix.
    pub fn financial_position(&self, currency: Currency) -> FinancialPosition {
        let (assets, total_assets) = self.lines_for(currency, &[AccountType::Asset]);
        let (liabilities, total_liabilities) = self.lines_for(currency, &[AccountType::Liability]);
        let (equity, total_equity) = self.lines_for(currency, &[AccountType::Equity]);
        let income_statement = self.income_statement(currency);

        FinancialPosition {
            currency,
            assets,
            liabilities,
            equity,
            total_assets,
            total_liabilities,
            total_equity,
            unclosed_net_income: income_statement.net_income,
        }
    }

    /// Closes an accounting period: zeroes every revenue and expense
    /// account's balance and rolls the net income (or loss) into
    /// `retained_earnings_account_id`, as one real posted
    /// [`BalancedEntry`], not a display-only recalculation.
    ///
    /// This doesn't need `income_statement`/`financial_position` to
    /// support date-range filtering (a real, separate, still-open gap)
    /// to be correct for its own purpose: after closing, every
    /// revenue/expense account balance is genuinely zero, so the *next*
    /// call to `income_statement()` naturally reflects only what's
    /// posted after this point, no date filtering required. Closing is
    /// what makes "the current period" a meaningful, self-resetting
    /// concept here, not a workaround for a missing feature.
    ///
    /// Returns [`LedgerError::EmptyEntry`] if there's nothing to close
    /// (every revenue/expense account is already zero and net income is
    /// zero), reuses `BalancedEntry::try_new`'s own empty-entry
    /// behavior rather than inventing a separate "nothing to do" case.
    ///
    /// Deliberately does not lock the period afterward, that's a
    /// separate, composable decision (`lock_period`), not something
    /// this function assumes every caller wants.
    pub fn close_period(
        &mut self,
        currency: Currency,
        retained_earnings_account_id: &AccountId,
        closing_date: NaiveDate,
        id: impl Into<String>,
    ) -> Result<BalancedEntry, LedgerError> {
        let income_statement = self.income_statement(currency);
        let mut lines = Vec::new();

        for line in &income_statement.revenue {
            lines.push(JournalLine { account_id: line.account_id.clone(), side: EntrySide::Debit(line.balance) });
        }
        for line in &income_statement.expenses {
            lines.push(JournalLine { account_id: line.account_id.clone(), side: EntrySide::Credit(line.balance) });
        }

        let net_income = income_statement.net_income;
        if net_income.minor_units() > 0 {
            lines.push(JournalLine {
                account_id: retained_earnings_account_id.clone(),
                side: EntrySide::Credit(net_income),
            });
        } else if net_income.minor_units() < 0 {
            let loss = Money::from_minor_units(-net_income.minor_units(), currency);
            lines.push(JournalLine { account_id: retained_earnings_account_id.clone(), side: EntrySide::Debit(loss) });
        }

        let entry = BalancedEntry::try_new(id, closing_date, "Period closing entry", None, lines)?;
        self.post(entry.clone())?;
        Ok(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use crate::account::{Account, AccountType};
    use crate::transaction::Transaction;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn sample_ledger() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("equipment", "1500", "Equipment", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("loan_payable", "2100", "Loan Payable", AccountType::Liability)).unwrap();
        ledger.add_account(Account::new("owner_equity", "3000", "Owner's Equity", AccountType::Equity)).unwrap();
        ledger.add_account(Account::new("salary", "4010", "Salary", AccountType::Revenue)).unwrap();
        ledger.add_account(Account::new("rent_expense", "5010", "Rent", AccountType::Expense)).unwrap();
        ledger
    }

    #[test]
    fn income_statement_computes_net_income_from_revenue_and_expenses() {
        let mut ledger = sample_ledger();
        let usd = usd();

        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 1), "Paycheck",
            Money::from_decimal_str("4000.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let rent = Transaction::new(
            "tx-2", d(2026, 8, 2), "Rent",
            Money::from_decimal_str("-1500.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("rent_expense".into()),
        ).unwrap();

        ledger.post(paycheck.into_balanced_entry().unwrap()).unwrap();
        ledger.post(rent.into_balanced_entry().unwrap()).unwrap();

        let statement = ledger.income_statement(usd);
        assert_eq!(statement.total_revenue.minor_units(), 400_000);
        assert_eq!(statement.total_expenses.minor_units(), 150_000);
        assert_eq!(statement.net_income.minor_units(), 250_000);
    }

    /// Posts an owner investment (Debit Checking, Credit Owner's Equity), 
    /// pulled out purely to keep the equation test's main body readable.
    fn post_owner_investment(ledger: &mut Ledger, currency: Currency) {
        let amount = Money::from_decimal_str("5000.00", currency).unwrap();
        let entry = crate::ledger::BalancedEntry::try_new(
            "je-invest", d(2026, 8, 1), "Owner investment", None,
            vec![
                crate::ledger::JournalLine { account_id: AccountId("checking".into()), side: crate::ledger::EntrySide::Debit(amount) },
                crate::ledger::JournalLine { account_id: AccountId("owner_equity".into()), side: crate::ledger::EntrySide::Credit(amount) },
            ],
        ).unwrap();
        ledger.post(entry).unwrap();
    }

    #[test]
    fn accounting_equation_holds_without_being_separately_enforced() {
        let mut ledger = sample_ledger();
        let usd = usd();

        // Owner invests cash (equity increases).
        post_owner_investment(&mut ledger, usd);

        // Take out a loan to buy equipment.
        let loan_amount = Money::from_decimal_str("8000.00", usd).unwrap();
        let entry = crate::ledger::BalancedEntry::try_new(
            "je-loan", d(2026, 8, 3), "Equipment loan", None,
            vec![
                crate::ledger::JournalLine { account_id: AccountId("equipment".into()), side: crate::ledger::EntrySide::Debit(loan_amount) },
                crate::ledger::JournalLine { account_id: AccountId("loan_payable".into()), side: crate::ledger::EntrySide::Credit(loan_amount) },
            ],
        ).unwrap();
        ledger.post(entry).unwrap();

        // Earn revenue and pay an expense.
        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 5), "Consulting income",
            Money::from_decimal_str("3000.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let rent = Transaction::new(
            "tx-2", d(2026, 8, 6), "Rent",
            Money::from_decimal_str("-1200.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("rent_expense".into()),
        ).unwrap();
        ledger.post(paycheck.into_balanced_entry().unwrap()).unwrap();
        ledger.post(rent.into_balanced_entry().unwrap()).unwrap();

        let position = ledger.financial_position(usd);

        let rhs = position
            .total_liabilities
            .checked_add(&position.total_equity)
            .unwrap()
            .checked_add(&position.unclosed_net_income)
            .unwrap();

        assert_eq!(position.total_assets.minor_units(), rhs.minor_units());
    }

    #[test]
    fn close_period_zeroes_revenue_and_expense_and_rolls_profit_into_retained_earnings() {
        let mut ledger = sample_ledger();
        ledger.add_account(Account::new("retained_earnings", "3900", "Retained Earnings", AccountType::Equity)).unwrap();
        let usd = usd();

        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 1), "Consulting income",
            Money::from_decimal_str("4000.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let rent = Transaction::new(
            "tx-2", d(2026, 8, 2), "Rent",
            Money::from_decimal_str("-1500.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("rent_expense".into()),
        ).unwrap();
        ledger.post(paycheck.into_balanced_entry().unwrap()).unwrap();
        ledger.post(rent.into_balanced_entry().unwrap()).unwrap();

        ledger.close_period(usd, &AccountId("retained_earnings".into()), d(2026, 8, 31), "close-aug").unwrap();

        // Revenue and expense accounts are genuinely zeroed, not just
        // hidden from a filtered report.
        assert_eq!(ledger.balance(&AccountId("salary".into()), usd).minor_units(), 0);
        assert_eq!(ledger.balance(&AccountId("rent_expense".into()), usd).minor_units(), 0);
        // Retained Earnings (Equity, normal=Credit) received the 2500.00
        // profit as a credit -> shows positive.
        assert_eq!(ledger.balance(&AccountId("retained_earnings".into()), usd).minor_units(), 250_000);

        // The next income statement reflects only what's posted after
        // closing -- which is nothing -- with no date filtering needed.
        let next_period = ledger.income_statement(usd);
        assert_eq!(next_period.net_income.minor_units(), 0);
        assert!(next_period.revenue.is_empty());
        assert!(next_period.expenses.is_empty());

        // The accounting equation still holds after closing, now with
        // zero unclosed net income (it's all in equity now).
        let position = ledger.financial_position(usd);
        assert_eq!(position.unclosed_net_income.minor_units(), 0);
        let rhs = position.total_liabilities.checked_add(&position.total_equity).unwrap();
        assert_eq!(position.total_assets.minor_units(), rhs.minor_units());
    }

    #[test]
    fn close_period_debits_retained_earnings_for_a_loss() {
        let mut ledger = sample_ledger();
        ledger.add_account(Account::new("retained_earnings", "3900", "Retained Earnings", AccountType::Equity)).unwrap();
        let usd = usd();

        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 1), "Small income",
            Money::from_decimal_str("500.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let rent = Transaction::new(
            "tx-2", d(2026, 8, 2), "Rent",
            Money::from_decimal_str("-1500.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("rent_expense".into()),
        ).unwrap();
        ledger.post(paycheck.into_balanced_entry().unwrap()).unwrap();
        ledger.post(rent.into_balanced_entry().unwrap()).unwrap();

        ledger.close_period(usd, &AccountId("retained_earnings".into()), d(2026, 8, 31), "close-aug").unwrap();

        // A 1000.00 loss debits Retained Earnings (Equity, normal=Credit)
        // -> shows negative.
        assert_eq!(ledger.balance(&AccountId("retained_earnings".into()), usd).minor_units(), -100_000);
    }

    #[test]
    fn closing_with_nothing_to_close_is_a_real_error_not_a_silent_no_op() {
        let mut ledger = sample_ledger();
        ledger.add_account(Account::new("retained_earnings", "3900", "Retained Earnings", AccountType::Equity)).unwrap();
        let result = ledger.close_period(usd(), &AccountId("retained_earnings".into()), d(2026, 8, 31), "close-aug");
        assert!(matches!(result, Err(LedgerError::EmptyEntry)));
    }

    #[test]
    fn a_period_can_be_closed_then_locked_and_the_lock_is_real() {
        let mut ledger = sample_ledger();
        ledger.add_account(Account::new("retained_earnings", "3900", "Retained Earnings", AccountType::Equity)).unwrap();
        let usd = usd();

        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 1), "Income",
            Money::from_decimal_str("1000.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        ledger.post(paycheck.into_balanced_entry().unwrap()).unwrap();

        ledger.close_period(usd, &AccountId("retained_earnings".into()), d(2026, 8, 31), "close-aug").unwrap();
        ledger.lock_period(2026, 8).unwrap();

        let late_entry = Transaction::new(
            "tx-2", d(2026, 8, 15), "Late-discovered income",
            Money::from_decimal_str("50.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let result = ledger.post(late_entry.into_balanced_entry().unwrap());
        assert!(matches!(result, Err(LedgerError::PeriodLocked(_))));
    }

    #[test]
    fn accounts_with_zero_balance_are_omitted_from_statements() {
        let ledger = sample_ledger();
        let statement = ledger.income_statement(usd());
        assert!(statement.revenue.is_empty());
        assert!(statement.expenses.is_empty());
        assert_eq!(statement.net_income.minor_units(), 0);
    }
}
