use crate::account::AccountId;
use crate::currency::Currency;
use chrono::NaiveDate;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LedgerError {
    #[error("amount {0:?} is not a valid decimal amount for this currency")]
    InvalidAmount(String),

    #[error("arithmetic overflow")]
    Overflow,

    #[error("currency mismatch: expected {expected}, found {found}")]
    CurrencyMismatch { expected: Currency, found: Currency },

    #[error("journal entry has no lines")]
    EmptyEntry,

    #[error("journal entry does not balance: {0:?}")]
    Unbalanced(Vec<CurrencyImbalance>),

    #[error("unknown account: {0:?}")]
    UnknownAccount(AccountId),

    #[error("account already exists: {0:?}")]
    DuplicateAccount(AccountId),

    #[error("{year}-{month:02} is not a valid calendar month")]
    InvalidPeriod { year: i32, month: u32 },

    #[error("cannot post to {0}: this accounting period is locked")]
    PeriodLocked(NaiveDate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrencyImbalance {
    pub currency: Currency,
    /// Positive = more debits than credits in this currency; negative = more credits.
    pub difference_minor_units: i64,
}
