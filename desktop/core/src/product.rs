use crate::error::LedgerError;
use crate::money::Money;
use serde::{Deserialize, Serialize};

/// An inventory product/SKU record.
///
/// Confirmed from the real Finwise source (`App.tsx` line 46, `interface
/// Product`; `addProduct`/`updateStock`, lines ~1906, ~1950): stock
/// adjustment (`updateStock`, add/remove) and low-stock detection
/// (`getLowStockProducts`, `quantity <= minStock`) are genuine, correct,
/// working features, ported here as `is_low_stock`.
///
/// `calculateInventoryValue`'s three valuation methods are deliberately
/// **not** ported, because two of the three are confirmed accounting
/// bugs, not real functionality worth preserving (master-prompt §46:
/// "If its implementation is poor: rewrite it", this is the "poor"
/// case, not a fake-but-harmless one):
/// - "LIFO" sums `quantity * price` (sale price), not `quantity * cost`;
///   that isn't LIFO valuation by any accounting definition. It's
///   just a different, wrong number.
/// - "Average" cost computes one single average `cost` blended across
///   *every* product in the whole inventory regardless of what it is
///   (`products.reduce((sum, p) => sum + p.cost, 0) / products.length`),
///   then applies that one blended number to every product's own
///   quantity. Averaging the cost of unrelated SKUs together (a $5 pen
///   and a $5,000 laptop) and pricing both at the blended figure isn't a
///   real weighted-average-cost method.
/// - Only "FIFO" (`quantity * cost`) is arithmetically sound here, but
///   only because with a single `cost` field per product (no purchase-lot
///   history), FIFO and LIFO are mathematically identical anyway, the
///   legacy shape has nothing that would let them differ. Real FIFO/LIFO
///   valuation needs cost-layer tracking (purchase lots consumed in
///   order), which is a genuine, separate core-engine feature this
///   migration doesn't attempt to invent, flagged as a real gap, not
///   quietly built partway.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub sku: String,
    pub quantity: u32,
    pub price: Money,
    pub cost: Money,
    pub category: Option<String>,
    pub min_stock: u32,
}

impl Product {
    /// `quantity`/`min_stock`/`category` aren't constructor parameters, 
    /// confirmed from `addProduct`'s own gate
    /// (`if (!newProduct.name || !newProduct.sku) return;`): only `name`
    /// and `sku` are actually required, everything else legitimately
    /// defaults to zero/blank in real data, restored afterward the same
    /// way every other optional-in-practice field in this crate is.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        sku: impl Into<String>,
        price: Money,
        cost: Money,
    ) -> Result<Self, LedgerError> {
        let name = name.into();
        let sku = sku.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("product name cannot be empty".into()));
        }
        if sku.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("product SKU cannot be empty".into()));
        }
        if price.minor_units() < 0 {
            return Err(LedgerError::InvalidAmount("product price cannot be negative".into()));
        }
        if cost.minor_units() < 0 {
            return Err(LedgerError::InvalidAmount("product cost cannot be negative".into()));
        }
        if price.currency() != cost.currency() {
            return Err(LedgerError::CurrencyMismatch { expected: price.currency(), found: cost.currency() });
        }
        Ok(Product { id: id.into(), name, sku, quantity: 0, price, cost, category: None, min_stock: 0 })
    }

    pub fn is_low_stock(&self) -> bool {
        self.quantity <= self.min_stock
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
    fn rejects_blank_name_or_sku() {
        let price = Money::from_decimal_str("19.99", usd()).unwrap();
        let cost = Money::from_decimal_str("8.00", usd()).unwrap();
        assert!(Product::new("p1", "   ", "SKU-1", price, cost).is_err());
        assert!(Product::new("p1", "Widget", "  ", price, cost).is_err());
    }

    #[test]
    fn accepts_zero_price_and_cost() {
        let product = Product::new("p1", "Widget", "SKU-1", Money::zero(usd()), Money::zero(usd())).unwrap();
        assert!(product.price.is_zero());
        assert!(product.cost.is_zero());
    }

    #[test]
    fn rejects_negative_price_or_cost() {
        let ok = Money::from_decimal_str("10.00", usd()).unwrap();
        let negative = Money::from_decimal_str("-1.00", usd()).unwrap();
        assert!(Product::new("p1", "Widget", "SKU-1", negative, ok).is_err());
        assert!(Product::new("p1", "Widget", "SKU-1", ok, negative).is_err());
    }

    #[test]
    fn is_low_stock_matches_the_confirmed_legacy_comparison() {
        let price = Money::from_decimal_str("19.99", usd()).unwrap();
        let cost = Money::from_decimal_str("8.00", usd()).unwrap();
        let mut product = Product::new("p1", "Widget", "SKU-1", price, cost).unwrap();

        product.quantity = 5;
        product.min_stock = 10;
        assert!(product.is_low_stock());

        product.quantity = 10;
        product.min_stock = 10;
        assert!(product.is_low_stock()); // <=, not <

        product.quantity = 11;
        assert!(!product.is_low_stock());
    }
}
