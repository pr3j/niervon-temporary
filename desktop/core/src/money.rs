use crate::currency::Currency;
use crate::error::LedgerError;
use serde::{Deserialize, Serialize};
use std::fmt;

/// An authoritative monetary amount: an integer count of minor units
/// (cents, fen, fils...) tagged with its currency. There is no `f64`
/// anywhere in this type on purpose, see the project's Phase 1 discovery
/// notes on why floating point must never be the source of truth for
/// financial amounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    minor_units: i64,
    currency: Currency,
}

impl Money {
    pub fn from_minor_units(minor_units: i64, currency: Currency) -> Self {
        Money { minor_units, currency }
    }

    /// Convenience constructor from a "major unit" decimal string (e.g.
    /// "12.34"), so callers never do their own float math to get here.
    /// Rejects anything that doesn't cleanly fit the currency's minor-unit
    /// precision instead of silently rounding.
    pub fn from_decimal_str(amount: &str, currency: Currency) -> Result<Self, LedgerError> {
        let negative = amount.starts_with('-');
        let unsigned = amount.trim_start_matches('-');
        let decimals = currency.minor_unit_decimals() as usize;

        let (whole, frac) = match unsigned.split_once('.') {
            Some((w, f)) => (w, f),
            None => (unsigned, ""),
        };

        if frac.len() > decimals || !whole.chars().all(|c| c.is_ascii_digit())
            || !frac.chars().all(|c| c.is_ascii_digit())
        {
            return Err(LedgerError::InvalidAmount(amount.to_string()));
        }

        let whole_val: i64 = whole.parse().map_err(|_| LedgerError::InvalidAmount(amount.to_string()))?;
        let frac_padded = format!("{:0<width$}", frac, width = decimals);
        let frac_val: i64 = if decimals == 0 {
            0
        } else {
            frac_padded.parse().map_err(|_| LedgerError::InvalidAmount(amount.to_string()))?
        };

        let scale = 10i64.checked_pow(decimals as u32).ok_or(LedgerError::Overflow)?;
        let mut total = whole_val
            .checked_mul(scale)
            .and_then(|v| v.checked_add(frac_val))
            .ok_or(LedgerError::Overflow)?;
        if negative {
            total = -total;
        }
        Ok(Money::from_minor_units(total, currency))
    }

    pub fn zero(currency: Currency) -> Self {
        Money { minor_units: 0, currency }
    }

    pub fn minor_units(&self) -> i64 {
        self.minor_units
    }

    pub fn currency(&self) -> Currency {
        self.currency
    }

    pub fn is_zero(&self) -> bool {
        self.minor_units == 0
    }

    /// Checked addition. Refuses to silently mix currencies (master-prompt
    /// §30) and refuses to silently overflow.
    pub fn checked_add(&self, other: &Money) -> Result<Money, LedgerError> {
        if self.currency != other.currency {
            return Err(LedgerError::CurrencyMismatch {
                expected: self.currency,
                found: other.currency,
            });
        }
        let sum = self
            .minor_units
            .checked_add(other.minor_units)
            .ok_or(LedgerError::Overflow)?;
        Ok(Money::from_minor_units(sum, self.currency))
    }

    pub fn checked_sub(&self, other: &Money) -> Result<Money, LedgerError> {
        if self.currency != other.currency {
            return Err(LedgerError::CurrencyMismatch {
                expected: self.currency,
                found: other.currency,
            });
        }
        let diff = self
            .minor_units
            .checked_sub(other.minor_units)
            .ok_or(LedgerError::Overflow)?;
        Ok(Money::from_minor_units(diff, self.currency))
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let decimals = self.currency.minor_unit_decimals();
        if decimals == 0 {
            return f.pad(&format!("{} {}", self.minor_units, self.currency));
        }
        let scale = 10i64.pow(decimals);
        let whole = self.minor_units / scale;
        let frac = (self.minor_units % scale).abs();
        // Integer division truncates toward zero, so a negative amount
        // smaller than one whole unit (e.g. -5 cents) gives `whole == 0`,
        // which carries no sign of its own. Without this, "-$0.05"
        // would silently print as "0.05 USD". Found by a property test
        // deliberately targeting this exact band after a broader,
        // uniformly-distributed property test passed 256/256 without ever
        // sampling it by chance.
        let sign = if self.minor_units < 0 && whole == 0 { "-" } else { "" };
        let formatted = format!("{sign}{}.{:0width$} {}", whole, frac, self.currency, width = decimals as usize);
        f.pad(&formatted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    #[test]
    fn parses_decimal_strings_exactly() {
        let m = Money::from_decimal_str("12.34", usd()).unwrap();
        assert_eq!(m.minor_units(), 1234);
    }

    #[test]
    fn rejects_over_precise_amounts() {
        // USD has 2 decimal places; a third digit must be rejected, not rounded.
        assert!(Money::from_decimal_str("12.345", usd()).is_err());
    }

    #[test]
    fn refuses_to_mix_currencies() {
        let usd_amt = Money::from_decimal_str("10.00", usd()).unwrap();
        let eur_amt = Money::from_decimal_str("10.00", Currency::new("EUR").unwrap()).unwrap();
        assert!(matches!(
            usd_amt.checked_add(&eur_amt),
            Err(LedgerError::CurrencyMismatch { .. })
        ));
    }

    #[test]
    fn zero_decimal_currency_has_no_fractional_part() {
        let jpy = Currency::new("JPY").unwrap();
        let m = Money::from_decimal_str("500", jpy).unwrap();
        assert_eq!(m.minor_units(), 500);
        assert_eq!(m.to_string(), "500 JPY");
    }

    /// Regression test for a real bug found by property testing
    /// (`core/tests/properties.rs`), not written in anticipation of one:
    /// a negative amount smaller than one whole unit was silently losing
    /// its sign, because `whole == 0` carries no sign of its own once
    /// integer division truncates toward zero.
    #[test]
    fn small_negative_amounts_keep_their_sign() {
        let cents = Money::from_minor_units(-5, usd());
        assert_eq!(cents.to_string(), "-0.05 USD");
        let one_cent = Money::from_minor_units(-1, usd());
        assert_eq!(one_cent.to_string(), "-0.01 USD");
        // Sanity check the boundary doesn't break the already-correct case.
        let a_dollar = Money::from_minor_units(-100, usd());
        assert_eq!(a_dollar.to_string(), "-1.00 USD");
    }

    /// Regression test for a real bug found by actually running the demo
    /// CLI, not by inspection: a plain `write!(f, ...)` inside a custom
    /// `Display` impl does not automatically respect an outer format
    /// string's width/alignment flags (`{:<12}`), that only happens if
    /// the impl builds the full string and calls `f.pad()` on it. Without
    /// this fix, a table of formatted amounts printed with zero spacing
    /// between columns.
    #[test]
    fn respects_outer_width_and_alignment_formatting() {
        let amount = Money::from_decimal_str("534.56", usd()).unwrap();
        assert_eq!(format!("{amount:<15}|"), "534.56 USD     |");
        assert_eq!(format!("{amount:>15}|"), "     534.56 USD|");
    }
}
