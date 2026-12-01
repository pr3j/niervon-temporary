//! These structs intentionally mirror the *old* Finwise shapes exactly
//! (field names, optionality, the fact that amounts are floats) rather than
//! niervon-core's types. Keeping legacy and current types separate means a
//! future change to the old format's quirks never has to touch core, and a
//! future change to core never has to know the old format existed.
//!
//! Source of truth for these shapes: `App.tsx` lines 134 to 178 in the
//! original repository (the `Account`, `JournalEntry`, `JournalLine`
//! interfaces), as recorded in the Phase 1 discovery report.

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct LegacyAccount {
    pub id: String,
    pub code: String,
    pub name: String,
    #[serde(rename = "type")]
    pub account_type: String,
    /// Deliberately not migrated. The old app let this disagree with
    /// `type` (see Phase 1 §4 discussion), niervon-core derives normal
    /// balance from account type instead, so there is nothing to carry
    /// forward here except the possibility of a bug.
    #[serde(rename = "normalBalance")]
    #[allow(dead_code)]
    pub normal_balance: Option<String>,
    /// Deliberately not migrated. The old app's cached balance is a
    /// float, and (per §4) was updated by a separate, non-atomic write
    /// from the journal-entry post. It is not trusted here; the correct
    /// balance is *recomputed* by replaying validated journal entries
    /// through `Ledger::post`.
    #[serde(default)]
    #[allow(dead_code)]
    pub balance: Option<f64>,
    #[serde(rename = "parentId")]
    pub parent_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LegacyJournalLine {
    #[serde(rename = "accountId")]
    pub account_id: String,
    pub debit: f64,
    pub credit: f64,
}

#[derive(Debug, Deserialize)]
pub struct LegacyJournalEntry {
    pub id: String,
    pub date: String,
    pub description: String,
    pub reference: Option<String>,
    pub entries: Vec<LegacyJournalLine>,
}

/// Source: `App.tsx` line 57 (`interface Customer`).
#[derive(Debug, Deserialize)]
pub struct LegacyCustomer {
    pub id: String,
    pub name: String,
    /// Non-optional plain strings in the legacy shape, unlike
    /// `niervon_core::Customer::email`/`phone` which are `Option<String>`,
    /// the old app just stored empty strings for "no value." Converted
    /// to `None` on the way in for a blank string rather than migrated as
    /// literal empty text (see `convert_customer`).
    pub email: String,
    pub phone: String,
    pub address: String,
}

/// Source: `App.tsx` line 180 (`interface Vendor`). Same shape as
/// `LegacyCustomer` for the fields `niervon_core::Vendor` actually
/// models, non-optional plain strings, converted to `None` for a blank
/// string the same way `convert_customer` does. Three legacy-only
/// fields are deliberately not carried over: `taxId?`, `website?`,
/// `notes?`. This isn't an oversight: `niervon_core::Vendor` was
/// explicitly designed to mirror `Customer` field-for-field (see
/// `Vendor`'s own doc comment), and `Customer` doesn't model any
/// equivalent extra fields either; keeping both record types at the
/// same scope is the point, not a gap specific to vendors. `createdAt`
/// is dropped too, for the same reason invoice-side line items are: see
/// `LegacyBill`'s doc comment for the fuller version of that argument.
#[derive(Debug, Deserialize)]
pub struct LegacyVendor {
    pub id: String,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
}

/// Source: `App.tsx` line 98 (`interface Loan`). Field names are
/// unusually short in the legacy shape (`amount`, `rate`, `term`), kept
/// exactly as they were rather than pre-emptively renamed to match
/// `niervon_core::Loan`'s more explicit field names, since this struct's
/// whole purpose is mirroring the old shape precisely.
#[derive(Debug, Deserialize)]
pub struct LegacyLoan {
    pub id: String,
    pub amount: f64,
    /// Confirmed from the original source, not assumed: `App.tsx` line
    /// 2264 computes `newLoan.rate / 100 / 12` to get a monthly decimal
    /// rate, so `rate` is whole percentage points (e.g. `6.5` for
    /// 6.5% APR), not a decimal fraction and not already in basis points.
    pub rate: f64,
    pub term: u32,
    /// Deliberately not migrated, for the same reason `LegacyAccount`'s
    /// `balance` isn't: a cached, non-atomically-derived value. The
    /// correct schedule is *recomputed* by `Loan::amortization_schedule`
    /// from the migrated `amount`/`rate`/`term`, not carried forward.
    #[serde(rename = "monthlyPayment", default)]
    #[allow(dead_code)]
    pub monthly_payment: Option<f64>,
}

/// Source: `App.tsx` line 73 (`interface Asset`).
#[derive(Debug, Deserialize)]
pub struct LegacyAsset {
    pub id: String,
    pub name: String,
    #[serde(rename = "purchasePrice")]
    pub purchase_price: f64,
    #[serde(rename = "usefulLife")]
    pub useful_life: u32,
    #[serde(rename = "salvageValue")]
    pub salvage_value: f64,
    /// Confirmed values from the original source (`App.tsx` lines 897,
    /// 2121-2122): `"straight-line"` or `"declining-balance"`.
    /// `niervon_core::Asset` only implements straight-line, a
    /// declining-balance asset is a real, reported per-item migration
    /// failure (see `convert_asset`), not silently reinterpreted as
    /// straight-line, which would misrepresent its actual depreciation
    /// schedule.
    pub method: String,
}

/// Source: `App.tsx` line 108 (`interface Invoice`). Two real gaps
/// relative to `niervon_core::Invoice`, both handled explicitly rather
/// than glossed over in `convert_invoice`:
/// - No relational customer id at all, just a free-text `customerName`.
///   The old app apparently never linked an invoice to a `Customer`
///   record by id.
/// - No accounts-receivable account id, the old app tracked invoices as
///   a flat `total` with no double-entry representation.
#[derive(Debug, Deserialize)]
pub struct LegacyInvoice {
    pub id: String,
    #[serde(rename = "customerName")]
    pub customer_name: String,
    #[serde(rename = "dueDate")]
    pub due_date: String,
    pub total: f64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// Source: `App.tsx` line 192 (`interface Bill`) and `addBill`/`payBill`
/// (lines 1233, 1290). Two real gaps relative to `niervon_core::Bill`,
/// both handled explicitly rather than glossed over:
/// - `items: BillItem[]` (line-item detail, each with its own optional
///   `accountId`) is not modeled, the same scope decision
///   `LegacyInvoice` already makes for its own `items: any[]`.
///   `niervon_core::Bill` mirrors `niervon_core::Invoice`'s flat-`amount`
///   design deliberately; migrating one side's line items but not the
///   other's would be an inconsistency this crate doesn't introduce.
/// - `status` (`'draft' | 'pending' | 'partial' | 'paid' | 'overdue'`)
///   is not modeled either. Confirmed from `payBill` (line 1294):
///   status is entirely *derived* from `paidAmount` vs `amount` for the
///   'partial'/'paid' half, and the one real check anywhere in the
///   source that reads it (line 3801, `bills.filter(b => b.status !==
///   'paid')`) only distinguishes "unpaid" from "paid", exactly what
///   `Bill::is_fully_paid` already computes live. 'draft'/'pending'/
///   'overdue' have no confirmed effect on any calculation anywhere in
///   the source.
/// - `billNumber` and `notes` are dropped for the same reason
///   `Customer`/`Vendor` don't model anything beyond core identity, a
///   pure display label, not something any calculation reads.
///
/// One genuinely important thing confirmed while reading `payBill`
/// (lines 1290-1315): the real app's bill-payment flow never actually
/// posts the journal entry it constructs, the code builds a
/// `journalEntry` object and the comment right below it literally reads
/// `// Would call addJournalEntry logic here`, and nothing calls it. So
/// a legacy bill's `paidAmount` was never backed by a real ledger fact
/// in the old app; there is no historical journal entry to replay here,
/// only the flat `paidAmount` total itself, which is exactly what
/// `convert_bill` restores onto the migrated `Bill`'s own
/// `amount_paid`, the same way `Store::load_bills` restores it on read.
/// There's nothing more to migrate than that single number.
#[derive(Debug, Deserialize)]
pub struct LegacyBill {
    pub id: String,
    #[serde(rename = "vendorId")]
    pub vendor_id: String,
    pub date: String,
    #[serde(rename = "dueDate")]
    pub due_date: String,
    pub amount: f64,
    #[serde(rename = "paidAmount")]
    pub paid_amount: f64,
}

/// Source: `App.tsx` line 889 (`useState<any[]>`, no formal TypeScript
/// interface exists for this one, unlike `Loan`/`Asset`/`Customer`; the
/// real shape is reconstructed from the object literal `addRecurringTransaction`
/// actually builds, line 1838).
///
/// Two things confirmed from the source, not assumed:
/// - `frequency` is exactly `"monthly"`, `"weekly"`, or `"yearly"` (the
///   dropdown's only options), matches `niervon_core::Frequency` exactly.
/// - `checkRecurringTransactions` (the function that actually fires these)
///   only ever evaluates `frequency === "monthly"`, a legacy weekly or
///   yearly rule was configured but had zero real-world effect. This
///   independently confirms, from a different angle, the exact gap Phase 1
///   discovery already found in the old recurring-transaction logic.
///
/// One genuine inconsistency in the legacy app itself, not resolved by
/// picking a side: `checkRecurringTransactions` always forces the fired
/// transaction's amount negative (`-Math.abs(recurring.amount)`) regardless
/// of what sign was stored, while a separate cash-flow forecast function
/// (line ~2477) treats a positive stored `amount` as inflow. The amount
/// input itself has no `min="0"`, so a negative stored value was always
/// possible. `convert_recurring_rule` preserves whatever sign is actually
/// stored rather than forcing it, `niervon_core::RecurringRule` supports
/// genuine recurring income natively, unlike the narrower auto-fire path.
#[derive(Debug, Deserialize)]
pub struct LegacyRecurringTransaction {
    pub id: String,
    pub description: String,
    pub amount: f64,
    /// Free-text, like `Transaction.category`, not a relational account
    /// id. Resolved against migrated account *names* in `convert_recurring_rule`,
    /// the same pattern `convert_invoice` uses for `customerName`.
    pub category: String,
    pub frequency: String,
    /// Only meaningful when `frequency == "monthly"`, the shared form
    /// always shows this field regardless of frequency, but nothing in
    /// the old app's logic ever reads it for weekly/yearly rules, since
    /// those never fired at all (see above).
    #[serde(rename = "dayOfMonth")]
    pub day_of_month: u32,
    /// Named `lastAdded`, but confirmed from the source that
    /// `checkRecurringTransactions` never writes back to this field when
    /// a rule fires, it's set once, at creation
    /// (`new Date().toISOString().split("T")[0]`), and never updated
    /// again. Effectively the rule's creation date despite the name;
    /// used as the basis for the migrated rule's `start_date`.
    #[serde(rename = "lastAdded")]
    pub last_added: String,
}

/// Source: `App.tsx` line 28 (`interface Transaction`). This is the old
/// app's *plain* transaction record, a simple "money moved" entry a
/// person types in directly, kept as an entirely separate legacy shape
/// from `LegacyJournalEntry` because the two lived as two independent
/// `localStorage` arrays (`transactions` and `journalEntries`) with no
/// relationship to each other in the old app: nothing links one to the
/// other, and nothing in the old app ever wrote to both for the same
/// real-world event.
///
/// Confirmed from `addTransaction` (line 1760): `amount`'s sign is
/// whatever the user typed, never forced, unlike the recurring-fire
/// path, and `category` is free text, resolved the same way
/// `LegacyRecurringTransaction.category` is: against migrated account
/// *names*. There is no relational source-account id in this shape at
/// all, only `category`, so the actual source account has to come from
/// the caller, via the same `default_account_id` parameter
/// `convert_recurring_rule` already takes.
///
/// Two things this migration deliberately does not attempt, both stated
/// here rather than silently handled:
/// - `attachments` (receipt images as base64 `dataUrl` strings, per
///   `interface Attachment`) are not modeled at all, the same "receipt
///   image attachments, explicitly deferred" gap already flagged in
///   Phase 1 discovery, not a new one.
/// - Deduplication against `LegacyJournalEntry`. Because the two arrays
///   were genuinely independent in the old app, it's possible (if
///   unlikely, given the old UI never wrote to both) that the same
///   real-world event was recorded twice: once as a plain transaction,
///   once as a manual journal entry. This migration has no way to detect
///   that and does not try, both would migrate and both would post,
///   which would double the affected ledger balances. A known limitation,
///   not a guess at a fix.
#[derive(Debug, Deserialize)]
pub struct LegacyTransaction {
    pub id: String,
    pub description: String,
    pub amount: f64,
    pub date: String,
    pub category: String,
}

/// Source: `App.tsx` line 156 (`interface ChangeLog`) and `addChangeLog`
/// (line 1072), the old app's audit trail, and the closest legacy
/// analog to `niervon_core::AuditEntry`. The shapes only partially line
/// up, and the differences are handled explicitly rather than smoothed
/// over:
///
/// - `action`: `'create'`/`'update'`/`'delete'` map cleanly to
///   `Created`/`Modified`/`Deleted`. `'attachment_add'`/`'attachment_remove'`
///   are part of the type union but, confirmed by checking every
///   `addChangeLog` call site in the real source, never actually
///   emitted by the app. `AuditAction` has no matching variant for them
///   anyway, so a change log carrying one (hand-edited data, or a future
///   version of the old app) is a real, reported-not-fatal migration
///   failure rather than a guessed mapping.
/// - `before`/`after`: the legacy shape does not store full entity
///   snapshots. A `'create'`/`'delete'` entry only ever carries
///   `entityName` (confirmed: `addChangeLog` is called with no `changes`
///   argument for either), so the migrated after-state (`create`) or
///   before-state (`delete`) is a minimal `{"entityName": ...}` object,
///   not a fabricated full record. An `'update'` entry's `changes` array
///   of `{field, oldValue, newValue}` triples genuinely *is* real
///   before/after data, just partial (only the fields that changed), so
///   it's reconstructed into two JSON objects keyed by field name rather
///   than discarded. An `'update'` entry with no `changes` array at all
///   (which the real app never produces, but stored or hand-edited data
///   could) has no real content to build a before/after pair from, and
///   is reported as a failure rather than migrated with a fabricated
///   diff.
/// - `entityType`: `'customer' | 'employee' | 'asset' | 'product' |
///   'bank' | 'transaction' | 'vendor' | 'bill'`, only three of these
///   (`customer`, `asset`, `transaction`) currently correspond to an
///   actual `niervon_core` domain type; the other five name entities
///   this workspace does not model yet at all (Phase 1's own "not
///   started" list). The legacy string is kept exactly as-is rather than
///   remapped to `niervon_core` type names for the three that do match, 
///   partial remapping would treat the other five inconsistently for no
///   real benefit, and this audit trail's value is historical record of
///   what happened, independent of whether the referenced entity is
///   otherwise modeled in this workspace yet.
/// - `user` is always the literal string `"Current User"` in the real
///   source (`addChangeLog`, line 1089), not a real per-user identity
///   system. Migrated as-is; there is nothing more specific to recover.
#[derive(Debug, Deserialize)]
pub struct LegacyChangeLog {
    pub id: String,
    pub timestamp: String,
    #[serde(rename = "entityType")]
    pub entity_type: String,
    #[serde(rename = "entityId")]
    pub entity_id: String,
    #[serde(rename = "entityName")]
    pub entity_name: String,
    pub action: String,
    pub reason: String,
    #[serde(default)]
    pub changes: Option<Vec<LegacyChangeLine>>,
    pub user: String,
}

/// One entry of a `LegacyChangeLog`'s `changes` array. `old_value`/
/// `new_value` are kept as `serde_json::Value` rather than a typed
/// field, the real source types them `any` (`App.tsx` line 1078)
/// because a single change log entry mixes string, number, and boolean
/// field changes depending on which form field was edited, and nothing
/// downstream needs them as anything more specific than "whatever JSON
/// value was there."
#[derive(Debug, Deserialize)]
pub struct LegacyChangeLine {
    pub field: String,
    #[serde(rename = "oldValue")]
    pub old_value: serde_json::Value,
    #[serde(rename = "newValue")]
    pub new_value: serde_json::Value,
}

/// Source: `App.tsx` line 888 (inline `useState` type, no named
/// `interface`) and `addSavingsGoal` (line 1894). The legacy shape is
/// genuinely just these four fields, see `SavingsGoal`'s own doc
/// comment for the more important finding: `current` is never updated
/// by anything in the real app, so every real legacy export will have
/// `current: 0` for every goal. Migrated as-is regardless; this
/// converter doesn't paper over that by inventing a nonzero value.
#[derive(Debug, Deserialize)]
pub struct LegacySavingsGoal {
    pub id: String,
    pub name: String,
    pub target: f64,
    pub current: f64,
}

/// Source: `App.tsx` line 83 (`interface BankAccount`). Unlike most
/// other legacy shapes this crate migrates, `currency` is a per-record
/// field here, not implied by the shared migration `currency` parameter,
/// each bank account genuinely carries its own currency code in the
/// real source. `lastSynced` is a full ISO timestamp (`new
/// Date().toISOString()`), confirmed from `addBankAccount`
/// (line ~2201), despite the name, see `niervon_core::BankAccount`'s
/// doc comment for why it's really just "last hand-edited," not a real
/// sync timestamp; nothing in the real app ever syncs anything.
#[derive(Debug, Deserialize)]
pub struct LegacyBankAccount {
    pub id: String,
    pub name: String,
    pub balance: f64,
    pub currency: String,
    #[serde(rename = "lastSynced")]
    pub last_synced: String,
}

/// Source: `App.tsx` line 65 (`interface Employee`) and `addEmployee`
/// (line 2074). `position` is a plain string in the legacy shape, not
/// optional, confirmed non-optional in the interface, but the real
/// form gate (`if (!newEmployee.name || !newEmployee.salary) return;`)
/// never requires it, so blank-to-`None` on the way in follows the same
/// idiom `convert_customer`/`convert_vendor` already use for their own
/// optional-in-practice string fields. `taxRate` is a whole percentage
/// number (confirmed from the `taxRate: 20` default and the `taxRates`
/// map using values like 19, 20, 9), see `Employee::tax_rate_bps`'s
/// doc comment for the basis-points conversion, same as `LegacyLoan`.
#[derive(Debug, Deserialize)]
pub struct LegacyEmployee {
    pub id: String,
    pub name: String,
    pub position: String,
    pub salary: f64,
    #[serde(rename = "taxRate")]
    pub tax_rate: f64,
}

/// Source: `App.tsx` line 119 (`interface InvoiceTemplate`) and
/// `addInvoiceTemplate`/`generateRecurringInvoices` (lines 803, 824).
///
/// Two real gaps handled explicitly:
/// - `customerId` is never actually set by anything in the real UI, 
///   confirmed the only place it's assigned is `addInvoiceTemplate`'s
///   `customerId: newTemplate.customerId || Date.now().toString()`, and
///   nothing anywhere ever sets `newTemplate.customerId` before that
///   runs. Every real template's `customerId` is a meaningless
///   generated string, never a genuine customer reference, the same
///   situation `LegacyInvoice` already has, so this converter resolves
///   the customer by `customerName` against migrated customers the same
///   way `convert_invoice` does, and doesn't deserialize `customerId`
///   at all.
/// - `items` (line-item detail) isn't modeled on `niervon_core::InvoiceTemplate`,
///   the same scope decision `Invoice`/`Bill` already make. Unlike
///   those two, though, there's no separately-stored flat total on the
///   legacy shape to take instead: `generateRecurringInvoices` computes
///   one fresh each time it fires
///   (`items.reduce((sum, item) => sum + item.quantity * item.price, 0)`),
///   so `convert_invoice_template` performs that same computation
///   during migration rather than dropping the amount entirely.
///
/// `dayOfMonth`/`dayOfWeek`/`nextInvoiceDate`/`lastGenerated`/`isActive`
/// aren't deserialized either, see `niervon_core::InvoiceTemplate`'s
/// doc comment for why none of them need to be. `nextInvoiceDate`
/// becomes this converter's `start_date`.
#[derive(Debug, Deserialize)]
pub struct LegacyInvoiceTemplate {
    pub id: String,
    #[serde(rename = "customerName")]
    pub customer_name: String,
    pub items: Vec<LegacyInvoiceTemplateItem>,
    pub frequency: String,
    #[serde(rename = "nextInvoiceDate")]
    pub next_invoice_date: String,
}

#[derive(Debug, Deserialize)]
pub struct LegacyInvoiceTemplateItem {
    pub quantity: f64,
    pub price: f64,
}

/// Source: `App.tsx` line 46 (`interface Product`) and
/// `addProduct`/`updateStock` (lines ~1906, ~1950). See
/// `niervon_core::Product`'s doc comment for the important part: the
/// legacy app's inventory *valuation* methods (FIFO/LIFO/Average) are
/// confirmed buggy, two of the three don't compute what their names
/// claim, and are deliberately not migrated forward as behavior. This
/// converter only restores the underlying data (`quantity`, `price`,
/// `cost`, etc.); it doesn't try to reproduce the broken calculations
/// that used to run on top of it.
#[derive(Debug, Deserialize)]
pub struct LegacyProduct {
    pub id: String,
    pub name: String,
    pub sku: String,
    pub quantity: f64,
    pub price: f64,
    pub cost: f64,
    pub category: String,
    #[serde(rename = "minStock")]
    pub min_stock: f64,
}

/// Source: `App.tsx` line 91 (`interface Company`) and `addCompany`
/// (line 2235). Confirmed real but genuinely limited legacy behavior, 
/// see `niervon_core::Entity`'s own doc comment for the full finding:
/// `switchCompany` only ever scoped `transactions` and `budgets` by
/// company id; every other data type (accounts, customers, invoices,
/// vendors, bills, employees, assets, loans, recurring rules, journal
/// entries) was a single list shared across every company. This
/// converter migrates the company *metadata* itself, enough to
/// populate a `niervon-storage` `EntityRegistry`, but does not, and
/// cannot, retroactively split a single legacy export's shared data
/// across the companies that export's own app never actually kept
/// separate. A user who genuinely used multiple companies in the old
/// app would need to migrate each company from data recovered
/// separately for it (only ever possible for the two fields that were
/// actually company-scoped: transactions and budgets), not from one
/// combined export.
#[derive(Debug, Deserialize)]
pub struct LegacyCompany {
    pub id: String,
    pub name: String,
    pub currency: String,
    #[serde(rename = "fiscalYearStart")]
    pub fiscal_year_start: String,
}
