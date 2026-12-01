use crate::error::LedgerError;
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// An employee roster record.
///
/// Confirmed from the real Finwise source: there is no `payEmployee`
/// function, no payroll processing, and nothing anywhere reads
/// `employee.salary` to calculate or post anything. Unlike `Bill`
/// (which at least had an inert `payBill` that built a journal entry it
/// never posted) or `BankAccount` (which had a fake "sync" button),
/// `Employee` has no behavior beyond CRUD at all in the legacy app, a
/// name, a position, a salary, and a tax rate, purely for record-keeping.
/// Payroll itself (actually paying an employee, posting the ledger
/// entries, withholding tax) remains a real, separate core-engine gap;
/// this type only restores the roster data, it doesn't invent the
/// missing feature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Employee {
    pub id: String,
    pub name: String,
    /// `Option` because the real legacy form doesn't require it, only
    /// `name` and a nonzero `salary` gate `addEmployee` (confirmed:
    /// `if (!newEmployee.name || !newEmployee.salary) return;`).
    pub position: Option<String>,
    pub salary: Money,
    /// Whole percentage points scaled to basis points (1% = 100 bps),
    /// the same representation `Loan::annual_interest_rate_bps` already
    /// uses for the same reason, confirmed from the real source
    /// (`taxRate: 20` default, `taxRates` map using values like 19, 20,
    /// 9): the legacy field is a plain percentage number, not a
    /// fraction.
    pub tax_rate_bps: u32,
}

impl Employee {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        salary: Money,
        tax_rate_bps: u32,
    ) -> Result<Self, LedgerError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("employee name cannot be empty".into()));
        }
        if salary.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("employee salary must be positive".into()));
        }
        Ok(Employee { id: id.into(), name, position: None, salary, tax_rate_bps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::currency::Currency;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    #[test]
    fn rejects_blank_name() {
        let salary = Money::from_decimal_str("50000.00", usd()).unwrap();
        assert!(Employee::new("e1", "   ", salary, 2000).is_err());
    }

    #[test]
    fn rejects_zero_or_negative_salary() {
        assert!(Employee::new("e1", "Alex Rivera", Money::zero(usd()), 2000).is_err());
        let negative = Money::from_decimal_str("-1.00", usd()).unwrap();
        assert!(Employee::new("e1", "Alex Rivera", negative, 2000).is_err());
    }

    #[test]
    fn accepts_valid_employee_with_no_position_set_by_default() {
        let salary = Money::from_decimal_str("75000.00", usd()).unwrap();
        let employee = Employee::new("e1", "Alex Rivera", salary, 2000).unwrap();
        assert_eq!(employee.position, None);
        assert_eq!(employee.tax_rate_bps, 2000);
    }
}
