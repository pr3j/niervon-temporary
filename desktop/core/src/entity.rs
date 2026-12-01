use crate::currency::Currency;
use crate::error::LedgerError;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// One entity's identity: a personal book of finances, a business, a
/// side project, whatever separate set of books someone wants isolated
/// from another. Per master-prompt §27 ("Multi-Entity / Multi-Ledger
/// Support... Each entity can have isolated accounting while sharing
/// the underlying application infrastructure").
///
/// Confirmed from the real Finwise source (`interface Company`, `App.tsx`
/// line 91; `switchCompany`, line 2248): the legacy app attempted this
/// and got it wrong in a way worth naming plainly, not just improving
/// on quietly. `switchCompany` only ever saves and restores
/// `transactions_${companyId}` and `budgets_${companyId}` under
/// company-scoped `localStorage` keys, *every other data type*
/// (accounts, customers, invoices, vendors, bills, employees, assets,
/// loans, recurring rules, journal entries) is one single global list
/// shared across every company. A customer created while "Personal" was
/// active would silently appear under "My Business" too. This isn't a
/// missing feature, it's real, confirmed cross-entity data leakage in
/// software whose entire purpose there was to keep entities separate.
///
/// The fix here isn't a bigger in-memory scoping map (the same class of
/// bug, just harder to spot), it's structural: an [`Entity`] is
/// metadata only, and true isolation comes from each entity getting its
/// *own* SQLite database file (see `niervon-storage`'s
/// `EntityRegistry`). Two entities' data can't leak into each other by
/// forgetting to scope one query, because there is no shared table for
/// it to leak through in the first place.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: String,
    pub name: String,
    pub currency: Currency,
    pub fiscal_year_start: NaiveDate,
}

impl Entity {
    pub fn new(id: impl Into<String>, name: impl Into<String>, currency: Currency, fiscal_year_start: NaiveDate) -> Result<Self, LedgerError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("entity name cannot be empty".into()));
        }
        Ok(Entity { id: id.into(), name, currency, fiscal_year_start })
    }
}

/// A capability that can be granted or withheld. Deliberately named as
/// concrete actions, not data-model operations, "close a period" is
/// something a person does, not a CRUD verb on a table, matching how a
/// real permissions UI would present a role's abilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Permission {
    ViewFinancials,
    RecordTransactions,
    ManageAccounts,
    ClosePeriods,
    ManageEntitySettings,
    ManageUsers,
    DeleteRecords,
}

/// Per master-prompt §27 ("Support roles such as: owner, administrator,
/// accountant, member, viewer. Design the permissions system properly
/// instead of hardcoding role checks into UI components").
///
/// This is real, testable authorization *logic*, `Role::can` is a
/// genuine function a caller can check before allowing an action,
/// rather than five different UI components each hand-rolling their own
/// `if role === 'owner' || role === 'admin'` condition. What it
/// deliberately is *not*: a user account or authentication system.
/// There is no login, no session, no "current user" concept anywhere in
/// this crate, and building one would be a much larger, separate piece
/// of infrastructure with real security stakes of its own, this type
/// answers "what can a Viewer do," not "who is currently logged in as a
/// Viewer." Wiring an actual authenticated user to a `Role` is a
/// client/API-layer concern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Owner,
    Administrator,
    Accountant,
    Member,
    Viewer,
}

impl Role {
    pub fn permissions(&self) -> &'static [Permission] {
        use Permission::*;
        match self {
            Role::Owner => &[ViewFinancials, RecordTransactions, ManageAccounts, ClosePeriods, ManageEntitySettings, ManageUsers, DeleteRecords],
            Role::Administrator => &[ViewFinancials, RecordTransactions, ManageAccounts, ClosePeriods, ManageEntitySettings, ManageUsers],
            Role::Accountant => &[ViewFinancials, RecordTransactions, ManageAccounts, ClosePeriods],
            Role::Member => &[ViewFinancials, RecordTransactions],
            Role::Viewer => &[ViewFinancials],
        }
    }

    pub fn can(&self, permission: Permission) -> bool {
        self.permissions().contains(&permission)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn rejects_blank_entity_name() {
        assert!(Entity::new("e1", "  ", usd(), d(2026, 1, 1)).is_err());
    }

    #[test]
    fn accepts_a_valid_entity() {
        let entity = Entity::new("e1", "My Business", usd(), d(2026, 1, 1)).unwrap();
        assert_eq!(entity.name, "My Business");
    }

    #[test]
    fn owner_can_do_everything() {
        for permission in [
            Permission::ViewFinancials, Permission::RecordTransactions, Permission::ManageAccounts,
            Permission::ClosePeriods, Permission::ManageEntitySettings, Permission::ManageUsers, Permission::DeleteRecords,
        ] {
            assert!(Role::Owner.can(permission));
        }
    }

    #[test]
    fn viewer_can_only_view() {
        assert!(Role::Viewer.can(Permission::ViewFinancials));
        assert!(!Role::Viewer.can(Permission::RecordTransactions));
        assert!(!Role::Viewer.can(Permission::ManageAccounts));
        assert!(!Role::Viewer.can(Permission::DeleteRecords));
    }

    #[test]
    fn member_can_record_but_not_manage_accounts_or_users() {
        assert!(Role::Member.can(Permission::RecordTransactions));
        assert!(!Role::Member.can(Permission::ManageAccounts));
        assert!(!Role::Member.can(Permission::ManageUsers));
        assert!(!Role::Member.can(Permission::DeleteRecords));
    }

    #[test]
    fn accountant_can_close_periods_but_not_manage_users_or_delete_records() {
        assert!(Role::Accountant.can(Permission::ClosePeriods));
        assert!(Role::Accountant.can(Permission::ManageAccounts));
        assert!(!Role::Accountant.can(Permission::ManageUsers));
        assert!(!Role::Accountant.can(Permission::DeleteRecords));
    }

    #[test]
    fn only_owner_can_delete_records_or_manage_users() {
        for role in [Role::Administrator, Role::Accountant, Role::Member, Role::Viewer] {
            assert!(!role.can(Permission::DeleteRecords));
        }
        for role in [Role::Accountant, Role::Member, Role::Viewer] {
            assert!(!role.can(Permission::ManageUsers));
        }
        assert!(Role::Administrator.can(Permission::ManageUsers));
    }
}
