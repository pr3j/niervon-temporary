use crate::currency::Currency;
use crate::error::LedgerError;
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// A fixed-rate, fixed-term amortizing loan. Interest is expressed in basis
/// points (1/100th of a percent, e.g. `550` = 5.50%) rather than a float;
/// the loan's *terms* are exact by construction; only the payment formula
/// itself needs floating point (see [`Loan::monthly_payment`] docs), and
/// that result is rounded to the currency's minor unit precision
/// immediately, before anything else touches it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Loan {
    pub id: String,
    pub principal: Money,
    pub annual_interest_rate_bps: u32,
    pub term_months: u32,
}

/// One line of an amortization schedule. `principal_portion + interest_portion
/// == payment`, always, by construction, not just usually.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmortizationPayment {
    pub period: u32,
    pub payment: Money,
    pub principal_portion: Money,
    pub interest_portion: Money,
    pub remaining_balance: Money,
}

impl Loan {
    pub fn new(id: impl Into<String>, principal: Money, annual_interest_rate_bps: u32, term_months: u32) -> Result<Self, LedgerError> {
        if term_months == 0 {
            return Err(LedgerError::InvalidAmount("loan term must be at least 1 month".into()));
        }
        if principal.is_zero() || principal.minor_units() < 0 {
            return Err(LedgerError::InvalidAmount("loan principal must be a positive amount".into()));
        }
        Ok(Loan { id: id.into(), principal, annual_interest_rate_bps, term_months })
    }

    fn currency(&self) -> Currency {
        self.principal.currency()
    }

    /// The one place this module uses floating point, and it's isolated on
    /// purpose: the standard fixed-payment amortization formula involves
    /// `(1+r)^-n`, which has no exact closed form in integer or fixed-point
    /// arithmetic for arbitrary rates and terms. The result is rounded to
    /// the currency's minor-unit precision the instant it's computed;
    /// every other calculation in this module (interest accrual, principal
    /// split, remaining balance) is exact `i64`/`i128` integer math from
    /// this point on.
    fn monthly_payment_minor_units(&self) -> Result<i64, LedgerError> {
        let principal = self.principal.minor_units();
        if self.annual_interest_rate_bps == 0 {
            // Zero-interest loan: even split. Any remainder from integer
            // division is absorbed by the final payment in
            // `amortization_schedule`, not by rounding here.
            return principal
                .checked_div(self.term_months as i64)
                .ok_or(LedgerError::Overflow);
        }
        let r = (self.annual_interest_rate_bps as f64) / 10_000.0 / 12.0;
        let n = self.term_months as f64;
        let factor = r / (1.0 - (1.0 + r).powf(-n));
        let payment = (principal as f64) * factor;
        if !payment.is_finite() {
            return Err(LedgerError::Overflow);
        }
        Ok(payment.round() as i64)
    }

    /// Builds the full amortization schedule. The invariant that matters
    /// most here, proven by `schedule_principal_sums_to_exact_original_principal`
    /// below, not just asserted in a comment, is that summing every
    /// period's `principal_portion` equals the original principal exactly,
    /// with no rounding leftover. The last period absorbs any drift that
    /// accumulated from rounding the payment amount on day one; every
    /// other period is a plain, exact integer calculation.
    pub fn amortization_schedule(&self) -> Result<Vec<AmortizationPayment>, LedgerError> {
        let currency = self.currency();
        let payment = self.monthly_payment_minor_units()?;
        let mut remaining = self.principal.minor_units();
        let mut schedule = Vec::with_capacity(self.term_months as usize);

        for period in 1..=self.term_months {
            // Interest for the period, computed in i128 to avoid overflow
            // on the intermediate product, rounded half-up to the nearest
            // minor unit.
            let interest: i64 = if self.annual_interest_rate_bps == 0 {
                0
            } else {
                let numerator = (remaining as i128) * (self.annual_interest_rate_bps as i128);
                let denominator: i128 = 10_000 * 12;
                ((numerator + denominator / 2) / denominator) as i64
            };

            let mut this_payment = payment;
            let mut principal_portion = this_payment - interest;

            // Final period (or an early period where rounding drift would
            // otherwise overshoot the remaining balance): close the loan
            // out exactly rather than leaving a residual balance or going
            // negative.
            if period == self.term_months || principal_portion >= remaining {
                principal_portion = remaining;
                this_payment = principal_portion + interest;
            }

            remaining -= principal_portion;

            schedule.push(AmortizationPayment {
                period,
                payment: Money::from_minor_units(this_payment, currency),
                principal_portion: Money::from_minor_units(principal_portion, currency),
                interest_portion: Money::from_minor_units(interest, currency),
                remaining_balance: Money::from_minor_units(remaining, currency),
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
    fn schedule_principal_sums_to_exact_original_principal() {
        // A rate/term combination that does NOT divide evenly is the point
        // of this test, it's exactly where naive per-period rounding
        // would normally leave a few cents unaccounted for.
        let loan = Loan::new(
            "loan-1",
            Money::from_decimal_str("10000.00", usd()).unwrap(),
            675, // 6.75% APR
            37,  // deliberately not a "round" term
        )
        .unwrap();

        let schedule = loan.amortization_schedule().unwrap();
        let total_principal: i64 = schedule.iter().map(|p| p.principal_portion.minor_units()).sum();

        assert_eq!(total_principal, 1_000_000); // $10,000.00 in cents, exactly
        assert_eq!(schedule.last().unwrap().remaining_balance.minor_units(), 0);
    }

    #[test]
    fn every_period_payment_equals_principal_plus_interest() {
        let loan = Loan::new(
            "loan-2",
            Money::from_decimal_str("25000.00", usd()).unwrap(),
            499,
            60,
        )
        .unwrap();

        for p in loan.amortization_schedule().unwrap() {
            assert_eq!(
                p.payment.minor_units(),
                p.principal_portion.minor_units() + p.interest_portion.minor_units()
            );
        }
    }

    #[test]
    fn zero_interest_loan_splits_evenly_and_still_zeroes_out() {
        let loan = Loan::new("loan-3", Money::from_decimal_str("1000.00", usd()).unwrap(), 0, 3).unwrap();
        let schedule = loan.amortization_schedule().unwrap();

        assert_eq!(schedule.len(), 3);
        for p in &schedule {
            assert_eq!(p.interest_portion.minor_units(), 0);
        }
        assert_eq!(schedule.last().unwrap().remaining_balance.minor_units(), 0);
        let total: i64 = schedule.iter().map(|p| p.principal_portion.minor_units()).sum();
        assert_eq!(total, 100_000);
    }

    #[test]
    fn single_month_loan_pays_off_entirely_in_one_period() {
        let loan = Loan::new("loan-4", Money::from_decimal_str("500.00", usd()).unwrap(), 1200, 1).unwrap();
        let schedule = loan.amortization_schedule().unwrap();
        assert_eq!(schedule.len(), 1);
        assert_eq!(schedule[0].remaining_balance.minor_units(), 0);
        assert_eq!(schedule[0].principal_portion.minor_units(), 50_000);
    }

    #[test]
    fn interest_only_decreases_as_principal_is_paid_down() {
        let loan = Loan::new("loan-5", Money::from_decimal_str("50000.00", usd()).unwrap(), 800, 24).unwrap();
        let schedule = loan.amortization_schedule().unwrap();
        for pair in schedule.windows(2) {
            assert!(pair[1].interest_portion.minor_units() <= pair[0].interest_portion.minor_units());
        }
    }

    #[test]
    fn rejects_zero_term_and_zero_principal() {
        assert!(Loan::new("bad-1", Money::from_decimal_str("100.00", usd()).unwrap(), 500, 0).is_err());
        assert!(Loan::new("bad-2", Money::zero(usd()), 500, 12).is_err());
    }
}
