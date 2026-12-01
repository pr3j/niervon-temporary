//! Finwise → Niervon migration.
//!
//! The core guarantee this module gives you: **passing `store: None` makes
//! a write physically impossible**, not just something the code chooses
//! not to do. There is no boolean flag to forget to check, a dry run has
//! no `&mut Store` in scope at all, so nothing in this function can call
//! into it. Validation always happens the same way regardless: every
//! account and every entry is run through the exact same
//! `Ledger::add_account` / `BalancedEntry::try_new` / `Ledger::post` path a
//! live client would use, via a throwaway in-memory `Ledger`. Only after an
//! entry has actually posted successfully in memory does it get written to
//! a real `Store`, if one was provided.
//!
//! Per-item failures don't abort the whole migration, a bad entry is
//! recorded in the report and skipped, and everything else still migrates.
//! This matches the master prompt's own migration requirements (§43):
//! preview, validation, and "incompatible-data warnings" rather than an
//! all-or-nothing assumption that old data is clean.

pub mod error;
pub mod legacy;

pub use error::MigrateError;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use legacy::{
    LegacyAccount, LegacyAsset, LegacyBankAccount, LegacyBill, LegacyChangeLog, LegacyCompany,
    LegacyCustomer, LegacyEmployee, LegacyInvoice, LegacyInvoiceTemplate, LegacyJournalEntry,
    LegacyLoan, LegacyProduct, LegacyRecurringTransaction, LegacySavingsGoal, LegacyTransaction,
    LegacyVendor,
};

use niervon_core::{
    Account, AccountId, AccountType, Asset, AuditAction, AuditEntry, BalancedEntry, BankAccount,
    Bill, Budget, Currency, Customer, Employee, EntrySide, Frequency, Invoice, InvoiceTemplate,
    JournalLine, Ledger, Loan, Money, Product, RecurringRule, SavingsGoal, Transaction, Vendor,
};
use niervon_storage::Store;

/// Every piece of a legacy Finwise export this crate knows how to migrate,
/// bundled into one input rather than a growing list of separate JSON
/// string parameters to `migrate()`, the shape a real migration tool
/// actually receives ("here is everything exported from localStorage"),
/// and the same reasoning that moved `RecurringRule::end_date` out of its
/// constructor's argument list during the clippy pass: past a handful of
/// parameters, a named struct reads better than positional strings.
pub struct LegacyExport<'a> {
    pub accounts_json: &'a str,
    pub entries_json: &'a str,
    pub customers_json: &'a str,
    pub loans_json: &'a str,
    pub assets_json: &'a str,
    pub invoices_json: &'a str,
    /// The old app's `vendors` array, the Accounts Payable counterpart
    /// of `customers_json`. See `LegacyVendor`'s doc comment.
    pub vendors_json: &'a str,
    /// The old app's `bills` array, the Accounts Payable counterpart of
    /// `invoices_json`. See `LegacyBill`'s doc comment.
    pub bills_json: &'a str,
    pub recurring_json: &'a str,
    /// The old app's *plain* `transactions` array, see
    /// `LegacyTransaction`'s doc comment for why this is a genuinely
    /// separate source from `entries_json`, not a duplicate of it.
    pub transactions_json: &'a str,
    /// The old app's `changeLogs` array, see `LegacyChangeLog`'s doc
    /// comment for how its shape maps onto `niervon_core::AuditEntry`.
    pub changelog_json: &'a str,
    /// The old app's `lockedPeriods` array, see `convert_locked_period`'s
    /// doc comment for its (very simple) legacy shape and for why what it
    /// migrates *to* is deliberately stronger than what the old app did
    /// with it.
    pub locked_periods_json: &'a str,
    /// The old app's `savingsGoals` array, see `LegacySavingsGoal`'s
    /// doc comment.
    pub savings_goals_json: &'a str,
    /// The old app's `bankAccounts` array, see `LegacyBankAccount`'s
    /// doc comment for the confirmed-fake "sync" functionality this
    /// deliberately does not carry forward.
    pub bank_accounts_json: &'a str,
    /// The old app's `employees` array, see `LegacyEmployee`'s doc
    /// comment. A roster record only; there is no real payroll
    /// processing anywhere in the legacy source to migrate alongside it.
    pub employees_json: &'a str,
    /// The old app's `invoiceTemplates` array, see
    /// `LegacyInvoiceTemplate`'s doc comment. Unlike most other legacy
    /// features this crate migrates, the schedule this generates from
    /// is genuinely real, functioning logic in the old app, not a
    /// confirmed-fake one.
    pub invoice_templates_json: &'a str,
    /// The old app's `products` array, see `LegacyProduct`'s doc
    /// comment for the confirmed-buggy inventory valuation methods this
    /// deliberately does not carry forward.
    pub products_json: &'a str,
    /// The old app's `budgets` array, `Array.from(budgets.entries())`,
    /// i.e. `[category, amount]` pairs, confirmed from `App.tsx` line
    /// 1623. See `convert_budget`'s doc comment for how `category`
    /// resolves the same way it does for `LegacyTransaction`.
    pub budgets_json: &'a str,
}

#[derive(Debug, Default)]
pub struct MigrationReport {
    pub dry_run: bool,
    pub accounts_migrated: usize,
    pub accounts_failed: Vec<(String, String)>,
    pub entries_migrated: usize,
    pub entries_skipped: Vec<(String, String)>,
    pub customers_migrated: usize,
    pub customers_failed: Vec<(String, String)>,
    pub loans_migrated: usize,
    pub loans_failed: Vec<(String, String)>,
    pub assets_migrated: usize,
    pub assets_failed: Vec<(String, String)>,
    pub invoices_migrated: usize,
    pub invoices_failed: Vec<(String, String)>,
    pub vendors_migrated: usize,
    pub vendors_failed: Vec<(String, String)>,
    pub bills_migrated: usize,
    pub bills_failed: Vec<(String, String)>,
    pub recurring_migrated: usize,
    pub recurring_failed: Vec<(String, String)>,
    pub transactions_migrated: usize,
    pub transactions_failed: Vec<(String, String)>,
    pub changelog_migrated: usize,
    pub changelog_failed: Vec<(String, String)>,
    pub locked_periods_migrated: usize,
    pub locked_periods_failed: Vec<(String, String)>,
    pub savings_goals_migrated: usize,
    pub savings_goals_failed: Vec<(String, String)>,
    pub bank_accounts_migrated: usize,
    pub bank_accounts_failed: Vec<(String, String)>,
    pub employees_migrated: usize,
    pub employees_failed: Vec<(String, String)>,
    pub invoice_templates_migrated: usize,
    pub invoice_templates_failed: Vec<(String, String)>,
    pub products_migrated: usize,
    pub products_failed: Vec<(String, String)>,
    pub budgets_migrated: usize,
    pub budgets_failed: Vec<(String, String)>,
}

impl MigrationReport {
    pub fn is_clean(&self) -> bool {
        self.accounts_failed.is_empty()
            && self.entries_skipped.is_empty()
            && self.customers_failed.is_empty()
            && self.loans_failed.is_empty()
            && self.assets_failed.is_empty()
            && self.invoices_failed.is_empty()
            && self.vendors_failed.is_empty()
            && self.bills_failed.is_empty()
            && self.recurring_failed.is_empty()
            && self.transactions_failed.is_empty()
            && self.changelog_failed.is_empty()
            && self.locked_periods_failed.is_empty()
            && self.savings_goals_failed.is_empty()
            && self.bank_accounts_failed.is_empty()
            && self.employees_failed.is_empty()
            && self.invoice_templates_failed.is_empty()
            && self.products_failed.is_empty()
            && self.budgets_failed.is_empty()
    }

    pub fn summary(&self) -> String {
        format!(
            "{}: {} accounts ({} failed), {} entries ({} skipped), {} customers ({} failed), {} loans ({} failed), {} assets ({} failed), {} invoices ({} failed), {} vendors ({} failed), {} bills ({} failed), {} recurring rules ({} failed), {} transactions ({} failed), {} change log entries ({} failed), {} locked periods ({} failed), {} savings goals ({} failed), {} bank accounts ({} failed), {} employees ({} failed), {} invoice templates ({} failed), {} products ({} failed), {} budgets ({} failed)",
            if self.dry_run { "DRY RUN" } else { "COMMITTED" },
            self.accounts_migrated, self.accounts_failed.len(),
            self.entries_migrated, self.entries_skipped.len(),
            self.customers_migrated, self.customers_failed.len(),
            self.loans_migrated, self.loans_failed.len(),
            self.assets_migrated, self.assets_failed.len(),
            self.invoices_migrated, self.invoices_failed.len(),
            self.vendors_migrated, self.vendors_failed.len(),
            self.bills_migrated, self.bills_failed.len(),
            self.recurring_migrated, self.recurring_failed.len(),
            self.transactions_migrated, self.transactions_failed.len(),
            self.changelog_migrated, self.changelog_failed.len(),
            self.locked_periods_migrated, self.locked_periods_failed.len(),
            self.savings_goals_migrated, self.savings_goals_failed.len(),
            self.bank_accounts_migrated, self.bank_accounts_failed.len(),
            self.employees_migrated, self.employees_failed.len(),
            self.invoice_templates_migrated, self.invoice_templates_failed.len(),
            self.products_migrated, self.products_failed.len(),
            self.budgets_migrated, self.budgets_failed.len(),
        )
    }
}

/// Converts a legacy float amount into minor units for `currency`, using
/// standard round-half-away-from-zero at the currency's decimal precision.
/// This is the one place float imprecision from the old app is dealt with, 
/// deliberately isolated here rather than left to propagate, and documented
/// rather than silent. It cannot recover precision the old data never had;
/// it can guarantee every downstream calculation from this point on is
/// exact integer math.
fn float_to_money(amount: f64, currency: Currency) -> Money {
    let scale = 10i64.pow(currency.minor_unit_decimals()) as f64;
    let minor_units = (amount * scale).round() as i64;
    Money::from_minor_units(minor_units, currency)
}

fn convert_account(legacy: &LegacyAccount) -> Result<Account, String> {
    let account_type = legacy.account_type.parse::<AccountType>()
        .map_err(|_| format!("unrecognized account type {:?}", legacy.account_type))?;
    let mut account = Account::new(legacy.id.clone(), legacy.code.clone(), legacy.name.clone(), account_type);
    account.parent_id = legacy.parent_id.clone().map(AccountId);
    Ok(account)
}

fn convert_entry(legacy: &LegacyJournalEntry, currency: Currency) -> Result<BalancedEntry, String> {
    // A malformed date in legacy data now surfaces as a real, reported
    // validation failure instead of being silently accepted as an opaque
    // string the way it would have been before `BalancedEntry` moved to
    // `NaiveDate`, one more thing the migration's dry-run report catches
    // rather than assumes.
    let date = NaiveDate::parse_from_str(&legacy.date, "%Y-%m-%d")
        .map_err(|_| format!("entry {:?} has an unparseable date {:?} (expected YYYY-MM-DD)", legacy.id, legacy.date))?;

    let mut lines = Vec::with_capacity(legacy.entries.len());
    for line in &legacy.entries {
        let side = match (line.debit > 0.0, line.credit > 0.0) {
            (true, false) => EntrySide::Debit(float_to_money(line.debit, currency)),
            (false, true) => EntrySide::Credit(float_to_money(line.credit, currency)),
            (true, true) => {
                return Err(format!(
                    "line for account {:?} has both debit ({}) and credit ({}) set",
                    line.account_id, line.debit, line.credit
                ))
            }
            (false, false) => {
                return Err(format!("line for account {:?} has neither debit nor credit set", line.account_id))
            }
        };
        lines.push(JournalLine { account_id: AccountId(line.account_id.clone()), side });
    }

    BalancedEntry::try_new(
        legacy.id.clone(),
        date,
        legacy.description.clone(),
        legacy.reference.clone(),
        lines,
    )
    .map_err(|e| e.to_string())
}

/// Blank strings in the legacy shape (the old app's way of representing
/// "no value" for a plain, non-optional `string` field) become `None`
/// here rather than being migrated as literal empty text.
fn blank_to_none(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

fn convert_customer(legacy: &LegacyCustomer) -> Result<Customer, String> {
    let mut customer = Customer::new(legacy.id.clone(), legacy.name.clone()).map_err(|e| e.to_string())?;
    customer.email = blank_to_none(&legacy.email);
    customer.phone = blank_to_none(&legacy.phone);
    customer.address = blank_to_none(&legacy.address);
    Ok(customer)
}

fn convert_vendor(legacy: &LegacyVendor) -> Result<Vendor, String> {
    let mut vendor = Vendor::new(legacy.id.clone(), legacy.name.clone()).map_err(|e| e.to_string())?;
    vendor.email = blank_to_none(&legacy.email);
    vendor.phone = blank_to_none(&legacy.phone);
    vendor.address = blank_to_none(&legacy.address);
    Ok(vendor)
}

fn convert_loan(legacy: &LegacyLoan, currency: Currency) -> Result<Loan, String> {
    let principal = float_to_money(legacy.amount, currency);
    // Confirmed from the original source (see `LegacyLoan::rate`'s doc
    // comment): `rate` is whole percentage points, so one percentage
    // point is 100 basis points.
    let rate_bps = (legacy.rate * 100.0).round();
    if !rate_bps.is_finite() || rate_bps < 0.0 || rate_bps > u32::MAX as f64 {
        return Err(format!("loan {:?} has an out-of-range interest rate {:?}", legacy.id, legacy.rate));
    }
    Loan::new(legacy.id.clone(), principal, rate_bps as u32, legacy.term).map_err(|e| e.to_string())
}

fn convert_asset(legacy: &LegacyAsset, currency: Currency) -> Result<Asset, String> {
    if legacy.method != "straight-line" {
        return Err(format!(
            "asset {:?} uses depreciation method {:?}, which niervon-core does not implement yet (only straight-line), not migrated to avoid misrepresenting its schedule",
            legacy.id, legacy.method
        ));
    }
    let cost = float_to_money(legacy.purchase_price, currency);
    let salvage = float_to_money(legacy.salvage_value, currency);
    Asset::new(legacy.id.clone(), legacy.name.clone(), cost, salvage, legacy.useful_life).map_err(|e| e.to_string())
}

/// Two things worth being explicit about, not silently papered over:
///
/// - The legacy `Invoice` has no relational customer id, only a free-text
///   `customerName`, and `LegacyCustomer` has its own separate, real
///   `id` field that shares nothing with that name string. Using
///   `customerName` directly as `customer_id` (an earlier version of this
///   function did exactly that) is fundamentally broken: it can never
///   match a properly-migrated `Customer.id`, and the `invoices` table's
///   own foreign-key constraint on `customer_id` proved that immediately
///   the first time this was actually run, not by inspection. The fix is
///   `customer_names_to_ids`: a name→id lookup built from the *already*
///   migrated customers, so an invoice resolves to the real customer it
///   was for. If two legacy customers happened to share a name, the map
///   (built by the caller) reflects whichever one wins, a real
///   limitation of a legacy model with no id on the invoice side, stated
///   here rather than hidden.
/// - The legacy shape has no accounts-receivable account at all, the old
///   app tracked invoices as a flat total with no double-entry
///   representation. `receivable_account_id` has to come from the caller
///   (the same shape of decision `currency` already is for the rest of
///   this module), not invented per-invoice.
///
/// `created_at` is a full ISO 8601 timestamp (`new Date().toISOString()`
/// in the original source) while `due_date` is a plain `YYYY-MM-DD` date
/// (`.toISOString().split("T")[0]`), confirmed from the actual source,
/// not assumed to match just because both are "dates" in the same struct.
/// Every migrated invoice starts fully unpaid: the legacy shape never
/// tracked partial payments at all, so there's no history to lose by
/// defaulting `amount_paid` to zero (`Invoice::new`'s own default).
fn convert_invoice(
    legacy: &LegacyInvoice,
    currency: Currency,
    receivable_account_id: &AccountId,
    customer_names_to_ids: &std::collections::HashMap<String, String>,
) -> Result<Invoice, String> {
    let customer_id = customer_names_to_ids.get(&legacy.customer_name).cloned().ok_or_else(|| {
        format!(
            "invoice {:?} references customer {:?}, but no migrated customer has that name",
            legacy.id, legacy.customer_name
        )
    })?;
    let issue_date = chrono::DateTime::parse_from_rfc3339(&legacy.created_at)
        .map_err(|_| format!("invoice {:?} has an unparseable createdAt timestamp {:?}", legacy.id, legacy.created_at))?
        .date_naive();
    let amount = float_to_money(legacy.total, currency);
    let mut invoice = Invoice::new(legacy.id.clone(), customer_id, amount, issue_date, receivable_account_id.clone())
        .map_err(|e| e.to_string())?;
    if let Ok(due) = NaiveDate::parse_from_str(&legacy.due_date, "%Y-%m-%d") {
        invoice.due_date = Some(due);
    }
    Ok(invoice)
}

/// See `LegacyBill`'s doc comment for the two real shape gaps (`items`,
/// `status`) and for why `amount_paid`, unlike `convert_invoice`, which
/// has no legacy payment total to restore at all, genuinely does get
/// set here from `legacy.paid_amount` rather than left at zero.
///
/// Unlike `convert_invoice`'s `customer_names_to_ids` (a name-to-id
/// lookup, because the legacy `Invoice` shape has no relational
/// customer id at all), `LegacyBill.vendor_id` *is* already a real id, 
/// confirmed from `addBill` (line 1261): `vendorId: newBill.vendorId`,
/// taken directly from the vendor picker's selected id, not typed as
/// free text. So `vendor_ids` here is a membership check (does a
/// migrated vendor with this id exist?), not a name resolution.
fn convert_bill(
    legacy: &LegacyBill,
    currency: Currency,
    payable_account_id: &AccountId,
    vendor_ids: &std::collections::HashSet<String>,
) -> Result<Bill, String> {
    if !vendor_ids.contains(&legacy.vendor_id) {
        return Err(format!(
            "bill {:?} references vendor id {:?}, but no migrated vendor has that id",
            legacy.id, legacy.vendor_id
        ));
    }
    let issue_date = NaiveDate::parse_from_str(&legacy.date, "%Y-%m-%d")
        .map_err(|_| format!("bill {:?} has an unparseable date {:?}", legacy.id, legacy.date))?;
    let amount = float_to_money(legacy.amount, currency);
    let mut bill = Bill::new(legacy.id.clone(), legacy.vendor_id.clone(), amount, issue_date, payable_account_id.clone())
        .map_err(|e| e.to_string())?;
    bill.amount_paid = float_to_money(legacy.paid_amount, currency);
    if let Ok(due) = NaiveDate::parse_from_str(&legacy.due_date, "%Y-%m-%d") {
        bill.due_date = Some(due);
    }
    Ok(bill)
}

/// Constructs a date in the same year/month as `base` but on `day`,
/// clamping to that month's actual last day if `day` overshoots it (e.g.
/// `day=31` in a 30-day month), the same clamping principle
/// `niervon_core::recurring::add_months_clamped` already applies, needed
/// here too since `lastAdded`'s month may not have as many days as the
/// legacy `dayOfMonth` value assumes.
fn clamp_day_of_month(base: NaiveDate, day: u32) -> NaiveDate {
    if let Some(d) = base.with_day(day) {
        return d;
    }
    let next_month_first = if base.month() == 12 {
        NaiveDate::from_ymd_opt(base.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(base.year(), base.month() + 1, 1)
    }
    .expect("valid calendar month");
    next_month_first - chrono::Duration::days(1)
}

/// See `LegacyRecurringTransaction`'s doc comment for the full detail on
/// what's confirmed vs. genuinely ambiguous in the legacy source. In
/// short: `category` is resolved against migrated account names (the same
/// pattern `convert_invoice` uses for `customerName`), `start_date` is
/// derived from `lastAdded` (adjusted to `dayOfMonth` only for monthly
/// rules, since that field is otherwise meaningless), and the stored
/// amount's sign is preserved as-is rather than forced negative, because
/// the legacy app's own two code paths disagree on what the sign means.
fn convert_recurring_rule(
    legacy: &LegacyRecurringTransaction,
    currency: Currency,
    default_account_id: &AccountId,
    account_names_to_ids: &std::collections::HashMap<String, String>,
) -> Result<RecurringRule, String> {
    let category_account_id = account_names_to_ids.get(&legacy.category).cloned().ok_or_else(|| {
        format!(
            "recurring transaction {:?} references category {:?}, but no migrated account has that name",
            legacy.id, legacy.category
        )
    })?;
    let frequency = legacy.frequency.parse::<Frequency>().map_err(|_| {
        format!("recurring transaction {:?} has an unrecognized frequency {:?}", legacy.id, legacy.frequency)
    })?;
    let base_date = NaiveDate::parse_from_str(&legacy.last_added, "%Y-%m-%d").map_err(|_| {
        format!("recurring transaction {:?} has an unparseable lastAdded date {:?}", legacy.id, legacy.last_added)
    })?;
    let start_date = if frequency == Frequency::Monthly {
        clamp_day_of_month(base_date, legacy.day_of_month)
    } else {
        base_date
    };
    let amount = float_to_money(legacy.amount, currency);
    RecurringRule::new(
        legacy.id.clone(),
        legacy.description.clone(),
        amount,
        default_account_id.clone(),
        AccountId(category_account_id),
        frequency,
        start_date,
    )
    .map_err(|e| e.to_string())
}

/// See `LegacyTransaction`'s doc comment for the full detail on what's
/// confirmed from the real source vs. deliberately not migrated. In
/// short: like `convert_recurring_rule`, `category` is resolved against
/// migrated account names via `account_names_to_ids`, and the source
/// account, absent from the legacy shape entirely, comes from the
/// caller via `default_account_id`. The stored amount's sign is
/// preserved exactly as entered (confirmed from `addTransaction`,
/// `App.tsx` line 1760: the old app never forces a sign here).
///
/// Returns the already-converted [`BalancedEntry`] rather than the
/// intermediate `Transaction`, since nothing in `migrate()` needs the
/// `Transaction` itself afterward, only the entry it produces gets
/// posted and persisted, the same as a `LegacyJournalEntry` conversion.
fn convert_transaction(
    legacy: &LegacyTransaction,
    currency: Currency,
    default_account_id: &AccountId,
    account_names_to_ids: &std::collections::HashMap<String, String>,
) -> Result<BalancedEntry, String> {
    let category_account_id = account_names_to_ids.get(&legacy.category).cloned().ok_or_else(|| {
        format!(
            "transaction {:?} references category {:?}, but no migrated account has that name",
            legacy.id, legacy.category
        )
    })?;
    let date = NaiveDate::parse_from_str(&legacy.date, "%Y-%m-%d").map_err(|_| {
        format!("transaction {:?} has an unparseable date {:?} (expected YYYY-MM-DD)", legacy.id, legacy.date)
    })?;
    let amount = float_to_money(legacy.amount, currency);
    let transaction = Transaction::new(
        legacy.id.clone(),
        date,
        legacy.description.clone(),
        amount,
        default_account_id.clone(),
        AccountId(category_account_id),
    )
    .map_err(|e| e.to_string())?;
    transaction.into_balanced_entry().map_err(|e| e.to_string())
}

/// See `LegacyChangeLog`'s doc comment for the full detail on the shape
/// mismatch this bridges. Returns the ready-to-persist `AuditEntry`
/// itself rather than delegating to `AuditEntry::record`'s generic `T:
/// Serialize`, the before/after values here are already
/// `serde_json::Value`, assembled from partial legacy data, not a
/// concrete domain type being serialized fresh, so `record` fits exactly
/// (`T = serde_json::Value`).
fn convert_change_log(legacy: &LegacyChangeLog) -> Result<AuditEntry, String> {
    let timestamp = DateTime::parse_from_rfc3339(&legacy.timestamp)
        .map_err(|_| format!("change log {:?} has an unparseable timestamp {:?}", legacy.id, legacy.timestamp))?
        .with_timezone(&Utc);

    let name_marker = || serde_json::json!({ "entityName": legacy.entity_name });

    let (action, before, after) = match legacy.action.as_str() {
        "create" => (AuditAction::Created, None, Some(name_marker())),
        "delete" => (AuditAction::Deleted, Some(name_marker()), None),
        "update" => {
            let changes = legacy.changes.as_ref().filter(|c| !c.is_empty()).ok_or_else(|| {
                format!("change log {:?} is an update with no recorded field changes", legacy.id)
            })?;
            let mut before_map = serde_json::Map::new();
            let mut after_map = serde_json::Map::new();
            for change in changes {
                before_map.insert(change.field.clone(), change.old_value.clone());
                after_map.insert(change.field.clone(), change.new_value.clone());
            }
            (AuditAction::Modified, Some(serde_json::Value::Object(before_map)), Some(serde_json::Value::Object(after_map)))
        }
        other => {
            return Err(format!(
                "change log {:?} has action {:?}, which has no niervon_core::AuditAction equivalent",
                legacy.id, other
            ));
        }
    };

    AuditEntry::record(
        legacy.id.clone(),
        timestamp,
        legacy.entity_type.clone(),
        legacy.entity_id.clone(),
        action,
        legacy.user.clone(),
        before.as_ref(),
        after.as_ref(),
        Some(legacy.reason.clone()),
    )
    .map_err(|e| e.to_string())
}

/// Source: `App.tsx` line 885 (`useState<string[]>([])`), the old app's
/// `lockedPeriods` legacy data is a flat array of `"YYYY-MM"` strings
/// (confirmed from `lockPeriod`/`yearEndClosing`, lines 2335-2359, e.g.
/// `` `${date.getFullYear()}-${String(i+1).padStart(2,"0")}` ``), not an
/// object with a reason or a lock date attached, there is no richer
/// shape being discarded here; this genuinely is all the legacy data
/// contains.
///
/// Unlike everything else this crate migrates, the *behavior* this
/// migrates to is deliberately stronger than the legacy behavior, see
/// `Ledger::lock_period`'s doc comment for why (the real Finwise source
/// never actually enforced a lock against new postings; it only
/// rendered a "(Locked)" label). A period migrated here will, from this
/// point on, genuinely reject new postings; it never did in the old app.
fn convert_locked_period(raw: &str) -> Result<(i32, u32), String> {
    let (year_str, month_str) = raw
        .split_once('-')
        .ok_or_else(|| format!("locked period {raw:?} is not in \"YYYY-MM\" form"))?;
    let year: i32 = year_str
        .parse()
        .map_err(|_| format!("locked period {raw:?} has an unparseable year"))?;
    let month: u32 = month_str
        .parse()
        .map_err(|_| format!("locked period {raw:?} has an unparseable month"))?;
    Ok((year, month))
}

/// See `LegacySavingsGoal`'s doc comment for the confirmed-empty
/// `current` finding. `current` is restored as-is regardless (real data
/// will be `0`, but this converter doesn't special-case that, a
/// hand-edited or otherwise nonzero export value still migrates
/// correctly).
fn convert_savings_goal(legacy: &LegacySavingsGoal, currency: Currency) -> Result<SavingsGoal, String> {
    let target = float_to_money(legacy.target, currency);
    let mut goal = SavingsGoal::new(legacy.id.clone(), legacy.name.clone(), target).map_err(|e| e.to_string())?;
    goal.current = float_to_money(legacy.current, currency);
    Ok(goal)
}

/// See `LegacyBankAccount`'s doc comment for why `currency` is parsed
/// per-record here rather than taking the shared migration `currency`
/// parameter every other converter in this module uses.
fn convert_bank_account(legacy: &LegacyBankAccount) -> Result<BankAccount, String> {
    let currency = Currency::new(&legacy.currency)
        .map_err(|_| format!("bank account {:?} has unrecognized currency {:?}", legacy.id, legacy.currency))?;
    let balance = float_to_money(legacy.balance, currency);
    let last_updated = DateTime::parse_from_rfc3339(&legacy.last_synced)
        .map_err(|_| format!("bank account {:?} has an unparseable lastSynced timestamp {:?}", legacy.id, legacy.last_synced))?
        .with_timezone(&Utc);
    BankAccount::new(legacy.id.clone(), legacy.name.clone(), balance, last_updated).map_err(|e| e.to_string())
}

/// See `LegacyEmployee`'s doc comment for the basis-points conversion
/// and the blank-position handling, both follow established precedent
/// (`convert_loan`, `convert_customer`) rather than inventing a new
/// approach for this converter specifically.
fn convert_employee(legacy: &LegacyEmployee, currency: Currency) -> Result<Employee, String> {
    let salary = float_to_money(legacy.salary, currency);
    let tax_rate_bps = (legacy.tax_rate * 100.0).round();
    if !tax_rate_bps.is_finite() || tax_rate_bps < 0.0 || tax_rate_bps > u32::MAX as f64 {
        return Err(format!("employee {:?} has an out-of-range tax rate {:?}", legacy.id, legacy.tax_rate));
    }
    let mut employee = Employee::new(legacy.id.clone(), legacy.name.clone(), salary, tax_rate_bps as u32)
        .map_err(|e| e.to_string())?;
    employee.position = blank_to_none(&legacy.position);
    Ok(employee)
}

/// See `LegacyInvoiceTemplate`'s doc comment for the two real shape
/// gaps (`customerId` being meaningless, `items` needing to be summed
/// rather than taken from a stored total). Customer resolution reuses
/// `customer_names_to_ids` and `receivable_account_id` the same way
/// `convert_invoice` does, this is the same shared-AR-account
/// convention, not a separate one for templates.
fn convert_invoice_template(
    legacy: &LegacyInvoiceTemplate,
    currency: Currency,
    receivable_account_id: &AccountId,
    customer_names_to_ids: &std::collections::HashMap<String, String>,
) -> Result<InvoiceTemplate, String> {
    let customer_id = customer_names_to_ids.get(&legacy.customer_name).cloned().ok_or_else(|| {
        format!(
            "invoice template {:?} references customer {:?}, but no migrated customer has that name",
            legacy.id, legacy.customer_name
        )
    })?;
    let frequency = legacy.frequency.parse::<Frequency>().map_err(|_| {
        format!("invoice template {:?} has unrecognized frequency {:?}", legacy.id, legacy.frequency)
    })?;
    let start_date = NaiveDate::parse_from_str(&legacy.next_invoice_date, "%Y-%m-%d").map_err(|_| {
        format!("invoice template {:?} has an unparseable nextInvoiceDate {:?}", legacy.id, legacy.next_invoice_date)
    })?;
    let total: f64 = legacy.items.iter().map(|item| item.quantity * item.price).sum();
    let amount = float_to_money(total, currency);
    InvoiceTemplate::new(legacy.id.clone(), customer_id, amount, receivable_account_id.clone(), frequency, start_date)
        .map_err(|e| e.to_string())
}

/// See `LegacyProduct`'s doc comment: this restores data only, not the
/// confirmed-buggy legacy valuation math.
fn convert_product(legacy: &LegacyProduct, currency: Currency) -> Result<Product, String> {
    let price = float_to_money(legacy.price, currency);
    let cost = float_to_money(legacy.cost, currency);
    let mut product = Product::new(legacy.id.clone(), legacy.name.clone(), legacy.sku.clone(), price, cost)
        .map_err(|e| e.to_string())?;
    if legacy.quantity < 0.0 || legacy.quantity > u32::MAX as f64 {
        return Err(format!("product {:?} has an out-of-range quantity {:?}", legacy.id, legacy.quantity));
    }
    if legacy.min_stock < 0.0 || legacy.min_stock > u32::MAX as f64 {
        return Err(format!("product {:?} has an out-of-range minStock {:?}", legacy.id, legacy.min_stock));
    }
    product.quantity = legacy.quantity.round() as u32;
    product.min_stock = legacy.min_stock.round() as u32;
    product.category = blank_to_none(&legacy.category);
    Ok(product)
}

/// See `LegacyCompany`'s doc comment for the confirmed scope boundary:
/// this converts one company's *metadata* into an [`niervon_core::Entity`],
/// suitable for `niervon-storage`'s `EntityRegistry`. Deliberately not
/// wired into `migrate()`/`LegacyExport`, those model "one legacy
/// export becomes one entity's own `Store`," and a company list is a
/// registry-level concern sitting above any single entity's books, not
/// a section of one entity's own data. A real migration tool calls this
/// once per company in the legacy `companies` array, and separately
/// calls `migrate()` for whatever data can actually be attributed to
/// each one.
pub fn convert_company(legacy: &LegacyCompany) -> Result<niervon_core::Entity, String> {
    let currency = Currency::new(&legacy.currency)
        .map_err(|_| format!("company {:?} has unrecognized currency {:?}", legacy.id, legacy.currency))?;
    let fiscal_year_start = NaiveDate::parse_from_str(&legacy.fiscal_year_start, "%Y-%m-%d").map_err(|_| {
        format!("company {:?} has an unparseable fiscalYearStart {:?}", legacy.id, legacy.fiscal_year_start)
    })?;
    niervon_core::Entity::new(legacy.id.clone(), legacy.name.clone(), currency, fiscal_year_start).map_err(|e| e.to_string())
}

/// Source: `App.tsx` line 1623, the old app's `budgets` is a
/// `Map<category, amount>`, exported as `Array.from(budgets.entries())`,
/// i.e. `[category, amount]` pairs. `category` resolves against
/// migrated account names via `account_names_to_ids`, the exact same
/// map (and the exact same resolution logic) `convert_transaction`
/// already uses for its own free-text `category` field, a legacy
/// budget category and a legacy transaction category are the same kind
/// of string in the same app, so reusing the identical lookup isn't a
/// simplification, it's the correct thing to do.
fn convert_budget(
    id: &str,
    category: &str,
    amount: f64,
    currency: Currency,
    account_names_to_ids: &std::collections::HashMap<String, String>,
) -> Result<Budget, String> {
    let category_account_id = account_names_to_ids.get(category).cloned().ok_or_else(|| {
        format!("budget {:?} references category {:?}, but no migrated account has that name", id, category)
    })?;
    let target = float_to_money(amount, currency);
    Budget::new(id, AccountId(category_account_id), target).map_err(|e| e.to_string())
}

pub fn migrate(
    export: &LegacyExport,
    currency: Currency,
    default_receivable_account_id: Option<&AccountId>,
    default_payable_account_id: Option<&AccountId>,
    default_account_id: Option<&AccountId>,
    mut store: Option<&mut Store>,
) -> Result<MigrationReport, MigrateError> {
    let legacy_accounts: Vec<LegacyAccount> = serde_json::from_str(export.accounts_json)
        .map_err(|source| MigrateError::BadJson { section: "accounts", source })?;
    let legacy_entries: Vec<LegacyJournalEntry> = serde_json::from_str(export.entries_json)
        .map_err(|source| MigrateError::BadJson { section: "entries", source })?;
    let legacy_customers: Vec<LegacyCustomer> = serde_json::from_str(export.customers_json)
        .map_err(|source| MigrateError::BadJson { section: "customers", source })?;
    let legacy_loans: Vec<LegacyLoan> = serde_json::from_str(export.loans_json)
        .map_err(|source| MigrateError::BadJson { section: "loans", source })?;
    let legacy_assets: Vec<LegacyAsset> = serde_json::from_str(export.assets_json)
        .map_err(|source| MigrateError::BadJson { section: "assets", source })?;
    let legacy_invoices: Vec<LegacyInvoice> = serde_json::from_str(export.invoices_json)
        .map_err(|source| MigrateError::BadJson { section: "invoices", source })?;
    let legacy_vendors: Vec<LegacyVendor> = serde_json::from_str(export.vendors_json)
        .map_err(|source| MigrateError::BadJson { section: "vendors", source })?;
    let legacy_bills: Vec<LegacyBill> = serde_json::from_str(export.bills_json)
        .map_err(|source| MigrateError::BadJson { section: "bills", source })?;
    let legacy_recurring: Vec<LegacyRecurringTransaction> = serde_json::from_str(export.recurring_json)
        .map_err(|source| MigrateError::BadJson { section: "recurring", source })?;
    let legacy_transactions: Vec<LegacyTransaction> = serde_json::from_str(export.transactions_json)
        .map_err(|source| MigrateError::BadJson { section: "transactions", source })?;
    let legacy_changelog: Vec<LegacyChangeLog> = serde_json::from_str(export.changelog_json)
        .map_err(|source| MigrateError::BadJson { section: "changelog", source })?;
    let legacy_locked_periods: Vec<String> = serde_json::from_str(export.locked_periods_json)
        .map_err(|source| MigrateError::BadJson { section: "locked_periods", source })?;
    let legacy_savings_goals: Vec<LegacySavingsGoal> = serde_json::from_str(export.savings_goals_json)
        .map_err(|source| MigrateError::BadJson { section: "savings_goals", source })?;
    let legacy_bank_accounts: Vec<LegacyBankAccount> = serde_json::from_str(export.bank_accounts_json)
        .map_err(|source| MigrateError::BadJson { section: "bank_accounts", source })?;
    let legacy_employees: Vec<LegacyEmployee> = serde_json::from_str(export.employees_json)
        .map_err(|source| MigrateError::BadJson { section: "employees", source })?;
    let legacy_invoice_templates: Vec<LegacyInvoiceTemplate> = serde_json::from_str(export.invoice_templates_json)
        .map_err(|source| MigrateError::BadJson { section: "invoice_templates", source })?;
    let legacy_products: Vec<LegacyProduct> = serde_json::from_str(export.products_json)
        .map_err(|source| MigrateError::BadJson { section: "products", source })?;
    let legacy_budgets: Vec<(String, f64)> = serde_json::from_str(export.budgets_json)
        .map_err(|source| MigrateError::BadJson { section: "budgets", source })?;

    let mut report = MigrationReport { dry_run: store.is_none(), ..Default::default() };
    let mut ledger = Ledger::new();

    for legacy_account in &legacy_accounts {
        match convert_account(legacy_account) {
            Ok(account) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_account(&account)?;
                }
                // add_account only fails on duplicate id, which would mean
                // the legacy export itself had a duplicate, record it the
                // same way as any other per-item failure rather than
                // aborting the whole run.
                match ledger.add_account(account) {
                    Ok(()) => report.accounts_migrated += 1,
                    Err(e) => report.accounts_failed.push((legacy_account.id.clone(), e.to_string())),
                }
            }
            Err(reason) => report.accounts_failed.push((legacy_account.id.clone(), reason)),
        }
    }

    let mut seq: i64 = 1;
    for legacy_entry in &legacy_entries {
        match convert_entry(legacy_entry, currency) {
            Ok(entry) => match ledger.post(entry.clone()) {
                Ok(()) => {
                    if let Some(s) = store.as_deref_mut() {
                        s.save_posted_entry(&entry, seq)?;
                        seq += 1;
                    }
                    report.entries_migrated += 1;
                }
                Err(e) => report.entries_skipped.push((legacy_entry.id.clone(), e.to_string())),
            },
            Err(reason) => report.entries_skipped.push((legacy_entry.id.clone(), reason)),
        }
    }

    for legacy_customer in &legacy_customers {
        match convert_customer(legacy_customer) {
            Ok(customer) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_customer(&customer)?;
                }
                report.customers_migrated += 1;
            }
            Err(reason) => report.customers_failed.push((legacy_customer.id.clone(), reason)),
        }
    }

    for legacy_vendor in &legacy_vendors {
        match convert_vendor(legacy_vendor) {
            Ok(vendor) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_vendor(&vendor)?;
                }
                report.vendors_migrated += 1;
            }
            Err(reason) => report.vendors_failed.push((legacy_vendor.id.clone(), reason)),
        }
    }

    for legacy_loan in &legacy_loans {
        match convert_loan(legacy_loan, currency) {
            Ok(loan) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_loan(&loan)?;
                }
                report.loans_migrated += 1;
            }
            Err(reason) => report.loans_failed.push((legacy_loan.id.clone(), reason)),
        }
    }

    for legacy_asset in &legacy_assets {
        match convert_asset(legacy_asset, currency) {
            Ok(asset) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_asset(&asset)?;
                }
                report.assets_migrated += 1;
            }
            Err(reason) => report.assets_failed.push((legacy_asset.id.clone(), reason)),
        }
    }

    // Built from the *legacy* customer records directly (id + name are
    // both right there), not from the converted `Customer` values, this
    // works whether or not a given customer actually passed its own
    // validation, and keeps the invoice loop from depending on iteration
    // order relative to the customer loop above.
    let customer_names_to_ids: std::collections::HashMap<String, String> =
        legacy_customers.iter().map(|c| (c.name.clone(), c.id.clone())).collect();

    for legacy_invoice in &legacy_invoices {
        let result = match default_receivable_account_id {
            Some(ar) => convert_invoice(legacy_invoice, currency, ar, &customer_names_to_ids),
            None => Err("no receivable account configured for invoice migration, pass default_receivable_account_id".to_string()),
        };
        match result {
            Ok(invoice) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_invoice(&invoice)?;
                }
                report.invoices_migrated += 1;
            }
            Err(reason) => report.invoices_failed.push((legacy_invoice.id.clone(), reason)),
        }
    }

    for legacy_template in &legacy_invoice_templates {
        let result = match default_receivable_account_id {
            Some(ar) => convert_invoice_template(legacy_template, currency, ar, &customer_names_to_ids),
            None => Err("no receivable account configured for invoice template migration, pass default_receivable_account_id".to_string()),
        };
        match result {
            Ok(template) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_invoice_template(&template)?;
                }
                report.invoice_templates_migrated += 1;
            }
            Err(reason) => report.invoice_templates_failed.push((legacy_template.id.clone(), reason)),
        }
    }

    for legacy_product in &legacy_products {
        match convert_product(legacy_product, currency) {
            Ok(product) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_product(&product)?;
                }
                report.products_migrated += 1;
            }
            Err(reason) => report.products_failed.push((legacy_product.id.clone(), reason)),
        }
    }

    // A membership set rather than a name-to-id map, see
    // `convert_bill`'s doc comment for why `LegacyBill.vendor_id` needs
    // no name resolution the way `LegacyInvoice.customer_name` does.
    let vendor_ids: std::collections::HashSet<String> =
        legacy_vendors.iter().map(|v| v.id.clone()).collect();

    for legacy_bill in &legacy_bills {
        let result = match default_payable_account_id {
            Some(ap) => convert_bill(legacy_bill, currency, ap, &vendor_ids),
            None => Err("no payable account configured for bill migration, pass default_payable_account_id".to_string()),
        };
        match result {
            Ok(bill) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_bill(&bill)?;
                }
                report.bills_migrated += 1;
            }
            Err(reason) => report.bills_failed.push((legacy_bill.id.clone(), reason)),
        }
    }

    // Built from the legacy account records directly, same reasoning as
    // `customer_names_to_ids` above: `category` in the legacy shape is
    // free text, and an Account's `name` is the closest real concept it
    // could have meant, accounts already *are* categories elsewhere in
    // this crate's design (`Transaction::category_account_id`).
    let account_names_to_ids: std::collections::HashMap<String, String> =
        legacy_accounts.iter().map(|a| (a.name.clone(), a.id.clone())).collect();

    for legacy_rule in &legacy_recurring {
        let result = match default_account_id {
            Some(acct) => convert_recurring_rule(legacy_rule, currency, acct, &account_names_to_ids),
            None => Err("no source account configured for recurring transaction migration, pass default_account_id".to_string()),
        };
        match result {
            Ok(rule) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_recurring_rule(&rule)?;
                }
                report.recurring_migrated += 1;
            }
            Err(reason) => report.recurring_failed.push((legacy_rule.id.clone(), reason)),
        }
    }

    // Reuses `account_names_to_ids` (built above for the recurring loop)
    // and shares `seq`/`ledger` with the journal-entry loop above, a
    // migrated plain transaction posts through exactly the same
    // ledger.post -> save_posted_entry path a migrated journal entry
    // does, because by this point it already *is* a `BalancedEntry`.
    for legacy_transaction in &legacy_transactions {
        let result = match default_account_id {
            Some(acct) => convert_transaction(legacy_transaction, currency, acct, &account_names_to_ids),
            None => Err("no source account configured for transaction migration, pass default_account_id".to_string()),
        };
        match result {
            Ok(entry) => match ledger.post(entry.clone()) {
                Ok(()) => {
                    if let Some(s) = store.as_deref_mut() {
                        s.save_posted_entry(&entry, seq)?;
                        seq += 1;
                    }
                    report.transactions_migrated += 1;
                }
                Err(e) => report.transactions_failed.push((legacy_transaction.id.clone(), e.to_string())),
            },
            Err(reason) => report.transactions_failed.push((legacy_transaction.id.clone(), reason)),
        }
    }

    for (category, amount) in &legacy_budgets {
        match convert_budget(category, category, *amount, currency, &account_names_to_ids) {
            Ok(budget) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_budget(&budget)?;
                }
                report.budgets_migrated += 1;
            }
            Err(reason) => report.budgets_failed.push((category.clone(), reason)),
        }
    }

    // Audit entries don't touch the ledger at all, no `Ledger::post`,
    // no `seq`, so unlike every loop above, "dry run" here just means
    // "converted and validated via `AuditEntry::record`'s own shape
    // check, but `store` was `None` so nothing was persisted."
    for legacy_change in &legacy_changelog {
        match convert_change_log(legacy_change) {
            Ok(entry) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_audit_entry(&entry)?;
                }
                report.changelog_migrated += 1;
            }
            Err(reason) => report.changelog_failed.push((legacy_change.id.clone(), reason)),
        }
    }

    // Deliberately last: every account, entry, and transaction above must
    // be allowed to post as real history before any period gets locked
    // against *new* postings. See `Ledger::restore_locked_periods`'s doc
    // comment (and the storage-layer equivalent) for the same ordering
    // requirement at the persistence boundary.
    for raw in &legacy_locked_periods {
        match convert_locked_period(raw) {
            Ok((year, month)) => match ledger.lock_period(year, month) {
                Ok(()) => {
                    if let Some(s) = store.as_deref_mut() {
                        s.save_locked_period(year, month)?;
                    }
                    report.locked_periods_migrated += 1;
                }
                Err(e) => report.locked_periods_failed.push((raw.clone(), e.to_string())),
            },
            Err(reason) => report.locked_periods_failed.push((raw.clone(), reason)),
        }
    }

    // No account references, no ordering dependency on anything else, 
    // this loop could run anywhere, but stays last for the same reason
    // the others do: keep every list in this function in the same order
    // the report's own fields and `summary()` present them in.
    for legacy_goal in &legacy_savings_goals {
        match convert_savings_goal(legacy_goal, currency) {
            Ok(goal) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_savings_goal(&goal)?;
                }
                report.savings_goals_migrated += 1;
            }
            Err(reason) => report.savings_goals_failed.push((legacy_goal.id.clone(), reason)),
        }
    }

    for legacy_bank in &legacy_bank_accounts {
        match convert_bank_account(legacy_bank) {
            Ok(account) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_bank_account(&account)?;
                }
                report.bank_accounts_migrated += 1;
            }
            Err(reason) => report.bank_accounts_failed.push((legacy_bank.id.clone(), reason)),
        }
    }

    for legacy_employee in &legacy_employees {
        match convert_employee(legacy_employee, currency) {
            Ok(employee) => {
                if let Some(s) = store.as_deref_mut() {
                    s.save_employee(&employee)?;
                }
                report.employees_migrated += 1;
            }
            Err(reason) => report.employees_failed.push((legacy_employee.id.clone(), reason)),
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_accounts() -> &'static str {
        r#"[
            {"id":"checking","code":"1010","name":"Checking","type":"asset","normalBalance":"debit","balance":0},
            {"id":"groceries","code":"5010","name":"Groceries","type":"expense","normalBalance":"debit","balance":0},
            {"id":"salary","code":"4010","name":"Salary","type":"revenue","normalBalance":"credit","balance":0}
        ]"#
    }

    fn export<'a>(accounts: &'a str, entries: &'a str) -> LegacyExport<'a> {
        LegacyExport { accounts_json: accounts, entries_json: entries, customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" }
    }

    #[test]
    fn dry_run_validates_without_any_store_in_scope() {
        let entries = r#"[
            {"id":"je-1","date":"2026-08-24","description":"Paycheck","reference":null,
             "entries":[{"accountId":"checking","debit":2500.00,"credit":0},
                        {"accountId":"salary","debit":0,"credit":2500.00}]}
        ]"#;

        // No `&mut Store` exists anywhere in this call, a write is not
        // just avoided, it's not expressible.
        let report = migrate(&export(sample_accounts(), entries), Currency::new("USD").unwrap(), None, None, None, None).unwrap();

        assert!(report.dry_run);
        assert_eq!(report.accounts_migrated, 3);
        assert_eq!(report.entries_migrated, 1);
        assert!(report.is_clean());
    }

    #[test]
    fn an_unbalanced_legacy_entry_is_skipped_and_reported_not_fatal() {
        // Simulates real legacy float drift: 2500.00 vs 2499.99, the kind
        // of thing that can genuinely happen with `number` arithmetic in
        // the old app over many edits.
        let entries = r#"[
            {"id":"je-good","date":"2026-08-24","description":"Good paycheck","reference":null,
             "entries":[{"accountId":"checking","debit":2500.00,"credit":0},
                        {"accountId":"salary","debit":0,"credit":2500.00}]},
            {"id":"je-drifted","date":"2026-08-25","description":"Drifted entry","reference":null,
             "entries":[{"accountId":"checking","debit":2500.00,"credit":0},
                        {"accountId":"salary","debit":0,"credit":2499.99}]}
        ]"#;

        let report = migrate(&export(sample_accounts(), entries), Currency::new("USD").unwrap(), None, None, None, None).unwrap();

        assert_eq!(report.entries_migrated, 1, "the good entry should still migrate");
        assert_eq!(report.entries_skipped.len(), 1);
        assert_eq!(report.entries_skipped[0].0, "je-drifted");
        assert!(!report.is_clean());
    }

    #[test]
    fn committed_migration_actually_lands_in_the_store_and_matches_the_report() {
        let entries = r#"[
            {"id":"je-1","date":"2026-08-24","description":"Paycheck","reference":null,
             "entries":[{"accountId":"checking","debit":2500.00,"credit":0},
                        {"accountId":"salary","debit":0,"credit":2500.00}]},
            {"id":"je-2","date":"2026-08-25","description":"Rent","reference":null,
             "entries":[{"accountId":"groceries","debit":1100.50,"credit":0},
                        {"accountId":"checking","debit":0,"credit":1100.50}]}
        ]"#;

        let mut store = Store::open(":memory:").unwrap();
        let usd = Currency::new("USD").unwrap();
        let report = migrate(&export(sample_accounts(), entries), usd, None, None, None, Some(&mut store)).unwrap();

        assert!(!report.dry_run);
        assert_eq!(report.accounts_migrated, 3);
        assert_eq!(report.entries_migrated, 2);
        assert!(report.is_clean());

        // Reload from the actual store, independent of the in-memory ledger
        // migrate() used internally, to prove it really persisted.
        let reloaded = store.load_ledger().unwrap();
        assert_eq!(
            reloaded.balance(&AccountId("checking".into()), usd).minor_units(),
            250000 - 110050
        );
    }

    #[test]
    fn unrecognized_account_type_is_reported_not_fatal_to_the_whole_run() {
        let accounts = r#"[
            {"id":"checking","code":"1010","name":"Checking","type":"asset","normalBalance":"debit","balance":0},
            {"id":"weird","code":"9999","name":"Mystery","type":"defi-position","normalBalance":"debit","balance":0}
        ]"#;
        let report = migrate(&export(accounts, "[]"), Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.accounts_migrated, 1);
        assert_eq!(report.accounts_failed.len(), 1);
        assert_eq!(report.accounts_failed[0].0, "weird");
    }

    #[test]
    fn customers_migrate_with_blank_fields_becoming_none() {
        let customers = r#"[
            {"id":"c1","name":"Alice Nguyen","email":"alice@example.com","phone":"","address":"123 Main St"},
            {"id":"c2","name":"Bob's Bakery","email":"","phone":"","address":""}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        assert_eq!(report.customers_migrated, 2);
        let loaded = store.load_customers().unwrap();
        let alice = loaded.iter().find(|c| c.id == "c1").unwrap();
        assert_eq!(alice.email.as_deref(), Some("alice@example.com"));
        assert_eq!(alice.phone, None); // blank string -> None, not migrated as ""
        assert_eq!(alice.address.as_deref(), Some("123 Main St"));

        let bob = loaded.iter().find(|c| c.id == "c2").unwrap();
        assert_eq!(bob.email, None);
        assert_eq!(bob.address, None);
    }

    #[test]
    fn loan_rate_converts_from_legacy_percentage_points_to_basis_points_correctly() {
        // Confirmed from the real source: rate=6.5 means 6.5% APR.
        let loans = r#"[{"id":"loan-1","amount":10000.00,"rate":6.5,"term":36,"monthlyPayment":306.75}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: loans, assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        assert_eq!(report.loans_migrated, 1);
        let loaded = store.load_loans().unwrap();
        assert_eq!(loaded[0].annual_interest_rate_bps, 650); // 6.5% == 650 bps
        assert_eq!(loaded[0].principal.minor_units(), 1_000_000);
        // The old monthlyPayment (306.75) is NOT trusted, the migrated
        // loan recomputes its own schedule from principal/rate/term.
        assert!(loaded[0].amortization_schedule().unwrap()[0].payment.minor_units() > 0);
    }

    #[test]
    fn straight_line_asset_migrates_but_declining_balance_is_reported_not_silently_coerced() {
        let assets = r#"[
            {"id":"laptop","name":"Laptop","purchasePrice":2400.00,"usefulLife":24,"salvageValue":0,"method":"straight-line"},
            {"id":"van","name":"Delivery Van","purchasePrice":30000.00,"usefulLife":60,"salvageValue":5000,"method":"declining-balance"}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: assets, invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        assert_eq!(report.assets_migrated, 1);
        assert_eq!(report.assets_failed.len(), 1);
        assert_eq!(report.assets_failed[0].0, "van");
        assert!(report.assets_failed[0].1.contains("declining-balance"));

        let loaded = store.load_assets().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "laptop");
    }

    #[test]
    fn invoice_migrates_with_correctly_distinguished_date_formats() {
        // createdAt is a full ISO timestamp; dueDate is a plain YYYY-MM-DD
        // date, confirmed from the real source, and this test would fail
        // if the two were parsed with the same assumption.
        let customers = r#"[{"id":"cust-acme-001","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let invoices = r#"[{
            "id":"inv-1","invoiceNumber":"INV-001","customerName":"Acme Corp","customerEmail":"billing@acme.example",
            "items":[],"dueDate":"2026-09-15","total":1200.00,"createdAt":"2026-08-15T14:30:00.000Z"
        }]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: invoices, vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.customers_migrated, 1);
        assert_eq!(report.invoices_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_invoices().unwrap();
        assert_eq!(loaded[0].issue_date, NaiveDate::from_ymd_opt(2026, 8, 15).unwrap());
        assert_eq!(loaded[0].due_date, Some(NaiveDate::from_ymd_opt(2026, 9, 15).unwrap()));
        // Resolved by name against the migrated customer's *real* id
        // (cust-acme-001), not the name string itself, see
        // convert_invoice's doc comment for why using the name directly
        // is broken.
        assert_eq!(loaded[0].customer_id, "cust-acme-001");
        assert_eq!(loaded[0].amount.minor_units(), 120_000);
        // Legacy invoices never tracked partial payments at all.
        assert!(loaded[0].amount_paid.is_zero());
    }

    #[test]
    fn an_invoice_naming_an_unmigrated_customer_is_reported_not_fatal() {
        let customers = r#"[{"id":"cust-1","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let invoices = r#"[{
            "id":"inv-1","invoiceNumber":"INV-001","customerName":"Totally Different Company","customerEmail":"",
            "items":[],"dueDate":"2026-09-15","total":500.00,"createdAt":"2026-08-15T14:30:00.000Z"
        }]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: invoices, vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.customers_migrated, 1); // the customer itself migrates fine
        assert_eq!(report.invoices_migrated, 0);
        assert_eq!(report.invoices_failed.len(), 1);
        assert!(report.invoices_failed[0].1.contains("no migrated customer"));
    }

    #[test]
    fn invoices_are_reported_not_fatal_when_no_receivable_account_is_configured() {
        let invoices = r#"[{
            "id":"inv-1","invoiceNumber":"INV-001","customerName":"Acme Corp","customerEmail":"",
            "items":[],"dueDate":"2026-09-15","total":1200.00,"createdAt":"2026-08-15T14:30:00.000Z"
        }]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: invoices, vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        // No `default_receivable_account_id` passed, this is a legitimate
        // caller state (an export with no invoices usually needs none),
        // and here it should surface as a reported per-item failure, not
        // a hard error that aborts everything else in the export.
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.invoices_migrated, 0);
        assert_eq!(report.invoices_failed.len(), 1);
        assert!(!report.is_clean());
    }

    #[test]
    fn vendors_migrate_with_blank_fields_becoming_none() {
        let vendors = r#"[{"id":"vendor-1","name":"Acme Office Supplies","email":"billing@acmesupplies.example","phone":"","address":""}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: vendors, bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.vendors_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_vendors().unwrap();
        assert_eq!(loaded[0].email.as_deref(), Some("billing@acmesupplies.example"));
        assert_eq!(loaded[0].phone, None);
        assert_eq!(loaded[0].address, None);
    }

    #[test]
    fn bill_migrates_using_the_real_dedicated_date_field_and_restores_paid_amount() {
        // Unlike Invoice (no separate issue-date field, only createdAt),
        // the real legacy Bill has a genuine `date` field, confirmed
        // from `addBill`. This test would fail if `date` and `dueDate`
        // were parsed with the wrong assumption swapped in from Invoice.
        let vendors = r#"[{"id":"vendor-1","name":"Acme Office Supplies","email":"","phone":"","address":""}]"#;
        let bills = r#"[{"id":"bill-1","vendorId":"vendor-1","date":"2026-08-01","dueDate":"2026-08-31","amount":1000.00,"paidAmount":400.00}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: vendors, bills_json: bills, recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ap", "2000", "Accounts Payable", AccountType::Liability)).unwrap();
        let ap_id = AccountId("ap".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), None, Some(&ap_id), None, Some(&mut store)).unwrap();
        assert_eq!(report.vendors_migrated, 1);
        assert_eq!(report.bills_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_bills().unwrap();
        assert_eq!(loaded[0].vendor_id, "vendor-1");
        assert_eq!(loaded[0].issue_date, NaiveDate::from_ymd_opt(2026, 8, 1).unwrap());
        assert_eq!(loaded[0].due_date, Some(NaiveDate::from_ymd_opt(2026, 8, 31).unwrap()));
        assert_eq!(loaded[0].amount.minor_units(), 100_000);
        // Confirmed from `payBill`: the real app never posted a journal
        // entry for a bill payment, only updated this flat total, so
        // this restored value is genuinely everything there is to migrate.
        assert_eq!(loaded[0].amount_paid.minor_units(), 40_000);
        assert_eq!(loaded[0].balance_due().unwrap().minor_units(), 60_000);
    }

    #[test]
    fn a_bill_referencing_an_unmigrated_vendor_id_is_reported_not_fatal() {
        let vendors = r#"[{"id":"vendor-1","name":"Acme Office Supplies","email":"","phone":"","address":""}]"#;
        let bills = r#"[{"id":"bill-1","vendorId":"vendor-does-not-exist","date":"2026-08-01","dueDate":"2026-08-31","amount":500.00,"paidAmount":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: vendors, bills_json: bills, recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ap", "2000", "Accounts Payable", AccountType::Liability)).unwrap();
        let ap_id = AccountId("ap".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), None, Some(&ap_id), None, Some(&mut store)).unwrap();
        assert_eq!(report.vendors_migrated, 1); // the vendor itself migrates fine
        assert_eq!(report.bills_migrated, 0);
        assert_eq!(report.bills_failed.len(), 1);
        assert!(report.bills_failed[0].1.contains("no migrated vendor"));
        assert!(!report.is_clean());
    }

    #[test]
    fn bills_are_reported_not_fatal_when_no_payable_account_is_configured() {
        let vendors = r#"[{"id":"vendor-1","name":"Acme Office Supplies","email":"","phone":"","address":""}]"#;
        let bills = r#"[{"id":"bill-1","vendorId":"vendor-1","date":"2026-08-01","dueDate":"2026-08-31","amount":500.00,"paidAmount":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: vendors, bills_json: bills, recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        // No `default_payable_account_id` passed.
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.bills_migrated, 0);
        assert_eq!(report.bills_failed.len(), 1);
        assert!(report.bills_failed[0].1.contains("no payable account configured"));
    }

    #[test]
    fn a_bill_with_an_unparseable_date_is_reported_not_fatal() {
        let vendors = r#"[{"id":"vendor-1","name":"Acme Office Supplies","email":"","phone":"","address":""}]"#;
        let bills = r#"[{"id":"bill-1","vendorId":"vendor-1","date":"not-a-date","dueDate":"2026-08-31","amount":500.00,"paidAmount":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: vendors, bills_json: bills, recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ap", "2000", "Accounts Payable", AccountType::Liability)).unwrap();
        let ap_id = AccountId("ap".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), None, Some(&ap_id), None, Some(&mut store)).unwrap();
        assert_eq!(report.bills_migrated, 0);
        assert_eq!(report.bills_failed.len(), 1);
        assert!(report.bills_failed[0].1.contains("unparseable date"));
    }

    #[test]
    fn a_bill_with_an_unparseable_due_date_still_migrates_leniently() {
        // Matches convert_invoice's own leniency for its due_date: an
        // un-parseable *due* date isn't fatal the way the issue date is,
        // it just leaves due_date as None.
        let vendors = r#"[{"id":"vendor-1","name":"Acme Office Supplies","email":"","phone":"","address":""}]"#;
        let bills = r#"[{"id":"bill-1","vendorId":"vendor-1","date":"2026-08-01","dueDate":"not-a-date","amount":500.00,"paidAmount":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: vendors, bills_json: bills, recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ap", "2000", "Accounts Payable", AccountType::Liability)).unwrap();
        let ap_id = AccountId("ap".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), None, Some(&ap_id), None, Some(&mut store)).unwrap();
        assert_eq!(report.bills_migrated, 1);
        assert!(report.is_clean());
        let loaded = store.load_bills().unwrap();
        assert_eq!(loaded[0].due_date, None);
    }

    #[test]
    fn monthly_recurring_rule_adjusts_start_date_to_day_of_month_with_clamping() {
        // lastAdded is 2026-08-05 (created on the 5th), but the configured
        // dayOfMonth is 31, a day that doesn't exist in every month.
        // start_date should land on day 31 of August (which has 31 days),
        // not silently roll into September.
        let accounts = r#"[{"id":"checking","code":"1010","name":"Checking","type":"asset","normalBalance":"debit","balance":0},
                            {"id":"rent","code":"5010","name":"Rent","type":"expense","normalBalance":"debit","balance":0}]"#;
        let recurring = r#"[{"id":"r1","description":"Rent","amount":1200.00,"category":"Rent","frequency":"monthly","dayOfMonth":31,"lastAdded":"2026-08-05"}]"#;
        let export = LegacyExport { accounts_json: accounts, entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: recurring, transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.recurring_migrated, 1);
        assert!(report.is_clean());
        let loaded = store.load_recurring_rules().unwrap();
        assert_eq!(loaded[0].start_date, NaiveDate::from_ymd_opt(2026, 8, 31).unwrap());
    }

    #[test]
    fn weekly_recurring_rule_uses_last_added_directly_and_ignores_day_of_month() {
        // dayOfMonth is meaningless for weekly rules in the original
        // app (never read for anything but monthly), confirmed from the
        // source, not assumed. start_date should be exactly lastAdded,
        // regardless of whatever dayOfMonth happens to hold.
        let accounts = r#"[{"id":"checking","code":"1010","name":"Checking","type":"asset","normalBalance":"debit","balance":0},
                            {"id":"subs","code":"5020","name":"Subscriptions","type":"expense","normalBalance":"debit","balance":0}]"#;
        let recurring = r#"[{"id":"r1","description":"Streaming","amount":15.99,"category":"Subscriptions","frequency":"weekly","dayOfMonth":31,"lastAdded":"2026-08-12"}]"#;
        let export = LegacyExport { accounts_json: accounts, entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: recurring, transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        let loaded = store.load_recurring_rules().unwrap();
        assert_eq!(loaded[0].start_date, NaiveDate::from_ymd_opt(2026, 8, 12).unwrap());
    }

    #[test]
    fn stored_amount_sign_is_preserved_not_forced_negative() {
        // The legacy app's own auto-fire logic always forces the amount
        // negative, but a separate forecast function treats a positive
        // stored value as income, a real inconsistency in the source
        // (see LegacyRecurringTransaction's doc comment). This migration
        // preserves whatever sign is actually stored.
        let accounts = r#"[{"id":"checking","code":"1010","name":"Checking","type":"asset","normalBalance":"debit","balance":0},
                            {"id":"salary","code":"4010","name":"Salary","type":"revenue","normalBalance":"credit","balance":0}]"#;
        let recurring = r#"[{"id":"r1","description":"Freelance retainer","amount":800.00,"category":"Salary","frequency":"monthly","dayOfMonth":1,"lastAdded":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: accounts, entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: recurring, transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        let loaded = store.load_recurring_rules().unwrap();
        assert_eq!(loaded[0].amount.minor_units(), 80_000); // positive, preserved as stored, not forced to -80000
    }

    #[test]
    fn a_recurring_rule_naming_an_unmigrated_category_account_is_reported_not_fatal() {
        let accounts = r#"[{"id":"checking","code":"1010","name":"Checking","type":"asset","normalBalance":"debit","balance":0}]"#;
        let recurring = r#"[{"id":"r1","description":"Mystery bill","amount":50.00,"category":"Nonexistent Category","frequency":"monthly","dayOfMonth":1,"lastAdded":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: accounts, entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: recurring, transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.recurring_migrated, 0);
        assert_eq!(report.recurring_failed.len(), 1);
        assert!(report.recurring_failed[0].1.contains("no migrated account"));
    }

    #[test]
    fn plain_transaction_migrates_against_the_default_account_and_resolves_category_by_name() {
        // The legacy `transactions` array has no source-account field at
        // all, only free-text `category`, so `default_account_id`
        // supplies the source account, the same as it does for recurring
        // rules.
        let transactions = r#"[{"id":"tx-1","description":"Grocery run","amount":-52.30,"date":"2026-08-24","category":"Groceries"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.transactions_migrated, 1);
        assert!(report.is_clean());

        let reloaded = store.load_ledger().unwrap();
        let usd = Currency::new("USD").unwrap();
        assert_eq!(reloaded.balance(&AccountId("checking".into()), usd).minor_units(), -5230);
        assert_eq!(reloaded.balance(&AccountId("groceries".into()), usd).minor_units(), 5230);
    }

    #[test]
    fn plain_transaction_amount_sign_is_preserved_for_income_too() {
        // Confirmed from `addTransaction` (App.tsx line 1760): the old
        // app never forces a sign on plain transactions, unlike the
        // recurring auto-fire path.
        let transactions = r#"[{"id":"tx-2","description":"Freelance payment","amount":800.00,"date":"2026-08-24","category":"Salary"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        let reloaded = store.load_ledger().unwrap();
        let usd = Currency::new("USD").unwrap();
        assert_eq!(reloaded.balance(&AccountId("checking".into()), usd).minor_units(), 80000);
        assert_eq!(reloaded.balance(&AccountId("salary".into()), usd).minor_units(), 80000);
    }

    #[test]
    fn a_transaction_naming_an_unmigrated_category_is_reported_not_fatal() {
        let transactions = r#"[{"id":"tx-1","description":"Mystery purchase","amount":-40.00,"date":"2026-08-24","category":"Nonexistent Category"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.transactions_migrated, 0);
        assert_eq!(report.transactions_failed.len(), 1);
        assert_eq!(report.transactions_failed[0].0, "tx-1");
        assert!(report.transactions_failed[0].1.contains("no migrated account"));
        assert!(!report.is_clean());
    }

    #[test]
    fn transactions_are_reported_not_fatal_when_no_default_account_is_configured() {
        let transactions = r#"[{"id":"tx-1","description":"Grocery run","amount":-52.30,"date":"2026-08-24","category":"Groceries"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        // No `default_account_id` passed, a legitimate caller state (an
        // export with no plain transactions usually needs none), should
        // surface as a reported per-item failure, not a hard error that
        // aborts everything else in the export.
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.transactions_migrated, 0);
        assert_eq!(report.transactions_failed.len(), 1);
        assert!(report.transactions_failed[0].1.contains("no source account"));
    }

    #[test]
    fn a_transaction_with_an_unparseable_date_is_reported_not_fatal() {
        let transactions = r#"[{"id":"tx-1","description":"Grocery run","amount":-52.30,"date":"not-a-date","category":"Groceries"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.transactions_migrated, 0);
        assert_eq!(report.transactions_failed.len(), 1);
        assert!(report.transactions_failed[0].1.contains("unparseable date"));
    }

    #[test]
    fn zero_amount_plain_transaction_is_reported_not_fatal() {
        // Legacy data (or a direct JSON edit) could still carry a stored
        // zero even though the old app's own form guards against saving
        // one (`if (!newTx.description || !newTx.amount) return;`).
        let transactions = r#"[{"id":"tx-1","description":"Nothing happened","amount":0,"date":"2026-08-24","category":"Groceries"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.transactions_migrated, 0);
        assert_eq!(report.transactions_failed.len(), 1);
    }

    #[test]
    fn plain_transactions_and_journal_entries_coexist_in_the_same_migration_run() {
        // Confirms the two legacy sources really do share one ledger and
        // one seq space rather than colliding, a manual journal entry
        // and a plain transaction, posted in the same run, both land
        // correctly.
        let entries = r#"[
            {"id":"je-1","date":"2026-08-20","description":"Opening balance","reference":null,
             "entries":[{"accountId":"checking","debit":1000.00,"credit":0},
                        {"accountId":"salary","debit":0,"credit":1000.00}]}
        ]"#;
        let transactions = r#"[{"id":"tx-1","description":"Grocery run","amount":-52.30,"date":"2026-08-24","category":"Groceries"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: entries, customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.entries_migrated, 1);
        assert_eq!(report.transactions_migrated, 1);
        assert!(report.is_clean());

        let reloaded = store.load_ledger().unwrap();
        let usd = Currency::new("USD").unwrap();
        assert_eq!(reloaded.balance(&AccountId("checking".into()), usd).minor_units(), 100000 - 5230);
    }

    #[test]
    fn create_change_log_migrates_with_a_minimal_after_state() {
        let changelog = r#"[{"id":"cl-1","timestamp":"2026-08-24T10:00:00.000Z","entityType":"customer","entityId":"cust-1","entityName":"Acme Corp","action":"create","reason":"New customer added","user":"Current User"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        assert_eq!(report.changelog_migrated, 1);
        assert!(report.is_clean());

        let log = store.load_audit_log().unwrap();
        assert_eq!(log.entries().len(), 1);
        let entry = &log.entries()[0];
        assert_eq!(entry.action, AuditAction::Created);
        assert!(entry.before.is_none());
        let after: serde_json::Value = serde_json::from_str(entry.after.as_ref().unwrap()).unwrap();
        assert_eq!(after["entityName"], "Acme Corp");
        assert_eq!(entry.actor, "Current User");
    }

    #[test]
    fn delete_change_log_migrates_with_a_minimal_before_state() {
        let changelog = r#"[{"id":"cl-1","timestamp":"2026-08-24T10:00:00.000Z","entityType":"asset","entityId":"asset-1","entityName":"Company Van","action":"delete","reason":"sold","user":"Current User"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        assert_eq!(report.changelog_migrated, 1);
        let log = store.load_audit_log().unwrap();
        let entry = &log.entries()[0];
        assert_eq!(entry.action, AuditAction::Deleted);
        assert!(entry.after.is_none());
        let before: serde_json::Value = serde_json::from_str(entry.before.as_ref().unwrap()).unwrap();
        assert_eq!(before["entityName"], "Company Van");
    }

    #[test]
    fn update_change_log_reconstructs_before_and_after_from_field_changes() {
        let changelog = r#"[{"id":"cl-1","timestamp":"2026-08-24T10:00:00.000Z","entityType":"customer","entityId":"cust-1","entityName":"Acme Corporation","action":"update","reason":"renamed","user":"Current User","changes":[{"field":"name","oldValue":"Acme Corp","newValue":"Acme Corporation"},{"field":"email","oldValue":null,"newValue":"billing@acme.example"}]}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        assert_eq!(report.changelog_migrated, 1);
        let log = store.load_audit_log().unwrap();
        let entry = &log.entries()[0];
        assert_eq!(entry.action, AuditAction::Modified);
        let before: serde_json::Value = serde_json::from_str(entry.before.as_ref().unwrap()).unwrap();
        let after: serde_json::Value = serde_json::from_str(entry.after.as_ref().unwrap()).unwrap();
        assert_eq!(before["name"], "Acme Corp");
        assert_eq!(after["name"], "Acme Corporation");
        assert_eq!(before["email"], serde_json::Value::Null);
        assert_eq!(after["email"], "billing@acme.example");
    }

    #[test]
    fn an_update_change_log_with_no_recorded_changes_is_reported_not_fatal() {
        // The real app never produces this (every `'update'` call site
        // passes a `changes` array), but stored or hand-edited data
        // could, and there is no real diff to migrate without it.
        let changelog = r#"[{"id":"cl-1","timestamp":"2026-08-24T10:00:00.000Z","entityType":"customer","entityId":"cust-1","entityName":"Acme Corp","action":"update","reason":"renamed","user":"Current User"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.changelog_migrated, 0);
        assert_eq!(report.changelog_failed.len(), 1);
        assert!(report.changelog_failed[0].1.contains("no recorded field changes"));
        assert!(!report.is_clean());
    }

    #[test]
    fn a_change_log_with_an_unsupported_action_is_reported_not_fatal() {
        // 'attachment_add'/'attachment_remove' are part of the legacy
        // type union but never actually emitted by the real app, and
        // `AuditAction` has no equivalent variant.
        let changelog = r#"[{"id":"cl-1","timestamp":"2026-08-24T10:00:00.000Z","entityType":"customer","entityId":"cust-1","entityName":"Acme Corp","action":"attachment_add","reason":"receipt attached","user":"Current User"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.changelog_migrated, 0);
        assert_eq!(report.changelog_failed.len(), 1);
        assert!(report.changelog_failed[0].1.contains("no niervon_core::AuditAction equivalent"));
    }

    #[test]
    fn a_change_log_with_an_unparseable_timestamp_is_reported_not_fatal() {
        let changelog = r#"[{"id":"cl-1","timestamp":"not-a-timestamp","entityType":"customer","entityId":"cust-1","entityName":"Acme Corp","action":"create","reason":"New customer added","user":"Current User"}]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.changelog_migrated, 0);
        assert_eq!(report.changelog_failed.len(), 1);
        assert!(report.changelog_failed[0].1.contains("unparseable timestamp"));
    }

    #[test]
    fn change_log_migration_needs_no_ledger_and_works_with_an_otherwise_empty_export() {
        // Confirms audit entries really are independent of the ledger, 
        // no accounts, no default_account_id, no default_receivable, 
        // and still migrate cleanly.
        let changelog = r#"[{"id":"cl-1","timestamp":"2026-08-24T10:00:00.000Z","entityType":"vendor","entityId":"vendor-1","entityName":"Office Supplies Co","action":"create","reason":"New vendor added","user":"Current User"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: changelog, locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.changelog_migrated, 1);
        assert!(report.is_clean());

        // `vendor` names an entity this workspace doesn't model yet, 
        // the legacy entity_type string is kept as-is regardless.
        let log = store.load_audit_log().unwrap();
        assert_eq!(log.entries()[0].entity_type, "vendor");
    }

    #[test]
    fn locked_periods_migrate_after_transactions_and_genuinely_block_a_new_posting_afterward() {
        // Proves the ordering claim in `migrate()`'s locked-periods loop:
        // a transaction dated *inside* the month being locked still
        // migrates successfully (it's real history from before the lock
        // existed), but once migration completes, that lock is real, 
        // reloading from the store and attempting a fresh post in that
        // month is genuinely rejected, not just cosmetically remembered.
        let transactions = r#"[{"id":"tx-1","description":"Grocery run","amount":-52.30,"date":"2026-08-24","category":"Groceries"}]"#;
        let locked_periods = r#"["2026-08"]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: transactions, changelog_json: "[]", locked_periods_json: locked_periods, savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let checking_id = AccountId("checking".into());
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, Some(&checking_id), Some(&mut store)).unwrap();

        assert_eq!(report.transactions_migrated, 1);
        assert_eq!(report.locked_periods_migrated, 1);
        assert!(report.is_clean());

        let mut reloaded = store.load_ledger().unwrap();
        let usd = Currency::new("USD").unwrap();
        // The historical August transaction is really there.
        assert_eq!(reloaded.balance(&AccountId("groceries".into()), usd).minor_units(), 5230);
        assert!(reloaded.is_period_locked(chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap()));

        let another = Transaction::new(
            "tx-2", chrono::NaiveDate::from_ymd_opt(2026, 8, 26).unwrap(), "Should be rejected",
            Money::from_decimal_str("-10.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("groceries".into()),
        ).unwrap();
        let result = reloaded.post(another.into_balanced_entry().unwrap());
        assert!(matches!(result, Err(niervon_core::LedgerError::PeriodLocked(_))));
    }

    #[test]
    fn a_malformed_locked_period_string_is_reported_not_fatal() {
        let locked_periods = r#"["not-a-period"]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: locked_periods, savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.locked_periods_migrated, 0);
        assert_eq!(report.locked_periods_failed.len(), 1);
        assert!(!report.is_clean());
    }

    #[test]
    fn an_out_of_range_locked_period_month_is_reported_not_fatal() {
        let locked_periods = r#"["2026-13"]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: locked_periods, savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.locked_periods_migrated, 0);
        assert_eq!(report.locked_periods_failed.len(), 1);
        assert!(report.locked_periods_failed[0].1.contains("not a valid calendar month"));
    }

    #[test]
    fn locked_periods_migrate_correctly_in_a_dry_run_with_no_store() {
        let locked_periods = r#"["2026-08", "2026-09"]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: locked_periods, savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.locked_periods_migrated, 2);
        assert!(report.is_clean());
    }

    #[test]
    fn savings_goal_migrates_with_confirmed_always_zero_current() {
        // Real legacy exports always have current: 0, see
        // LegacySavingsGoal's doc comment, but this converter doesn't
        // special-case that; it just restores whatever's actually there.
        let goals = r#"[{"id":"goal-1","name":"Vacation","target":2000.00,"current":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: goals, bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.savings_goals_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_savings_goals().unwrap();
        assert_eq!(loaded[0].target.minor_units(), 200_000);
        assert!(loaded[0].current.is_zero());
        assert!(!loaded[0].is_reached());
    }

    #[test]
    fn a_savings_goal_with_a_nonzero_current_still_migrates_correctly() {
        // Confirms this converter isn't hard-coding the "always zero"
        // finding, a hand-edited or otherwise nonzero export value
        // still comes through correctly rather than being clamped.
        let goals = r#"[{"id":"goal-1","name":"Emergency Fund","target":10000.00,"current":3500.00}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: goals, bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();

        let loaded = store.load_savings_goals().unwrap();
        assert_eq!(loaded[0].current.minor_units(), 350_000);
        assert_eq!(loaded[0].remaining().unwrap().minor_units(), 650_000);
    }

    #[test]
    fn a_savings_goal_with_a_zero_or_negative_target_is_reported_not_fatal() {
        let goals = r#"[
            {"id":"goal-1","name":"Zero Target","target":0,"current":0},
            {"id":"goal-2","name":"Negative Target","target":-100.00,"current":0}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: goals, bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.savings_goals_migrated, 0);
        assert_eq!(report.savings_goals_failed.len(), 2);
        assert!(!report.is_clean());
    }

    #[test]
    fn a_savings_goal_with_a_blank_name_is_reported_not_fatal() {
        let goals = r#"[{"id":"goal-1","name":"   ","target":500.00,"current":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: goals, bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.savings_goals_migrated, 0);
        assert_eq!(report.savings_goals_failed.len(), 1);
    }

    #[test]
    fn bank_account_migrates_using_its_own_per_record_currency_and_negative_balance() {
        // Confirms currency really is read per-record here, not from the
        // shared migration `currency` parameter, this bank account's
        // currency (EUR) differs from the currency passed to migrate()
        // (USD), and the migrated record should end up in EUR regardless.
        let bank_accounts = r#"[{"id":"bank-1","name":"Business Checking","balance":-125.50,"currency":"EUR","lastSynced":"2026-08-24T10:00:00.000Z"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: bank_accounts, employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.bank_accounts_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_bank_accounts().unwrap();
        assert_eq!(loaded[0].balance.currency().as_str(), "EUR");
        assert_eq!(loaded[0].balance.minor_units(), -12550);
    }

    #[test]
    fn a_bank_account_with_an_unrecognized_currency_is_reported_not_fatal() {
        let bank_accounts = r#"[{"id":"bank-1","name":"Weird Account","balance":100.00,"currency":"NOTREAL","lastSynced":"2026-08-24T10:00:00.000Z"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: bank_accounts, employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.bank_accounts_migrated, 0);
        assert_eq!(report.bank_accounts_failed.len(), 1);
        assert!(report.bank_accounts_failed[0].1.contains("unrecognized currency"));
    }

    #[test]
    fn a_bank_account_with_an_unparseable_last_synced_timestamp_is_reported_not_fatal() {
        let bank_accounts = r#"[{"id":"bank-1","name":"Checking","balance":100.00,"currency":"USD","lastSynced":"not-a-timestamp"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: bank_accounts, employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.bank_accounts_migrated, 0);
        assert_eq!(report.bank_accounts_failed.len(), 1);
        assert!(report.bank_accounts_failed[0].1.contains("unparseable lastSynced"));
    }

    #[test]
    fn a_bank_account_with_a_blank_name_is_reported_not_fatal() {
        let bank_accounts = r#"[{"id":"bank-1","name":"","balance":100.00,"currency":"USD","lastSynced":"2026-08-24T10:00:00.000Z"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: bank_accounts, employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.bank_accounts_migrated, 0);
        assert_eq!(report.bank_accounts_failed.len(), 1);
    }

    #[test]
    fn employee_migrates_with_percentage_converted_to_basis_points_and_blank_position_dropped() {
        let employees = r#"[{"id":"e1","name":"Alex Rivera","position":"","salary":75000.00,"taxRate":22.5}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: employees, invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.employees_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_employees().unwrap();
        assert_eq!(loaded[0].salary.minor_units(), 7_500_000);
        assert_eq!(loaded[0].tax_rate_bps, 2250); // 22.5% -> 2250 bps
        assert_eq!(loaded[0].position, None);
    }

    #[test]
    fn a_non_blank_employee_position_is_preserved() {
        let employees = r#"[{"id":"e1","name":"Alex Rivera","position":"Sales Manager","salary":75000.00,"taxRate":20}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: employees, invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        let loaded = store.load_employees().unwrap();
        assert_eq!(loaded[0].position.as_deref(), Some("Sales Manager"));
    }

    #[test]
    fn an_employee_with_zero_or_negative_salary_is_reported_not_fatal() {
        let employees = r#"[
            {"id":"e1","name":"Zero Salary","position":"","salary":0,"taxRate":20},
            {"id":"e2","name":"Negative Salary","position":"","salary":-500.00,"taxRate":20}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: employees, invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.employees_migrated, 0);
        assert_eq!(report.employees_failed.len(), 2);
        assert!(!report.is_clean());
    }

    #[test]
    fn an_employee_with_a_negative_tax_rate_is_reported_not_fatal() {
        let employees = r#"[{"id":"e1","name":"Alex Rivera","position":"","salary":50000.00,"taxRate":-5}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: employees, invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.employees_migrated, 0);
        assert_eq!(report.employees_failed.len(), 1);
        assert!(report.employees_failed[0].1.contains("out-of-range tax rate"));
    }

    #[test]
    fn an_employee_with_a_blank_name_is_reported_not_fatal() {
        let employees = r#"[{"id":"e1","name":"   ","position":"","salary":50000.00,"taxRate":20}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: employees, invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.employees_migrated, 0);
        assert_eq!(report.employees_failed.len(), 1);
    }

    #[test]
    fn invoice_template_migrates_with_items_summed_into_a_single_amount() {
        let customers = r#"[{"id":"cust-1","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let templates = r#"[{"id":"tmpl-1","customerId":"whatever-junk-id","customerName":"Acme Corp","items":[{"description":"Consulting","quantity":10,"price":150.00},{"description":"Support","quantity":1,"price":200.00}],"frequency":"monthly","nextInvoiceDate":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: templates, products_json: "[]", budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.customers_migrated, 1);
        assert_eq!(report.invoice_templates_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_invoice_templates().unwrap();
        // 10*150.00 + 1*200.00 = 1700.00 -- confirms customerId (junk in
        // the legacy data) was ignored and the real customerName was
        // resolved instead, and confirms the item sum matches what
        // generateRecurringInvoices itself would have computed.
        assert_eq!(loaded[0].customer_id, "cust-1");
        assert_eq!(loaded[0].amount.minor_units(), 170_000);
        assert_eq!(loaded[0].start_date, NaiveDate::from_ymd_opt(2026, 8, 1).unwrap());
    }

    #[test]
    fn an_invoice_template_naming_an_unmigrated_customer_is_reported_not_fatal() {
        let templates = r#"[{"id":"tmpl-1","customerId":"x","customerName":"Nonexistent Customer","items":[{"description":"x","quantity":1,"price":100.00}],"frequency":"monthly","nextInvoiceDate":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: templates, products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.invoice_templates_migrated, 0);
        assert_eq!(report.invoice_templates_failed.len(), 1);
        assert!(report.invoice_templates_failed[0].1.contains("no migrated customer"));
        assert!(!report.is_clean());
    }

    #[test]
    fn invoice_templates_are_reported_not_fatal_when_no_receivable_account_is_configured() {
        let customers = r#"[{"id":"cust-1","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let templates = r#"[{"id":"tmpl-1","customerId":"x","customerName":"Acme Corp","items":[{"description":"x","quantity":1,"price":100.00}],"frequency":"monthly","nextInvoiceDate":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: templates, products_json: "[]", budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.invoice_templates_migrated, 0);
        assert_eq!(report.invoice_templates_failed.len(), 1);
        assert!(report.invoice_templates_failed[0].1.contains("no receivable account configured"));
    }

    #[test]
    fn an_invoice_template_with_an_unrecognized_frequency_is_reported_not_fatal() {
        let customers = r#"[{"id":"cust-1","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let templates = r#"[{"id":"tmpl-1","customerId":"x","customerName":"Acme Corp","items":[{"description":"x","quantity":1,"price":100.00}],"frequency":"daily","nextInvoiceDate":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: templates, products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.invoice_templates_migrated, 0);
        assert_eq!(report.invoice_templates_failed.len(), 1);
        assert!(report.invoice_templates_failed[0].1.contains("unrecognized frequency"));
    }

    #[test]
    fn an_invoice_template_with_an_unparseable_next_invoice_date_is_reported_not_fatal() {
        let customers = r#"[{"id":"cust-1","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let templates = r#"[{"id":"tmpl-1","customerId":"x","customerName":"Acme Corp","items":[{"description":"x","quantity":1,"price":100.00}],"frequency":"monthly","nextInvoiceDate":"not-a-date"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: templates, products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.invoice_templates_migrated, 0);
        assert_eq!(report.invoice_templates_failed.len(), 1);
        assert!(report.invoice_templates_failed[0].1.contains("unparseable nextInvoiceDate"));
    }

    #[test]
    fn an_invoice_template_whose_items_sum_to_zero_is_reported_not_fatal() {
        let customers = r#"[{"id":"cust-1","name":"Acme Corp","email":"","phone":"","address":""}]"#;
        let templates = r#"[{"id":"tmpl-1","customerId":"x","customerName":"Acme Corp","items":[],"frequency":"monthly","nextInvoiceDate":"2026-08-01"}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: customers, loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: templates, products_json: "[]", budgets_json: "[]" };
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        let ar_id = AccountId("ar".into());

        let report = migrate(&export, Currency::new("USD").unwrap(), Some(&ar_id), None, None, Some(&mut store)).unwrap();
        assert_eq!(report.invoice_templates_migrated, 0);
        assert_eq!(report.invoice_templates_failed.len(), 1);
    }

    #[test]
    fn product_migrates_with_quantity_price_cost_and_low_stock_state_preserved() {
        let products = r#"[{"id":"p1","name":"Widget","sku":"SKU-1","quantity":3,"price":19.99,"cost":8.00,"category":"Hardware","minStock":10}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: products, budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.products_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_products().unwrap();
        assert_eq!(loaded[0].sku, "SKU-1");
        assert_eq!(loaded[0].quantity, 3);
        assert_eq!(loaded[0].price.minor_units(), 1999);
        assert_eq!(loaded[0].cost.minor_units(), 800);
        assert_eq!(loaded[0].category.as_deref(), Some("Hardware"));
        assert!(loaded[0].is_low_stock());
    }

    #[test]
    fn a_product_with_blank_category_becomes_none() {
        let products = r#"[{"id":"p1","name":"Widget","sku":"SKU-1","quantity":0,"price":19.99,"cost":8.00,"category":"","minStock":0}]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: products, budgets_json: "[]" };

        let mut store = Store::open(":memory:").unwrap();
        migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        let loaded = store.load_products().unwrap();
        assert_eq!(loaded[0].category, None);
    }

    #[test]
    fn a_product_with_a_blank_name_or_sku_is_reported_not_fatal() {
        let products = r#"[
            {"id":"p1","name":"","sku":"SKU-1","quantity":0,"price":10.00,"cost":5.00,"category":"","minStock":0},
            {"id":"p2","name":"Gadget","sku":"","quantity":0,"price":10.00,"cost":5.00,"category":"","minStock":0}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: products, budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.products_migrated, 0);
        assert_eq!(report.products_failed.len(), 2);
        assert!(!report.is_clean());
    }

    #[test]
    fn a_product_with_negative_price_or_cost_is_reported_not_fatal() {
        let products = r#"[
            {"id":"p1","name":"Widget","sku":"SKU-1","quantity":0,"price":-5.00,"cost":8.00,"category":"","minStock":0},
            {"id":"p2","name":"Gadget","sku":"SKU-2","quantity":0,"price":10.00,"cost":-5.00,"category":"","minStock":0}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: products, budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.products_migrated, 0);
        assert_eq!(report.products_failed.len(), 2);
    }

    #[test]
    fn a_product_with_negative_quantity_or_min_stock_is_reported_not_fatal() {
        let products = r#"[
            {"id":"p1","name":"Widget","sku":"SKU-1","quantity":-3,"price":10.00,"cost":5.00,"category":"","minStock":0},
            {"id":"p2","name":"Gadget","sku":"SKU-2","quantity":0,"price":10.00,"cost":5.00,"category":"","minStock":-1}
        ]"#;
        let export = LegacyExport { accounts_json: "[]", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: products, budgets_json: "[]" };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.products_migrated, 0);
        assert_eq!(report.products_failed.len(), 2);
        assert!(report.products_failed[0].1.contains("out-of-range quantity"));
        assert!(report.products_failed[1].1.contains("out-of-range minStock"));
    }

    #[test]
    fn budget_resolves_category_against_migrated_account_names_and_uses_category_as_id() {
        let budgets = r#"[["Groceries", 400.00]]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: budgets };

        let mut store = Store::open(":memory:").unwrap();
        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, Some(&mut store)).unwrap();
        assert_eq!(report.budgets_migrated, 1);
        assert!(report.is_clean());

        let loaded = store.load_budgets().unwrap();
        assert_eq!(loaded[0].id, "Groceries");
        assert_eq!(loaded[0].category_account_id, AccountId("groceries".into()));
        assert_eq!(loaded[0].amount.minor_units(), 40000);
    }

    #[test]
    fn a_budget_naming_an_unmigrated_category_is_reported_not_fatal() {
        let budgets = r#"[["Nonexistent Category", 400.00]]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: budgets };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.budgets_migrated, 0);
        assert_eq!(report.budgets_failed.len(), 1);
        assert!(report.budgets_failed[0].1.contains("no migrated account"));
        assert!(!report.is_clean());
    }

    #[test]
    fn a_budget_with_a_zero_or_negative_amount_is_reported_not_fatal() {
        let budgets = r#"[["Groceries", 0], ["Groceries", -50.00]]"#;
        let export = LegacyExport { accounts_json: sample_accounts(), entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: budgets };

        let report = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None).unwrap();
        assert_eq!(report.budgets_migrated, 0);
        assert_eq!(report.budgets_failed.len(), 2);
    }

    #[test]
    fn convert_company_migrates_valid_metadata() {
        let legacy: LegacyCompany = serde_json::from_str(
            r#"{"id":"biz-1","name":"My Business","currency":"USD","fiscalYearStart":"2026-04-01"}"#,
        ).unwrap();
        let entity = convert_company(&legacy).unwrap();
        assert_eq!(entity.id, "biz-1");
        assert_eq!(entity.name, "My Business");
        assert_eq!(entity.currency.as_str(), "USD");
        assert_eq!(entity.fiscal_year_start, NaiveDate::from_ymd_opt(2026, 4, 1).unwrap());
    }

    #[test]
    fn convert_company_rejects_unrecognized_currency() {
        let legacy: LegacyCompany = serde_json::from_str(
            r#"{"id":"biz-1","name":"My Business","currency":"NOTREAL","fiscalYearStart":"2026-04-01"}"#,
        ).unwrap();
        let result = convert_company(&legacy);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("unrecognized currency"));
    }

    #[test]
    fn convert_company_rejects_unparseable_fiscal_year_start() {
        let legacy: LegacyCompany = serde_json::from_str(
            r#"{"id":"biz-1","name":"My Business","currency":"USD","fiscalYearStart":"not-a-date"}"#,
        ).unwrap();
        let result = convert_company(&legacy);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("unparseable fiscalYearStart"));
    }

    #[test]
    fn convert_company_rejects_blank_name() {
        let legacy: LegacyCompany = serde_json::from_str(
            r#"{"id":"biz-1","name":"   ","currency":"USD","fiscalYearStart":"2026-04-01"}"#,
        ).unwrap();
        assert!(convert_company(&legacy).is_err());
    }

    #[test]
    fn a_malformed_json_section_names_which_section_failed() {
        let export = LegacyExport { accounts_json: "not json", entries_json: "[]", customers_json: "[]", loans_json: "[]", assets_json: "[]", invoices_json: "[]", vendors_json: "[]", bills_json: "[]", recurring_json: "[]", transactions_json: "[]", changelog_json: "[]", locked_periods_json: "[]", savings_goals_json: "[]", bank_accounts_json: "[]", employees_json: "[]", invoice_templates_json: "[]", products_json: "[]", budgets_json: "[]" };
        let result = migrate(&export, Currency::new("USD").unwrap(), None, None, None, None);
        match result {
            Err(MigrateError::BadJson { section, .. }) => assert_eq!(section, "accounts"),
            other => panic!("expected BadJson error naming the accounts section, got {other:?}"),
        }
    }
}
