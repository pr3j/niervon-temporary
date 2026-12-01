use crate::error::LedgerError;
use serde::{Deserialize, Serialize};

/// A vendor record, the Accounts Payable counterpart of
/// [`crate::customer::Customer`], explicitly anticipated in that type's
/// own doc comment ("same as how the remaining record types (vendors,
/// invoices, payroll, inventory items) should be modeled"). Same
/// reasoning applies here: no balance of its own, no debit or credit
/// side, no ledger-invariant enforcement beyond "this data is
/// well-formed." A plain, storage-backed fact.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vendor {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
}

impl Vendor {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Result<Self, LedgerError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("vendor name cannot be empty".into()));
        }
        Ok(Vendor { id: id.into(), name, email: None, phone: None, address: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_blank_name() {
        assert!(Vendor::new("v1", "   ").is_err());
    }

    #[test]
    fn accepts_valid_name() {
        let v = Vendor::new("v1", "Office Supplies Co").unwrap();
        assert_eq!(v.name, "Office Supplies Co");
    }
}
