use crate::currency::Currency;
use crate::error::LedgerError;
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// A depreciable fixed asset. Unlike [`crate::loan::Loan`], straight-line
/// depreciation needs no floating point anywhere, it's exact integer
/// division of the depreciable base across the useful life, with the final
/// period absorbing whatever remainder integer division leaves behind. That
/// contrast is worth keeping in mind: not every deterministic financial
/// calculation needs the loan module's float-isolation treatment, but every
/// one of them needs the same discipline of landing on an exact result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub name: String,
    pub purchase_cost: Money,
    pub salvage_value: Money,
    pub useful_life_months: u32,
}

/// One period of a depreciation schedule.
/// `accumulated_depreciation + book_value == purchase_cost`, always.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepreciationEntry {
    pub period: u32,
    pub depreciation_expense: Money,
    pub accumulated_depreciation: Money,
    pub book_value: Money,
}

impl Asset {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        purchase_cost: Money,
        salvage_value: Money,
        useful_life_months: u32,
    ) -> Result<Self, LedgerError> {
        if purchase_cost.currency() != salvage_value.currency() {
            return Err(LedgerError::CurrencyMismatch {
                expected: purchase_cost.currency(),
                found: salvage_value.currency(),
            });
        }
        if useful_life_months == 0 {
            return Err(LedgerError::InvalidAmount("useful life must be at least 1 month".into()));
        }
        if purchase_cost.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("purchase cost must be positive".into()));
        }
        if salvage_value.minor_units() < 0 || salvage_value.minor_units() > purchase_cost.minor_units() {
            return Err(LedgerError::InvalidAmount(
                "salvage value must be between zero and the purchase cost".into(),
            ));
        }
        Ok(Asset { id: id.into(), name: name.into(), purchase_cost, salvage_value, useful_life_months })
    }

    fn currency(&self) -> Currency {
        self.purchase_cost.currency()
    }

    /// Straight-line depreciation schedule. `depreciable_base =
    /// purchase_cost - salvage_value`, split evenly across
    /// `useful_life_months` via integer division; the last period takes
    /// whatever the division left over, so accumulated depreciation lands
    /// on exactly `purchase_cost - salvage_value`, not "close to it."
    pub fn straight_line_schedule(&self) -> Result<Vec<DepreciationEntry>, LedgerError> {
        let currency = self.currency();
        let depreciable_base = self
            .purchase_cost
            .checked_sub(&self.salvage_value)?
            .minor_units();

        let per_period = depreciable_base / self.useful_life_months as i64;
        let mut accumulated: i64 = 0;
        let mut schedule = Vec::with_capacity(self.useful_life_months as usize);

        for period in 1..=self.useful_life_months {
            let expense = if period == self.useful_life_months {
                depreciable_base - accumulated
            } else {
                per_period
            };
            accumulated += expense;
            let book_value = self.purchase_cost.minor_units() - accumulated;

            schedule.push(DepreciationEntry {
                period,
                depreciation_expense: Money::from_minor_units(expense, currency),
                accumulated_depreciation: Money::from_minor_units(accumulated, currency),
                book_value: Money::from_minor_units(book_value, currency),
            });
        }

        Ok(schedule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    #[test]
    fn schedule_reaches_salvage_value_exactly_even_with_a_non_dividing_term() {
        // $10,000 cost, $1,000 salvage -> $9,000 depreciable base over 36
        // months. 9000 / 36 = 250.00 evenly... so use a term that does NOT
        // divide evenly to actually exercise the remainder-absorption path.
        let asset = Asset::new(
            "asset-1", "Delivery Van",
            Money::from_decimal_str("10000.00", usd()).unwrap(),
            Money::from_decimal_str("1000.00", usd()).unwrap(),
            37,
        ).unwrap();

        let schedule = asset.straight_line_schedule().unwrap();
        let last = schedule.last().unwrap();

        assert_eq!(last.book_value.minor_units(), 100_000); // exactly $1,000.00 salvage value
        assert_eq!(last.accumulated_depreciation.minor_units(), 900_000); // exactly $9,000.00 depreciated
    }

    #[test]
    fn every_period_expense_sums_to_accumulated_depreciation() {
        let asset = Asset::new(
            "asset-2", "Laptop",
            Money::from_decimal_str("2400.00", usd()).unwrap(),
            Money::zero(usd()),
            24,
        ).unwrap();

        let schedule = asset.straight_line_schedule().unwrap();
        let total_expense: i64 = schedule.iter().map(|e| e.depreciation_expense.minor_units()).sum();
        assert_eq!(total_expense, schedule.last().unwrap().accumulated_depreciation.minor_units());
        assert_eq!(total_expense, 240_000); // fully depreciated to zero salvage value
    }

    #[test]
    fn book_value_plus_accumulated_always_equals_purchase_cost() {
        let asset = Asset::new(
            "asset-3", "Machinery",
            Money::from_decimal_str("15750.00", usd()).unwrap(),
            Money::from_decimal_str("2250.00", usd()).unwrap(),
            13,
        ).unwrap();

        for entry in asset.straight_line_schedule().unwrap() {
            assert_eq!(
                entry.book_value.minor_units() + entry.accumulated_depreciation.minor_units(),
                1_575_000
            );
        }
    }

    #[test]
    fn rejects_salvage_value_exceeding_purchase_cost() {
        let result = Asset::new(
            "bad-1", "Nonsense",
            Money::from_decimal_str("100.00", usd()).unwrap(),
            Money::from_decimal_str("200.00", usd()).unwrap(),
            12,
        );
        assert!(result.is_err());
    }

    #[test]
    fn rejects_zero_useful_life() {
        let result = Asset::new(
            "bad-2", "Nonsense",
            Money::from_decimal_str("100.00", usd()).unwrap(),
            Money::zero(usd()),
            0,
        );
        assert!(result.is_err());
    }

    #[test]
    fn fully_depreciating_asset_with_no_salvage_value_zeroes_out() {
        let asset = Asset::new(
            "asset-4", "Furniture",
            Money::from_decimal_str("999.99", usd()).unwrap(),
            Money::zero(usd()),
            7,
        ).unwrap();
        let schedule = asset.straight_line_schedule().unwrap();
        assert_eq!(schedule.last().unwrap().book_value.minor_units(), 0);
    }
}
