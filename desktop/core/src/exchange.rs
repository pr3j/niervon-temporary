use crate::currency::Currency;
use crate::error::LedgerError;
use crate::money::Money;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// A single exchange rate between two currencies, effective as of a
/// specific date. Per master-prompt §30: "historical exchange rates" is a
/// named requirement, not an afterthought, `ExchangeRateTable` below
/// keeps every rate ever added rather than overwriting old ones, so a
/// transaction from six months ago converts at the rate that was actually
/// in effect then, not today's rate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExchangeRate {
    pub from: Currency,
    pub to: Currency,
    /// Units of `to` per one unit of `from`. A real-world exchange rate is
    /// market-determined and has no exact rational form in general, this
    /// is the one place in the module floating point is unavoidable, the
    /// same reasoning `Loan`'s payment formula and `anomaly`'s standard
    /// deviation already document elsewhere in this crate. Every
    /// conversion still lands on an exact integer minor-unit result;
    /// only the rate itself is approximate, and only until it's applied.
    pub rate: f64,
    pub as_of: NaiveDate,
}

impl ExchangeRate {
    pub fn new(from: Currency, to: Currency, rate: f64, as_of: NaiveDate) -> Result<Self, LedgerError> {
        if from == to {
            return Err(LedgerError::InvalidAmount(
                "an exchange rate between a currency and itself is meaningless, conversion between matching currencies is always the identity, handled by ExchangeRateTable::convert_as_of without needing a rate at all".into(),
            ));
        }
        if !rate.is_finite() || rate <= 0.0 {
            return Err(LedgerError::InvalidAmount(format!("exchange rate must be a positive, finite number, got {rate}")));
        }
        Ok(ExchangeRate { from, to, rate, as_of })
    }

    /// Converts `amount` (which must be in `self.from`) into `self.to`,
    /// correctly accounting for the two currencies' minor-unit precision
    /// possibly differing (e.g. USD's 2 decimals vs JPY's 0), this is not
    /// just "multiply the integers," a naive version of that would be off
    /// by orders of magnitude whenever precisions don't match.
    pub fn convert(&self, amount: Money) -> Result<Money, LedgerError> {
        if amount.currency() != self.from {
            return Err(LedgerError::CurrencyMismatch { expected: self.from, found: amount.currency() });
        }
        let from_scale = 10f64.powi(self.from.minor_unit_decimals() as i32);
        let to_scale = 10f64.powi(self.to.minor_unit_decimals() as i32);
        let major_amount = amount.minor_units() as f64 / from_scale;
        let converted_major = major_amount * self.rate;
        let to_minor = (converted_major * to_scale).round() as i64;
        Ok(Money::from_minor_units(to_minor, self.to))
    }
}

/// A historical record of exchange rates. Never mutates or overwrites a
/// past rate, `add_rate` only ever adds, and `rate_as_of` looks backward
/// from a given date to find whichever rate was actually in effect then,
/// per §30's "historical exchange rates" requirement.
#[derive(Debug, Clone, Default)]
pub struct ExchangeRateTable {
    rates: Vec<ExchangeRate>,
}

impl ExchangeRateTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_rate(&mut self, rate: ExchangeRate) {
        self.rates.push(rate);
    }

    /// The most recent rate for `from -> to` that was in effect on or
    /// before `date`, never a future rate applied retroactively to a
    /// past transaction.
    pub fn rate_as_of(&self, from: Currency, to: Currency, date: NaiveDate) -> Option<&ExchangeRate> {
        self.rates
            .iter()
            .filter(|r| r.from == from && r.to == to && r.as_of <= date)
            .max_by_key(|r| r.as_of)
    }

    /// Converts `amount` into `to` using whichever rate was in effect on
    /// `date`. Same-currency conversion is always the identity and never
    /// needs a rate lookup at all, this is why `ExchangeRate::new`
    /// refuses to construct a same-currency rate in the first place;
    /// there's no ambiguity to resolve here.
    pub fn convert_as_of(&self, amount: Money, to: Currency, date: NaiveDate) -> Result<Money, LedgerError> {
        if amount.currency() == to {
            return Ok(amount);
        }
        let rate = self.rate_as_of(amount.currency(), to, date).ok_or_else(|| {
            LedgerError::InvalidAmount(format!(
                "no exchange rate found for {} -> {to} as of {date}",
                amount.currency()
            ))
        })?;
        rate.convert(amount)
    }
}

/// The unrealized gain or loss, in `to` currency, from holding an amount
/// that was originally converted at `original_rate` versus what it would
/// convert to now at `current_rate`. Per master-prompt §30's "currency
/// gain/loss where appropriate", this is the concrete shape of that: the
/// same `from`-currency amount, two different points in time, the
/// difference between them.
pub fn currency_gain_loss(
    original_amount: Money,
    original_rate: &ExchangeRate,
    current_rate: &ExchangeRate,
) -> Result<Money, LedgerError> {
    if original_rate.from != current_rate.from || original_rate.to != current_rate.to {
        return Err(LedgerError::InvalidAmount(
            "original_rate and current_rate must be for the same currency pair to compute a gain/loss".into(),
        ));
    }
    let original_value = original_rate.convert(original_amount)?;
    let current_value = current_rate.convert(original_amount)?;
    current_value.checked_sub(&original_value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn eur() -> Currency {
        Currency::new("EUR").unwrap()
    }
    fn jpy() -> Currency {
        Currency::new("JPY").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn converts_between_currencies_of_equal_precision() {
        let rate = ExchangeRate::new(usd(), eur(), 0.92, d(2026, 8, 1)).unwrap();
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let converted = rate.convert(amount).unwrap();
        assert_eq!(converted.currency(), eur());
        assert_eq!(converted.minor_units(), 9200); // 100.00 * 0.92 = 92.00 EUR
    }

    #[test]
    fn correctly_handles_differing_minor_unit_precision() {
        // USD (2 decimals) -> JPY (0 decimals): a naive "multiply the raw
        // integers" approach would be off by a factor of 100.
        let rate = ExchangeRate::new(usd(), jpy(), 149.50, d(2026, 8, 1)).unwrap();
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let converted = rate.convert(amount).unwrap();
        assert_eq!(converted.currency(), jpy());
        assert_eq!(converted.minor_units(), 14950); // 100 USD * 149.50 = 14,950 JPY (0 decimals)
    }

    #[test]
    fn rejects_converting_an_amount_in_the_wrong_currency() {
        let rate = ExchangeRate::new(usd(), eur(), 0.92, d(2026, 8, 1)).unwrap();
        let wrong_currency_amount = Money::from_decimal_str("100.00", eur()).unwrap();
        assert!(matches!(rate.convert(wrong_currency_amount), Err(LedgerError::CurrencyMismatch { .. })));
    }

    #[test]
    fn rejects_same_currency_rate_and_nonpositive_or_nonfinite_rates() {
        assert!(ExchangeRate::new(usd(), usd(), 1.0, d(2026, 8, 1)).is_err());
        assert!(ExchangeRate::new(usd(), eur(), 0.0, d(2026, 8, 1)).is_err());
        assert!(ExchangeRate::new(usd(), eur(), -0.5, d(2026, 8, 1)).is_err());
        assert!(ExchangeRate::new(usd(), eur(), f64::NAN, d(2026, 8, 1)).is_err());
        assert!(ExchangeRate::new(usd(), eur(), f64::INFINITY, d(2026, 8, 1)).is_err());
    }

    #[test]
    fn historical_lookup_uses_the_rate_in_effect_at_the_time_not_the_latest_one() {
        let mut table = ExchangeRateTable::new();
        table.add_rate(ExchangeRate::new(usd(), eur(), 0.90, d(2026, 6, 1)).unwrap());
        table.add_rate(ExchangeRate::new(usd(), eur(), 0.92, d(2026, 7, 1)).unwrap());
        table.add_rate(ExchangeRate::new(usd(), eur(), 0.95, d(2026, 8, 1)).unwrap());

        let amount = Money::from_decimal_str("100.00", usd()).unwrap();

        // A transaction dated in mid-June should use the June rate, not
        // August's, even though August's rate is the most recently added.
        let mid_june = table.convert_as_of(amount, eur(), d(2026, 6, 15)).unwrap();
        assert_eq!(mid_june.minor_units(), 9000);

        let mid_july = table.convert_as_of(amount, eur(), d(2026, 7, 15)).unwrap();
        assert_eq!(mid_july.minor_units(), 9200);

        let september = table.convert_as_of(amount, eur(), d(2026, 9, 1)).unwrap();
        assert_eq!(september.minor_units(), 9500);
    }

    #[test]
    fn no_rate_before_the_first_known_date_is_a_clear_error_not_a_guess() {
        let mut table = ExchangeRateTable::new();
        table.add_rate(ExchangeRate::new(usd(), eur(), 0.92, d(2026, 7, 1)).unwrap());
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let result = table.convert_as_of(amount, eur(), d(2026, 1, 1)); // before any known rate
        assert!(result.is_err());
    }

    #[test]
    fn same_currency_conversion_is_the_identity_and_needs_no_rate() {
        let table = ExchangeRateTable::new(); // deliberately empty
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let result = table.convert_as_of(amount, usd(), d(2026, 8, 1)).unwrap();
        assert_eq!(result, amount);
    }

    #[test]
    fn currency_gain_loss_reflects_a_rate_move_correctly() {
        let bought_at = ExchangeRate::new(usd(), eur(), 0.90, d(2026, 6, 1)).unwrap();
        let now_at = ExchangeRate::new(usd(), eur(), 0.95, d(2026, 8, 1)).unwrap();
        let original_amount = Money::from_decimal_str("1000.00", usd()).unwrap();

        let gain = currency_gain_loss(original_amount, &bought_at, &now_at).unwrap();
        // 1000 USD was worth 900 EUR when converted, now worth 950 EUR -> 50 EUR gain.
        assert_eq!(gain.currency(), eur());
        assert_eq!(gain.minor_units(), 5000);
    }

    #[test]
    fn currency_gain_loss_rejects_mismatched_rate_pairs() {
        let usd_eur = ExchangeRate::new(usd(), eur(), 0.90, d(2026, 6, 1)).unwrap();
        let usd_jpy = ExchangeRate::new(usd(), jpy(), 149.0, d(2026, 8, 1)).unwrap();
        let amount = Money::from_decimal_str("1000.00", usd()).unwrap();
        assert!(currency_gain_loss(amount, &usd_eur, &usd_jpy).is_err());
    }
}
