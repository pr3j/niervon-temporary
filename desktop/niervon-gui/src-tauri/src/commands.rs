use niervon_core::{
    Account, AccountId, AccountType, Asset, BalancedEntry, BankAccount, Bill, Budget, Currency,
    Customer, Document, Employee, ExchangeRate, Frequency,
    Invoice, InvoiceTemplate, Ledger, Loan, Money, Product,
    RecurringRule, Rule, SavingsGoal,
    Transaction, Vendor,
};
use niervon_storage::Store;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;
use uuid::Uuid;
use chrono::{DateTime, NaiveDate, Utc};
use crate::state::{
    AppState, AppSettings, UserTheme, ThemeColors, NotificationSettings, TraySettings,
    AutoSaveSettings, BackupSettings, GoalSettings, DensitySettings
};

// ===== Disk persistence helpers (real files, never :memory:) =====

fn ensure_data_dir(state: &AppState) -> Result<std::path::PathBuf, String> {
    let dir = state.resolved_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn save_settings_to_disk(state: &AppState) -> Result<(), String> {
    ensure_data_dir(state)?;
    let settings = state.settings.read().clone();
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    atomic_write(&state.settings_path(), json.as_bytes())?;
    Ok(())
}

pub fn save_dismissed_to_disk(state: &AppState) -> Result<(), String> {
    ensure_data_dir(state)?;
    let ids: Vec<String> = state.dismissed_notifications.read().iter().cloned().collect();
    atomic_write(
        &state.dismissed_path(),
        serde_json::to_string_pretty(&ids).map_err(|e| e.to_string())?.as_bytes(),
    )?;
    Ok(())
}

pub fn load_dismissed_from_disk(state: &AppState) -> Result<(), String> {
    let path = state.dismissed_path();
    if !path.exists() {
        return Ok(());
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let ids: Vec<String> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    *state.dismissed_notifications.write() = ids.into_iter().collect();
    Ok(())
}

/// Returns true when a settings file existed and was applied.
pub fn load_settings_from_disk(state: &AppState) -> Result<bool, String> {
    let path = state.settings_path();
    if !path.exists() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut settings: AppSettings = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    // Migrate older installs: ensure both built-in bases exist (never deletes
    // user themes, never changes the active one).
    if !settings.themes.iter().any(|t| t.id == "default-light") {
        settings.themes.push(UserTheme::default_light());
    }
    if !settings.themes.iter().any(|t| t.id == "default-dark") {
        settings.themes.push(UserTheme::default());
    }
    *state.settings.write() = settings;
    let _ = save_settings_to_disk(state);
    Ok(true)
}

fn snapshot_export(state: &AppState) -> ExportData {
    ExportData {
        accounts: state.accounts.read().values().cloned().collect(),
        transactions: state.transactions.read().values().cloned().collect(),
        recurring_rules: state.recurring_rules.read().values().cloned().collect(),
        loans: state.loans.read().values().cloned().collect(),
        assets: state.assets.read().values().cloned().collect(),
        invoices: state.invoices.read().values().cloned().collect(),
        customers: state.customers.read().values().cloned().collect(),
        vendors: state.vendors.read().values().cloned().collect(),
        bills: state.bills.read().values().cloned().collect(),
        budgets: state.budgets.read().values().cloned().collect(),
        invoice_templates: state.invoice_templates.read().values().cloned().collect(),
        // No in-memory exchange-rate / locked-period stores yet (no commands
        // create them); SQLite mirror keeps whatever was saved previously.
        exchange_rates: vec![],
        locked_periods: vec![],
        savings_goals: state.savings_goals.read().values().cloned().collect(),
        bank_accounts: state.bank_accounts.read().values().cloned().collect(),
        employees: state.employees.read().values().cloned().collect(),
        products: state.products.read().values().cloned().collect(),
        documents: state.documents.read().values().cloned().collect(),
        rules: state.rules.read().values().cloned().collect(),
        extra_entries: state.extra_entries.read().clone(),
    }
}

fn restore_from_export(state: &AppState, import: ExportData) {
    *state.accounts.write() = import.accounts.into_iter().map(|a| (a.id.0.clone(), a)).collect();
    *state.transactions.write() = import.transactions.into_iter().map(|t| (t.id.clone(), t)).collect();
    *state.recurring_rules.write() = import.recurring_rules.into_iter().map(|r| (r.id.clone(), r)).collect();
    *state.loans.write() = import.loans.into_iter().map(|l| (l.id.clone(), l)).collect();
    *state.assets.write() = import.assets.into_iter().map(|a| (a.id.clone(), a)).collect();
    *state.invoices.write() = import.invoices.into_iter().map(|i| (i.id.clone(), i)).collect();
    *state.customers.write() = import.customers.into_iter().map(|c| (c.id.clone(), c)).collect();
    *state.vendors.write() = import.vendors.into_iter().map(|v| (v.id.clone(), v)).collect();
    *state.bills.write() = import.bills.into_iter().map(|b| (b.id.clone(), b)).collect();
    *state.budgets.write() = import.budgets.into_iter().map(|b| (b.id.clone(), b)).collect();
    *state.invoice_templates.write() = import.invoice_templates.into_iter().map(|t| (t.id.clone(), t)).collect();
    *state.savings_goals.write() = import.savings_goals.into_iter().map(|g| (g.id.clone(), g)).collect();
    *state.bank_accounts.write() = import.bank_accounts.into_iter().map(|b| (b.id.clone(), b)).collect();
    *state.employees.write() = import.employees.into_iter().map(|e| (e.id.clone(), e)).collect();
    *state.products.write() = import.products.into_iter().map(|p| (p.id.clone(), p)).collect();
    *state.documents.write() = import.documents.into_iter().map(|d| (d.id.clone(), d)).collect();
    *state.rules.write() = import.rules.into_iter().map(|r| (r.id.clone(), r)).collect();
    *state.extra_entries.write() = import.extra_entries;
}

/// Writes data.json + settings.json (atomic) and mirrors the ledger into the
/// SQLite file. data.json is the primary store (exact round-trip of every
/// entity); SQLite is the integrity-checked ledger mirror.
pub fn persist_all_to_disk(state: &AppState) -> Result<String, String> {
    let dir = ensure_data_dir(state)?;
    let export = snapshot_export(state);
    let counts = format!(
        "{} accounts, {} transactions",
        export.accounts.len(),
        export.transactions.len()
    );
    atomic_write(
        &state.data_json_path(),
        serde_json::to_string_pretty(&export).map_err(|e| e.to_string())?.as_bytes(),
    )?;
    save_settings_to_disk(state)?;

    // The SQLite file is a pure mirror rebuilt from state on every save, so
    // start from a fresh file: re-saving into the old one would hit primary
    // keys on journal entries (plain INSERT) and either error or duplicate.
    let db_path = state.db_path();
    let _ = std::fs::remove_file(&db_path);
    let db_str = db_path.to_string_lossy().to_string();
    let mut store = Store::open(&db_str).map_err(|e| e.to_string())?;
    let ledger = state.build_ledger()?;
    for account in ledger.accounts() {
        store.save_account(account).map_err(|e| e.to_string())?;
    }
    for (i, entry) in ledger.posted_entries().iter().enumerate() {
        store.save_posted_entry(entry, (i + 1) as i64).map_err(|e| e.to_string())?;
    }
    for rule in state.recurring_rules.read().values() {
        store.save_recurring_rule(rule).map_err(|e| e.to_string())?;
    }
    for loan in state.loans.read().values() {
        store.save_loan(loan).map_err(|e| e.to_string())?;
    }
    for asset in state.assets.read().values() {
        store.save_asset(asset).map_err(|e| e.to_string())?;
    }
    for invoice in state.invoices.read().values() {
        store.save_invoice(invoice).map_err(|e| e.to_string())?;
    }
    for customer in state.customers.read().values() {
        store.save_customer(customer).map_err(|e| e.to_string())?;
    }
    for vendor in state.vendors.read().values() {
        store.save_vendor(vendor).map_err(|e| e.to_string())?;
    }
    for bill in state.bills.read().values() {
        store.save_bill(bill).map_err(|e| e.to_string())?;
    }
    for t in state.invoice_templates.read().values() {
        store.save_invoice_template(t).map_err(|e| e.to_string())?;
    }
    for g in state.savings_goals.read().values() {
        store.save_savings_goal(g).map_err(|e| e.to_string())?;
    }
    for b in state.bank_accounts.read().values() {
        store.save_bank_account(b).map_err(|e| e.to_string())?;
    }
    for e in state.employees.read().values() {
        store.save_employee(e).map_err(|e| e.to_string())?;
    }
    for p in state.products.read().values() {
        store.save_product(p).map_err(|e| e.to_string())?;
    }
    for b in state.budgets.read().values() {
        store.save_budget(b).map_err(|e| e.to_string())?;
    }
    for d in state.documents.read().values() {
        store.save_document(d).map_err(|e| e.to_string())?;
    }
    for r in state.rules.read().values() {
        store.save_rule(r).map_err(|e| e.to_string())?;
    }
    for rate in export.exchange_rates.iter() {
        store.save_exchange_rate(rate).map_err(|e| e.to_string())?;
    }
    for (year, month) in export.locked_periods.iter() {
        store.save_locked_period(*year, *month).map_err(|e| e.to_string())?;
    }

    {
        let mut settings = state.settings.write();
        settings.auto_save.last_save = Some(Utc::now().to_rfc3339());
    }
    let _ = save_settings_to_disk(state);
    *state.last_auto_save.write() = Some(Utc::now());

    Ok(format!("Saved {} to {}", counts, dir.to_string_lossy()))
}

/// Loads data.json when present (exact restore), else falls back to the
/// SQLite ledger mirror (accounts only, transactions predate the JSON
/// store). Returns a human message; fresh start when neither exists.
pub fn load_all_from_disk(state: &AppState) -> Result<String, String> {
    ensure_data_dir(state)?;
    let _ = load_settings_from_disk(state);
    let _ = load_dismissed_from_disk(state);
    let data_path = state.data_json_path();
    if data_path.exists() {
        let raw = std::fs::read_to_string(&data_path).map_err(|e| e.to_string())?;
        let import: ExportData = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let msg = format!(
            "Restored {} accounts, {} transactions",
            import.accounts.len(),
            import.transactions.len()
        );
        restore_from_export(state, import);
        return Ok(msg);
    }
    let db_path = state.db_path();
    if db_path.exists() {
        let db_str = db_path.to_string_lossy().to_string();
        let store = Store::open(&db_str).map_err(|e| e.to_string())?;
        let ledger = store.load_ledger().map_err(|e| e.to_string())?;
        let n = ledger.accounts().count();
        let mut accounts = state.accounts.write();
        for acc in ledger.accounts() {
            accounts.insert(acc.id.0.clone(), acc.clone());
        }
        return Ok(format!(
            "Restored {n} accounts from ledger mirror (transactions predate JSON store)"
        ));
    }
    Ok("Fresh start, no saved data yet".to_string())
}

// ===== Request/Response Types =====

#[derive(Deserialize)]
pub struct AccountCreateRequest {
    code: String,
    name: String,
    account_type: AccountType,
    parent_id: Option<String>,
}

#[derive(Deserialize)]
pub struct AccountUpdateRequest {
    code: Option<String>,
    name: Option<String>,
    account_type: Option<AccountType>,
    parent_id: Option<String>,
    is_active: Option<bool>,
}

#[derive(Deserialize)]
pub struct TransactionCreateRequest {
    date: String,
    description: String,
    amount_minor_units: i64,
    currency: String,
    account_id: String,
    category_account_id: String,
    notes: Option<String>,
}

#[derive(Deserialize)]
pub struct RecurringRuleCreateRequest {
    id: String,
    description: String,
    amount_minor_units: i64,
    currency: String,
    account_id: String,
    category_account_id: String,
    frequency: String,
    start_date: String,
    end_date: Option<String>,
}

#[derive(Deserialize)]
pub struct ForecastRequest {
    account_id: String,
    currency: String,
    start_date: String,
    end_date: String,
}

#[derive(Serialize)]
pub struct CashFlowForecastResponse {
    account_id: String,
    currency: String,
    points: Vec<ForecastPointResponse>,
}

#[derive(Serialize)]
pub struct ForecastPointResponse {
    date: String,
    balance_minor_units: i64,
    currency: String,
    kind: String,
}

#[derive(Deserialize)]
pub struct LoanCreateRequest {
    id: String,
    principal_minor_units: i64,
    currency: String,
    annual_interest_rate_bps: u32,
    term_months: u32,
}

#[derive(Serialize)]
pub struct LoanPaymentResponse {
    period: u32,
    payment_minor_units: i64,
    currency: String,
    principal_portion_minor_units: i64,
    interest_portion_minor_units: i64,
    remaining_balance_minor_units: i64,
}

#[derive(Deserialize)]
pub struct AssetCreateRequest {
    id: String,
    name: String,
    purchase_cost_minor_units: i64,
    salvage_value_minor_units: i64,
    currency: String,
    useful_life_months: u32,
}

#[derive(Serialize)]
pub struct DepreciationResponse {
    period: u32,
    depreciation_expense_minor_units: i64,
    currency: String,
    accumulated_depreciation_minor_units: i64,
    book_value_minor_units: i64,
}

#[derive(Deserialize)]
pub struct InvoiceCreateRequest {
    id: String,
    customer_id: String,
    amount_minor_units: i64,
    currency: String,
    issue_date: String,
    receivable_account_id: String,
    due_date: Option<String>,
}

#[derive(Deserialize)]
pub struct InvoicePaymentRequest {
    payment_id: String,
    date: String,
    amount_minor_units: i64,
    currency: String,
    cash_account_id: String,
}

#[derive(Deserialize)]
pub struct CustomerCreateRequest {
    id: String,
    name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
}

#[derive(Serialize)]
pub struct FinancialPositionResponse {
    currency: String,
    assets: Vec<StatementLineResponse>,
    liabilities: Vec<StatementLineResponse>,
    equity: Vec<StatementLineResponse>,
    total_assets_minor_units: i64,
    total_liabilities_minor_units: i64,
    total_equity_minor_units: i64,
    unclosed_net_income_minor_units: i64,
}

#[derive(Serialize)]
pub struct StatementLineResponse {
    account_id: String,
    balance_minor_units: i64,
    currency: String,
}

#[derive(Serialize)]
pub struct IncomeStatementResponse {
    currency: String,
    revenue: Vec<StatementLineResponse>,
    expenses: Vec<StatementLineResponse>,
    total_revenue_minor_units: i64,
    total_expenses_minor_units: i64,
    net_income_minor_units: i64,
}

#[derive(Serialize)]
pub struct HealthMetricResponse {
    name: &'static str,
    formula: &'static str,
    inputs: Vec<(&'static str, String)>,
    value: f64,
    engine_version: &'static str,
}

#[derive(Serialize)]
pub struct AnomalyResponse {
    transaction_id: String,
    amount_minor_units: i64,
    z_score: f64,
}

#[derive(Deserialize)]
pub struct ScenarioTransactionRequest {
    date: String,
    description: String,
    amount_minor_units: i64,
    currency: String,
    account_id: String,
    category_account_id: String,
}

#[derive(Serialize)]
pub struct ScenarioResponse {
    name: String,
    checking_balance_minor_units: i64,
    currency: String,
}

#[derive(Serialize)]
pub struct PersistenceResponse {
    success: bool,
    message: String,
}

#[derive(Serialize)]
pub struct SettingsResponse {
    theme: String,
    currency: String,
    language: String,
    date_format: String,
    number_format: String,
    density: DensitySettings,
    notifications: NotificationSettings,
    tray: TraySettings,
    auto_save: AutoSaveSettings,
    backup: BackupSettings,
    goals: GoalSettings,
    themes: Vec<UserTheme>,
    active_theme_id: String,
}

#[derive(Deserialize)]
pub struct SettingsRequest {
    theme: Option<String>,
    currency: Option<String>,
    language: Option<String>,
    date_format: Option<String>,
    number_format: Option<String>,
    density: Option<DensitySettings>,
    notifications: Option<NotificationSettings>,
    tray: Option<TraySettings>,
    auto_save: Option<AutoSaveSettings>,
    backup: Option<BackupSettings>,
    goals: Option<GoalSettings>,
}

#[derive(Serialize)]
pub struct MoneyResponse {
    minor_units: i64,
    currency: String,
}

#[derive(Serialize, Deserialize)]
pub struct ExportData {
    accounts: Vec<Account>,
    transactions: Vec<Transaction>,
    recurring_rules: Vec<RecurringRule>,
    loans: Vec<Loan>,
    assets: Vec<Asset>,
    invoices: Vec<Invoice>,
    customers: Vec<Customer>,
    vendors: Vec<Vendor>,
    bills: Vec<Bill>,
    budgets: Vec<Budget>,
    invoice_templates: Vec<InvoiceTemplate>,
    exchange_rates: Vec<ExchangeRate>,
    locked_periods: Vec<(i32, u32)>,
    savings_goals: Vec<SavingsGoal>,
    bank_accounts: Vec<BankAccount>,
    employees: Vec<Employee>,
    products: Vec<Product>,
    documents: Vec<Document>,
    rules: Vec<Rule>,
    /// Multi-line journal facts (payroll). `default` keeps pre-existing
    /// backups loadable after this field was added.
    #[serde(default)]
    extra_entries: Vec<BalancedEntry>,
}

// ===== Account Commands =====

#[tauri::command]
pub async fn get_accounts(state: State<'_, AppState>) -> Result<Vec<Account>, String> {
    Ok(state.accounts.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_account(
    state: State<'_, AppState>,
    account: AccountCreateRequest,
) -> Result<Account, String> {
    let mut accounts = state.accounts.write();
    let id = AccountId(Uuid::new_v4().to_string());
    let mut new_account = Account::new(id.0.clone(), account.code, account.name, account.account_type);
    if let Some(parent_id) = account.parent_id {
        new_account.parent_id = Some(AccountId(parent_id));
    }
    accounts.insert(id.0.clone(), new_account.clone());
    drop(accounts);
    let _ = persist_all_to_disk(&state);
    Ok(new_account)
}

#[tauri::command]
pub async fn update_account(
    state: State<'_, AppState>,
    id: String,
    account: AccountUpdateRequest,
) -> Result<Account, String> {
    let mut accounts = state.accounts.write();
    let account_id = id;
    let mut acc = accounts.get_mut(&account_id).ok_or("Account not found")?.clone();
    
    if let Some(code) = account.code { acc.code = code; }
    if let Some(name) = account.name { acc.name = name; }
    if let Some(account_type) = account.account_type { acc.account_type = account_type; }
    if let Some(parent_id) = account.parent_id { acc.parent_id = Some(AccountId(parent_id)); }
    if let Some(is_active) = account.is_active { acc.is_active = is_active; }

    accounts.insert(account_id.clone(), acc.clone());
    drop(accounts);
    let _ = persist_all_to_disk(&state);
    Ok(acc)
}

#[tauri::command]
pub async fn delete_account(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.accounts.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Transaction Commands =====

#[tauri::command]
pub async fn get_transactions(state: State<'_, AppState>) -> Result<Vec<Transaction>, String> {
    Ok(state.transactions.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_transaction(
    state: State<'_, AppState>,
    tx: TransactionCreateRequest,
) -> Result<Transaction, String> {
    let mut transactions = state.transactions.write();
    let currency = Currency::new(&tx.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(tx.amount_minor_units, currency);
    
    let new_tx = Transaction::new(
        Uuid::new_v4().to_string(),
        NaiveDate::parse_from_str(&tx.date, "%Y-%m-%d").map_err(|e| e.to_string())?,
        tx.description,
        amount,
        AccountId(tx.account_id),
        AccountId(tx.category_account_id),
    ).map_err(|e| e.to_string())?;
    
    transactions.insert(new_tx.id.clone(), new_tx.clone());
    drop(transactions);
    let _ = persist_all_to_disk(&state);
    Ok(new_tx)
}

#[tauri::command]
pub async fn delete_transaction(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.transactions.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Recurring Commands =====

#[tauri::command]
pub async fn get_recurring_rules(state: State<'_, AppState>) -> Result<Vec<RecurringRule>, String> {
    Ok(state.recurring_rules.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_recurring_rule(
    state: State<'_, AppState>,
    rule: RecurringRuleCreateRequest,
) -> Result<RecurringRule, String> {
    let mut rules = state.recurring_rules.write();
    let currency = Currency::new(&rule.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(rule.amount_minor_units, currency);
    let frequency = rule.frequency.parse::<Frequency>().map_err(|e| e.to_string())?;
    let start_date = NaiveDate::parse_from_str(&rule.start_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    
    let mut new_rule = RecurringRule::new(
        rule.id.clone(),
        rule.description,
        amount,
        AccountId(rule.account_id),
        AccountId(rule.category_account_id),
        frequency,
        start_date,
    ).map_err(|e| e.to_string())?;
    
    if let Some(end_date_str) = rule.end_date {
        let end_date = NaiveDate::parse_from_str(&end_date_str, "%Y-%m-%d").map_err(|e| e.to_string())?;
        new_rule = new_rule.with_end_date(end_date).map_err(|e| e.to_string())?;
    }
    
    rules.insert(new_rule.id.clone(), new_rule.clone());
    drop(rules);
    let _ = persist_all_to_disk(&state);
    Ok(new_rule)
}

#[tauri::command]
pub async fn delete_recurring_rule(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.recurring_rules.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Forecast Commands =====

#[tauri::command]
pub async fn get_cash_flow_forecast(
    state: State<'_, AppState>,
    params: ForecastRequest,
) -> Result<CashFlowForecastResponse, String> {
    let rules = state.recurring_rules.read();
    let ledger = state.build_ledger()?;
    
    let rule_refs: Vec<RecurringRule> = rules.values().cloned().collect();
    
    let forecast = niervon_core::forecast_cash_flow(
        &ledger,
        &AccountId(params.account_id),
        Currency::new(&params.currency).map_err(|e| e.to_string())?,
        &rule_refs,
        NaiveDate::parse_from_str(&params.start_date, "%Y-%m-%d").map_err(|e| e.to_string())?,
        NaiveDate::parse_from_str(&params.end_date, "%Y-%m-%d").map_err(|e| e.to_string())?,
    );
    
    Ok(CashFlowForecastResponse {
        account_id: forecast.account_id.0,
        currency: forecast.currency.as_str().to_string(),
        points: forecast.points.into_iter().map(|p| ForecastPointResponse {
            date: p.date.to_string(),
            balance_minor_units: p.balance.minor_units(),
            currency: p.balance.currency().as_str().to_string(),
            kind: format!("{:?}", p.kind),
        }).collect(),
    })
}

// ===== Loan Commands =====

#[tauri::command]
pub async fn get_loans(state: State<'_, AppState>) -> Result<Vec<Loan>, String> {
    Ok(state.loans.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_loan(
    state: State<'_, AppState>,
    loan: LoanCreateRequest,
) -> Result<Loan, String> {
    let mut loans = state.loans.write();
    let currency = Currency::new(&loan.currency).map_err(|e| e.to_string())?;
    let principal = Money::from_minor_units(loan.principal_minor_units, currency);
    
    let new_loan = Loan::new(
        loan.id.clone(),
        principal,
        loan.annual_interest_rate_bps,
        loan.term_months,
    ).map_err(|e| e.to_string())?;
    
    loans.insert(new_loan.id.clone(), new_loan.clone());
    drop(loans);
    let _ = persist_all_to_disk(&state);
    Ok(new_loan)
}

#[tauri::command]
pub async fn delete_loan(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.loans.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[tauri::command]
pub async fn delete_asset(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.assets.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[tauri::command]
pub async fn get_loan_schedule(state: State<'_, AppState>, loan_id: String) -> Result<Vec<LoanPaymentResponse>, String> {
    let loans = state.loans.read();
    let loan = loans.get(&loan_id).ok_or("Loan not found")?;
    let schedule = loan.amortization_schedule().map_err(|e| e.to_string())?;
    
    Ok(schedule.into_iter().map(|p| LoanPaymentResponse {
        period: p.period,
        payment_minor_units: p.payment.minor_units(),
        currency: p.payment.currency().as_str().to_string(),
        principal_portion_minor_units: p.principal_portion.minor_units(),
        interest_portion_minor_units: p.interest_portion.minor_units(),
        remaining_balance_minor_units: p.remaining_balance.minor_units(),
    }).collect())
}

// ===== Asset Commands =====

#[tauri::command]
pub async fn get_assets(state: State<'_, AppState>) -> Result<Vec<Asset>, String> {
    Ok(state.assets.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_asset(
    state: State<'_, AppState>,
    asset: AssetCreateRequest,
) -> Result<Asset, String> {
    let mut assets = state.assets.write();
    let currency = Currency::new(&asset.currency).map_err(|e| e.to_string())?;
    let purchase_cost = Money::from_minor_units(asset.purchase_cost_minor_units, currency);
    let salvage_value = Money::from_minor_units(asset.salvage_value_minor_units, currency);
    
    let new_asset = Asset::new(
        asset.id.clone(),
        asset.name,
        purchase_cost,
        salvage_value,
        asset.useful_life_months,
    ).map_err(|e| e.to_string())?;
    
    assets.insert(new_asset.id.clone(), new_asset.clone());
    drop(assets);
    let _ = persist_all_to_disk(&state);
    Ok(new_asset)
}

#[tauri::command]
pub async fn get_asset_schedule(state: State<'_, AppState>, asset_id: String) -> Result<Vec<DepreciationResponse>, String> {
    let assets = state.assets.read();
    let asset = assets.get(&asset_id).ok_or("Asset not found")?;
    let schedule = asset.straight_line_schedule().map_err(|e| e.to_string())?;
    
    Ok(schedule.into_iter().map(|e| DepreciationResponse {
        period: e.period,
        depreciation_expense_minor_units: e.depreciation_expense.minor_units(),
        currency: e.depreciation_expense.currency().as_str().to_string(),
        accumulated_depreciation_minor_units: e.accumulated_depreciation.minor_units(),
        book_value_minor_units: e.book_value.minor_units(),
    }).collect())
}

// ===== Invoice Commands =====

#[tauri::command]
pub async fn get_invoices(state: State<'_, AppState>) -> Result<Vec<Invoice>, String> {
    Ok(state.invoices.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_invoice(
    state: State<'_, AppState>,
    invoice: InvoiceCreateRequest,
) -> Result<Invoice, String> {
    let mut invoices = state.invoices.write();
    let currency = Currency::new(&invoice.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(invoice.amount_minor_units, currency);
    let issue_date = NaiveDate::parse_from_str(&invoice.issue_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    
    let mut new_invoice = Invoice::new(
        invoice.id.clone(),
        invoice.customer_id,
        amount,
        issue_date,
        AccountId(invoice.receivable_account_id),
    ).map_err(|e| e.to_string())?;
    
    if let Some(due_date_str) = invoice.due_date {
        let due_date = NaiveDate::parse_from_str(&due_date_str, "%Y-%m-%d").map_err(|e| e.to_string())?;
        new_invoice.due_date = Some(due_date);
    }
    
    invoices.insert(new_invoice.id.clone(), new_invoice.clone());
    drop(invoices);
    let _ = persist_all_to_disk(&state);
    Ok(new_invoice)
}

#[tauri::command]
pub async fn record_invoice_payment(
    state: State<'_, AppState>,
    invoice_id: String,
    payment: InvoicePaymentRequest,
) -> Result<(), String> {
    let mut invoices = state.invoices.write();
    let invoice = invoices.get_mut(&invoice_id).ok_or("Invoice not found")?;
    let currency = Currency::new(&payment.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(payment.amount_minor_units, currency);
    let date = NaiveDate::parse_from_str(&payment.date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    
    let tx = invoice.record_payment(
        payment.payment_id,
        date,
        amount,
        AccountId(payment.cash_account_id),
    ).map_err(|e| e.to_string())?;
    drop(invoices);
    // The payment IS a ledger fact: store it so build_ledger posts it and so
    // it survives restarts via the JSON/SQLite mirror.
    state.transactions.write().insert(tx.id.clone(), tx);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[tauri::command]
pub async fn delete_invoice(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.invoices.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[tauri::command]
pub async fn get_customers(state: State<'_, AppState>) -> Result<Vec<Customer>, String> {
    Ok(state.customers.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_customer(
    state: State<'_, AppState>,
    customer: CustomerCreateRequest,
) -> Result<Customer, String> {
    let mut customers = state.customers.write();
    let new_customer = Customer {
        id: customer.id,
        name: customer.name,
        email: customer.email,
        phone: customer.phone,
        address: customer.address,
    };
    customers.insert(new_customer.id.clone(), new_customer.clone());
    drop(customers);
    let _ = persist_all_to_disk(&state);
    Ok(new_customer)
}

// ===== Budget Commands =====

#[derive(Deserialize)]
pub struct BudgetCreateRequest {
    id: String,
    category_account_id: String,
    amount_minor_units: i64,
    currency: String,
}

#[tauri::command]
pub async fn get_budgets(state: State<'_, AppState>) -> Result<Vec<Budget>, String> {
    Ok(state.budgets.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_budget(
    state: State<'_, AppState>,
    budget: BudgetCreateRequest,
) -> Result<Budget, String> {
    let currency = Currency::new(&budget.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(budget.amount_minor_units, currency);
    let new_budget = Budget::new(budget.id.clone(), AccountId(budget.category_account_id), amount)
        .map_err(|e| e.to_string())?;
    state.budgets.write().insert(new_budget.id.clone(), new_budget.clone());
    let _ = persist_all_to_disk(&state);
    Ok(new_budget)
}

#[tauri::command]
pub async fn delete_budget(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.budgets.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Savings Goal Commands =====

#[derive(Deserialize)]
pub struct SavingsGoalCreateRequest {
    id: String,
    name: String,
    target_minor_units: i64,
    currency: String,
}

#[tauri::command]
pub async fn get_savings_goals(state: State<'_, AppState>) -> Result<Vec<SavingsGoal>, String> {
    Ok(state.savings_goals.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_savings_goal(
    state: State<'_, AppState>,
    goal: SavingsGoalCreateRequest,
) -> Result<SavingsGoal, String> {
    let currency = Currency::new(&goal.currency).map_err(|e| e.to_string())?;
    let target = Money::from_minor_units(goal.target_minor_units, currency);
    let new_goal =
        SavingsGoal::new(goal.id.clone(), goal.name, target).map_err(|e| e.to_string())?;
    state.savings_goals.write().insert(new_goal.id.clone(), new_goal.clone());
    let _ = persist_all_to_disk(&state);
    Ok(new_goal)
}

#[tauri::command]
pub async fn contribute_to_goal(
    state: State<'_, AppState>,
    goal_id: String,
    amount_minor_units: i64,
) -> Result<SavingsGoal, String> {
    let mut goals = state.savings_goals.write();
    let goal = goals.get_mut(&goal_id).ok_or("Savings goal not found")?;
    if amount_minor_units <= 0 {
        return Err("Contribution must be positive".to_string());
    }
    let amount = Money::from_minor_units(amount_minor_units, goal.target.currency());
    goal.current = goal.current.checked_add(&amount).map_err(|e| e.to_string())?;
    let updated = goal.clone();
    drop(goals);
    let _ = persist_all_to_disk(&state);
    Ok(updated)
}

#[tauri::command]
pub async fn delete_savings_goal(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.savings_goals.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Vendor Commands =====

#[derive(Deserialize)]
pub struct VendorCreateRequest {
    id: String,
    name: String,
    email: Option<String>,
    phone: Option<String>,
    address: Option<String>,
}

#[tauri::command]
pub async fn get_vendors(state: State<'_, AppState>) -> Result<Vec<Vendor>, String> {
    Ok(state.vendors.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_vendor(
    state: State<'_, AppState>,
    vendor: VendorCreateRequest,
) -> Result<Vendor, String> {
    let new_vendor = Vendor::new(vendor.id.clone(), vendor.name).map_err(|e| e.to_string())?;
    let mut full = new_vendor;
    full.email = vendor.email;
    full.phone = vendor.phone;
    full.address = vendor.address;
    state.vendors.write().insert(full.id.clone(), full.clone());
    let _ = persist_all_to_disk(&state);
    Ok(full)
}

#[tauri::command]
pub async fn delete_vendor(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.vendors.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Bill Commands =====

#[derive(Deserialize)]
pub struct BillCreateRequest {
    id: String,
    vendor_id: String,
    amount_minor_units: i64,
    currency: String,
    issue_date: String,
    payable_account_id: String,
    due_date: Option<String>,
}

#[derive(Deserialize)]
pub struct BillPaymentRequest {
    payment_id: String,
    date: String,
    amount_minor_units: i64,
    currency: String,
    cash_account_id: String,
}

#[tauri::command]
pub async fn get_bills(state: State<'_, AppState>) -> Result<Vec<Bill>, String> {
    Ok(state.bills.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_bill(
    state: State<'_, AppState>,
    bill: BillCreateRequest,
) -> Result<Bill, String> {
    if !state.vendors.read().contains_key(&bill.vendor_id) {
        return Err(format!("Vendor '{}' does not exist", bill.vendor_id));
    }
    let currency = Currency::new(&bill.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(bill.amount_minor_units, currency);
    let issue_date =
        NaiveDate::parse_from_str(&bill.issue_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let mut new_bill = Bill::new(
        bill.id.clone(),
        bill.vendor_id,
        amount,
        issue_date,
        AccountId(bill.payable_account_id),
    )
    .map_err(|e| e.to_string())?;
    if let Some(due) = bill.due_date {
        new_bill.due_date =
            Some(NaiveDate::parse_from_str(&due, "%Y-%m-%d").map_err(|e| e.to_string())?);
    }
    state.bills.write().insert(new_bill.id.clone(), new_bill.clone());
    let _ = persist_all_to_disk(&state);
    Ok(new_bill)
}

#[tauri::command]
pub async fn delete_bill(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.bills.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[tauri::command]
pub async fn pay_bill(
    state: State<'_, AppState>,
    bill_id: String,
    payment: BillPaymentRequest,
) -> Result<(), String> {
    let tx = {
        let mut bills = state.bills.write();
        let bill = bills.get_mut(&bill_id).ok_or("Bill not found")?;
        let currency = Currency::new(&payment.currency).map_err(|e| e.to_string())?;
        let amount = Money::from_minor_units(payment.amount_minor_units, currency);
        let date =
            NaiveDate::parse_from_str(&payment.date, "%Y-%m-%d").map_err(|e| e.to_string())?;
        bill.record_payment(
            payment.payment_id,
            date,
            amount,
            AccountId(payment.cash_account_id),
        )
        .map_err(|e| e.to_string())?
    };
    // The payment IS a ledger fact: store it so build_ledger posts it and so
    // it survives restarts via the JSON/SQLite mirror.
    state.transactions.write().insert(tx.id.clone(), tx);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

// ===== Employee / Payroll Commands =====

#[derive(Deserialize)]
pub struct EmployeeCreateRequest {
    id: String,
    name: String,
    position: Option<String>,
    salary_minor_units: i64,
    currency: String,
    tax_rate_bps: u32,
}

#[tauri::command]
pub async fn get_employees(state: State<'_, AppState>) -> Result<Vec<Employee>, String> {
    Ok(state.employees.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_employee(
    state: State<'_, AppState>,
    employee: EmployeeCreateRequest,
) -> Result<Employee, String> {
    let currency = Currency::new(&employee.currency).map_err(|e| e.to_string())?;
    let salary = Money::from_minor_units(employee.salary_minor_units, currency);
    let mut new_employee = Employee::new(employee.id.clone(), employee.name, salary, employee.tax_rate_bps)
        .map_err(|e| e.to_string())?;
    new_employee.position = employee.position;
    state.employees.write().insert(new_employee.id.clone(), new_employee.clone());
    let _ = persist_all_to_disk(&state);
    Ok(new_employee)
}

#[tauri::command]
pub async fn delete_employee(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.employees.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[derive(Serialize)]
pub struct PayrollRunResponse {
    entry_id: String,
    date: String,
    gross_minor_units: i64,
    tax_minor_units: i64,
    net_minor_units: i64,
    currency: String,
}

#[derive(Deserialize)]
pub struct PayrollRunRequest {
    employee_id: String,
    date: String,
    salary_expense_account_id: String,
    cash_account_id: String,
    tax_payable_account_id: String,
}

#[tauri::command]
pub async fn run_payroll(
    state: State<'_, AppState>,
    payroll: PayrollRunRequest,
) -> Result<PayrollRunResponse, String> {
    let employee = state
        .employees
        .read()
        .get(&payroll.employee_id)
        .cloned()
        .ok_or("Employee not found")?;
    let date =
        NaiveDate::parse_from_str(&payroll.date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let result = niervon_core::run_payroll(
        &employee,
        Uuid::new_v4().to_string(),
        date,
        AccountId(payroll.salary_expense_account_id),
        AccountId(payroll.cash_account_id),
        AccountId(payroll.tax_payable_account_id),
    )
    .map_err(|e| e.to_string())?;
    // Validate against a scratch ledger first so a bad run never corrupts
    // state: only commit the entry when it posts cleanly.
    {
        let mut scratch = state.build_ledger()?;
        scratch.post(result.entry.clone()).map_err(|e| e.to_string())?;
    }
    let response = PayrollRunResponse {
        entry_id: result.entry.id().to_string(),
        date: result.entry.date().to_string(),
        gross_minor_units: result.gross_pay.minor_units(),
        tax_minor_units: result.tax_withheld.minor_units(),
        net_minor_units: result.net_pay.minor_units(),
        currency: result.gross_pay.currency().as_str().to_string(),
    };
    state.extra_entries.write().push(result.entry);
    let _ = persist_all_to_disk(&state);
    Ok(response)
}

// ===== Invoice Template Commands =====

#[derive(Deserialize)]
pub struct InvoiceTemplateCreateRequest {
    id: String,
    customer_id: String,
    amount_minor_units: i64,
    currency: String,
    receivable_account_id: String,
    frequency: String,
    start_date: String,
    end_date: Option<String>,
}

#[tauri::command]
pub async fn get_invoice_templates(state: State<'_, AppState>) -> Result<Vec<InvoiceTemplate>, String> {
    Ok(state.invoice_templates.read().values().cloned().collect())
}

#[tauri::command]
pub async fn create_invoice_template(
    state: State<'_, AppState>,
    template: InvoiceTemplateCreateRequest,
) -> Result<InvoiceTemplate, String> {
    let currency = Currency::new(&template.currency).map_err(|e| e.to_string())?;
    let amount = Money::from_minor_units(template.amount_minor_units, currency);
    let frequency = template.frequency.parse::<Frequency>().map_err(|e| e.to_string())?;
    let start_date =
        NaiveDate::parse_from_str(&template.start_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let mut new_template = InvoiceTemplate::new(
        template.id.clone(),
        template.customer_id,
        amount,
        AccountId(template.receivable_account_id),
        frequency,
        start_date,
    )
    .map_err(|e| e.to_string())?;
    if let Some(end) = template.end_date {
        new_template.end_date =
            Some(NaiveDate::parse_from_str(&end, "%Y-%m-%d").map_err(|e| e.to_string())?);
    }
    state
        .invoice_templates
        .write()
        .insert(new_template.id.clone(), new_template.clone());
    let _ = persist_all_to_disk(&state);
    Ok(new_template)
}

#[tauri::command]
pub async fn delete_invoice_template(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.invoice_templates.write().remove(&id);
    let _ = persist_all_to_disk(&state);
    Ok(())
}

#[tauri::command]
pub async fn generate_invoices(
    state: State<'_, AppState>,
    template_id: String,
    through_date: String,
) -> Result<Vec<String>, String> {
    let template = state
        .invoice_templates
        .read()
        .get(&template_id)
        .cloned()
        .ok_or("Invoice template not found")?;
    let through =
        NaiveDate::parse_from_str(&through_date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    let generated = template.generate_invoices_through(through).map_err(|e| e.to_string())?;
    // Idempotent: deterministic `{template}-{date}` ids insert only when absent.
    let mut ids = Vec::new();
    {
        let mut invoices = state.invoices.write();
        for invoice in generated {
            if !invoices.contains_key(&invoice.id) {
                ids.push(invoice.id.clone());
                invoices.insert(invoice.id.clone(), invoice);
            }
        }
    }
    let _ = persist_all_to_disk(&state);
    Ok(ids)
}

// ===== Budget Progress + Journal =====

#[derive(Serialize)]
pub struct BudgetProgressResponse {
    budget_id: String,
    spent_minor_units: i64,
    budgeted_minor_units: i64,
    currency: String,
    ratio: f64,
    remaining_minor_units: i64,
    over_budget: bool,
}

#[tauri::command]
pub async fn get_budget_progress(
    state: State<'_, AppState>,
    budget_id: String,
) -> Result<BudgetProgressResponse, String> {
    let budget = state
        .budgets
        .read()
        .get(&budget_id)
        .cloned()
        .ok_or("Budget not found")?;
    let ledger = state.build_ledger()?;
    let spent = ledger.balance(&budget.category_account_id, budget.amount.currency());
    let remaining = budget.remaining(&ledger).map_err(|e| e.to_string())?;
    Ok(BudgetProgressResponse {
        budget_id: budget.id.clone(),
        spent_minor_units: spent.minor_units(),
        budgeted_minor_units: budget.amount.minor_units(),
        currency: budget.amount.currency().as_str().to_string(),
        ratio: budget.progress(&ledger).value,
        remaining_minor_units: remaining.minor_units(),
        over_budget: budget.is_over_budget(&ledger),
    })
}

#[derive(Serialize)]
pub struct JournalLineResponse {
    account_id: String,
    side: String,
    minor_units: i64,
    currency: String,
}

#[derive(Serialize)]
pub struct JournalEntryResponse {
    id: String,
    date: String,
    description: String,
    reference: Option<String>,
    lines: Vec<JournalLineResponse>,
}

/// Full double-entry journal: every posted fact (transactions + payroll),
/// newest first. Powers payroll history and any future audit view.
#[tauri::command]
pub async fn get_journal(state: State<'_, AppState>) -> Result<Vec<JournalEntryResponse>, String> {
    let ledger = state.build_ledger()?;
    let mut entries: Vec<JournalEntryResponse> = ledger
        .posted_entries()
        .iter()
        .map(|e| JournalEntryResponse {
            id: e.id().to_string(),
            date: e.date().to_string(),
            description: e.description().to_string(),
            reference: e.reference().map(|s| s.to_string()),
            lines: e
                .lines()
                .iter()
                .map(|l| {
                    let (side, money) = match l.side {
                        niervon_core::EntrySide::Debit(m) => ("Debit", m),
                        niervon_core::EntrySide::Credit(m) => ("Credit", m),
                    };
                    JournalLineResponse {
                        account_id: l.account_id.0.clone(),
                        side: side.to_string(),
                        minor_units: money.minor_units(),
                        currency: money.currency().as_str().to_string(),
                    }
                })
                .collect(),
        })
        .collect();
    entries.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(entries)
}

// ===== Report Commands =====

#[tauri::command]
pub async fn get_financial_position(
    state: State<'_, AppState>,
    currency: String,
) -> Result<FinancialPositionResponse, String> {
    let ledger = state.build_ledger()?;
    let cur = Currency::new(&currency).map_err(|e| e.to_string())?;
    let pos = ledger.financial_position(cur);
    
    Ok(FinancialPositionResponse {
        currency: pos.currency.as_str().to_string(),
        assets: pos.assets.into_iter().map(|l| StatementLineResponse {
            account_id: l.account_id.0,
            balance_minor_units: l.balance.minor_units(),
            currency: l.balance.currency().as_str().to_string(),
        }).collect(),
        liabilities: pos.liabilities.into_iter().map(|l| StatementLineResponse {
            account_id: l.account_id.0,
            balance_minor_units: l.balance.minor_units(),
            currency: l.balance.currency().as_str().to_string(),
        }).collect(),
        equity: pos.equity.into_iter().map(|l| StatementLineResponse {
            account_id: l.account_id.0,
            balance_minor_units: l.balance.minor_units(),
            currency: l.balance.currency().as_str().to_string(),
        }).collect(),
        total_assets_minor_units: pos.total_assets.minor_units(),
        total_liabilities_minor_units: pos.total_liabilities.minor_units(),
        total_equity_minor_units: pos.total_equity.minor_units(),
        unclosed_net_income_minor_units: pos.unclosed_net_income.minor_units(),
    })
}

#[tauri::command]
pub async fn get_income_statement(
    state: State<'_, AppState>,
    currency: String,
) -> Result<IncomeStatementResponse, String> {
    let ledger = state.build_ledger()?;
    let cur = Currency::new(&currency).map_err(|e| e.to_string())?;
    let stmt = ledger.income_statement(cur);
    
    Ok(IncomeStatementResponse {
        currency: stmt.currency.as_str().to_string(),
        revenue: stmt.revenue.into_iter().map(|l| StatementLineResponse {
            account_id: l.account_id.0,
            balance_minor_units: l.balance.minor_units(),
            currency: l.balance.currency().as_str().to_string(),
        }).collect(),
        expenses: stmt.expenses.into_iter().map(|l| StatementLineResponse {
            account_id: l.account_id.0,
            balance_minor_units: l.balance.minor_units(),
            currency: l.balance.currency().as_str().to_string(),
        }).collect(),
        total_revenue_minor_units: stmt.total_revenue.minor_units(),
        total_expenses_minor_units: stmt.total_expenses.minor_units(),
        net_income_minor_units: stmt.net_income.minor_units(),
    })
}

#[tauri::command]
pub async fn get_health_metrics(
    state: State<'_, AppState>,
    currency: String,
) -> Result<Vec<HealthMetricResponse>, String> {
    let ledger = state.build_ledger()?;
    let cur = Currency::new(&currency).map_err(|e| e.to_string())?;
    let pos = ledger.financial_position(cur);
    let inc = ledger.income_statement(cur);
    // Liquid holdings: first asset account if the user has one, else total
    // assets. No hardcoded account ids.
    let liquid = state
        .accounts
        .read()
        .values()
        .find(|a| matches!(a.account_type, AccountType::Asset))
        .map(|a| ledger.balance(&a.id, cur))
        .unwrap_or(pos.total_assets);
    // Monthly burn from the user's own recurring rules (outflows only).
    // When the user configured no rules there is no honest burn figure, so
    // the liquidity metric is omitted instead of fabricated.
    let mut monthly_burn_minor: i64 = 0;
    for rule in state.recurring_rules.read().values() {
        let outflow = rule.amount.minor_units().min(0).abs();
        monthly_burn_minor += match rule.frequency {
            Frequency::Monthly => outflow,
            Frequency::Weekly => outflow * 52 / 12,
            Frequency::Yearly => outflow / 12,
        };
    }

    let mut metrics = Vec::new();
    
    if let Ok(m) = niervon_core::debt_to_asset_ratio(&pos) {
        metrics.push(HealthMetricResponse {
            name: m.name,
            formula: m.formula,
            inputs: m.inputs,
            value: m.value,
            engine_version: m.engine_version,
        });
    }
    
    if let Ok(m) = niervon_core::savings_rate(&inc) {
        metrics.push(HealthMetricResponse {
            name: m.name,
            formula: m.formula,
            inputs: m.inputs,
            value: m.value,
            engine_version: m.engine_version,
        });
    }
    
    if monthly_burn_minor > 0 {
        let monthly_expense = Money::from_minor_units(monthly_burn_minor, cur);
        if let Ok(m) = niervon_core::liquidity_months(liquid, monthly_expense) {
            metrics.push(HealthMetricResponse {
                name: m.name,
                formula: m.formula,
                inputs: m.inputs,
                value: m.value,
                engine_version: m.engine_version,
            });
        }
    }
    
    Ok(metrics)
}

// ===== Anomaly Commands =====

#[tauri::command]
pub async fn detect_anomalies(
    state: State<'_, AppState>,
    category_account_id: String,
    threshold: f64,
) -> Result<Vec<AnomalyResponse>, String> {
    let transactions = state.transactions.read();
    let cat_id = AccountId(category_account_id);
    let txs: Vec<&Transaction> = transactions.values()
        .filter(|t| t.category_account_id == cat_id)
        .collect();
    let anomalies = niervon_core::detect_amount_anomalies(&txs, threshold).map_err(|e| e.to_string())?;
    
    Ok(anomalies.into_iter().map(|a| AnomalyResponse {
        transaction_id: a.transaction_id,
        amount_minor_units: a.amount_minor_units,
        z_score: a.z_score,
    }).collect())
}

// ===== Scenario Commands =====

#[tauri::command]
pub async fn run_scenario(
    state: State<'_, AppState>,
    name: String,
    transactions: Vec<ScenarioTransactionRequest>,
) -> Result<ScenarioResponse, String> {
    let ledger = state.build_ledger()?;
    let mut scenario = niervon_core::Scenario::from_ledger(name.clone(), &ledger);
    
    for tx in transactions {
        let currency = Currency::new(&tx.currency).map_err(|e| e.to_string())?;
        let amount = Money::from_minor_units(tx.amount_minor_units, currency);
        let transaction = Transaction::new(
            &format!("scenario-{}", Uuid::new_v4()),
            NaiveDate::parse_from_str(&tx.date, "%Y-%m-%d").map_err(|e| e.to_string())?,
            &tx.description,
            amount,
            AccountId(tx.account_id),
            AccountId(tx.category_account_id),
        ).map_err(|e| e.to_string())?;
        
        scenario.apply_transaction(&transaction).map_err(|e| e.to_string())?;
    }
    
    let checking_balance = scenario.balance(&AccountId("checking".to_string()), Currency::new("USD").unwrap());
    
    Ok(ScenarioResponse {
        name,
        checking_balance_minor_units: checking_balance.minor_units(),
        currency: checking_balance.currency().as_str().to_string(),
    })
}

// ===== Persistence Commands =====

#[tauri::command]
pub async fn persist_to_sqlite(state: State<'_, AppState>) -> Result<PersistenceResponse, String> {
    let msg = persist_all_to_disk(&state)?;
    Ok(PersistenceResponse { success: true, message: msg })
}

#[tauri::command]
pub async fn load_from_sqlite(state: State<'_, AppState>) -> Result<PersistenceResponse, String> {
    let msg = load_all_from_disk(&state)?;
    Ok(PersistenceResponse { success: true, message: msg })
}

// ===== Migration Commands =====

#[tauri::command]
pub async fn migrate_from_finwise(state: State<'_, AppState>, json_data: String) -> Result<PersistenceResponse, String> {
    // Accepts our own backup format (ExportData JSON). True legacy-Finwise
    // migration (18-section localStorage blobs via niervon-migrate) is wired
    // in the backup/restore batch, this no longer fakes success.
    let import: ExportData = serde_json::from_str(&json_data).map_err(|e| {
        format!("Unrecognized backup format (expected Niervon ExportData JSON): {e}")
    })?;
    let msg = format!(
        "Migrated {} accounts, {} transactions",
        import.accounts.len(),
        import.transactions.len()
    );
    restore_from_export(&state, import);
    let _ = persist_all_to_disk(&state);
    Ok(PersistenceResponse { success: true, message: msg })
}

#[tauri::command]
pub async fn export_data(state: State<'_, AppState>) -> Result<String, String> {
    let export = snapshot_export(&state);
    serde_json::to_string_pretty(&export).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_data(state: State<'_, AppState>, json_data: String) -> Result<PersistenceResponse, String> {
    let import: ExportData = serde_json::from_str(&json_data).map_err(|e| e.to_string())?;
    restore_from_export(&state, import);
    let msg = persist_all_to_disk(&state).unwrap_or_else(|e| format!("Imported (disk write failed: {e})"));
    Ok(PersistenceResponse { success: true, message: format!("Data imported successfully. {msg}") })
}

// ===== Settings Commands =====

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<SettingsResponse, String> {
    let settings = state.settings.read();
    Ok(SettingsResponse {
        theme: settings.theme.clone(),
        currency: settings.currency.clone(),
        language: settings.language.clone(),
        date_format: settings.date_format.clone(),
        number_format: settings.number_format.clone(),
        density: settings.density.clone(),
        notifications: settings.notifications.clone(),
        tray: settings.tray.clone(),
        auto_save: settings.auto_save.clone(),
        backup: settings.backup.clone(),
        goals: settings.goals.clone(),
        themes: settings.themes.clone(),
        active_theme_id: settings.active_theme_id.clone(),
    })
}

#[tauri::command]
pub async fn save_settings(state: State<'_, AppState>, settings: SettingsRequest) -> Result<(), String> {
    let mut s = state.settings.write();
    if let Some(theme) = settings.theme { s.theme = theme; }
    if let Some(currency) = settings.currency { s.currency = currency; }
    if let Some(language) = settings.language { s.language = language; }
    if let Some(date_format) = settings.date_format { s.date_format = date_format; }
    if let Some(number_format) = settings.number_format { s.number_format = number_format; }
    if let Some(density) = settings.density { s.density = density; }
    if let Some(notifications) = settings.notifications { s.notifications = notifications; }
    if let Some(tray) = settings.tray { s.tray = tray; }
    if let Some(auto_save) = settings.auto_save { s.auto_save = auto_save; }
    if let Some(backup) = settings.backup { s.backup = backup; }
    if let Some(goals) = settings.goals { s.goals = goals; }
    s.last_updated = Utc::now().to_rfc3339();
    drop(s);
    save_settings_to_disk(&state)?;
    Ok(())
}



    // ===== Theme Commands =====

#[tauri::command]
pub async fn get_themes(state: State<'_, AppState>) -> Result<Vec<UserTheme>, String> {
    let settings = state.settings.read();
    Ok(settings.themes.clone())
}

#[tauri::command]
pub async fn create_theme(state: State<'_, AppState>, theme: UserTheme) -> Result<UserTheme, String> {
    {
        let mut settings = state.settings.write();
        settings.themes.push(theme.clone());
        settings.last_updated = Utc::now().to_rfc3339();
    }
    save_settings_to_disk(&state)?;
    Ok(theme)
}

#[tauri::command]
pub async fn update_theme(state: State<'_, AppState>, theme: UserTheme) -> Result<UserTheme, String> {
    let mut settings = state.settings.write();
    let found = if let Some(index) = settings.themes.iter().position(|t| t.id == theme.id) {
        settings.themes[index] = theme.clone();
        settings.themes[index].updated_at = Utc::now().to_rfc3339();
        settings.last_updated = Utc::now().to_rfc3339();
        true
    } else {
        false
    };
    drop(settings);
    if found {
        save_settings_to_disk(&state)?;
        Ok(theme)
    } else {
        Err("Theme not found".to_string())
    }
}

#[tauri::command]
pub async fn delete_theme(state: State<'_, AppState>, theme_id: String) -> Result<(), String> {
    {
        let mut settings = state.settings.write();
        settings.themes.retain(|t| t.id != theme_id);
        if settings.active_theme_id == theme_id {
            settings.active_theme_id = settings.themes.first().map(|t| t.id.clone()).unwrap_or_default();
        }
        settings.last_updated = Utc::now().to_rfc3339();
    }
    save_settings_to_disk(&state)?;
    Ok(())
}

#[tauri::command]
pub async fn set_active_theme(state: State<'_, AppState>, theme_id: String) -> Result<(), String> {
    let found = {
        let mut settings = state.settings.write();
        if settings.themes.iter().any(|t| t.id == theme_id) {
            settings.active_theme_id = theme_id;
            settings.last_updated = Utc::now().to_rfc3339();
            true
        } else {
            false
        }
    };
    if found {
        save_settings_to_disk(&state)?;
        Ok(())
    } else {
        Err("Theme not found".to_string())
    }
}

#[tauri::command]
pub async fn export_theme(state: State<'_, AppState>, theme_id: String) -> Result<String, String> {
    let settings = state.settings.read();
    if let Some(theme) = settings.themes.iter().find(|t| t.id == theme_id) {
        serde_json::to_string_pretty(theme).map_err(|e| e.to_string())
    } else {
        Err("Theme not found".to_string())
    }
}

#[tauri::command]
pub async fn import_theme(state: State<'_, AppState>, theme_json: String) -> Result<UserTheme, String> {
    let mut theme: UserTheme = serde_json::from_str(&theme_json).map_err(|e| e.to_string())?;
    let mut settings = state.settings.write();
    if settings.themes.iter().any(|t| t.id == theme.id) {
        theme.id = Uuid::new_v4().to_string();
    }
    theme.created_at = Utc::now().to_rfc3339();
    theme.updated_at = Utc::now().to_rfc3339();
    settings.themes.push(theme.clone());
    settings.last_updated = Utc::now().to_rfc3339();
    drop(settings);
    save_settings_to_disk(&state)?;
    Ok(theme)
}

// ===== Backup/Restore Commands =====

#[tauri::command]
pub async fn create_backup(state: State<'_, AppState>) -> Result<String, String> {
    let export = snapshot_export(&state);
    let mut backup = serde_json::to_string_pretty(&export).map_err(|e| e.to_string())?;
    
    // Add settings to backup
    let settings = state.settings.read();
    let mut full_backup = serde_json::json!({
        "data": serde_json::from_str::<serde_json::Value>(&backup).unwrap(),
        "settings": *settings,
        "version": "1.0",
        "created_at": Utc::now().to_rfc3339(),
    });
    serde_json::to_string_pretty(&full_backup).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_backup(state: State<'_, AppState>, backup_json: String) -> Result<PersistenceResponse, String> {
    let full_backup: serde_json::Value = serde_json::from_str(&backup_json).map_err(|e| e.to_string())?;
    
if let Some(data) = full_backup.get("data") {
        let import: ExportData = serde_json::from_value(data.clone()).map_err(|e| e.to_string())?;
        *state.accounts.write() = import.accounts.into_iter().map(|a| (a.id.0.clone(), a)).collect();
        *state.transactions.write() = import.transactions.into_iter().map(|t| (t.id.clone(), t)).collect();
        *state.recurring_rules.write() = import.recurring_rules.into_iter().map(|r| (r.id.clone(), r)).collect();
        *state.loans.write() = import.loans.into_iter().map(|l| (l.id.clone(), l)).collect();
        *state.assets.write() = import.assets.into_iter().map(|a| (a.id.clone(), a)).collect();
        *state.invoices.write() = import.invoices.into_iter().map(|i| (i.id.clone(), i)).collect();
        *state.customers.write() = import.customers.into_iter().map(|c| (c.id.clone(), c)).collect();
        *state.vendors.write() = import.vendors.into_iter().map(|v| (v.id.clone(), v)).collect();
        *state.bills.write() = import.bills.into_iter().map(|b| (b.id.clone(), b)).collect();
        *state.budgets.write() = import.budgets.into_iter().map(|b| (b.id.clone(), b)).collect();
        *state.invoice_templates.write() = import.invoice_templates.into_iter().map(|t| (t.id.clone(), t)).collect();
        *state.savings_goals.write() = import.savings_goals.into_iter().map(|g| (g.id.clone(), g)).collect();
        *state.bank_accounts.write() = import.bank_accounts.into_iter().map(|b| (b.id.clone(), b)).collect();
        *state.employees.write() = import.employees.into_iter().map(|e| (e.id.clone(), e)).collect();
        *state.products.write() = import.products.into_iter().map(|p| (p.id.clone(), p)).collect();
        *state.documents.write() = import.documents.into_iter().map(|d| (d.id.clone(), d)).collect();
        *state.rules.write() = import.rules.into_iter().map(|r| (r.id.clone(), r)).collect();
    }
    
    if let Some(settings) = full_backup.get("settings") {
        let settings: AppSettings = serde_json::from_value(settings.clone()).map_err(|e| e.to_string())?;
        *state.settings.write() = settings;
    }

    let _ = persist_all_to_disk(&state);
    Ok(PersistenceResponse { success: true, message: "Backup restored successfully".to_string() })
}

// ===== Notification/Suggestions Commands =====

#[derive(Serialize)]
pub struct NotificationResponse {
    id: String,
    title: String,
    message: String,
    kind: String, // "warning" | "info" | "suggestion" | "success"
    created_at: String,
    read: bool,
    action: Option<String>,
    /// Machine-readable template id; the UI renders localized copy from it.
    code: String,
    /// Positional template arguments (money as minor units + currency code).
    params: Vec<String>,
}

/// Stable derived notifications. Ids embed kind + entity (+ date where the
/// fact recurs), so dismissing one survives restarts via dismissed.json.
/// Nothing here is fabricated: every item traces to ledger/state facts.
#[tauri::command]
pub async fn get_notifications(state: State<'_, AppState>) -> Result<Vec<NotificationResponse>, String> {
    let cfg = state.settings.read().notifications.clone();
    if !cfg.enabled {
        return Ok(vec![]);
    }
    let dismissed = state.dismissed_notifications.read().clone();
    let now = Utc::now();
    let today = now.date_naive();
    let mut out: Vec<NotificationResponse> = Vec::new();
    let mut push = |id: String,
                    title: &str,
                    message: String,
                    kind: &str,
                    action: Option<String>,
                    code: &str,
                    params: Vec<String>| {
        if !dismissed.contains(&id) && out.len() < 20 {
            out.push(NotificationResponse {
                id,
                title: title.to_string(),
                message,
                kind: kind.to_string(),
                created_at: now.to_rfc3339(),
                read: false,
                action,
                code: code.to_string(),
                params,
            });
        }
    };

    let ledger = state.build_ledger()?;
    let currency = Currency::new(&state.settings.read().currency).unwrap_or(Currency::new("USD").unwrap());

    // 1. Low balances on asset accounts.
    let scale = 10f64.powi(currency.minor_unit_decimals() as i32);
    for account in state.accounts.read().values() {
        if !matches!(account.account_type, AccountType::Asset) || !account.is_active {
            continue;
        }
        let balance = ledger.balance(&account.id, currency);
        let major = balance.minor_units() as f64 / scale;
        if major < cfg.low_balance_threshold {
            let threshold_minor = (cfg.low_balance_threshold * scale).round() as i64;
            push(
                format!("low-balance:{}", account.id.0),
                "Low balance",
                format!("{} is at {} (below {})", account.name, balance, cfg.low_balance_threshold),
                "warning",
                Some("navigate:/accounts".to_string()),
                "lowBalance",
                vec![
                    account.name.clone(),
                    balance.minor_units().to_string(),
                    currency.as_str().to_string(),
                    threshold_minor.to_string(),
                ],
            );
        }
    }

    // 2. Upcoming recurring outflows due within the configured window.
    if cfg.upcoming_bills_days > 0 {
        let horizon = today + chrono::Duration::days(cfg.upcoming_bills_days as i64);
        for rule in state.recurring_rules.read().values() {
            if rule.amount.minor_units() >= 0 {
                continue;
            }
            let mut upcoming: Vec<NaiveDate> = rule
                .occurrences_through(horizon)
                .into_iter()
                .filter(|d| *d >= today)
                .collect();
            upcoming.sort();
            if let Some(next) = upcoming.first() {
                push(
                    format!("upcoming:{}:{}", rule.id, next),
                    "Upcoming bill",
                    format!("{} of {} due {}", rule.description, rule.amount, next),
                    "info",
                    Some("navigate:/recurring".to_string()),
                    "upcomingBill",
                    vec![
                        rule.description.clone(),
                        rule.amount.minor_units().abs().to_string(),
                        rule.amount.currency().as_str().to_string(),
                        next.to_string(),
                    ],
                );
            }
        }
    }

    // 3. Over-budget categories (only when the user configured budgets).
    if cfg.budget_warnings {
        for budget in state.budgets.read().values() {
            if budget.is_over_budget(&ledger) {
                let spent = ledger.balance(&budget.category_account_id, budget.amount.currency());
                push(
                    format!("over-budget:{}", budget.id),
                    "Over budget",
                    format!("Spent {} of budgeted {}", spent, budget.amount),
                    "warning",
                    Some("navigate:/reports".to_string()),
                    "overBudget",
                    vec![
                        spent.minor_units().to_string(),
                        budget.amount.minor_units().to_string(),
                        budget.amount.currency().as_str().to_string(),
                    ],
                );
            }
        }
    }

    // 4. Statistical anomalies (only when enabled and enough history exists).
    if cfg.anomaly_detection {
        use std::collections::HashMap as Map;
        let txs = state.transactions.read();
        let mut by_category: Map<String, Vec<&Transaction>> = Map::new();
        for tx in txs.values() {
            by_category.entry(tx.category_account_id.0.clone()).or_default().push(tx);
        }
        for txs_in_cat in by_category.values() {
            if txs_in_cat.len() < 4 {
                continue;
            }
            if let Ok(found) = niervon_core::detect_amount_anomalies(txs_in_cat, 3.0) {
                for a in found.into_iter().take(3) {
                    push(
                        format!("anomaly:{}", a.transaction_id),
                        "Unusual transaction",
                        format!("Transaction {} is {:.1}σ from its category mean", a.transaction_id, a.z_score.abs()),
                        "warning",
                        Some("navigate:/transactions".to_string()),
                        "anomaly",
                        vec![a.transaction_id.to_string(), format!("{:.1}", a.z_score.abs())],
                    );
                }
            }
        }
    }

    Ok(out)
}

#[tauri::command]
pub async fn mark_notification_read(state: State<'_, AppState>, notification_id: String) -> Result<(), String> {
    state.dismissed_notifications.write().insert(notification_id);
    save_dismissed_to_disk(&state)?;
    Ok(())
}

// ===== Auto-save Commands =====

#[tauri::command]
pub async fn trigger_auto_save(state: State<'_, AppState>) -> Result<PersistenceResponse, String> {
    if !state.settings.read().auto_save.enabled {
        return Ok(PersistenceResponse { success: false, message: "Auto-save is disabled".to_string() });
    }

    let msg = persist_all_to_disk(&state)?;
    Ok(PersistenceResponse { success: true, message: format!("Auto-save completed. {msg}") })
}

#[tauri::command]
pub async fn get_auto_save_status(state: State<'_, AppState>) -> Result<AutoSaveSettings, String> {
    let settings = state.settings.read();
    Ok(settings.auto_save.clone())
}

// ===== Tray Commands =====

#[tauri::command]
pub async fn set_tray_settings(state: State<'_, AppState>, tray_settings: TraySettings) -> Result<(), String> {
    {
        let mut settings = state.settings.write();
        settings.tray = tray_settings.clone();
        settings.last_updated = Utc::now().to_rfc3339();
    }
    save_settings_to_disk(&state)?;
    // Apply OS-level autostart immediately so the toggles take effect
    // without a restart.
    apply_autostart(tray_settings.run_at_startup, tray_settings.run_at_startup_in_tray);
    Ok(())
}

/// Synchronizes the OS autostart entry with the user's flags, per platform:
/// Windows uses the HKCU Run key through the native registry API (no
/// subprocess to silently fail, no quoting edge cases), Linux writes a
/// .desktop entry to ~/.config/autostart, and macOS writes a LaunchAgent
/// plist. The entry only exists while run_at_startup is on; `--minimized`
/// is appended when in_tray is also on. Best-effort: failures are logged
/// but never propagated.
pub fn apply_autostart(run_at_startup: bool, in_tray: bool) {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
        };

        const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
        const VALUE_NAME: &str = "Niervon";

        let wide = |s: &str| -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        };

        if !run_at_startup {
            // Deleting from a key we cannot even open is fine to ignore: the
            // entry cannot exist in that case.
            unsafe {
                let mut hkey = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(wide(RUN_SUBKEY).as_ptr()),
                    None,
                    KEY_READ | KEY_WRITE,
                    &mut hkey,
                ) == ERROR_SUCCESS
                {
                    let err = RegDeleteValueW(hkey, PCWSTR(wide(VALUE_NAME).as_ptr()));
                    if err != ERROR_SUCCESS && err != ERROR_FILE_NOT_FOUND {
                        eprintln!("Niervon autostart: RegDeleteValueW failed: {err:?}");
                    }
                    let _ = RegCloseKey(hkey);
                }
            }
            return;
        }

        let exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        if exe.is_empty() {
            eprintln!("Niervon autostart: could not resolve current_exe");
            return;
        }
        let value = if in_tray {
            format!("\"{exe}\" --minimized")
        } else {
            format!("\"{exe}\"")
        };

        unsafe {
            let mut hkey = HKEY::default();
            let err = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide(RUN_SUBKEY).as_ptr()),
                None,
                KEY_READ | KEY_WRITE,
                &mut hkey,
            );
            if err != ERROR_SUCCESS {
                eprintln!("Niervon autostart: RegOpenKeyExW failed: {err:?}");
                return;
            }
            // REG_SZ payload is UTF-16 with a NUL terminator.
            let mut data: Vec<u16> = value.encode_utf16().collect();
            data.push(0);
            let bytes: Vec<u8> = data.iter().flat_map(|w| w.to_le_bytes()).collect();
            let err = RegSetValueExW(
                hkey,
                PCWSTR(wide(VALUE_NAME).as_ptr()),
                None,
                REG_SZ,
                Some(&bytes),
            );
            if err != ERROR_SUCCESS {
                eprintln!("Niervon autostart: RegSetValueExW failed: {err:?}");
            }
            let _ = RegCloseKey(hkey);
        }
    }
    #[cfg(target_os = "linux")]
    apply_autostart_linux(run_at_startup, in_tray);

    #[cfg(target_os = "macos")]
    apply_autostart_macos(run_at_startup, in_tray);
}

/// Linux autostart: a .desktop entry in the user autostart directory.
#[cfg(target_os = "linux")]
fn apply_autostart_linux(run_at_startup: bool, in_tray: bool) {
    use std::io::Write;

    let config_home = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(x) if !x.is_empty() => std::path::PathBuf::from(x),
        _ => match std::env::var_os("HOME") {
            Some(home) => std::path::PathBuf::from(home).join(".config"),
            None => return,
        },
    };
    let path = config_home.join("autostart").join("niervon.desktop");

    if !run_at_startup {
        let _ = std::fs::remove_file(&path);
        return;
    }

    let exe = match std::env::current_exe() {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(e) => {
            eprintln!("Niervon autostart: could not resolve current_exe: {e}");
            return;
        }
    };
    let exec = if in_tray {
        format!("\"{exe}\" --minimized")
    } else {
        format!("\"{exe}\"")
    };

    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            eprintln!("Niervon autostart: create_dir_all failed: {e}");
            return;
        }
    }
    match std::fs::File::create(&path).and_then(|mut f| {
        write!(
            f,
            "[Desktop Entry]\r\nType=Application\r\nName=Niervon\r\nExec={exec}\r\nTerminal=false\r\nX-GNOME-Autostart-enabled=true\r\n"
        )
    }) {
        Ok(_) => {}
        Err(e) => eprintln!("Niervon autostart: writing {} failed: {e}", path.display()),
    }
}

/// macOS autostart: a LaunchAgent plist, loaded through launchctl so the
/// change applies without a logout.
#[cfg(target_os = "macos")]
fn apply_autostart_macos(run_at_startup: bool, in_tray: bool) {
    use std::process::Command;

    let home = match std::env::var_os("HOME") {
        Some(h) => h,
        None => return,
    };
    let dir = std::path::PathBuf::from(home).join("Library").join("LaunchAgents");
    let path = dir.join("com.niervon.app.plist");

    if !run_at_startup {
        let _ = Command::new("launchctl")
            .arg("unload")
            .arg("-w")
            .arg(&path)
            .status();
        let _ = std::fs::remove_file(&path);
        return;
    }

    let exe = match std::env::current_exe() {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(e) => {
            eprintln!("Niervon autostart: could not resolve current_exe: {e}");
            return;
        }
    };
    let exe = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let minimized = if in_tray {
        "    <string>--minimized</string>\n"
    } else {
        ""
    };
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
  <key>Label</key>\n\
  <string>com.niervon.app</string>\n\
  <key>ProgramArguments</key>\n\
  <array>\n\
    <string>{exe}</string>\n\
{minimized}  </array>\n\
  <key>RunAtLoad</key>\n\
  <true/>\n\
</dict>\n\
</plist>\n"
    );

    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("Niervon autostart: create_dir_all failed: {e}");
        return;
    }
    if let Err(e) = std::fs::write(&path, plist) {
        eprintln!("Niervon autostart: writing {} failed: {e}", path.display());
        return;
    }
    let _ = Command::new("launchctl")
        .arg("unload")
        .arg("-w")
        .arg(&path)
        .status();
    let _ = Command::new("launchctl")
        .arg("load")
        .arg("-w")
        .arg(&path)
        .status();
}

// ===== Goal/Suggestion Commands =====

#[tauri::command]
pub async fn set_active_goal(state: State<'_, AppState>, goal_id: String) -> Result<(), String> {
    {
        let mut settings = state.settings.write();
        settings.goals.active_goal_id = Some(goal_id);
        settings.last_updated = Utc::now().to_rfc3339();
    }
    save_settings_to_disk(&state)?;
    Ok(())
}

/// Goal-driven suggestions engine. Every suggestion traces to a measurable
/// fact (goal progress, burn vs liquid, budget state, onboarding gaps) and
/// carries a stable id so it can be dismissed like a notification.
#[tauri::command]
pub async fn get_suggestions(state: State<'_, AppState>) -> Result<Vec<NotificationResponse>, String> {
    let settings = state.settings.read().clone();
    if !settings.notifications.enabled || !settings.notifications.goal_suggestions {
        return Ok(vec![]);
    }
    let dismissed = state.dismissed_notifications.read().clone();
    let now = Utc::now();
    let today = now.date_naive();
    let mut out: Vec<NotificationResponse> = Vec::new();
    let mut push = |id: String,
                    title: String,
                    message: String,
                    action: Option<String>,
                    code: &str,
                    params: Vec<String>| {
        if !dismissed.contains(&id) && out.len() < 10 {
            out.push(NotificationResponse {
                id,
                title,
                message,
                kind: "suggestion".to_string(),
                created_at: now.to_rfc3339(),
                read: false,
                action,
                code: code.to_string(),
                params,
            });
        }
    };

    let ledger = state.build_ledger()?;
    let currency =
        Currency::new(&settings.currency).unwrap_or(Currency::new("USD").unwrap());

    // Onboarding: fresh app gets setup suggestions, not silence.
    if state.accounts.read().is_empty() {
        push(
            "onboarding:accounts".to_string(),
            "Create your first account".to_string(),
            "Add a checking account so transactions have somewhere to live.".to_string(),
            Some("navigate:/accounts".to_string()),
            "onboardingAccounts",
            vec![],
        );
    }
    if state.transactions.read().is_empty() {
        push(
            "onboarding:transactions".to_string(),
            "Record your first transaction".to_string(),
            "One real entry unlocks reports, forecasts and anomaly detection.".to_string(),
            Some("navigate:/transactions".to_string()),
            "onboardingTransactions",
            vec![],
        );
    }
    if settings.goals.active_goal_id.is_none() {
        push(
            "onboarding:goal".to_string(),
            "Pick a financial goal".to_string(),
            "Choose a goal in Settings and suggestions will steer toward it.".to_string(),
            Some("navigate:/settings".to_string()),
            "onboardingGoal",
            vec![],
        );
    }

    // Goal-anchored suggestions.
    if let Some(goal_id) = &settings.goals.active_goal_id {
        if let Some(goal) = state.savings_goals.read().get(goal_id).cloned() {
            let remaining = goal.remaining().map_err(|e| e.to_string())?;
            if remaining.is_zero() {
                push(
                    format!("goal:done:{goal_id}"),
                    "Goal reached".to_string(),
                    format!("{} is fully funded at {}. Consider a new goal.", goal.name, goal.target),
                    Some("navigate:/settings".to_string()),
                    "goalReached",
                    vec![
                        goal.name.clone(),
                        goal.target.minor_units().to_string(),
                        goal.target.currency().as_str().to_string(),
                    ],
                );
            } else {
                push(
                    format!("goal:progress:{goal_id}"),
                    "Goal progress".to_string(),
                    format!("{}: {} saved of {}, {} to go.", goal.name, goal.current, goal.target, remaining),
                    Some("navigate:/settings".to_string()),
                    "goalProgress",
                    vec![
                        goal.name.clone(),
                        goal.current.minor_units().to_string(),
                        goal.target.minor_units().to_string(),
                        remaining.minor_units().to_string(),
                        goal.target.currency().as_str().to_string(),
                    ],
                );
                // Threat check: next 30 days of recurring outflows vs liquid assets.
                let horizon = today + chrono::Duration::days(30);
                let mut outflow_minor: i64 = 0;
                for rule in state.recurring_rules.read().values() {
                    let n = rule
                        .occurrences_through(horizon)
                        .into_iter()
                        .filter(|d| *d >= today)
                        .count() as i64;
                    outflow_minor += rule.amount.minor_units().min(0).abs() * n;
                }
                let liquid_minor: i64 = state
                    .accounts
                    .read()
                    .values()
                    .filter(|a| matches!(a.account_type, AccountType::Asset) && a.is_active)
                    .map(|a| ledger.balance(&a.id, currency).minor_units().max(0))
                    .sum();
                if outflow_minor > 0 && liquid_minor - outflow_minor < remaining.minor_units() {
                    push(
                        format!("goal:threat:{goal_id}"),
                        "Goal at risk".to_string(),
                        format!(
                            "Scheduled outflows ({}) plus the remaining {} for '{}' exceed liquid funds ({}).",
                            Money::from_minor_units(outflow_minor, currency),
                            remaining,
                            goal.name,
                            Money::from_minor_units(liquid_minor, currency),
                        ),
                        Some("navigate:/forecast".to_string()),
                        "goalThreat",
                        vec![
                            outflow_minor.to_string(),
                            remaining.minor_units().to_string(),
                            goal.name.clone(),
                            liquid_minor.to_string(),
                            currency.as_str().to_string(),
                        ],
                    );
                }
            }
        } else {
            push(
                "goal:missing".to_string(),
                "Goal not found".to_string(),
                format!("Active goal '{goal_id}' matches no savings goal. Pick an existing one in Settings."),
                Some("navigate:/settings".to_string()),
                "goalMissing",
                vec![goal_id.clone()],
            );
        }

        // Over-budget categories directly threaten any active goal.
        for budget in state.budgets.read().values() {
            if budget.is_over_budget(&ledger) {
                push(
                    format!("goal:budget:{}:{}", goal_id, budget.id),
                    "Spending threatens your goal".to_string(),
                    format!("Budget '{}' is over; underspending there moves '{}' closer.", budget.id, goal_id),
                    Some("navigate:/reports".to_string()),
                    "goalBudget",
                    vec![budget.id.clone(), goal_id.clone()],
                );
            }
        }
    }

    Ok(out)
}

// ===== License Commands =====

#[tauri::command]
pub async fn get_license_status(
    state: State<'_, AppState>,
) -> Result<crate::license::LicenseStatus, String> {
    Ok(crate::license::stored_status(&state))
}

/// Installs a license file chosen by the user. Verification is offline; the
/// accepted file is copied into the app data dir and checked on every launch.
#[tauri::command]
pub async fn activate_license(
    state: State<'_, AppState>,
    path: String,
) -> Result<crate::license::LicenseStatus, String> {
    crate::license::install_license_file(&state, std::path::Path::new(&path))
}

// ===== Release Info =====

#[derive(Deserialize)]
struct ReleaseMetadata {
    first_published: String,
}

#[derive(Serialize)]
pub struct ReleaseInfo {
    version: String,
    first_published: String,
    last_updated: String,
}

#[tauri::command]
pub async fn get_release_info(app: tauri::AppHandle) -> Result<ReleaseInfo, String> {
    let metadata: ReleaseMetadata = serde_json::from_str(include_str!("../release.json"))
        .map_err(|error| error.to_string())?;
    let build_unix: i64 = env!("NIERVON_BUILD_UNIX").parse().unwrap_or(0);
    let last_updated = DateTime::<Utc>::from_timestamp(build_unix, 0)
        .map(|date| date.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_else(|| Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    Ok(ReleaseInfo {
        version: app.package_info().version.to_string(),
        first_published: metadata.first_published,
        last_updated,
    })
}

// ===== Density Commands =====

#[tauri::command]
pub async fn set_density(state: State<'_, AppState>, density: DensitySettings) -> Result<(), String> {
    {
        let mut settings = state.settings.write();
        settings.density = density;
        settings.last_updated = Utc::now().to_rfc3339();
    }
    save_settings_to_disk(&state)?;
    Ok(())
}


