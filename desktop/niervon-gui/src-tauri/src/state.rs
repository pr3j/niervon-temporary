use niervon_core::{
    Account, AccountId, AccountType, Asset, BankAccount, Bill, Budget, Currency, Customer,
    Document, Employee, Frequency, Invoice, InvoiceTemplate,
    Loan, Money, Product, RecurringRule, Rule, SavingsGoal, Transaction,
    Vendor,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeColors {
    pub primary: String,
    pub primary_foreground: String,
    pub secondary: String,
    pub secondary_foreground: String,
    pub background: String,
    pub foreground: String,
    pub muted: String,
    pub muted_foreground: String,
    pub accent: String,
    pub accent_foreground: String,
    pub destructive: String,
    pub destructive_foreground: String,
    pub border: String,
    pub input: String,
    pub ring: String,
    pub radius: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserTheme {
    pub id: String,
    pub name: String,
    pub is_dark: bool,
    pub colors: ThemeColors,
    pub created_at: String,
    pub updated_at: String,
}

impl Default for UserTheme {
    fn default() -> Self {
        Self {
            id: "default-dark".to_string(),
            name: "Default Dark".to_string(),
            is_dark: true,
            colors: ThemeColors {
                primary: "hsl(199 89% 48%)".to_string(),
                primary_foreground: "hsl(210 40% 98%)".to_string(),
                secondary: "hsl(217 33% 17%)".to_string(),
                secondary_foreground: "hsl(213 31% 91%)".to_string(),
                background: "hsl(222 47% 4%)".to_string(),
                foreground: "hsl(213 31% 91%)".to_string(),
                muted: "hsl(217 33% 17%)".to_string(),
                muted_foreground: "hsl(215 20% 65%)".to_string(),
                accent: "hsl(217 33% 17%)".to_string(),
                accent_foreground: "hsl(213 31% 91%)".to_string(),
                destructive: "hsl(0 63% 31%)".to_string(),
                destructive_foreground: "hsl(210 40% 98%)".to_string(),
                border: "hsl(217 33% 17%)".to_string(),
                input: "hsl(217 33% 17%)".to_string(),
                ring: "hsl(199 89% 48%)".to_string(),
                radius: "0.75rem".to_string(),
            },
            created_at: chrono::Utc::now().to_rfc3339(),
            updated_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub low_balance_threshold: f64,
    pub upcoming_bills_days: u32,
    pub budget_warnings: bool,
    pub anomaly_detection: bool,
    pub goal_suggestions: bool,
    pub auto_save_notifications: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            low_balance_threshold: 100.0,
            upcoming_bills_days: 7,
            budget_warnings: true,
            anomaly_detection: true,
            goal_suggestions: true,
            auto_save_notifications: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraySettings {
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub run_at_startup: bool,
    pub run_at_startup_in_tray: bool,
}

impl Default for TraySettings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            start_minimized: false,
            run_at_startup: false,
            run_at_startup_in_tray: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoSaveSettings {
    pub enabled: bool,
    pub interval_minutes: u32,
    pub last_save: Option<String>,
}

impl Default for AutoSaveSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_minutes: 5,
            last_save: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSettings {
    pub auto_backup_enabled: bool,
    pub backup_interval_hours: u32,
    pub max_backups: u32,
    pub backup_path: Option<PathBuf>,
    pub last_backup: Option<String>,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            auto_backup_enabled: true,
            backup_interval_hours: 24,
            max_backups: 10,
            backup_path: None,
            last_backup: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalSettings {
    pub active_goal_id: Option<String>,
    pub suggestion_frequency_hours: u32,
}

impl Default for GoalSettings {
    fn default() -> Self {
        Self {
            active_goal_id: None,
            suggestion_frequency_hours: 24,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DensitySettings {
    pub density: String, // "compact" | "comfortable" | "spacious"
}

impl Default for DensitySettings {
    fn default() -> Self {
        Self {
            density: "comfortable".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String, // "dark" | "light" | "system"
    pub currency: String,
    pub language: String,
    pub date_format: String,
    pub number_format: String,
    pub density: DensitySettings,
    pub notifications: NotificationSettings,
    pub tray: TraySettings,
    pub auto_save: AutoSaveSettings,
    pub backup: BackupSettings,
    pub goals: GoalSettings,
    pub themes: Vec<UserTheme>,
    pub active_theme_id: String,
    pub last_updated: String,
}

impl UserTheme {
    /// Built-in light base, mirroring the `.light` overrides in index.css.
    pub fn default_light() -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            id: "default-light".to_string(),
            name: "Default Light".to_string(),
            is_dark: false,
            colors: ThemeColors {
                primary: "hsl(199 89% 48%)".to_string(),
                primary_foreground: "hsl(210 40% 98%)".to_string(),
                secondary: "hsl(210 40% 96%)".to_string(),
                secondary_foreground: "hsl(222 47% 4%)".to_string(),
                background: "hsl(0 0% 100%)".to_string(),
                foreground: "hsl(222 47% 4%)".to_string(),
                muted: "hsl(210 40% 96%)".to_string(),
                muted_foreground: "hsl(215 16% 47%)".to_string(),
                accent: "hsl(210 40% 96%)".to_string(),
                accent_foreground: "hsl(222 47% 4%)".to_string(),
                destructive: "hsl(0 84% 60%)".to_string(),
                destructive_foreground: "hsl(210 40% 98%)".to_string(),
                border: "hsl(214 32% 91%)".to_string(),
                input: "hsl(214 32% 91%)".to_string(),
                ring: "hsl(199 89% 48%)".to_string(),
                radius: "0.75rem".to_string(),
            },
            created_at: now.clone(),
            updated_at: now,
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        let default_theme = UserTheme::default();
        let theme_id = default_theme.id.clone();
        Self {
            theme: "dark".to_string(),
            currency: "USD".to_string(),
            language: "en".to_string(),
            date_format: "MM/DD/YYYY".to_string(),
            number_format: "US".to_string(),
            density: DensitySettings::default(),
            notifications: NotificationSettings::default(),
            tray: TraySettings::default(),
            auto_save: AutoSaveSettings::default(),
            backup: BackupSettings::default(),
            goals: GoalSettings::default(),
            themes: vec![default_theme, UserTheme::default_light()],
            active_theme_id: theme_id,
            last_updated: chrono::Utc::now().to_rfc3339(),
        }
    }
}

pub struct AppState {
    pub accounts: RwLock<HashMap<String, niervon_core::Account>>,
    pub transactions: RwLock<HashMap<String, niervon_core::Transaction>>,
    pub recurring_rules: RwLock<HashMap<String, niervon_core::RecurringRule>>,
    pub loans: RwLock<HashMap<String, niervon_core::Loan>>,
    pub assets: RwLock<HashMap<String, niervon_core::Asset>>,
    pub invoices: RwLock<HashMap<String, niervon_core::Invoice>>,
    pub customers: RwLock<HashMap<String, niervon_core::Customer>>,
    pub vendors: RwLock<HashMap<String, niervon_core::Vendor>>,
    pub bills: RwLock<HashMap<String, niervon_core::Bill>>,
    pub budgets: RwLock<HashMap<String, niervon_core::Budget>>,
    pub invoice_templates: RwLock<HashMap<String, niervon_core::InvoiceTemplate>>,
    pub savings_goals: RwLock<HashMap<String, niervon_core::SavingsGoal>>,
    pub bank_accounts: RwLock<HashMap<String, niervon_core::BankAccount>>,
    pub employees: RwLock<HashMap<String, niervon_core::Employee>>,
    pub products: RwLock<HashMap<String, niervon_core::Product>>,
    pub documents: RwLock<HashMap<String, niervon_core::Document>>,
    pub rules: RwLock<HashMap<String, niervon_core::Rule>>,
    /// Multi-line journal facts that are not single transactions (today:
    /// payroll runs). Posted by build_ledger after the transaction entries.
    pub extra_entries: RwLock<Vec<niervon_core::BalancedEntry>>,
    pub settings: RwLock<AppSettings>,
    /// Stable notification/suggestion ids the user dismissed. Ids are derived
    /// from content (kind + entity + date), so a dismissal survives restarts.
    pub dismissed_notifications: RwLock<std::collections::HashSet<String>>,
    pub data_dir: Arc<std::sync::Mutex<Option<PathBuf>>>,
    pub last_auto_save: RwLock<Option<chrono::DateTime<chrono::Utc>>>,
}

impl AppState {
    pub fn new() -> Self {
        let state = Self {
            accounts: RwLock::new(HashMap::new()),
            transactions: RwLock::new(HashMap::new()),
            recurring_rules: RwLock::new(HashMap::new()),
            loans: RwLock::new(HashMap::new()),
            assets: RwLock::new(HashMap::new()),
            invoices: RwLock::new(HashMap::new()),
            customers: RwLock::new(HashMap::new()),
            vendors: RwLock::new(HashMap::new()),
            bills: RwLock::new(HashMap::new()),
            budgets: RwLock::new(HashMap::new()),
            invoice_templates: RwLock::new(HashMap::new()),
            savings_goals: RwLock::new(HashMap::new()),
            bank_accounts: RwLock::new(HashMap::new()),
            employees: RwLock::new(HashMap::new()),
            products: RwLock::new(HashMap::new()),
            documents: RwLock::new(HashMap::new()),
            rules: RwLock::new(HashMap::new()),
            extra_entries: RwLock::new(Vec::new()),
            settings: RwLock::new(AppSettings::default()),
            dismissed_notifications: RwLock::new(std::collections::HashSet::new()),
            data_dir: Arc::new(std::sync::Mutex::new(None)),
            last_auto_save: RwLock::new(None),
        };
        state
    }

    pub fn set_data_dir(&self, path: PathBuf) {
        let mut dir = self.data_dir.lock().unwrap();
        *dir = Some(path);
    }

    pub fn get_data_dir(&self) -> Option<PathBuf> {
        self.data_dir.lock().unwrap().clone()
    }

    /// Directory holding all user data. Prefers the OS app-data dir set at
    /// startup; falls back to `./niervon-data` next to the binary so data is
    /// still file-backed (never silently `:memory:`).
    pub fn resolved_data_dir(&self) -> PathBuf {
        if let Some(dir) = self.get_data_dir() {
            return dir;
        }
        PathBuf::from("niervon-data")
    }

    pub fn db_path(&self) -> PathBuf {
        self.resolved_data_dir().join("niervon.db")
    }

    pub fn data_json_path(&self) -> PathBuf {
        self.resolved_data_dir().join("data.json")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.resolved_data_dir().join("settings.json")
    }

    pub fn dismissed_path(&self) -> PathBuf {
        self.resolved_data_dir().join("dismissed.json")
    }

    pub fn build_ledger(&self) -> Result<niervon_core::Ledger, String> {
        let mut ledger = niervon_core::Ledger::new();
        let accounts = self.accounts.read();

        for account in accounts.values() {
            ledger.add_account(account.clone()).map_err(|e| e.to_string())?;
        }

        let transactions = self.transactions.read();
        for tx in transactions.values() {
            let entry = tx.clone().into_balanced_entry().map_err(|e| e.to_string())?;
            ledger.post(entry).map_err(|e| e.to_string())?;
        }

        for entry in self.extra_entries.read().iter() {
            ledger.post(entry.clone()).map_err(|e| e.to_string())?;
        }

        Ok(ledger)
    }
}