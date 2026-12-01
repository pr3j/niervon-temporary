//! niervon-api â€” the bridge crate between the Flutter app and the
//! tested `niervon-core` / `niervon-storage` engine.
//!
//! Design rules, deliberately followed everywhere:
//! - Flat signatures only. Every exposed type has plain mirrorable fields
//!   and every function takes `String`/`i64`/`f64`/`Vec`/`Option` inputs â€”
//!   nothing from `niervon_core` (Money, NaiveDate, AccountId...) crosses
//!   the boundary raw. Money is always a signed `i64` of *minor units*
//!   (negative = outflow, the same convention `Transaction` documents);
//!   dates are always "YYYY-MM-DD" strings.
//! - Every read runs against a *fresh reload* of the entity's store
//!   (`load_ledger` replays all posted entries in `seq` order), so a Dart
//!   caller can never see a number the Rust core has not actually
//!   computed from persisted state. The session holds no cached ledger â€”
//!   reload-per-read is exactly the discipline that makes the Flutter
//!   service's reload-after-every-mutation flow safe.
//! - Every mutating method is role-gated (`require_permission_static`),
//!   matching `niervon_core::Role`'s capability matrix. The mobile app
//!   opens its session as `'owner'`, so in practice everything is
//!   allowed â€” the gate exists so a future multi-user flow is one
//!   parameter change away, not a rewrite.
//!
//! Identifiers are camelCase on purpose: this crate exists to satisfy one
//! exact Dart-side contract (`lib/services/niervon_service.dart`), and
//! camelCase names survive any bridge-side identifier mapping unchanged.
#![allow(non_snake_case, non_camel_case_types)]

pub mod scenario_store;

use chrono::{Datelike, NaiveDate, Utc};
use niervon_core::{
    build_financial_inbox, detect_amount_anomalies, evaluate_rules, run_payroll, settle, Account,
    AccountId, AccountType, Anomaly, Asset, BalancedEntry, BankAccount, Bill, Budget, Currency,
    Customer, Document, DocumentType, Employee, Entity, EntrySide, FinancialPosition,
    Frequency, IncomeStatement, InboxPriority, Invoice, InvoiceTemplate, JournalLine, Ledger,
    Loan, Money, NormalBalance, Permission, RecurringRule, Role, Rule, RuleCondition,
    SavingsGoal, SharedExpense, Transaction, Vendor,
};
use niervon_storage::{open_entity_store, EntityRegistry, Store};
use rusqlite::{params, Connection};

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// The only error type this crate ever surfaces to Dart. FRB renders it
/// as a Dart exception carrying the `Display` text; the Flutter service's
/// `catch (error)` blocks show that text to the user.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Internal(String),
}

impl From<niervon_core::LedgerError> for ApiError {
    fn from(value: niervon_core::LedgerError) -> Self {
        ApiError::Internal(value.to_string())
    }
}

impl From<niervon_storage::StorageError> for ApiError {
    fn from(value: niervon_storage::StorageError) -> Self {
        ApiError::Internal(value.to_string())
    }
}

impl From<niervon_core::CurrencyError> for ApiError {
    fn from(value: niervon_core::CurrencyError) -> Self {
        ApiError::InvalidInput(value.to_string())
    }
}

impl From<niervon_core::ParseAccountTypeError> for ApiError {
    fn from(value: niervon_core::ParseAccountTypeError) -> Self {
        ApiError::InvalidInput(value.to_string())
    }
}

impl From<niervon_core::ParseFrequencyError> for ApiError {
    fn from(value: niervon_core::ParseFrequencyError) -> Self {
        ApiError::InvalidInput(value.to_string())
    }
}

impl From<niervon_core::ParseInboxPriorityError> for ApiError {
    fn from(value: niervon_core::ParseInboxPriorityError) -> Self {
        ApiError::InvalidInput(value.to_string())
    }
}

impl From<niervon_core::ParseDocumentTypeError> for ApiError {
    fn from(value: niervon_core::ParseDocumentTypeError) -> Self {
        ApiError::InvalidInput(value.to_string())
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(value: rusqlite::Error) -> Self {
        ApiError::Internal(value.to_string())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(value: serde_json::Error) -> Self {
        ApiError::Internal(value.to_string())
    }
}

impl From<std::io::Error> for ApiError {
    fn from(value: std::io::Error) -> Self {
        ApiError::Internal(value.to_string())
    }
}

fn parseDate(raw: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|_| ApiError::InvalidInput(format!("not a valid YYYY-MM-DD date: {raw:?}")))
}

fn parseRole(raw: &str) -> Result<Role, ApiError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "owner" => Ok(Role::Owner),
        "administrator" | "admin" => Ok(Role::Administrator),
        "accountant" => Ok(Role::Accountant),
        "member" => Ok(Role::Member),
        "viewer" => Ok(Role::Viewer),
        _ => Err(ApiError::InvalidInput(format!("unknown role: {raw:?}"))),
    }
}

// ---------------------------------------------------------------------------
// Summary types (the exact shapes the Flutter service + screens consume)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct EntitySummary {
    pub id: String,
    pub name: String,
    pub currency: String,
    pub fiscalYearStart: String,
    pub dbFilename: String,
    pub currencyDecimals: i32,
}

#[derive(Debug, Clone)]
pub struct AccountSummary {
    pub id: String,
    pub code: String,
    pub name: String,
    pub accountType: String,
    pub balanceMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct FinancialPositionSummary {
    pub currency: String,
    pub totalAssetsMinorUnits: i64,
    pub totalLiabilitiesMinorUnits: i64,
    pub totalEquityMinorUnits: i64,
    pub unclosedNetIncomeMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct IncomeStatementSummary {
    pub currency: String,
    pub totalRevenueMinorUnits: i64,
    pub totalExpensesMinorUnits: i64,
    pub netIncomeMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct BudgetSummary {
    pub id: String,
    pub spentMinorUnits: i64,
    pub amountMinorUnits: i64,
    pub percentUsed: f64,
}

#[derive(Debug, Clone)]
pub struct InboxItemSummary {
    pub priority: String,
    pub summary: String,
}

#[derive(Debug, Clone)]
pub struct CustomerSummary {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VendorSummary {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InvoiceSummary {
    pub id: String,
    pub customerId: String,
    pub amountMinorUnits: i64,
    pub amountPaidMinorUnits: i64,
    pub balanceDueMinorUnits: i64,
    pub isFullyPaid: bool,
    pub issueDate: String,
    pub dueDate: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BillSummary {
    pub id: String,
    pub vendorId: String,
    pub amountMinorUnits: i64,
    pub amountPaidMinorUnits: i64,
    pub balanceDueMinorUnits: i64,
    pub isFullyPaid: bool,
    pub issueDate: String,
    pub dueDate: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RuleSummary {
    pub id: String,
    pub name: String,
    pub conditionSummary: String,
    pub message: String,
    pub priority: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct LoanSummary {
    pub id: String,
    pub principalMinorUnits: i64,
    pub annualInterestRateBps: i64,
    pub termMonths: i64,
}

#[derive(Debug, Clone)]
pub struct AmortizationPaymentSummary {
    pub period: i32,
    pub paymentMinorUnits: i64,
    pub principalPortionMinorUnits: i64,
    pub interestPortionMinorUnits: i64,
    pub remainingBalanceMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct AssetSummary {
    pub id: String,
    pub name: String,
    pub purchaseCostMinorUnits: i64,
    pub salvageValueMinorUnits: i64,
    pub usefulLifeMonths: i64,
}

#[derive(Debug, Clone)]
pub struct DepreciationEntrySummary {
    pub period: i32,
    pub depreciationExpenseMinorUnits: i64,
    pub accumulatedDepreciationMinorUnits: i64,
    pub bookValueMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct EmployeeSummary {
    pub id: String,
    pub name: String,
    pub position: Option<String>,
    pub salaryMinorUnits: i64,
    pub taxRateBps: i64,
}

#[derive(Debug, Clone)]
pub struct PayrollResultSummary {
    pub grossPayMinorUnits: i64,
    pub taxWithheldMinorUnits: i64,
    pub netPayMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct SavingsGoalSummary {
    pub id: String,
    pub name: String,
    pub currentMinorUnits: i64,
    pub targetMinorUnits: i64,
    pub isReached: bool,
}

#[derive(Debug, Clone)]
pub struct BankAccountSummary {
    pub id: String,
    pub name: String,
    pub balanceMinorUnits: i64,
    pub lastUpdated: String,
}

#[derive(Debug, Clone)]
pub struct RecurringRuleSummary {
    pub id: String,
    pub description: String,
    pub amountMinorUnits: i64,
    pub frequency: String,
    pub startDate: String,
    pub endDate: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InvoiceTemplateSummary {
    pub id: String,
    pub customerId: String,
    pub amountMinorUnits: i64,
    pub frequency: String,
    pub startDate: String,
    pub endDate: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DocumentSummary {
    pub id: String,
    pub title: String,
    pub documentType: String,
    pub filePath: String,
    pub linkedEntityType: Option<String>,
    pub linkedEntityId: Option<String>,
    pub uploadedAt: String,
}

#[derive(Debug, Clone)]
pub struct SharedExpenseShareSummary {
    pub member: String,
    pub amountMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct SharedExpenseSummary {
    pub id: String,
    pub description: String,
    pub amountMinorUnits: i64,
    pub paidBy: String,
    pub shares: Vec<SharedExpenseShareSummary>,
}

#[derive(Debug, Clone)]
pub struct SettlementNetBalanceSummary {
    pub member: String,
    pub amountMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct SettlementTransferSummary {
    pub from: String,
    pub to: String,
    pub amountMinorUnits: i64,
}

#[derive(Debug, Clone)]
pub struct SettlementSummary {
    pub netBalances: Vec<SettlementNetBalanceSummary>,
    pub transfers: Vec<SettlementTransferSummary>,
}

#[derive(Debug, Clone)]
pub struct ScenarioSummary {
    pub id: String,
    pub name: String,
    pub transactionCount: i64,
}

#[derive(Debug, Clone)]
pub struct ClosePeriodSummary {
    pub netIncomeMinorUnits: i64,
    pub currency: String,
}

// ---------------------------------------------------------------------------
// Entity registry functions (before a session is open)
// ---------------------------------------------------------------------------

/// Lists every entity in the registry, alongside where each one's own
/// database file lives (`dbFilename` â€” pass it to `NiervonSession.open`).
pub fn listEntities(registryPath: String) -> Result<Vec<EntitySummary>, ApiError> {
    let registry = EntityRegistry::open(&registryPath)?;
    Ok(registry
        .list_entities()?
        .into_iter()
        .map(|(entity, dbFilename)| summary_of_entity(entity, dbFilename))
        .collect())
}

/// Creates a new entity: registry row + the entity's own, completely
/// separate SQLite file (schema created immediately so `open` can never
/// hit a missing file). Filename safety is enforced here because the id
/// becomes a filename â€” the entity-selection screen slugs user input,
/// but this crate does not trust that alone.
pub fn createEntity(
    registryPath: String,
    baseDir: String,
    id: String,
    name: String,
    currencyCode: String,
    fiscalYearStart: String,
) -> Result<EntitySummary, ApiError> {
    let id = id.trim().to_string();
    if id.is_empty() {
        return Err(ApiError::InvalidInput("entity id cannot be empty".into()));
    }
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err(ApiError::InvalidInput(format!(
            "entity id {:?} must be filename-safe (no slashes or '..')",
            id
        )));
    }
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::InvalidInput("entity name cannot be empty".into()));
    }
    let currency = Currency::new(currencyCode.trim())?;
    let fiscalYearStart = parseFiscalYearStart(&fiscalYearStart)?;

    let entity = Entity::new(id.as_str(), name, currency, fiscalYearStart)?;
    let dbFilename = format!("{id}.db");

    let registry = EntityRegistry::open(&registryPath)?;
    registry.save_entity(&entity, &dbFilename)?;
    // Create the entity's own database file now (schema included) so a
    // later `NiervonSession.open` cannot hit a missing file.
    open_entity_store(&baseDir, &dbFilename)?;

    Ok(summary_of_entity(entity, dbFilename))
}

fn summary_of_entity(entity: Entity, dbFilename: String) -> EntitySummary {
    EntitySummary {
        id: entity.id,
        name: entity.name,
        currency: entity.currency.as_str().to_string(),
        fiscalYearStart: entity.fiscal_year_start.format("%Y-%m-%d").to_string(),
        dbFilename,
        currencyDecimals: entity.currency.minor_unit_decimals() as i32,
    }
}

fn parseFiscalYearStart(raw: &str) -> Result<NaiveDate, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        // Sensible default the form is allowed to omit: January 1st of
        // the current year. An explicit date string still wins.
        let year = Utc::now().year();
        return NaiveDate::from_ymd_opt(year, 1, 1)
            .ok_or_else(|| ApiError::Internal("failed to build default fiscal year start".into()));
    }
    parseDate(trimmed)
}

// ---------------------------------------------------------------------------
// NiervonSession â€” the one open entity
// ---------------------------------------------------------------------------

/// One open entity: its own SQLite store, its currency, and the role
/// every mutator on this session is gated by.
///
/// The session opens with role `'owner'` in this app (see the Flutter
/// service's `openEntity`), because there is no signed-in-user concept
/// yet â€” "no role specified" has to default to something, and defaulting
/// to the most-permissive role matches the master prompt's design where
/// roles gate a *future* multi-user flow rather than a current one.
///
/// Nothing is cached between calls: every read reloads the ledger from
/// disk, and every mutation posts through the real `Ledger::post` +
/// `save_posted_entry` path with its full invariants (balanced entry,
/// existing accounts, unlocked period) enforced by the core, not here.
pub struct NiervonSession {
    storeLock: std::sync::Mutex<Store>,
    currency: Currency,
    role: Role,
    /// Absolute path of the entity's SQLite file â€” used by the journal
    /// entry id/seq queries (`nextSeq`, `entryExists`) that the limited
    /// `Store` API does not directly expose.
    dbPath: String,
    /// Kept for scenario sidecar paths (`<db_filename>.scenarios.json`).
    baseDir: String,
    dbFilename: String,
}

impl NiervonSession {
    /// A `rusqlite::Connection` is `Send` but deliberately *not* `Sync`,
    /// and FRB's auto-opaque wrapper requires the wrapped opaque type to
    /// be thread-safe. A `Mutex<Store>` inside the session gives every
    /// method short, `&self`-compatible access with that safety — which
    /// also makes concurrent Dart calls serialize harmlessly instead of
    /// corrupting SQLite state.
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        // A poisoned lock (a panic mid-mutation) must not deadlock the
        // app: report/continue with the store as-is, matching how the
        // desktop app treats panics during a single command.
        match self.storeLock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub fn open(
        baseDir: String,
        dbFilename: String,
        currencyCode: String,
        role: String,
    ) -> Result<Self, ApiError> {
        let store = open_entity_store(&baseDir, &dbFilename)?;
        let currency = Currency::new(currencyCode.trim())?;
        let role = parseRole(&role)?;
        Ok(NiervonSession {
            storeLock: std::sync::Mutex::new(store),
            currency,
            role,
            dbPath: format!("{baseDir}/{dbFilename}"),
            baseDir,
            dbFilename,
        })
    }

    fn ledger(&self) -> Result<Ledger, ApiError> {
        Ok(self.store().load_ledger()?)
    }

    /// Next journal-entry sequence number, straight from the store â€”
    /// `save_posted_entry` needs an explicit `seq`, and "last used + 1"
    /// is the definition of posting order this crate adheres to.
    fn nextSeq(&self) -> Result<i64, ApiError> {
        let conn = Connection::open(&self.dbPath)?;
        let seq: i64 = conn.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM journal_entries",
            [],
            |row| row.get(0),
        )?;
        Ok(seq + 1)
    }

    /// Whether a journal entry id already exists â€” the mechanism behind
    /// the recurring/template generators' idempotency guarantee: the
    /// generated ids are deterministic, so "already present" means
    /// "already posted", and the generator must count it as *not new*.
    fn entryExists(&self, id: &str) -> Result<bool, ApiError> {
        let conn = Connection::open(&self.dbPath)?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM journal_entries WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }

    /// Posts an already-built entry into storage with the next seq.
    /// Callers must have run `Ledger::post` on a fresh reload first, so
    /// the invariants were checked against the same state now written.
    fn saveEntry(&mut self, entry: &BalancedEntry) -> Result<(), ApiError> {
        let seq = self.nextSeq()?;
        self.store().save_posted_entry(entry, seq)?;
        Ok(())
    }

    // ---- Reads ------------------------------------------------------------

    /// The accounting-equation summary the dashboard and reports screens
    /// render: assets = liabilities + equity + unclosed net income.
    pub fn getFinancialPosition(&self) -> Result<FinancialPositionSummary, ApiError> {
        let position = self.ledger()?.financial_position(self.currency);
        Ok(summary_of_position(position, self.currency))
    }

    /// Revenue/expense/net income from every posted entry currently in
    /// the ledger (no date filter â€” the same scope the core's
    /// `income_statement` is honest about). Date-filtered variant:
    /// `getIncomeStatementBetween`.
    pub fn getIncomeStatement(&self) -> Result<IncomeStatementSummary, ApiError> {
        let statement = self.ledger()?.income_statement(self.currency);
        Ok(summary_of_statement(statement, self.currency))
    }

    /// Revenue/expenses computed over only the entries dated inside the
    /// `start`..`end` window (either bound may be omitted). Built by
    /// replaying journal lines through the same normal-balance signed
    /// delta formula `Ledger::post` uses â€” reusing core's posting math,
    /// not reinventing it.
    pub fn getIncomeStatementBetween(
        &self,
        start: Option<String>,
        end: Option<String>,
    ) -> Result<IncomeStatementSummary, ApiError> {
        let ledger = self.ledger()?;
        let start = start.as_deref().map(parseDate).transpose()?;
        let end = end.as_deref().map(parseDate).transpose()?;
        let balances = replayedSignedBalances(&ledger, start, end);
        let totalRevenue = sumByAccountType(&ledger, &balances, &[AccountType::Revenue]);
        let totalExpenses = sumByAccountType(&ledger, &balances, &[AccountType::Expense]);
        Ok(IncomeStatementSummary {
            currency: self.currency.as_str().to_string(),
            totalRevenueMinorUnits: totalRevenue,
            totalExpensesMinorUnits: totalExpenses,
            netIncomeMinorUnits: totalRevenue - totalExpenses,
        })
    }

    /// Assets/liabilities/equity accumulated from every entry dated up to
    /// and including `asOf` (omitted = all history). Same replay math as
    /// `getIncomeStatementBetween`, wider window.
    pub fn getFinancialPositionAsOf(
        &self,
        asOf: Option<String>,
    ) -> Result<FinancialPositionSummary, ApiError> {
        let ledger = self.ledger()?;
        let asOf = asOf.as_deref().map(parseDate).transpose()?;
        let balances = replayedSignedBalances(&ledger, None, asOf);
        let totalAssets = sumByAccountType(&ledger, &balances, &[AccountType::Asset]);
        let totalLiabilities = sumByAccountType(&ledger, &balances, &[AccountType::Liability]);
        let totalEquity = sumByAccountType(&ledger, &balances, &[AccountType::Equity]);
        let totalRevenue = sumByAccountType(&ledger, &balances, &[AccountType::Revenue]);
        let totalExpenses = sumByAccountType(&ledger, &balances, &[AccountType::Expense]);
        Ok(FinancialPositionSummary {
            currency: self.currency.as_str().to_string(),
            totalAssetsMinorUnits: totalAssets,
            totalLiabilitiesMinorUnits: totalLiabilities,
            totalEquityMinorUnits: totalEquity,
            unclosedNetIncomeMinorUnits: totalRevenue - totalExpenses,
        })
    }

    pub fn listAccounts(&self) -> Result<Vec<AccountSummary>, ApiError> {
        let ledger = self.ledger()?;
        let mut accounts: Vec<AccountSummary> = ledger
            .accounts()
            .map(|account| AccountSummary {
                id: account.id.0.clone(),
                code: account.code.clone(),
                name: account.name.clone(),
                accountType: account.account_type.as_str().to_string(),
                balanceMinorUnits: ledger.balance(&account.id, self.currency).minor_units(),
            })
            .collect();
        // `Ledger::accounts` iterates a HashMap, whose order is
        // non-deterministic between runs â€” a stable screen needs a stable
        // list, so order by chart-of-accounts code.
        accounts.sort_by(|a, b| a.code.cmp(&b.code).then(a.name.cmp(&b.name)));
        Ok(accounts)
    }

    pub fn listBudgets(&self) -> Result<Vec<BudgetSummary>, ApiError> {
        let budgets = self.store().load_budgets()?;
        let ledger = self.ledger()?;
        Ok(budgets
            .iter()
            .map(|budget| {
                let spent = ledger.balance(&budget.category_account_id, budget.amount.currency());
                let amountMinor = budget.amount.minor_units();
                BudgetSummary {
                    id: budget.id.clone(),
                    spentMinorUnits: spent.minor_units(),
                    amountMinorUnits: amountMinor,
                    percentUsed: if amountMinor == 0 {
                        0.0
                    } else {
                        spent.minor_units() as f64 / amountMinor as f64 * 100.0
                    },
                }
            })
            .collect())
    }

    /// The unified attention list: rule firings, budget warnings, and
    /// unusual-amount anomalies, combined and prioritized by the core's
    /// `build_financial_inbox` â€” everything on screen comes from that one
    /// deterministic computation, never from ad-hoc UI logic.
    pub fn getFinancialInbox(&self) -> Result<Vec<InboxItemSummary>, ApiError> {
        let ledger = self.ledger()?;
        let budgets = self.store().load_budgets()?;
        let rules = self.store().load_rules()?;
        let triggers = evaluate_rules(&rules, &ledger, &budgets);
        let anomalies = detectLedgerAnomalies(&ledger, self.currency);
        let items = build_financial_inbox(&anomalies, None, &budgets, &triggers, &ledger);
        Ok(items
            .into_iter()
            .map(|item| InboxItemSummary {
                priority: item.priority.as_str().to_string(),
                summary: item.summary,
            })
            .collect())
    }

    pub fn listCustomers(&self) -> Result<Vec<CustomerSummary>, ApiError> {
        let customers = self.store().load_customers()?;
        Ok(customers
            .into_iter()
            .map(|c| CustomerSummary { id: c.id, name: c.name, email: c.email, phone: c.phone })
            .collect())
    }

    pub fn listInvoices(&self) -> Result<Vec<InvoiceSummary>, ApiError> {
        let invoices = self.store().load_invoices()?;
        Ok(invoices
            .into_iter()
            .map(|invoice| {
                let due = invoice
                    .balance_due()
                    .unwrap_or(Money::zero(invoice.amount.currency()));
                InvoiceSummary {
                    id: invoice.id.clone(),
                    customerId: invoice.customer_id.clone(),
                    amountMinorUnits: invoice.amount.minor_units(),
                    amountPaidMinorUnits: invoice.amount_paid.minor_units(),
                    balanceDueMinorUnits: due.minor_units(),
                    isFullyPaid: invoice.is_fully_paid().unwrap_or(false),
                    issueDate: invoice.issue_date.format("%Y-%m-%d").to_string(),
                    dueDate: invoice.due_date.map(|d| d.format("%Y-%m-%d").to_string()),
                }
            })
            .collect())
    }

    pub fn listVendors(&self) -> Result<Vec<VendorSummary>, ApiError> {
        let vendors = self.store().load_vendors()?;
        Ok(vendors
            .into_iter()
            .map(|v| VendorSummary {
                id: v.id,
                name: v.name,
                email: v.email,
                phone: v.phone,
                address: v.address,
            })
            .collect())
    }

    pub fn listBills(&self) -> Result<Vec<BillSummary>, ApiError> {
        let bills = self.store().load_bills()?;
        Ok(bills
            .into_iter()
            .map(|bill| {
                let due = bill.balance_due().unwrap_or(Money::zero(bill.amount.currency()));
                BillSummary {
                    id: bill.id.clone(),
                    vendorId: bill.vendor_id.clone(),
                    amountMinorUnits: bill.amount.minor_units(),
                    amountPaidMinorUnits: bill.amount_paid.minor_units(),
                    balanceDueMinorUnits: due.minor_units(),
                    isFullyPaid: bill.is_fully_paid().unwrap_or(false),
                    issueDate: bill.issue_date.format("%Y-%m-%d").to_string(),
                    dueDate: bill.due_date.map(|d| d.format("%Y-%m-%d").to_string()),
                }
            })
            .collect())
    }

    /// Read-only: rules are an *evaluation* engine and this lists what
    /// exists, describing each condition in human words â€” exactly the
    /// shape the rules screen renders.
    pub fn listRules(&self) -> Result<Vec<RuleSummary>, ApiError> {
        let rules = self.store().load_rules()?;
        Ok(rules
            .into_iter()
            .map(|rule| RuleSummary {
                id: rule.id,
                name: rule.name,
                conditionSummary: summarizeCondition(&rule.condition),
                message: rule.message,
                priority: rule.priority.as_str().to_string(),
                enabled: rule.enabled,
            })
            .collect())
    }

    pub fn listLoans(&self) -> Result<Vec<LoanSummary>, ApiError> {
        let loans = self.store().load_loans()?;
        Ok(loans
            .into_iter()
            .map(|loan| LoanSummary {
                id: loan.id,
                principalMinorUnits: loan.principal.minor_units(),
                annualInterestRateBps: loan.annual_interest_rate_bps as i64,
                termMonths: loan.term_months as i64,
            })
            .collect())
    }

    /// A pure read of one loan's schedule â€” nothing cached, nothing posted.
    pub fn getAmortizationSchedule(&self, loanId: String) -> Result<Vec<AmortizationPaymentSummary>, ApiError> {
        let loans = self.store().load_loans()?;
        let loan = loans
            .into_iter()
            .find(|loan| loan.id == loanId)
            .ok_or_else(|| ApiError::NotFound(format!("loan {loanId:?}")))?;
        Ok(loan
            .amortization_schedule()?
            .into_iter()
            .map(|payment| AmortizationPaymentSummary {
                period: payment.period as i32,
                paymentMinorUnits: payment.payment.minor_units(),
                principalPortionMinorUnits: payment.principal_portion.minor_units(),
                interestPortionMinorUnits: payment.interest_portion.minor_units(),
                remainingBalanceMinorUnits: payment.remaining_balance.minor_units(),
            })
            .collect())
    }

    pub fn listAssets(&self) -> Result<Vec<AssetSummary>, ApiError> {
        let assets = self.store().load_assets()?;
        Ok(assets
            .into_iter()
            .map(|asset| AssetSummary {
                id: asset.id,
                name: asset.name,
                purchaseCostMinorUnits: asset.purchase_cost.minor_units(),
                salvageValueMinorUnits: asset.salvage_value.minor_units(),
                usefulLifeMonths: asset.useful_life_months as i64,
            })
            .collect())
    }

    /// A pure read of one asset's straight-line depreciation schedule.
    pub fn getDepreciationSchedule(&self, assetId: String) -> Result<Vec<DepreciationEntrySummary>, ApiError> {
        let assets = self.store().load_assets()?;
        let asset = assets
            .into_iter()
            .find(|asset| asset.id == assetId)
            .ok_or_else(|| ApiError::NotFound(format!("asset {assetId:?}")))?;
        Ok(asset
            .straight_line_schedule()?
            .into_iter()
            .map(|entry| DepreciationEntrySummary {
                period: entry.period as i32,
                depreciationExpenseMinorUnits: entry.depreciation_expense.minor_units(),
                accumulatedDepreciationMinorUnits: entry.accumulated_depreciation.minor_units(),
                bookValueMinorUnits: entry.book_value.minor_units(),
            })
            .collect())
    }

    pub fn listEmployees(&self) -> Result<Vec<EmployeeSummary>, ApiError> {
        let employees = self.store().load_employees()?;
        Ok(employees
            .into_iter()
            .map(|employee| EmployeeSummary {
                id: employee.id,
                name: employee.name,
                position: employee.position,
                salaryMinorUnits: employee.salary.minor_units(),
                taxRateBps: employee.tax_rate_bps as i64,
            })
            .collect())
    }

    pub fn listSavingsGoals(&self) -> Result<Vec<SavingsGoalSummary>, ApiError> {
        let goals = self.store().load_savings_goals()?;
        Ok(goals
            .into_iter()
            .map(|goal| {
                let isReached = goal.is_reached();
                SavingsGoalSummary {
                    id: goal.id,
                    currentMinorUnits: goal.current.minor_units(),
                    targetMinorUnits: goal.target.minor_units(),
                    isReached,
                    name: goal.name,
                }
            })
            .collect())
    }

    pub fn listBankAccounts(&self) -> Result<Vec<BankAccountSummary>, ApiError> {
        let accounts = self.store().load_bank_accounts()?;
        Ok(accounts
            .into_iter()
            .map(|account| BankAccountSummary {
                id: account.id,
                name: account.name,
                balanceMinorUnits: account.balance.minor_units(),
                lastUpdated: account.last_updated.to_rfc3339(),
            })
            .collect())
    }

    pub fn listRecurringRules(&self) -> Result<Vec<RecurringRuleSummary>, ApiError> {
        let rules = self.store().load_recurring_rules()?;
        Ok(rules
            .into_iter()
            .map(|rule| RecurringRuleSummary {
                id: rule.id,
                description: rule.description,
                amountMinorUnits: rule.amount.minor_units(),
                frequency: rule.frequency.as_str().to_string(),
                startDate: rule.start_date.format("%Y-%m-%d").to_string(),
                endDate: rule.end_date.map(|d| d.format("%Y-%m-%d").to_string()),
            })
            .collect())
    }

    pub fn listInvoiceTemplates(&self) -> Result<Vec<InvoiceTemplateSummary>, ApiError> {
        let templates = self.store().load_invoice_templates()?;
        Ok(templates
            .into_iter()
            .map(|template| InvoiceTemplateSummary {
                id: template.id,
                customerId: template.customer_id,
                amountMinorUnits: template.amount.minor_units(),
                frequency: template.frequency.as_str().to_string(),
                startDate: template.start_date.format("%Y-%m-%d").to_string(),
                endDate: template.end_date.map(|d| d.format("%Y-%m-%d").to_string()),
            })
            .collect())
    }

    pub fn listDocuments(&self) -> Result<Vec<DocumentSummary>, ApiError> {
        let documents = self.store().load_documents()?;
        Ok(documents
            .into_iter()
            .map(|document| DocumentSummary {
                id: document.id,
                title: document.title,
                documentType: document.document_type.as_str().to_string(),
                filePath: document.file_path,
                linkedEntityType: document.linked_entity.as_ref().map(|(t, _)| t.clone()),
                linkedEntityId: document.linked_entity.as_ref().map(|(_, id)| id.clone()),
                uploadedAt: document.uploaded_at.to_rfc3339(),
            })
            .collect())
    }

    pub fn listSharedExpenses(&self) -> Result<Vec<SharedExpenseSummary>, ApiError> {
        let expenses = self.store().load_shared_expenses()?;
        Ok(expenses
            .into_iter()
            .map(|expense| SharedExpenseSummary {
                id: expense.id,
                description: expense.description,
                amountMinorUnits: expense.amount.minor_units(),
                paidBy: expense.paid_by,
                shares: expense
                    .shares
                    .into_iter()
                    .map(|(member, share)| SharedExpenseShareSummary {
                        member,
                        amountMinorUnits: share.minor_units(),
                    })
                    .collect(),
            })
            .collect())
    }

    /// A pure calculation over every stored shared expense â€” derived data
    /// a screen asks for on demand, never a mutated fact.
    pub fn settleSharedExpenses(&self) -> Result<SettlementSummary, ApiError> {
        let expenses = self.store().load_shared_expenses()?;
        if expenses.is_empty() {
            return Ok(SettlementSummary { netBalances: vec![], transfers: vec![] });
        }
        let settlement = settle(&expenses, expenses[0].amount.currency())?;
        Ok(SettlementSummary {
            netBalances: settlement
                .net_balances
                .into_iter()
                .map(|(member, amount)| SettlementNetBalanceSummary { member, amountMinorUnits: amount.minor_units() })
                .collect(),
            transfers: settlement
                .transfers
                .into_iter()
                .map(|transfer| SettlementTransferSummary {
                    from: transfer.from,
                    to: transfer.to,
                    amountMinorUnits: transfer.amount.minor_units(),
                })
                .collect(),
        })
    }

    // ---- Mutators ----------------------------------------------------------

    pub fn createAccount(
        &mut self,
        id: String,
        code: String,
        name: String,
        accountType: String,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::ManageAccounts, "create an account")?;
        let accountType = accountType.trim().parse::<AccountType>()?;
        let account = Account::new(id.trim(), code.trim(), name.trim(), accountType);
        Ok(self.store().save_account(&account)?)
    }

    /// The everyday transaction: converts into a balanced entry against
    /// the category account and posts it through the real ledger
    /// invariants (existing accounts, unlocked period, non-zero amount).
    pub fn recordTransaction(
        &mut self,
        id: String,
        date: String,
        description: String,
        amountMinorUnits: i64,
        sourceAccountId: String,
        categoryAccountId: String,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "record a transaction")?;
        let date = parseDate(&date)?;
        let transaction = Transaction::new(
            id.trim(),
            date,
            description.trim().to_string(),
            Money::from_minor_units(amountMinorUnits, self.currency),
            AccountId(sourceAccountId),
            AccountId(categoryAccountId),
        )?;
        let entry = transaction.into_balanced_entry()?;
        let mut ledger = self.ledger()?;
        ledger.post(entry.clone())?;
        self.saveEntry(&entry)
    }

    pub fn createBudget(
        &mut self,
        id: String,
        categoryAccountId: String,
        amountMinorUnits: i64,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a budget")?;
        let budget = Budget::new(
            id.trim(),
            AccountId(categoryAccountId),
            Money::from_minor_units(amountMinorUnits, self.currency),
        )?;
        Ok(self.store().save_budget(&budget)?)
    }

    pub fn createCustomer(&mut self, id: String, name: String) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a customer")?;
        let customer = Customer::new(id.trim(), name.trim())?;
        Ok(self.store().save_customer(&customer)?)
    }

    /// Creates an invoice record *and* posts its revenue recognition
    /// entry (Debit Receivable / Credit Revenue) as one real ledger fact,
    /// so the invoice is reflected in the account balances immediately.
    pub fn createInvoice(
        &mut self,
        id: String,
        customerId: String,
        amountMinorUnits: i64,
        issueDate: String,
        receivableAccountId: String,
        revenueAccountId: String,
        dueDate: Option<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create an invoice")?;
        let id = id.trim().to_string();
        let issueDate = parseDate(&issueDate)?;
        let dueDate = dueDate.as_deref().map(parseDate).transpose()?;
        let amount = Money::from_minor_units(amountMinorUnits, self.currency);

        let mut invoice = Invoice::new(
            id.as_str(),
            customerId,
            amount,
            issueDate,
            AccountId(receivableAccountId.clone()),
        )?;
        invoice.due_date = dueDate;

        let entry = BalancedEntry::try_new(
            format!("{id}-recognition"),
            issueDate,
            format!("Invoice {id} issued"),
            None,
            recognition_lines(&receivableAccountId, &revenueAccountId, amount),
        )?;
        let mut ledger = self.ledger()?;
        ledger.post(entry.clone())?;
        self.saveEntry(&entry)?;
        Ok(self.store().save_invoice(&invoice)?)
    }

    /// Records a payment against an invoice: the invoice's record is
    /// updated and the returned transaction (Debit Cash / Credit
    /// Receivable) is posted as a real entry. Overpayment and
    /// non-positive amounts are rejected by the core before anything is
    /// written â€” the invoice is left unmodified on error.
    pub fn recordInvoicePayment(
        &mut self,
        invoiceId: String,
        paymentId: String,
        date: String,
        amountMinorUnits: i64,
        cashAccountId: String,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "record an invoice payment")?;
        let date = parseDate(&date)?;
        let mut invoices = self.store().load_invoices()?;
        let index = invoices
            .iter()
            .position(|invoice| invoice.id == invoiceId)
            .ok_or_else(|| ApiError::NotFound(format!("invoice {invoiceId:?}")))?;
        let payment = invoices[index].record_payment(
            paymentId.trim(),
            date,
            Money::from_minor_units(amountMinorUnits, self.currency),
            AccountId(cashAccountId),
        )?;
        let entry = payment.into_balanced_entry()?;
        let mut ledger = self.ledger()?;
        ledger.post(entry.clone())?;
        self.store().save_invoice(&invoices[index])?;
        self.saveEntry(&entry)
    }

    pub fn createVendor(&mut self, id: String, name: String) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a vendor")?;
        let vendor = Vendor::new(id.trim(), name.trim())?;
        Ok(self.store().save_vendor(&vendor)?)
    }

    /// Creates a bill record *and* posts its expense recognition entry
    /// (Debit Expense / Credit Payable) as one real ledger fact â€” the
    /// mirrored accounts-payable flow of `createInvoice`.
    pub fn createBill(
        &mut self,
        id: String,
        vendorId: String,
        amountMinorUnits: i64,
        issueDate: String,
        payableAccountId: String,
        expenseAccountId: String,
        dueDate: Option<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a bill")?;
        let id = id.trim().to_string();
        let issueDate = parseDate(&issueDate)?;
        let dueDate = dueDate.as_deref().map(parseDate).transpose()?;
        let amount = Money::from_minor_units(amountMinorUnits, self.currency);

        let mut bill = Bill::new(
            id.as_str(),
            vendorId,
            amount,
            issueDate,
            AccountId(payableAccountId.clone()),
        )?;
        bill.due_date = dueDate;

        let entry = BalancedEntry::try_new(
            format!("{id}-recognition"),
            issueDate,
            format!("Bill {id} recorded"),
            None,
            recognition_lines(&expenseAccountId, &payableAccountId, amount),
        )?;
        let mut ledger = self.ledger()?;
        ledger.post(entry.clone())?;
        self.saveEntry(&entry)?;
        Ok(self.store().save_bill(&bill)?)
    }

    /// Records a payment against a bill: Debit Payable / Credit Cash,
    /// posted as a real entry â€” same shape as `recordInvoicePayment`.
    pub fn recordBillPayment(
        &mut self,
        billId: String,
        paymentId: String,
        date: String,
        amountMinorUnits: i64,
        cashAccountId: String,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "record a bill payment")?;
        let date = parseDate(&date)?;
        let mut bills = self.store().load_bills()?;
        let index = bills
            .iter()
            .position(|bill| bill.id == billId)
            .ok_or_else(|| ApiError::NotFound(format!("bill {billId:?}")))?;
        let payment = bills[index].record_payment(
            paymentId.trim(),
            date,
            Money::from_minor_units(amountMinorUnits, self.currency),
            AccountId(cashAccountId),
        )?;
        let entry = payment.into_balanced_entry()?;
        let mut ledger = self.ledger()?;
        ledger.post(entry.clone())?;
        self.store().save_bill(&bills[index])?;
        self.saveEntry(&entry)
    }

    /// Creates an account-balance threshold rule (falls below / rises
    /// above). Rules are evaluation-only by design; this never posts or
    /// mutates anything itself.
    pub fn createAccountBalanceRule(
        &mut self,
        id: String,
        name: String,
        accountId: String,
        thresholdMinorUnits: i64,
        below: bool,
        message: String,
        priority: String,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a rule")?;
        let priority = priority.trim().parse::<InboxPriority>()?;
        let threshold = Money::from_minor_units(thresholdMinorUnits, self.currency);
        let condition = match below {
            true => RuleCondition::AccountBalanceBelow { account_id: AccountId(accountId), threshold },
            false => RuleCondition::AccountBalanceAbove { account_id: AccountId(accountId), threshold },
        };
        let rule = Rule::new(id.trim(), name, condition, message, priority)?;
        Ok(self.store().save_rule(&rule)?)
    }

    // ---- Loans & assets (pure calculators, no ledger posting) --------------

    pub fn createLoan(
        &mut self,
        id: String,
        principalMinorUnits: i64,
        annualInterestRateBps: i64,
        termMonths: i64,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a loan")?;
        // Rates/terms arrive as i64 across the bridge; the core's u32
        // parameters enforce the real constraint (non-negative), so a
        // negative never silently wraps. Checked here first so the error
        // message names the real problem instead of a cast artifact.
        if annualInterestRateBps < 0 || termMonths < 0 {
            return Err(ApiError::InvalidInput("loan rate and term must be non-negative".into()));
        }
        let loan = Loan::new(
            id.trim(),
            Money::from_minor_units(principalMinorUnits, self.currency),
            annualInterestRateBps as u32,
            termMonths as u32,
        )?;
        Ok(self.store().save_loan(&loan)?)
    }

    pub fn createAsset(
        &mut self,
        id: String,
        name: String,
        purchaseCostMinorUnits: i64,
        salvageValueMinorUnits: i64,
        usefulLifeMonths: i64,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create an asset")?;
        if usefulLifeMonths < 0 {
            return Err(ApiError::InvalidInput("useful life must be non-negative".into()));
        }
        let asset = Asset::new(
            id.trim(),
            name.trim(),
            Money::from_minor_units(purchaseCostMinorUnits, self.currency),
            Money::from_minor_units(salvageValueMinorUnits, self.currency),
            usefulLifeMonths as u32,
        )?;
        Ok(self.store().save_asset(&asset)?)
    }

    // ---- Employees & payroll -------------------------------------------------

    pub fn createEmployee(
        &mut self,
        id: String,
        name: String,
        salaryMinorUnits: i64,
        taxRateBps: i64,
        position: Option<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create an employee")?;
        if taxRateBps < 0 {
            return Err(ApiError::InvalidInput("tax rate must be non-negative".into()));
        }
        let mut employee = Employee::new(
            id.trim(),
            name.trim(),
            Money::from_minor_units(salaryMinorUnits, self.currency),
            taxRateBps as u32,
        )?;
        employee.position = position;
        Ok(self.store().save_employee(&employee)?)
    }

    /// Posts one payroll run for one employee: a real three-line entry
    /// (Debit Salary Expense, Credit Cash, Credit Tax Payable), with the
    /// gross/withheld/net breakdown returned for the screen's summary.
    pub fn runPayrollForEmployee(
        &mut self,
        employeeId: String,
        payrollId: String,
        date: String,
        salaryExpenseAccountId: String,
        cashAccountId: String,
        taxPayableAccountId: String,
    ) -> Result<PayrollResultSummary, ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "run payroll")?;
        let date = parseDate(&date)?;
        let employees = self.store().load_employees()?;
        let index = employees
            .iter()
            .position(|employee| employee.id == employeeId)
            .ok_or_else(|| ApiError::NotFound(format!("employee {employeeId:?}")))?;
        let result = run_payroll(
            &employees[index],
            payrollId.trim(),
            date,
            AccountId(salaryExpenseAccountId),
            AccountId(cashAccountId),
            AccountId(taxPayableAccountId),
        )?;
        let entry = result.entry.clone();
        let summary = PayrollResultSummary {
            grossPayMinorUnits: result.gross_pay.minor_units(),
            taxWithheldMinorUnits: result.tax_withheld.minor_units(),
            netPayMinorUnits: result.net_pay.minor_units(),
        };
        let mut ledger = self.ledger()?;
        ledger.post(entry.clone())?;
        self.saveEntry(&entry)?;
        Ok(summary)
    }

    // ---- Savings goals & bank accounts ----------------------------------------

    pub fn createSavingsGoal(&mut self, id: String, name: String, targetMinorUnits: i64) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a savings goal")?;
        let goal = SavingsGoal::new(
            id.trim(),
            name.trim(),
            Money::from_minor_units(targetMinorUnits, self.currency),
        )?;
        Ok(self.store().save_savings_goal(&goal)?)
    }

    pub fn createBankAccount(&mut self, id: String, name: String, balanceMinorUnits: i64) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a bank account")?;
        let account = BankAccount::new(
            id.trim(),
            name.trim(),
            Money::from_minor_units(balanceMinorUnits, self.currency),
            Utc::now(),
        )?;
        Ok(self.store().save_bank_account(&account)?)
    }

    pub fn updateBankAccountBalance(&mut self, id: String, newBalanceMinorUnits: i64) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "update a bank account balance")?;
        let mut accounts = self.store().load_bank_accounts()?;
        let index = accounts
            .iter()
            .position(|account| account.id == id)
            .ok_or_else(|| ApiError::NotFound(format!("bank account {id:?}")))?;
        accounts[index].balance = Money::from_minor_units(newBalanceMinorUnits, self.currency);
        accounts[index].last_updated = Utc::now();
        Ok(self.store().save_bank_account(&accounts[index])?)
    }

    // ---- Recurring rules & invoice templates -----------------------------------

    pub fn createRecurringRule(
        &mut self,
        id: String,
        description: String,
        amountMinorUnits: i64,
        accountId: String,
        categoryAccountId: String,
        frequency: String,
        startDate: String,
        endDate: Option<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a recurring rule")?;
        let start_date = parseDate(&startDate)?;
        let end_date = endDate.as_deref().map(parseDate).transpose()?;
        let mut rule = RecurringRule::new(
            id.trim(),
            description.trim().to_string(),
            Money::from_minor_units(amountMinorUnits, self.currency),
            AccountId(accountId),
            AccountId(categoryAccountId),
            frequency.trim().parse::<Frequency>()?,
            start_date,
        )?;
        if let Some(end_date) = end_date {
            rule = rule.with_end_date(end_date)?;
        }
        Ok(self.store().save_recurring_rule(&rule)?)
    }

    /// Generates and posts every occurrence of the rule through `through`.
    /// Deterministic generated ids (`{rule_id}-{date}`) make this
    /// idempotent: a second call with the same horizon returns 0, because
    /// each generated entry already exists â€” no double-posting ever.
    pub fn generateTransactionsFromRecurringRule(
        &mut self,
        ruleId: String,
        through: String,
    ) -> Result<i32, ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "generate recurring transactions")?;
        let through = parseDate(&through)?;
        let rules = self.store().load_recurring_rules()?;
        let rule = rules
            .into_iter()
            .find(|rule| rule.id == ruleId)
            .ok_or_else(|| ApiError::NotFound(format!("recurring rule {ruleId:?}")))?;
        let transactions = rule.generate_transactions_through(through)?;

        let mut ledger = self.ledger()?;
        let mut count: i32 = 0;
        for transaction in transactions {
            if self.entryExists(&transaction.id)? {
                continue;
            }
            let entry = transaction.into_balanced_entry()?;
            ledger.post(entry.clone())?;
            self.saveEntry(&entry)?;
            count += 1;
        }
        Ok(count)
    }

    pub fn createInvoiceTemplate(
        &mut self,
        id: String,
        customerId: String,
        amountMinorUnits: i64,
        receivableAccountId: String,
        frequency: String,
        startDate: String,
        endDate: Option<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create an invoice template")?;
        let start_date = parseDate(&startDate)?;
        let end_date = endDate.as_deref().map(parseDate).transpose()?;
        let mut template = InvoiceTemplate::new(
            id.trim(),
            customerId,
            Money::from_minor_units(amountMinorUnits, self.currency),
            AccountId(receivableAccountId),
            frequency.trim().parse::<Frequency>()?,
            start_date,
        )?;
        if let Some(end_date) = end_date {
            template = template.with_end_date(end_date)?;
        }
        Ok(self.store().save_invoice_template(&template)?)
    }

    /// Generates invoices for every occurrence through `through`, saving
    /// each and posting its revenue recognition entry â€” idempotent the
    /// same way `generateTransactionsFromRecurringRule` is.
    pub fn generateInvoicesFromTemplate(
        &mut self,
        templateId: String,
        revenueAccountId: String,
        through: String,
    ) -> Result<i32, ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "generate invoices")?;
        let through = parseDate(&through)?;
        let templates = self.store().load_invoice_templates()?;
        let template = templates
            .into_iter()
            .find(|template| template.id == templateId)
            .ok_or_else(|| ApiError::NotFound(format!("invoice template {templateId:?}")))?;
        let invoices = template.generate_invoices_through(through)?;

        let mut ledger = self.ledger()?;
        let mut count: i32 = 0;
        for invoice in invoices {
            let recognitionId = format!("{}-recognition", invoice.id);
            if self.entryExists(&recognitionId)? {
                continue;
            }
            let entry = BalancedEntry::try_new(
                recognitionId,
                invoice.issue_date,
                format!("Invoice {} issued", invoice.id),
                None,
                recognition_lines(
                    &invoice.receivable_account_id.0,
                    &revenueAccountId,
                    invoice.amount,
                ),
            )?;
            ledger.post(entry.clone())?;
            self.saveEntry(&entry)?;
            self.store().save_invoice(&invoice)?;
            count += 1;
        }
        Ok(count)
    }

    // ---- Period closing -----------------------------------------------------------

    /// Rolls every revenue/expense balance into the retained-earnings
    /// account as one real posted entry â€” and returns the net income that
    /// was moved, for the screen's summary. Genuinely role-gated
    /// (`ClosePeriods`); deliberately does not lock the period, matching
    /// the core's own choice that closing and locking are composable and
    /// separate decisions.
    pub fn closePeriod(
        &mut self,
        retainedEarningsAccountId: String,
        closingDate: String,
        id: String,
    ) -> Result<ClosePeriodSummary, ApiError> {
        require_permission_static(self.role, Permission::ClosePeriods, "close a period")?;
        let closingDate = parseDate(&closingDate)?;
        let mut ledger = self.ledger()?;
        let netIncome = ledger.income_statement(self.currency).net_income;
        let entry = ledger.close_period(
            self.currency,
            &AccountId(retainedEarningsAccountId),
            closingDate,
            id.trim(),
        )?;
        self.saveEntry(&entry)?;
        Ok(ClosePeriodSummary {
            netIncomeMinorUnits: netIncome.minor_units(),
            currency: self.currency.as_str().to_string(),
        })
    }

    // ---- Document vault -------------------------------------------------------------

    /// Stores document *metadata* only â€” `filePath` is a reference the
    /// app composes (a device picker path), not an upload this crate
    /// performs.
    pub fn createDocument(
        &mut self,
        id: String,
        title: String,
        documentType: String,
        filePath: String,
        linkedEntityType: Option<String>,
        linkedEntityId: Option<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a document")?;
        let documentType = documentType.trim().parse::<DocumentType>()?;
        let mut document =
            Document::new(id.trim(), title.trim(), documentType, filePath.trim(), Utc::now())?;
        if let (Some(entityType), Some(entityId)) =
            (linkedEntityType.as_deref(), linkedEntityId.as_deref())
        {
            document.link_to(entityType, entityId);
        }
        Ok(self.store().save_document(&document)?)
    }

    // ---- Household finance ------------------------------------------------------------

    pub fn createSharedExpenseEqualSplit(
        &mut self,
        id: String,
        description: String,
        amountMinorUnits: i64,
        paidBy: String,
        participants: Vec<String>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a shared expense")?;
        let expense = SharedExpense::split_equally(
            id.trim(),
            description.trim().to_string(),
            Money::from_minor_units(amountMinorUnits, self.currency),
            paidBy.trim(),
            &participants,
        )?;
        Ok(self.store().save_shared_expense(&expense)?)
    }

    /// `memberIds` and `shareMinorUnits` are two parallel lists, matched
    /// index-by-index: the bridge surface stays flat, while the core
    /// still enforces "shares must sum exactly to the amount."
    pub fn createSharedExpenseCustomSplit(
        &mut self,
        id: String,
        description: String,
        amountMinorUnits: i64,
        paidBy: String,
        memberIds: Vec<String>,
        shareMinorUnits: Vec<i64>,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::RecordTransactions, "create a shared expense")?;
        if memberIds.len() != shareMinorUnits.len() {
            return Err(ApiError::InvalidInput(
                "memberIds and shareMinorUnits must have the same length (they are parallel lists)".into(),
            ));
        }
        let shares = memberIds
            .into_iter()
            .zip(shareMinorUnits.into_iter())
            .map(|(member, minorUnits)| (member, Money::from_minor_units(minorUnits, self.currency)))
            .collect();
        let expense = SharedExpense::new(
            id.trim(),
            description.trim().to_string(),
            Money::from_minor_units(amountMinorUnits, self.currency),
            paidBy.trim(),
            shares,
        )?;
        Ok(self.store().save_shared_expense(&expense)?)
    }

    // ---- Scenarios (what-if simulation) -------------------------------------------------

    pub fn createScenario(&mut self, id: String, name: String) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::ViewFinancials, "create a scenario")?;
        let path = scenario_store::scenario_path(&self.baseDir, &self.dbFilename);
        let mut file = scenario_store::load(&path)?;
        // Upsert: re-creating an id replaces the old (empty, then built
        // up again) scenario rather than erroring, matching how the
        // screens treat re-created items generically.
        file.scenarios.retain(|scenario| scenario.id != id);
        file.scenarios.push(scenario_store::ScenarioRecord {
            id: id.trim().to_string(),
            name: name.trim().to_string(),
            transactions: Vec::new(),
        });
        Ok(scenario_store::save(&path, &file)?)
    }

    /// Applies one hypothetical transaction to a scenario. Validated by
    /// being posted into a fresh clone of the real ledger first â€” a
    /// hypothetical entry is held to the same balance invariants a real
    /// one would be, and only then appended to the sidecar.
    pub fn applyTransactionToScenario(
        &mut self,
        scenarioId: String,
        transactionId: String,
        date: String,
        description: String,
        amountMinorUnits: i64,
        accountId: String,
        categoryAccountId: String,
    ) -> Result<(), ApiError> {
        require_permission_static(self.role, Permission::ViewFinancials, "edit a scenario")?;
        let date = parseDate(&date)?;
        let path = scenario_store::scenario_path(&self.baseDir, &self.dbFilename);
        let mut file = scenario_store::load(&path)?;
        let index = file
            .scenarios
            .iter()
            .position(|scenario| scenario.id == scenarioId)
            .ok_or_else(|| ApiError::NotFound(format!("scenario {scenarioId:?}")))?;

        // Validate exactly what will be applied, before persisting it.
        let transaction = Transaction::new(
            transactionId,
            date,
            description,
            Money::from_minor_units(amountMinorUnits, self.currency),
            AccountId(accountId.clone()),
            AccountId(categoryAccountId.clone()),
        )?;
        let mut scratch = self.ledger()?;
        scratch.post(transaction.into_balanced_entry()?)?;

        file.scenarios[index].transactions.push(scenario_store::ScenarioTransactionRecord {
            id: transaction.id,
            date: date.format("%Y-%m-%d").to_string(),
            description: transaction.description,
            amountMinorUnits: transaction.amount.minor_units(),
            accountId,
            categoryAccountId,
        });
        Ok(scenario_store::save(&path, &file)?)
    }

    /// The scenario's projected balance sheet â€” rebuilt fresh against the
    /// *current* real ledger every call, so it stays honest as the real
    /// books change (see `scenario_store`'s module doc for why).
    pub fn getScenarioPosition(&self, scenarioId: String) -> Result<FinancialPositionSummary, ApiError> {
        let ledger = self.buildScenarioLedger(scenarioId)?;
        let position = ledger.financial_position(self.currency);
        Ok(summary_of_position(position, self.currency))
    }

    /// The difference the scenario makes to one account's balance
    /// (positive = the scenario would end up higher than reality).
    pub fn getScenarioAccountDiff(&self, scenarioId: String, accountId: String) -> Result<i64, ApiError> {
        let baseline = self.ledger()?;
        let baselineBalance = baseline.balance(&AccountId(accountId.clone()), self.currency);
        let scenarioLedger = self.buildScenarioLedger(scenarioId)?;
        let scenarioBalance = scenarioLedger.balance(&AccountId(accountId), self.currency);
        Ok(scenarioBalance.minor_units() - baselineBalance.minor_units())
    }

    pub fn listScenarios(&self) -> Result<Vec<ScenarioSummary>, ApiError> {
        let path = scenario_store::scenario_path(&self.baseDir, &self.dbFilename);
        let file = scenario_store::load(&path)?;
        Ok(file
            .scenarios
            .iter()
            .map(|scenario| ScenarioSummary {
                id: scenario.id.clone(),
                name: scenario.name.clone(),
                transactionCount: scenario.transactions.len() as i64,
            })
            .collect())
    }

    /// Fresh real ledger + every hypothetical transaction this scenario
    /// has stored, replayed through the same posting path. This is the
    /// runtime equivalent of `Scenario::from_ledger` + `apply_transaction`
    /// â€” deliberately done on an owned ledger clone so the real store is
    /// never mutated by what-if planning.
    fn buildScenarioLedger(&self, scenarioId: String) -> Result<Ledger, ApiError> {
        let path = scenario_store::scenario_path(&self.baseDir, &self.dbFilename);
        let file = scenario_store::load(&path)?;
        let scenarioRecord = file
            .scenarios
            .into_iter()
            .find(|scenario| scenario.id == scenarioId)
            .ok_or_else(|| ApiError::NotFound(format!("scenario {scenarioId:?}")))?;

        let mut ledger = self.ledger()?;
        for record in scenarioRecord.transactions {
            let transaction = Transaction::new(
                record.id,
                parseDate(&record.date)?,
                record.description,
                Money::from_minor_units(record.amountMinorUnits, self.currency),
                AccountId(record.accountId),
                AccountId(record.categoryAccountId),
            )?;
            ledger.post(transaction.into_balanced_entry()?)?;
        }
        Ok(ledger)
    }
}

// ---------------------------------------------------------------------------
// Free helpers (pure, no session state)
// ---------------------------------------------------------------------------

fn require_permission_static(role: Role, permission: Permission, actionDescription: &str) -> Result<(), ApiError> {
    if role.can(permission) {
        Ok(())
    } else {
        Err(ApiError::PermissionDenied(format!(
            "role {role:?} is not allowed to {actionDescription}"
        )))
    }
}

fn summary_of_position(position: FinancialPosition, currency: Currency) -> FinancialPositionSummary {
    FinancialPositionSummary {
        currency: currency.as_str().to_string(),
        totalAssetsMinorUnits: position.total_assets.minor_units(),
        totalLiabilitiesMinorUnits: position.total_liabilities.minor_units(),
        totalEquityMinorUnits: position.total_equity.minor_units(),
        unclosedNetIncomeMinorUnits: position.unclosed_net_income.minor_units(),
    }
}

fn summary_of_statement(statement: IncomeStatement, currency: Currency) -> IncomeStatementSummary {
    IncomeStatementSummary {
        currency: currency.as_str().to_string(),
        totalRevenueMinorUnits: statement.total_revenue.minor_units(),
        totalExpensesMinorUnits: statement.total_expenses.minor_units(),
        netIncomeMinorUnits: statement.net_income.minor_units(),
    }
}

fn summarizeCondition(condition: &RuleCondition) -> String {
    match condition {
        RuleCondition::AccountBalanceBelow { threshold, .. } => format!("Falls below {threshold}"),
        RuleCondition::AccountBalanceAbove { threshold, .. } => format!("Rises above {threshold}"),
        RuleCondition::BudgetPercentAtLeast { percent, .. } => format!("Budget used at least {percent:.0}%"),
    }
}

/// The recognition lines both invoices and bills share: Debit the
/// primary account (receivable / expense), Credit the counterpart
/// (revenue / payable) â€” the same two-sided rule `Transaction::
/// into_balanced_entry` applies uniformly to everyday transactions.
fn recognition_lines(debitAccountId: &str, creditAccountId: &str, amount: Money) -> Vec<JournalLine> {
    vec![
        JournalLine { account_id: AccountId(debitAccountId.to_string()), side: EntrySide::Debit(amount) },
        JournalLine { account_id: AccountId(creditAccountId.to_string()), side: EntrySide::Credit(amount) },
    ]
}

/// Replays posted entries into signed per-account balances, using the
/// identical normal-balance signed-delta formula `Ledger::post` uses.
/// `start`/`end` bound the *included* entry dates â€” this is where the
/// date filtering the core's reports deliberately leave open lives.
fn replayedSignedBalances(
    ledger: &Ledger,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
) -> std::collections::BTreeMap<String, i64> {
    let mut balances: std::collections::BTreeMap<String, i64> = Default::default();
    for entry in ledger.posted_entries() {
        let date = entry.date();
        if let Some(start) = start {
            if date < start {
                continue;
            }
        }
        if let Some(end) = end {
            if date > end {
                continue;
            }
        }
        for line in entry.lines() {
            let Some(account) = ledger.account(&line.account_id) else { continue };
            let delta = match (account.account_type.normal_balance(), &line.side) {
                (NormalBalance::Debit, EntrySide::Debit(m)) => m.minor_units(),
                (NormalBalance::Debit, EntrySide::Credit(m)) => -m.minor_units(),
                (NormalBalance::Credit, EntrySide::Credit(m)) => m.minor_units(),
                (NormalBalance::Credit, EntrySide::Debit(m)) => -m.minor_units(),
            };
            *balances.entry(line.account_id.0.clone()).or_insert(0) += delta;
        }
    }
    balances
}

/// Sum of replayed balances across accounts of the given types. A
/// revenue account's replayed balance is *credit-normal signed*, so it
/// reads positive for bookings that increase revenue â€” the same
/// convention the core's own statements use.
fn sumByAccountType(
    ledger: &Ledger,
    balances: &std::collections::BTreeMap<String, i64>,
    accountTypes: &[AccountType],
) -> i64 {
    ledger
        .accounts()
        .filter(|account| accountTypes.contains(&account.account_type))
        .map(|account| balances.get(&account.id.0).copied().unwrap_or(0))
        .sum()
}

/// Reconstructs transactions from posted entries for anomaly detection.
///
/// Journal entries don't store which account was the everyday
/// "category" versus the "money source" â€” that distinction is the
/// `Transaction` convenience layer, not a ledger fact. What *is* a fact
/// is each entry's debit side, so flows are grouped by their debit-side
/// account and magnitude (an entry with multiple debit lines counts
/// once, with its total). Same parameters as the desktop app's inbox:
/// at least 4 entries per group, 3.0 standard deviations, top 3 per
/// group, most severe first.
fn detectLedgerAnomalies(ledger: &Ledger, currency: Currency) -> Vec<Anomaly> {
    let mut byAccount: std::collections::HashMap<String, Vec<Transaction>> = Default::default();
    for entry in ledger.posted_entries() {
        let mut debitTotal = 0i64;
        let mut debitAccount: Option<String> = None;
        for line in entry.lines() {
            if let EntrySide::Debit(money) = &line.side {
                debitTotal += money.minor_units();
                if debitAccount.is_none() {
                    debitAccount = Some(line.account_id.0.clone());
                }
            }
        }
        let (Some(accountKey), true) = (debitAccount, debitTotal != 0) else { continue };
        if let Ok(transaction) = Transaction::new(
            entry.id().to_string(),
            entry.date(),
            entry.description().to_string(),
            Money::from_minor_units(debitTotal, currency),
            AccountId(accountKey.clone()),
            AccountId(accountKey.clone()),
        ) {
            byAccount.entry(accountKey).or_default().push(transaction);
        }
    }

    let mut anomalies = Vec::new();
    for transactions in byAccount.into_values() {
        if transactions.len() < 4 {
            continue;
        }
        let references: Vec<&Transaction> = transactions.iter().collect();
        if let Ok(found) = detect_amount_anomalies(&references, 3.0) {
            let top = found.into_iter().take(3);
            anomalies.extend(top);
        }
    }
    anomalies
}
