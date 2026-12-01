import { invoke } from '@tauri-apps/api/core'

// ===== Core shapes (mirror niervon-core serde exactly) =====

export interface Money {
  minor_units: number
  /** ISO code string, e.g. "USD" (backend serializes Currency as a string) */
  currency: string
}

export type AccountType = 'Asset' | 'Liability' | 'Equity' | 'Revenue' | 'Expense'

export interface Account {
  /** AccountId newtype serializes as a plain string */
  id: string
  code: string
  name: string
  account_type: AccountType
  parent_id: string | null
  is_active: boolean
}

export interface Transaction {
  id: string
  /** YYYY-MM-DD */
  date: string
  description: string
  amount: Money
  account_id: string
  category_account_id: string
  notes?: string | null
}

export type Frequency = 'Weekly' | 'Monthly' | 'Yearly'

export interface RecurringRule {
  id: string
  description: string
  amount: Money
  account_id: string
  category_account_id: string
  frequency: Frequency
  start_date: string
  end_date?: string | null
}

export interface Loan {
  id: string
  principal: Money
  annual_interest_rate_bps: number
  term_months: number
}

export interface LoanPayment {
  period: number
  payment_minor_units: number
  currency: string
  principal_portion_minor_units: number
  interest_portion_minor_units: number
  remaining_balance_minor_units: number
}

export interface Asset {
  id: string
  name: string
  purchase_cost: Money
  salvage_value: Money
  useful_life_months: number
}

export interface DepreciationEntry {
  period: number
  depreciation_expense_minor_units: number
  currency: string
  accumulated_depreciation_minor_units: number
  book_value_minor_units: number
}

export interface Invoice {
  id: string
  customer_id: string
  amount: Money
  amount_paid: Money
  issue_date: string
  receivable_account_id: string
  due_date?: string | null
}

export interface Customer {
  id: string
  name: string
  email?: string | null
  phone?: string | null
  address?: string | null
}

export interface StatementLine {
  account_id: string
  balance_minor_units: number
  currency: string
}

export interface FinancialPosition {
  currency: string
  assets: StatementLine[]
  liabilities: StatementLine[]
  equity: StatementLine[]
  total_assets_minor_units: number
  total_liabilities_minor_units: number
  total_equity_minor_units: number
  unclosed_net_income_minor_units: number
}

export interface IncomeStatement {
  currency: string
  revenue: StatementLine[]
  expenses: StatementLine[]
  total_revenue_minor_units: number
  total_expenses_minor_units: number
  net_income_minor_units: number
}

export interface HealthMetric {
  name: string
  formula: string
  inputs: [string, string][]
  value: number
  engine_version: string
}

export interface Anomaly {
  transaction_id: string
  amount_minor_units: number
  z_score: number
}

export interface ForecastPoint {
  date: string
  balance_minor_units: number
  currency: string
  kind: string
}

export interface CashFlowForecast {
  account_id: string
  currency: string
  points: ForecastPoint[]
}

// ===== Settings (mirror AppSettings) =====

export interface ThemeColors {
  primary: string
  primary_foreground: string
  secondary: string
  secondary_foreground: string
  background: string
  foreground: string
  muted: string
  muted_foreground: string
  accent: string
  accent_foreground: string
  destructive: string
  destructive_foreground: string
  border: string
  input: string
  ring: string
  radius: string
}

export interface UserTheme {
  id: string
  name: string
  is_dark: boolean
  colors: ThemeColors
  created_at: string
  updated_at: string
}

export interface AppSettings {
  theme: string
  currency: string
  language: string
  date_format: string
  number_format: string
  density: { density: string }
  notifications: {
    enabled: boolean
    low_balance_threshold: number
    upcoming_bills_days: number
    budget_warnings: boolean
    anomaly_detection: boolean
    goal_suggestions: boolean
    auto_save_notifications: boolean
  }
  tray: {
    close_to_tray: boolean
    start_minimized: boolean
    run_at_startup: boolean
    run_at_startup_in_tray: boolean
  }
  auto_save: { enabled: boolean; interval_minutes: number; last_save?: string | null }
  backup: {
    auto_backup_enabled: boolean
    backup_interval_hours: number
    max_backups: number
    backup_path?: string | null
    last_backup?: string | null
  }
  goals: { active_goal_id?: string | null; suggestion_frequency_hours: number }
  themes: UserTheme[]
  active_theme_id: string
}

export interface Notification {
  id: string
  title: string
  message: string
  kind: 'warning' | 'info' | 'suggestion' | 'success' | string
  created_at: string
  read: boolean
  action?: string | null
  /** Template id for localized copy; params are positional. */
  code?: string
  params?: string[]
}

// ===== Accounts =====

export async function getAccounts(): Promise<Account[]> {
  return invoke('get_accounts')
}

export async function createAccount(req: {
  code: string
  name: string
  account_type: AccountType
  parent_id?: string | null
}): Promise<Account> {
  return invoke('create_account', { account: req })
}

export async function updateAccount(
  id: string,
  req: Partial<{ code: string; name: string; account_type: AccountType; parent_id: string | null; is_active: boolean }>,
): Promise<Account> {
  return invoke('update_account', { id, account: req })
}

export async function deleteAccount(id: string): Promise<void> {
  return invoke('delete_account', { id })
}

// ===== Transactions =====

export async function getTransactions(): Promise<Transaction[]> {
  return invoke('get_transactions')
}

export async function createTransaction(req: {
  date: string
  description: string
  amount_minor_units: number
  currency: string
  account_id: string
  category_account_id: string
  notes?: string | null
}): Promise<Transaction> {
  return invoke('create_transaction', { tx: req })
}

export async function deleteTransaction(id: string): Promise<void> {
  return invoke('delete_transaction', { id })
}

// ===== Recurring =====

export async function getRecurringRules(): Promise<RecurringRule[]> {
  return invoke('get_recurring_rules')
}

export async function createRecurringRule(req: {
  id: string
  description: string
  amount_minor_units: number
  currency: string
  account_id: string
  category_account_id: string
  frequency: Frequency
  start_date: string
  end_date?: string | null
}): Promise<RecurringRule> {
  return invoke('create_recurring_rule', { rule: req })
}

export async function deleteRecurringRule(id: string): Promise<void> {
  return invoke('delete_recurring_rule', { id })
}

// ===== Forecast =====

export async function getCashFlowForecast(params: {
  account_id: string
  currency: string
  start_date: string
  end_date: string
}): Promise<CashFlowForecast> {
  return invoke('get_cash_flow_forecast', { params })
}

// ===== Loans / Assets =====

export async function getLoans(): Promise<Loan[]> {
  return invoke('get_loans')
}

export async function createLoan(req: {
  id: string
  principal_minor_units: number
  currency: string
  annual_interest_rate_bps: number
  term_months: number
}): Promise<Loan> {
  return invoke('create_loan', { loan: req })
}

export async function deleteLoan(id: string): Promise<void> {
  return invoke('delete_loan', { id })
}

export async function deleteAsset(id: string): Promise<void> {
  return invoke('delete_asset', { id })
}

export async function getLoanSchedule(loanId: string): Promise<LoanPayment[]> {
  return invoke('get_loan_schedule', { loanId })
}

export async function getAssets(): Promise<Asset[]> {
  return invoke('get_assets')
}

export async function createAsset(req: {
  id: string
  name: string
  purchase_cost_minor_units: number
  salvage_value_minor_units: number
  currency: string
  useful_life_months: number
}): Promise<Asset> {
  return invoke('create_asset', { asset: req })
}

export async function getAssetSchedule(assetId: string): Promise<DepreciationEntry[]> {
  return invoke('get_asset_schedule', { assetId })
}

// ===== Invoices / Customers =====

export async function getInvoices(): Promise<Invoice[]> {
  return invoke('get_invoices')
}

export async function createInvoice(req: {
  id: string
  customer_id: string
  amount_minor_units: number
  currency: string
  issue_date: string
  receivable_account_id: string
  due_date?: string | null
}): Promise<Invoice> {
  return invoke('create_invoice', { invoice: req })
}

export async function deleteInvoice(id: string): Promise<void> {
  return invoke('delete_invoice', { id })
}

export async function recordInvoicePayment(
  invoiceId: string,
  payment: { payment_id: string; date: string; amount_minor_units: number; currency: string; cash_account_id: string },
): Promise<void> {
  return invoke('record_invoice_payment', { invoiceId, payment })
}

export async function getCustomers(): Promise<Customer[]> {
  return invoke('get_customers')
}

export async function createCustomer(req: {
  id: string
  name: string
  email?: string | null
  phone?: string | null
  address?: string | null
}): Promise<Customer> {
  return invoke('create_customer', { customer: req })
}

// ===== Budgets / Savings goals =====

export interface Budget {
  id: string
  category_account_id: string
  amount: Money
}

export interface SavingsGoal {
  id: string
  name: string
  target: Money
  current: Money
}

export async function getBudgets(): Promise<Budget[]> {
  return invoke('get_budgets')
}

export async function createBudget(req: {
  id: string
  category_account_id: string
  amount_minor_units: number
  currency: string
}): Promise<Budget> {
  return invoke('create_budget', { budget: req })
}

export async function deleteBudget(id: string): Promise<void> {
  return invoke('delete_budget', { id })
}

export async function getSavingsGoals(): Promise<SavingsGoal[]> {
  return invoke('get_savings_goals')
}

export async function createSavingsGoal(req: {
  id: string
  name: string
  target_minor_units: number
  currency: string
}): Promise<SavingsGoal> {
  return invoke('create_savings_goal', { goal: req })
}

export async function contributeToGoal(goalId: string, amountMinorUnits: number): Promise<SavingsGoal> {
  return invoke('contribute_to_goal', { goalId, amountMinorUnits })
}

export async function deleteSavingsGoal(id: string): Promise<void> {
  return invoke('delete_savings_goal', { id })
}

// ===== Vendors / Bills =====

export interface Vendor {
  id: string
  name: string
  email?: string | null
  phone?: string | null
  address?: string | null
}

export interface Bill {
  id: string
  vendor_id: string
  amount: Money
  amount_paid: Money
  issue_date: string
  payable_account_id: string
  due_date?: string | null
}

export async function getVendors(): Promise<Vendor[]> {
  return invoke('get_vendors')
}

export async function createVendor(req: {
  id: string
  name: string
  email?: string | null
  phone?: string | null
  address?: string | null
}): Promise<Vendor> {
  return invoke('create_vendor', { vendor: req })
}

export async function deleteVendor(id: string): Promise<void> {
  return invoke('delete_vendor', { id })
}

export async function getBills(): Promise<Bill[]> {
  return invoke('get_bills')
}

export async function createBill(req: {
  id: string
  vendor_id: string
  amount_minor_units: number
  currency: string
  issue_date: string
  payable_account_id: string
  due_date?: string | null
}): Promise<Bill> {
  return invoke('create_bill', { bill: req })
}

export async function deleteBill(id: string): Promise<void> {
  return invoke('delete_bill', { id })
}

export async function payBill(
  billId: string,
  payment: { payment_id: string; date: string; amount_minor_units: number; currency: string; cash_account_id: string },
): Promise<void> {
  return invoke('pay_bill', { billId, payment })
}

// ===== Employees / Payroll =====

export interface Employee {
  id: string
  name: string
  position?: string | null
  salary: Money
  tax_rate_bps: number
}

export interface PayrollRun {
  entry_id: string
  date: string
  gross_minor_units: number
  tax_minor_units: number
  net_minor_units: number
  currency: string
}

export async function getEmployees(): Promise<Employee[]> {
  return invoke('get_employees')
}

export async function createEmployee(req: {
  id: string
  name: string
  position?: string | null
  salary_minor_units: number
  currency: string
  tax_rate_bps: number
}): Promise<Employee> {
  return invoke('create_employee', { employee: req })
}

export async function deleteEmployee(id: string): Promise<void> {
  return invoke('delete_employee', { id })
}

export async function runPayroll(req: {
  employee_id: string
  date: string
  salary_expense_account_id: string
  cash_account_id: string
  tax_payable_account_id: string
}): Promise<PayrollRun> {
  return invoke('run_payroll', { payroll: req })
}

// ===== Invoice templates =====

export interface InvoiceTemplate {
  id: string
  customer_id: string
  amount: Money
  receivable_account_id: string
  frequency: Frequency
  start_date: string
  end_date?: string | null
}

export async function getInvoiceTemplates(): Promise<InvoiceTemplate[]> {
  return invoke('get_invoice_templates')
}

export async function createInvoiceTemplate(req: {
  id: string
  customer_id: string
  amount_minor_units: number
  currency: string
  receivable_account_id: string
  frequency: Frequency
  start_date: string
  end_date?: string | null
}): Promise<InvoiceTemplate> {
  return invoke('create_invoice_template', { template: req })
}

export async function deleteInvoiceTemplate(id: string): Promise<void> {
  return invoke('delete_invoice_template', { id })
}

export async function generateInvoices(templateId: string, throughDate: string): Promise<string[]> {
  return invoke('generate_invoices', { templateId, throughDate })
}

// ===== Budget progress / Journal =====

export interface BudgetProgress {
  budget_id: string
  spent_minor_units: number
  budgeted_minor_units: number
  currency: string
  ratio: number
  remaining_minor_units: number
  over_budget: boolean
}

export async function getBudgetProgress(budgetId: string): Promise<BudgetProgress> {
  return invoke('get_budget_progress', { budgetId })
}

export interface JournalLine {
  account_id: string
  side: 'Debit' | 'Credit'
  minor_units: number
  currency: string
}

export interface JournalEntry {
  id: string
  date: string
  description: string
  reference?: string | null
  lines: JournalLine[]
}

export async function getJournal(): Promise<JournalEntry[]> {
  return invoke('get_journal')
}

// ===== Reports / Health / Anomalies / Scenarios =====

export async function getFinancialPosition(currency: string): Promise<FinancialPosition> {
  return invoke('get_financial_position', { currency })
}

export async function getIncomeStatement(currency: string): Promise<IncomeStatement> {
  return invoke('get_income_statement', { currency })
}

export async function getHealthMetrics(currency: string): Promise<HealthMetric[]> {
  return invoke('get_health_metrics', { currency })
}

export async function detectAnomalies(categoryAccountId: string, threshold: number): Promise<Anomaly[]> {
  return invoke('detect_anomalies', { categoryAccountId, threshold })
}

export async function runScenario(
  name: string,
  transactions: {
    date: string
    description: string
    amount_minor_units: number
    currency: string
    account_id: string
    category_account_id: string
  }[],
): Promise<{ name: string; checking_balance_minor_units: number; currency: string }> {
  return invoke('run_scenario', { name, transactions })
}

// ===== Persistence / Migration / Backup =====

export async function persistToSqlite(): Promise<{ success: boolean; message: string }> {
  return invoke('persist_to_sqlite')
}

export async function loadFromSqlite(): Promise<{ success: boolean; message: string }> {
  return invoke('load_from_sqlite')
}

export async function migrateFromFinwise(jsonData: string): Promise<{ success: boolean; message: string }> {
  return invoke('migrate_from_finwise', { jsonData })
}

export async function exportData(): Promise<string> {
  return invoke('export_data')
}

export async function importData(jsonData: string): Promise<{ success: boolean; message: string }> {
  return invoke('import_data', { jsonData })
}

export async function createBackup(): Promise<string> {
  return invoke('create_backup')
}

export async function restoreBackup(backupJson: string): Promise<{ success: boolean; message: string }> {
  return invoke('restore_backup', { backupJson })
}

export async function triggerAutoSave(): Promise<{ success: boolean; message: string }> {
  return invoke('trigger_auto_save')
}

export async function getAutoSaveStatus(): Promise<AppSettings['auto_save']> {
  return invoke('get_auto_save_status')
}

// ===== Settings =====

export async function getSettings(): Promise<AppSettings> {
  return invoke('get_settings')
}

export async function saveSettings(settings: Partial<{
  theme: string
  currency: string
  language: string
  date_format: string
  number_format: string
  density: { density: string }
  notifications: AppSettings['notifications']
  tray: AppSettings['tray']
  auto_save: AppSettings['auto_save']
  backup: AppSettings['backup']
  goals: AppSettings['goals']
}>): Promise<void> {
  return invoke('save_settings', { settings })
}

export async function setTraySettings(traySettings: AppSettings['tray']): Promise<void> {
  return invoke('set_tray_settings', { traySettings })
}

export async function setActiveGoal(goalId: string): Promise<void> {
  return invoke('set_active_goal', { goalId })
}

export async function setDensity(density: { density: string }): Promise<void> {
  return invoke('set_density', { density })
}

// ===== Themes (.nrvtheme content is UserTheme JSON) =====

export async function getThemes(): Promise<UserTheme[]> {
  return invoke('get_themes')
}

export async function createTheme(theme: UserTheme): Promise<UserTheme> {
  return invoke('create_theme', { theme })
}

export async function updateTheme(theme: UserTheme): Promise<UserTheme> {
  return invoke('update_theme', { theme })
}

export async function deleteTheme(themeId: string): Promise<void> {
  return invoke('delete_theme', { themeId })
}

export async function setActiveTheme(themeId: string): Promise<void> {
  return invoke('set_active_theme', { themeId })
}

export async function exportTheme(themeId: string): Promise<string> {
  return invoke('export_theme', { themeId })
}

export async function importTheme(themeJson: string): Promise<UserTheme> {
  return invoke('import_theme', { themeJson })
}

// ===== Notifications / Suggestions =====

export async function getNotifications(): Promise<Notification[]> {
  return invoke('get_notifications')
}

export async function markNotificationRead(notificationId: string): Promise<void> {
  return invoke('mark_notification_read', { notificationId })
}

export async function getSuggestions(): Promise<Notification[]> {
  return invoke('get_suggestions')
}

// ===== License =====

export interface LicenseSummary {
  license_id: string
  account_public_id: string
  product: string
  edition: string
  issue_date: string
  expires_at: string | null
}

export interface LicenseStatus {
  licensed: boolean
  reason: string | null
  license: LicenseSummary | null
}

export interface ReleaseInfo {
  version: string
  first_published: string
  last_updated: string
}

export async function getLicenseStatus(): Promise<LicenseStatus> {
  return invoke('get_license_status')
}

export async function activateLicense(path: string): Promise<LicenseStatus> {
  return invoke('activate_license', { path })
}

export async function getReleaseInfo(): Promise<ReleaseInfo> {
  return invoke('get_release_info')
}
