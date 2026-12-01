use crate::error::LedgerError;
use serde::{Deserialize, Serialize};

/// A customer record. Deliberately not part of the ledger invariant system:
/// a customer has no balance of its own to keep consistent, no debit or
/// credit side. It's a plain, storage-backed fact, same as how the
/// remaining record types (vendors, invoices, payroll, inventory items)
/// should be modeled: validated at construction, persisted, no special
/// core-engine enforcement needed beyond "this data is well-formed."
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Customer {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
}

impl Customer {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Result<Self, LedgerError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("customer name cannot be empty".into()));
        }
        Ok(Customer { id: id.into(), name, email: None, phone: None, address: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_blank_name() {
        assert!(Customer::new("c1", "   ").is_err());
    }

    #[test]
    fn accepts_valid_name() {
        let c = Customer::new("c1", "Acme Corp").unwrap();
        assert_eq!(c.name, "Acme Corp");
    }
}
