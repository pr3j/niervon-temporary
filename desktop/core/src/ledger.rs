use crate::account::{Account, AccountId, NormalBalance};
use crate::currency::Currency;
use crate::error::{CurrencyImbalance, LedgerError};
use crate::money::Money;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntrySide {
    Debit(Money),
    Credit(Money),
}

impl EntrySide {
    fn money(&self) -> Money {
        match self {
            EntrySide::Debit(m) | EntrySide::Credit(m) => *m,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalLine {
    pub account_id: AccountId,
    pub side: EntrySide,
}

/// A journal entry that is *guaranteed* to balance (debits == credits, per
/// currency), because there is no way to construct one except through
/// [`BalancedEntry::try_new`]. All fields are private and there is no public
/// struct literal or setter, if you are holding a `BalancedEntry` anywhere
/// in the program, it is balanced. This is the fix for the gap found in
/// Phase 1 discovery, where the debit==credit check lived inside a UI click
/// handler and nothing stopped an unbalanced entry reaching storage through
/// any other code path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalancedEntry {
    id: String,
    date: NaiveDate,
    description: String,
    reference: Option<String>,
    lines: Vec<JournalLine>,
}

impl BalancedEntry {
    pub fn try_new(
        id: impl Into<String>,
        date: NaiveDate,
        description: impl Into<String>,
        reference: Option<String>,
        lines: Vec<JournalLine>,
    ) -> Result<Self, LedgerError> {
        if lines.is_empty() {
            return Err(LedgerError::EmptyEntry);
        }

        // Sum debits and credits independently per currency. Balance must
        // hold *within* each currency, a 100 USD debit and a 100 EUR
        // credit is not a balanced entry, it's two unrelated facts (see
        // master-prompt §30: never silently mix currencies).
        let mut per_currency: HashMap<Currency, (i64, i64)> = HashMap::new();
        for line in &lines {
            let money = line.side.money();
            let entry = per_currency.entry(money.currency()).or_insert((0, 0));
            match line.side {
                EntrySide::Debit(m) => {
                    entry.0 = entry
                        .0
                        .checked_add(m.minor_units())
                        .ok_or(LedgerError::Overflow)?
                }
                EntrySide::Credit(m) => {
                    entry.1 = entry
                        .1
                        .checked_add(m.minor_units())
                        .ok_or(LedgerError::Overflow)?
                }
            }
        }

        let imbalances: Vec<CurrencyImbalance> = per_currency
            .iter()
            .filter_map(|(currency, (debit, credit))| {
                let diff = debit - credit;
                if diff != 0 {
                    Some(CurrencyImbalance {
                        currency: *currency,
                        difference_minor_units: diff,
                    })
                } else {
                    None
                }
            })
            .collect();

        if !imbalances.is_empty() {
            return Err(LedgerError::Unbalanced(imbalances));
        }

        Ok(BalancedEntry {
            id: id.into(),
            date,
            description: description.into(),
            reference,
            lines,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn date(&self) -> NaiveDate {
        self.date
    }
    pub fn description(&self) -> &str {
        &self.description
    }
    pub fn reference(&self) -> Option<&str> {
        self.reference.as_deref()
    }
    pub fn lines(&self) -> &[JournalLine] {
        &self.lines
    }
}

/// The in-memory ledger: the set of accounts and their balances, per
/// currency. `post` is the only way balances change, and it is atomic:
/// every account referenced by the entry is validated to exist *before* any
/// balance is mutated, and all new balances are computed into a scratch map
/// before being committed together. A partially-applied post is not
/// possible.
#[derive(Debug, Default, Clone)]
pub struct Ledger {
    accounts: HashMap<AccountId, Account>,
    balances: HashMap<(AccountId, Currency), i64>,
    posted_entries: Vec<BalancedEntry>,
    locked_periods: HashSet<(i32, u32)>,
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_account(&mut self, account: Account) -> Result<(), LedgerError> {
        if self.accounts.contains_key(&account.id) {
            return Err(LedgerError::DuplicateAccount(account.id));
        }
        self.accounts.insert(account.id.clone(), account);
        Ok(())
    }

    pub fn account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.get(id)
    }

    pub fn accounts(&self) -> impl Iterator<Item = &Account> {
        self.accounts.values()
    }

    pub fn balance(&self, id: &AccountId, currency: Currency) -> Money {
        let minor = self
            .balances
            .get(&(id.clone(), currency))
            .copied()
            .unwrap_or(0);
        Money::from_minor_units(minor, currency)
    }

    pub fn post(&mut self, entry: BalancedEntry) -> Result<(), LedgerError> {
        if self.is_period_locked(entry.date()) {
            return Err(LedgerError::PeriodLocked(entry.date()));
        }

        // Validate every account exists first, no partial application.
        for line in entry.lines() {
            if !self.accounts.contains_key(&line.account_id) {
                return Err(LedgerError::UnknownAccount(line.account_id.clone()));
            }
        }

        // Compute all new balances into a scratch map before committing.
        let mut scratch: HashMap<(AccountId, Currency), i64> = HashMap::new();
        for line in entry.lines() {
            let account = &self.accounts[&line.account_id];
            let money = line.side.money();
            let key = (line.account_id.clone(), money.currency());
            let current = scratch
                .get(&key)
                .copied()
                .or_else(|| self.balances.get(&key).copied())
                .unwrap_or(0);

            let signed_delta = match (account.normal_balance(), line.side) {
                (NormalBalance::Debit, EntrySide::Debit(m)) => m.minor_units(),
                (NormalBalance::Debit, EntrySide::Credit(m)) => -m.minor_units(),
                (NormalBalance::Credit, EntrySide::Credit(m)) => m.minor_units(),
                (NormalBalance::Credit, EntrySide::Debit(m)) => -m.minor_units(),
            };

            let new_balance = current.checked_add(signed_delta).ok_or(LedgerError::Overflow)?;
            scratch.insert(key, new_balance);
        }

        // Commit.
        for (key, value) in scratch {
            self.balances.insert(key, value);
        }
        self.posted_entries.push(entry);
        Ok(())
    }

    pub fn posted_entries(&self) -> &[BalancedEntry] {
        &self.posted_entries
    }

    /// Locks a calendar month against new postings. Per master-prompt §7
    /// ("accounting periods... closing entries"), this is a real enforced
    /// invariant, not a label.
    ///
    /// Confirmed from the real Finwise source (`lockPeriod`/
    /// `yearEndClosing`, `App.tsx` lines 2335-2359): the old app recorded
    /// which months were "locked" but never actually checked that list
    /// anywhere before accepting a new transaction, 
    /// `lockedPeriods.includes(...)` is only ever read to render a
    /// "(Locked)" label in a dropdown. Treated here as an implementation
    /// gap to fix rather than a behavior to preserve (master-prompt §46:
    /// "If its implementation is poor: rewrite it"), so `post` genuinely
    /// rejects a [`BalancedEntry`] dated inside a locked month.
    pub fn lock_period(&mut self, year: i32, month: u32) -> Result<(), LedgerError> {
        if !(1..=12).contains(&month) {
            return Err(LedgerError::InvalidPeriod { year, month });
        }
        self.locked_periods.insert((year, month));
        Ok(())
    }

    pub fn unlock_period(&mut self, year: i32, month: u32) {
        self.locked_periods.remove(&(year, month));
    }

    pub fn is_period_locked(&self, date: NaiveDate) -> bool {
        self.locked_periods.contains(&(date.year(), date.month()))
    }

    pub fn locked_periods(&self) -> impl Iterator<Item = (i32, u32)> + '_ {
        self.locked_periods.iter().copied()
    }

    /// Restores an already-validated set of locked periods. Used only by
    /// storage's `load_ledger`, which must call this *after* replaying
    /// posted history, never before: replay reconstructs entries that
    /// were already legitimately accepted in the past, and those must
    /// never be re-rejected by a lock added only afterward. Still
    /// validates each month via the same `1..=12` check `lock_period`
    /// uses, a hand-corrupted `(year, month)` row fails to load instead
    /// of silently becoming an unreachable, un-postable phantom period.
    pub fn restore_locked_periods(
        &mut self,
        periods: impl IntoIterator<Item = (i32, u32)>,
    ) -> Result<(), LedgerError> {
        let mut set = HashSet::new();
        for (year, month) in periods {
            if !(1..=12).contains(&month) {
                return Err(LedgerError::InvalidPeriod { year, month });
            }
            set.insert((year, month));
        }
        self.locked_periods = set;
        Ok(())
    }

    /// Trial balance: for every account/currency with a nonzero balance,
    /// its balance expressed on its normal-balance side. Total debits must
    /// equal total credits per currency, this isn't a UI check, it's a
    /// mathematical consequence of `post` only ever applying balanced
    /// entries, and this function exists to make that consequence visible
    /// and testable.
    pub fn trial_balance(&self) -> HashMap<Currency, (i64, i64)> {
        let mut totals: HashMap<Currency, (i64, i64)> = HashMap::new();
        for ((account_id, currency), balance) in &self.balances {
            let account = &self.accounts[account_id];
            let entry = totals.entry(*currency).or_insert((0, 0));
            match account.normal_balance() {
                NormalBalance::Debit => entry.0 += balance,
                NormalBalance::Credit => entry.1 += balance,
            }
        }
        totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::AccountType;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn cash_and_revenue() -> Ledger {
        let mut ledger = Ledger::new();
        ledger
            .add_account(Account::new("cash", "1000", "Cash", AccountType::Asset))
            .unwrap();
        ledger
            .add_account(Account::new("revenue", "4000", "Revenue", AccountType::Revenue))
            .unwrap();
        ledger
    }

    #[test]
    fn balanced_entry_can_be_constructed_and_posted() {
        let mut ledger = cash_and_revenue();
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let entry = BalancedEntry::try_new(
            "je-1",
            d(2026, 8, 24),
            "Consulting income",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(amount) },
                JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(amount) },
            ],
        )
        .unwrap();

        ledger.post(entry).unwrap();

        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), 10000);
        assert_eq!(ledger.balance(&AccountId("revenue".into()), usd()).minor_units(), 10000);
    }

    #[test]
    fn unbalanced_entry_cannot_be_constructed_at_all() {
        let debit = Money::from_decimal_str("100.00", usd()).unwrap();
        let credit = Money::from_decimal_str("99.00", usd()).unwrap();
        let result = BalancedEntry::try_new(
            "je-bad",
            d(2026, 8, 24),
            "Oops",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(debit) },
                JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(credit) },
            ],
        );
        // There is no BalancedEntry value to inspect here, construction
        // itself fails, which is the point.
        assert!(matches!(result, Err(LedgerError::Unbalanced(_))));
    }

    #[test]
    fn balance_must_hold_per_currency_not_just_in_aggregate() {
        let eur = Currency::new("EUR").unwrap();
        let usd_amt = Money::from_decimal_str("100.00", usd()).unwrap();
        let eur_amt = Money::from_decimal_str("100.00", eur).unwrap();
        let result = BalancedEntry::try_new(
            "je-mixed",
            d(2026, 8, 24),
            "100 USD debit vs 100 EUR credit is NOT balanced",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(usd_amt) },
                JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(eur_amt) },
            ],
        );
        assert!(matches!(result, Err(LedgerError::Unbalanced(_))));
    }

    #[test]
    fn posting_to_unknown_account_fails_without_mutating_anything() {
        let mut ledger = cash_and_revenue();
        let amount = Money::from_decimal_str("50.00", usd()).unwrap();
        let entry = BalancedEntry::try_new(
            "je-2",
            d(2026, 8, 24),
            "Bad account",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(amount) },
                JournalLine { account_id: AccountId("ghost".into()), side: EntrySide::Credit(amount) },
            ],
        )
        .unwrap();

        let result = ledger.post(entry);
        assert!(matches!(result, Err(LedgerError::UnknownAccount(_))));
        // Cash balance must be untouched, validation happens before mutation.
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), 0);
    }

    #[test]
    fn trial_balance_matches_across_multiple_entries() {
        let mut ledger = cash_and_revenue();
        let amounts = ["100.00", "250.50", "10.00"];
        for (i, amt) in amounts.iter().enumerate() {
            let money = Money::from_decimal_str(amt, usd()).unwrap();
            let entry = BalancedEntry::try_new(
                format!("je-{i}"),
                d(2026, 8, 24),
                "Sale",
                None,
                vec![
                    JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(money) },
                    JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(money) },
                ],
            )
            .unwrap();
            ledger.post(entry).unwrap();
        }

        let totals = ledger.trial_balance();
        let (debits, credits) = totals[&usd()];
        assert_eq!(debits, credits);
        assert_eq!(debits, 10000 + 25050 + 1000);
    }

    #[test]
    fn posting_into_a_locked_period_is_rejected_without_mutating_anything() {
        let mut ledger = cash_and_revenue();
        ledger.lock_period(2026, 8).unwrap();

        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let entry = BalancedEntry::try_new(
            "je-locked",
            d(2026, 8, 24),
            "Should be rejected",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(amount) },
                JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(amount) },
            ],
        )
        .unwrap();

        let result = ledger.post(entry);
        assert!(matches!(result, Err(LedgerError::PeriodLocked(_))));
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), 0);
        assert!(ledger.posted_entries().is_empty());
    }

    #[test]
    fn locking_a_month_does_not_affect_other_months() {
        let mut ledger = cash_and_revenue();
        ledger.lock_period(2026, 8).unwrap();

        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let entry = BalancedEntry::try_new(
            "je-1",
            d(2026, 9, 1),
            "September is not locked",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(amount) },
                JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(amount) },
            ],
        )
        .unwrap();

        ledger.post(entry).unwrap();
        assert_eq!(ledger.balance(&AccountId("cash".into()), usd()).minor_units(), 10000);
    }

    #[test]
    fn unlocking_a_period_allows_posting_again() {
        let mut ledger = cash_and_revenue();
        ledger.lock_period(2026, 8).unwrap();
        ledger.unlock_period(2026, 8);

        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let entry = BalancedEntry::try_new(
            "je-1",
            d(2026, 8, 24),
            "Unlocked again",
            None,
            vec![
                JournalLine { account_id: AccountId("cash".into()), side: EntrySide::Debit(amount) },
                JournalLine { account_id: AccountId("revenue".into()), side: EntrySide::Credit(amount) },
            ],
        )
        .unwrap();
        assert!(ledger.post(entry).is_ok());
    }

    #[test]
    fn locking_an_out_of_range_month_is_rejected() {
        let mut ledger = Ledger::new();
        assert!(matches!(ledger.lock_period(2026, 13), Err(LedgerError::InvalidPeriod { .. })));
        assert!(matches!(ledger.lock_period(2026, 0), Err(LedgerError::InvalidPeriod { .. })));
        assert!(ledger.locked_periods().next().is_none());
    }

    #[test]
    fn restore_locked_periods_validates_like_lock_period_does() {
        let mut ledger = Ledger::new();
        let result = ledger.restore_locked_periods(vec![(2026, 8), (2026, 13)]);
        assert!(matches!(result, Err(LedgerError::InvalidPeriod { year: 2026, month: 13 })));
    }

    #[test]
    fn restore_locked_periods_replaces_rather_than_merges() {
        let mut ledger = Ledger::new();
        ledger.lock_period(2026, 1).unwrap();
        ledger.restore_locked_periods(vec![(2026, 8)]).unwrap();

        let locked: Vec<_> = ledger.locked_periods().collect();
        assert_eq!(locked, vec![(2026, 8)]);
    }
}
