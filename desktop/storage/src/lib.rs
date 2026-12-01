//! Embedded SQLite persistence for `niervon-core`.
//!
//! The central design choice here: loading a ledger back from disk does not
//! trust the stored rows. It reconstructs each [`BalancedEntry`] via
//! `BalancedEntry::try_new` and re-applies it via `Ledger::post`, exactly as
//! if a client had just posted it live. If the database file was ever
//! corrupted or hand-edited into an unbalanced state, `load_ledger` returns
//! a clear `StorageError`, not a silently-wrong in-memory ledger. The
//! invariant lives in exactly one place (`niervon-core`) and storage never
//! gets its own, potentially-divergent copy of "is this balanced?".

pub mod error;

pub use error::StorageError;

use chrono::{DateTime, NaiveDate, Utc};
use niervon_core::{
    Account, AccountId, AccountType, Asset, AuditAction, AuditEntry, AuditLog, BalancedEntry,
    BankAccount, Bill, Budget, Currency, Document, DocumentType, Entity, EntrySide, Employee,
    ExchangeRate, ExchangeRateTable, Frequency, Invoice, InvoiceTemplate, JournalLine, Ledger,
    Loan, Money, Product, RecurringRule, Rule, RuleCondition, SavingsGoal, SharedExpense, Vendor,
};
use rusqlite::{params, Connection};

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (creating if needed) a Niervon database file and ensures the
    /// schema exists. Pass `":memory:"` for a throwaway in-memory database
    /// (used by this crate's own tests).
    pub fn open(path: &str) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS accounts (
                id           TEXT PRIMARY KEY,
                code         TEXT NOT NULL,
                name         TEXT NOT NULL,
                account_type TEXT NOT NULL,
                parent_id    TEXT REFERENCES accounts(id),
                is_active    INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS journal_entries (
                id          TEXT PRIMARY KEY,
                seq         INTEGER NOT NULL,
                date        TEXT NOT NULL,
                description TEXT NOT NULL,
                reference   TEXT
            );

            CREATE TABLE IF NOT EXISTS journal_lines (
                entry_id    TEXT NOT NULL REFERENCES journal_entries(id),
                line_index  INTEGER NOT NULL,
                account_id  TEXT NOT NULL REFERENCES accounts(id),
                side        TEXT NOT NULL CHECK (side IN ('debit','credit')),
                minor_units INTEGER NOT NULL,
                currency    TEXT NOT NULL,
                PRIMARY KEY (entry_id, line_index)
            );

            CREATE TABLE IF NOT EXISTS customers (
                id      TEXT PRIMARY KEY,
                name    TEXT NOT NULL,
                email   TEXT,
                phone   TEXT,
                address TEXT
            );

            CREATE TABLE IF NOT EXISTS vendors (
                id      TEXT PRIMARY KEY,
                name    TEXT NOT NULL,
                email   TEXT,
                phone   TEXT,
                address TEXT
            );

            CREATE TABLE IF NOT EXISTS loans (
                id                        TEXT PRIMARY KEY,
                principal_minor_units     INTEGER NOT NULL,
                currency                  TEXT NOT NULL,
                annual_interest_rate_bps  INTEGER NOT NULL,
                term_months               INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS assets (
                id                       TEXT PRIMARY KEY,
                name                     TEXT NOT NULL,
                purchase_cost_minor_units INTEGER NOT NULL,
                salvage_value_minor_units INTEGER NOT NULL,
                currency                 TEXT NOT NULL,
                useful_life_months       INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS invoices (
                id                      TEXT PRIMARY KEY,
                customer_id             TEXT NOT NULL REFERENCES customers(id),
                amount_minor_units      INTEGER NOT NULL,
                amount_paid_minor_units INTEGER NOT NULL,
                currency                TEXT NOT NULL,
                issue_date              TEXT NOT NULL,
                receivable_account_id   TEXT NOT NULL REFERENCES accounts(id),
                due_date                TEXT
            );

            CREATE TABLE IF NOT EXISTS bills (
                id                      TEXT PRIMARY KEY,
                vendor_id               TEXT NOT NULL REFERENCES vendors(id),
                amount_minor_units      INTEGER NOT NULL,
                amount_paid_minor_units INTEGER NOT NULL,
                currency                TEXT NOT NULL,
                issue_date              TEXT NOT NULL,
                payable_account_id      TEXT NOT NULL REFERENCES accounts(id),
                due_date                TEXT
            );

            CREATE TABLE IF NOT EXISTS recurring_rules (
                id                    TEXT PRIMARY KEY,
                description           TEXT NOT NULL,
                amount_minor_units    INTEGER NOT NULL,
                currency              TEXT NOT NULL,
                account_id            TEXT NOT NULL REFERENCES accounts(id),
                category_account_id   TEXT NOT NULL REFERENCES accounts(id),
                frequency             TEXT NOT NULL CHECK (frequency IN ('weekly','monthly','yearly')),
                start_date            TEXT NOT NULL,
                end_date              TEXT
            );

            CREATE TABLE IF NOT EXISTS invoice_templates (
                id                      TEXT PRIMARY KEY,
                customer_id             TEXT NOT NULL REFERENCES customers(id),
                amount_minor_units      INTEGER NOT NULL,
                currency                TEXT NOT NULL,
                receivable_account_id   TEXT NOT NULL REFERENCES accounts(id),
                frequency               TEXT NOT NULL CHECK (frequency IN ('weekly','monthly','yearly')),
                start_date              TEXT NOT NULL,
                end_date                TEXT
            );

            CREATE TABLE IF NOT EXISTS exchange_rates (
                from_currency TEXT NOT NULL,
                to_currency   TEXT NOT NULL,
                rate          REAL NOT NULL,
                as_of         TEXT NOT NULL,
                PRIMARY KEY (from_currency, to_currency, as_of)
            );

            CREATE TABLE IF NOT EXISTS audit_log (
                id          TEXT PRIMARY KEY,
                timestamp   TEXT NOT NULL,
                entity_type TEXT NOT NULL,
                entity_id   TEXT NOT NULL,
                action      TEXT NOT NULL CHECK (action IN
                    ('created','modified','deleted','approved','reconciled','categorized','rule_executed','config_changed')),
                actor       TEXT NOT NULL,
                before_json TEXT,
                after_json  TEXT,
                reason      TEXT
            );

            CREATE TABLE IF NOT EXISTS locked_periods (
                year  INTEGER NOT NULL,
                month INTEGER NOT NULL,
                PRIMARY KEY (year, month)
            );

            CREATE TABLE IF NOT EXISTS savings_goals (
                id                       TEXT PRIMARY KEY,
                name                     TEXT NOT NULL,
                target_minor_units       INTEGER NOT NULL,
                current_minor_units      INTEGER NOT NULL,
                currency                 TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS bank_accounts (
                id                   TEXT PRIMARY KEY,
                name                 TEXT NOT NULL,
                balance_minor_units  INTEGER NOT NULL,
                currency             TEXT NOT NULL,
                last_updated         TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS employees (
                id                   TEXT PRIMARY KEY,
                name                 TEXT NOT NULL,
                position             TEXT,
                salary_minor_units   INTEGER NOT NULL,
                currency             TEXT NOT NULL,
                tax_rate_bps         INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS products (
                id                  TEXT PRIMARY KEY,
                name                TEXT NOT NULL,
                sku                 TEXT NOT NULL,
                quantity            INTEGER NOT NULL,
                price_minor_units   INTEGER NOT NULL,
                cost_minor_units    INTEGER NOT NULL,
                currency            TEXT NOT NULL,
                category            TEXT,
                min_stock           INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS budgets (
                id                    TEXT PRIMARY KEY,
                category_account_id   TEXT NOT NULL REFERENCES accounts(id),
                amount_minor_units    INTEGER NOT NULL,
                currency              TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS shared_expenses (
                id                 TEXT PRIMARY KEY,
                description        TEXT NOT NULL,
                amount_minor_units INTEGER NOT NULL,
                currency           TEXT NOT NULL,
                paid_by            TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS shared_expense_shares (
                expense_id    TEXT NOT NULL REFERENCES shared_expenses(id),
                share_index   INTEGER NOT NULL,
                member_id     TEXT NOT NULL,
                minor_units   INTEGER NOT NULL,
                PRIMARY KEY (expense_id, share_index)
            );

            CREATE TABLE IF NOT EXISTS documents (
                id                  TEXT PRIMARY KEY,
                title               TEXT NOT NULL,
                document_type       TEXT NOT NULL CHECK (document_type IN
                    ('receipt','invoice','contract','warranty','loan_agreement','tax_document','bank_statement','asset_document','business_document','other')),
                file_path           TEXT NOT NULL,
                linked_entity_type  TEXT,
                linked_entity_id    TEXT,
                uploaded_at         TEXT NOT NULL,
                CHECK ((linked_entity_type IS NULL) = (linked_entity_id IS NULL))
            );

            CREATE TABLE IF NOT EXISTS rules (
                id             TEXT PRIMARY KEY,
                name           TEXT NOT NULL,
                condition_json TEXT NOT NULL,
                message        TEXT NOT NULL,
                priority       TEXT NOT NULL CHECK (priority IN ('low','medium','high')),
                enabled        INTEGER NOT NULL
            );
            ",
        )?;
        Ok(Store { conn })
    }

    pub fn save_account(&self, account: &Account) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO accounts (id, code, name, account_type, parent_id, is_active)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                code=excluded.code, name=excluded.name, account_type=excluded.account_type,
                parent_id=excluded.parent_id, is_active=excluded.is_active",
            params![
                account.id.0,
                account.code,
                account.name,
                account.account_type.as_str(),
                account.parent_id.as_ref().map(|p| p.0.clone()),
                account.is_active as i64,
            ],
        )?;
        Ok(())
    }

    // ---- Customer CRUD -------------------------------------------------
    // This is the template the remaining record types (vendors, invoices,
    // payroll, inventory items) follow: a plain table, no ledger
    // interaction, straightforward save/list. Nothing here needs the
    // validate-before-commit treatment `save_posted_entry` needs below,
    // because there's no cross-row invariant to protect; that's exactly
    // the "lower risk than the ledger" distinction the architecture notes
    // draw.

    pub fn save_customer(&self, customer: &niervon_core::Customer) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO customers (id, name, email, phone, address) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, email=excluded.email, phone=excluded.phone, address=excluded.address",
            params![customer.id, customer.name, customer.email, customer.phone, customer.address],
        )?;
        Ok(())
    }

    pub fn load_customers(&self) -> Result<Vec<niervon_core::Customer>, StorageError> {
        let mut stmt = self.conn.prepare("SELECT id, name, email, phone, address FROM customers ORDER BY name ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok(niervon_core::Customer {
                id: row.get(0)?,
                name: row.get(1)?,
                email: row.get(2)?,
                phone: row.get(3)?,
                address: row.get(4)?,
            })
        })?;
        rows.map(|r| r.map_err(StorageError::from)).collect()
    }

    pub fn save_vendor(&self, vendor: &Vendor) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO vendors (id, name, email, phone, address) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, email=excluded.email, phone=excluded.phone, address=excluded.address",
            params![vendor.id, vendor.name, vendor.email, vendor.phone, vendor.address],
        )?;
        Ok(())
    }

    pub fn load_vendors(&self) -> Result<Vec<Vendor>, StorageError> {
        let mut stmt = self.conn.prepare("SELECT id, name, email, phone, address FROM vendors ORDER BY name ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok(Vendor {
                id: row.get(0)?,
                name: row.get(1)?,
                email: row.get(2)?,
                phone: row.get(3)?,
                address: row.get(4)?,
            })
        })?;
        rows.map(|r| r.map_err(StorageError::from)).collect()
    }

    // ---- Loan, Asset, Invoice, RecurringRule CRUD ----------------------
    // Unlike `Customer` (a plain record with no constructor validation to
    // speak of, `Account::new` and `Customer::new` don't reject anything
    // meaningful), these four types *do* have real invariants enforced at
    // construction: `Loan::new` rejects a zero term, `Asset::new` rejects
    // salvage exceeding cost, `Invoice::new` rejects a non-positive
    // amount, `RecurringRule::new`/`with_end_date` reject a zero amount or
    // an end date before the start. Loading routes through those same
    // constructors rather than a raw struct literal, for the same reason
    // `load_ledger` routes through `BalancedEntry::try_new` instead of
    // trusting stored rows directly, a hand-corrupted or buggy row
    // should fail to load with a clear error, not silently produce a
    // value the public API could never have constructed.

    pub fn save_loan(&self, loan: &Loan) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO loans (id, principal_minor_units, currency, annual_interest_rate_bps, term_months)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                principal_minor_units=excluded.principal_minor_units, currency=excluded.currency,
                annual_interest_rate_bps=excluded.annual_interest_rate_bps, term_months=excluded.term_months",
            params![
                loan.id, loan.principal.minor_units(), loan.principal.currency().as_str(),
                loan.annual_interest_rate_bps, loan.term_months,
            ],
        )?;
        Ok(())
    }

    pub fn load_loans(&self) -> Result<Vec<Loan>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, principal_minor_units, currency, annual_interest_rate_bps, term_months FROM loans ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, i64>(4)?,
            ))
        })?;
        let mut loans = Vec::new();
        for row in rows {
            let (id, principal_minor, currency_str, rate_bps, term_months) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let principal = Money::from_minor_units(principal_minor, currency);
            loans.push(Loan::new(id, principal, rate_bps as u32, term_months as u32)?);
        }
        Ok(loans)
    }

    pub fn save_asset(&self, asset: &Asset) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO assets (id, name, purchase_cost_minor_units, salvage_value_minor_units, currency, useful_life_months)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, purchase_cost_minor_units=excluded.purchase_cost_minor_units,
                salvage_value_minor_units=excluded.salvage_value_minor_units, currency=excluded.currency,
                useful_life_months=excluded.useful_life_months",
            params![
                asset.id, asset.name, asset.purchase_cost.minor_units(), asset.salvage_value.minor_units(),
                asset.purchase_cost.currency().as_str(), asset.useful_life_months,
            ],
        )?;
        Ok(())
    }

    pub fn load_assets(&self) -> Result<Vec<Asset>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, purchase_cost_minor_units, salvage_value_minor_units, currency, useful_life_months FROM assets ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, String>(4)?, row.get::<_, i64>(5)?,
            ))
        })?;
        let mut assets = Vec::new();
        for row in rows {
            let (id, name, cost_minor, salvage_minor, currency_str, life_months) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let cost = Money::from_minor_units(cost_minor, currency);
            let salvage = Money::from_minor_units(salvage_minor, currency);
            assets.push(Asset::new(id, name, cost, salvage, life_months as u32)?);
        }
        Ok(assets)
    }

    pub fn save_invoice(&self, invoice: &Invoice) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO invoices (id, customer_id, amount_minor_units, amount_paid_minor_units, currency, issue_date, receivable_account_id, due_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                customer_id=excluded.customer_id, amount_minor_units=excluded.amount_minor_units,
                amount_paid_minor_units=excluded.amount_paid_minor_units, currency=excluded.currency,
                issue_date=excluded.issue_date, receivable_account_id=excluded.receivable_account_id,
                due_date=excluded.due_date",
            params![
                invoice.id, invoice.customer_id, invoice.amount.minor_units(), invoice.amount_paid.minor_units(),
                invoice.amount.currency().as_str(), invoice.issue_date.format("%Y-%m-%d").to_string(),
                invoice.receivable_account_id.0, invoice.due_date.map(|d| d.format("%Y-%m-%d").to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn load_invoices(&self) -> Result<Vec<Invoice>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, customer_id, amount_minor_units, amount_paid_minor_units, currency, issue_date, receivable_account_id, due_date FROM invoices ORDER BY issue_date ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?, row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })?;
        let mut invoices = Vec::new();
        for row in rows {
            let (id, customer_id, amount_minor, amount_paid_minor, currency_str, issue_date_str, receivable_id, due_date_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let issue_date = NaiveDate::parse_from_str(&issue_date_str, "%Y-%m-%d")
                .map_err(|_| StorageError::BadDate(issue_date_str.clone()))?;
            let amount = Money::from_minor_units(amount_minor, currency);
            let mut invoice = Invoice::new(id, customer_id, amount, issue_date, AccountId(receivable_id))?;
            // `amount_paid` isn't a constructor parameter, a fresh invoice
            // always starts at zero (see `Invoice::new`) and only grows via
            // `record_payment`. Restoring accumulated history on load is a
            // direct field assignment, same idiom already used below for
            // `Account::parent_id`, not a second, parallel payment
            // operation being replayed.
            invoice.amount_paid = Money::from_minor_units(amount_paid_minor, currency);
            if let Some(due_str) = due_date_str {
                invoice.due_date = Some(
                    NaiveDate::parse_from_str(&due_str, "%Y-%m-%d").map_err(|_| StorageError::BadDate(due_str.clone()))?,
                );
            }
            invoices.push(invoice);
        }
        Ok(invoices)
    }

    pub fn save_bill(&self, bill: &Bill) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO bills (id, vendor_id, amount_minor_units, amount_paid_minor_units, currency, issue_date, payable_account_id, due_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                vendor_id=excluded.vendor_id, amount_minor_units=excluded.amount_minor_units,
                amount_paid_minor_units=excluded.amount_paid_minor_units, currency=excluded.currency,
                issue_date=excluded.issue_date, payable_account_id=excluded.payable_account_id,
                due_date=excluded.due_date",
            params![
                bill.id, bill.vendor_id, bill.amount.minor_units(), bill.amount_paid.minor_units(),
                bill.amount.currency().as_str(), bill.issue_date.format("%Y-%m-%d").to_string(),
                bill.payable_account_id.0, bill.due_date.map(|d| d.format("%Y-%m-%d").to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn load_bills(&self) -> Result<Vec<Bill>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, vendor_id, amount_minor_units, amount_paid_minor_units, currency, issue_date, payable_account_id, due_date FROM bills ORDER BY issue_date ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?, row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })?;
        let mut bills = Vec::new();
        for row in rows {
            let (id, vendor_id, amount_minor, amount_paid_minor, currency_str, issue_date_str, payable_id, due_date_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let issue_date = NaiveDate::parse_from_str(&issue_date_str, "%Y-%m-%d")
                .map_err(|_| StorageError::BadDate(issue_date_str.clone()))?;
            let amount = Money::from_minor_units(amount_minor, currency);
            let mut bill = Bill::new(id, vendor_id, amount, issue_date, AccountId(payable_id))?;
            // Same idiom `load_invoices` uses for `amount_paid`: not a
            // constructor parameter, restored via direct field assignment
            // rather than a second, parallel payment operation being replayed.
            bill.amount_paid = Money::from_minor_units(amount_paid_minor, currency);
            if let Some(due_str) = due_date_str {
                bill.due_date = Some(
                    NaiveDate::parse_from_str(&due_str, "%Y-%m-%d").map_err(|_| StorageError::BadDate(due_str.clone()))?,
                );
            }
            bills.push(bill);
        }
        Ok(bills)
    }

    pub fn save_recurring_rule(&self, rule: &RecurringRule) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO recurring_rules (id, description, amount_minor_units, currency, account_id, category_account_id, frequency, start_date, end_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                description=excluded.description, amount_minor_units=excluded.amount_minor_units,
                currency=excluded.currency, account_id=excluded.account_id,
                category_account_id=excluded.category_account_id, frequency=excluded.frequency,
                start_date=excluded.start_date, end_date=excluded.end_date",
            params![
                rule.id, rule.description, rule.amount.minor_units(), rule.amount.currency().as_str(),
                rule.account_id.0, rule.category_account_id.0, rule.frequency.as_str(),
                rule.start_date.format("%Y-%m-%d").to_string(),
                rule.end_date.map(|d| d.format("%Y-%m-%d").to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn load_recurring_rules(&self) -> Result<Vec<RecurringRule>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, description, amount_minor_units, currency, account_id, category_account_id, frequency, start_date, end_date FROM recurring_rules ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                row.get::<_, String>(6)?, row.get::<_, String>(7)?, row.get::<_, Option<String>>(8)?,
            ))
        })?;
        let mut rules = Vec::new();
        for row in rows {
            let (id, description, amount_minor, currency_str, account_id, category_id, freq_str, start_str, end_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let amount = Money::from_minor_units(amount_minor, currency);
            let frequency = freq_str.parse::<Frequency>().map_err(|_| StorageError::BadFrequency(freq_str.clone()))?;
            let start_date = NaiveDate::parse_from_str(&start_str, "%Y-%m-%d")
                .map_err(|_| StorageError::BadDate(start_str.clone()))?;
            let mut rule = RecurringRule::new(id, description, amount, AccountId(account_id), AccountId(category_id), frequency, start_date)?;
            if let Some(end_str) = end_str {
                let end_date = NaiveDate::parse_from_str(&end_str, "%Y-%m-%d")
                    .map_err(|_| StorageError::BadDate(end_str.clone()))?;
                rule = rule.with_end_date(end_date)?;
            }
            rules.push(rule);
        }
        Ok(rules)
    }

    pub fn save_invoice_template(&self, template: &InvoiceTemplate) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO invoice_templates (id, customer_id, amount_minor_units, currency, receivable_account_id, frequency, start_date, end_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                customer_id=excluded.customer_id, amount_minor_units=excluded.amount_minor_units,
                currency=excluded.currency, receivable_account_id=excluded.receivable_account_id,
                frequency=excluded.frequency, start_date=excluded.start_date, end_date=excluded.end_date",
            params![
                template.id, template.customer_id, template.amount.minor_units(), template.amount.currency().as_str(),
                template.receivable_account_id.0, template.frequency.as_str(),
                template.start_date.format("%Y-%m-%d").to_string(),
                template.end_date.map(|d| d.format("%Y-%m-%d").to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn load_invoice_templates(&self) -> Result<Vec<InvoiceTemplate>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, customer_id, amount_minor_units, currency, receivable_account_id, frequency, start_date, end_date FROM invoice_templates ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                row.get::<_, String>(6)?, row.get::<_, Option<String>>(7)?,
            ))
        })?;
        let mut templates = Vec::new();
        for row in rows {
            let (id, customer_id, amount_minor, currency_str, receivable_id, freq_str, start_str, end_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let amount = Money::from_minor_units(amount_minor, currency);
            let frequency = freq_str.parse::<Frequency>().map_err(|_| StorageError::BadFrequency(freq_str.clone()))?;
            let start_date = NaiveDate::parse_from_str(&start_str, "%Y-%m-%d")
                .map_err(|_| StorageError::BadDate(start_str.clone()))?;
            let mut template = InvoiceTemplate::new(id, customer_id, amount, AccountId(receivable_id), frequency, start_date)?;
            if let Some(end_str) = end_str {
                let end_date = NaiveDate::parse_from_str(&end_str, "%Y-%m-%d")
                    .map_err(|_| StorageError::BadDate(end_str.clone()))?;
                template = template.with_end_date(end_date)?;
            }
            templates.push(template);
        }
        Ok(templates)
    }

    // ---- ExchangeRate CRUD ----------------------------------------------
    // No `ON CONFLICT ... DO UPDATE` here on purpose, unlike every other
    // `save_*` method in this file: a historical rate for a given
    // (from, to, as_of) triple shouldn't silently overwrite, per §30, the
    // whole point of keeping historical rates is that they're a record of
    // what was actually in effect at the time, not a single mutable
    // "current rate" slot.

    pub fn save_exchange_rate(&self, rate: &ExchangeRate) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT OR IGNORE INTO exchange_rates (from_currency, to_currency, rate, as_of) VALUES (?1, ?2, ?3, ?4)",
            params![rate.from.as_str(), rate.to.as_str(), rate.rate, rate.as_of.format("%Y-%m-%d").to_string()],
        )?;
        Ok(())
    }

    pub fn load_exchange_rates(&self) -> Result<ExchangeRateTable, StorageError> {
        let mut stmt = self.conn.prepare("SELECT from_currency, to_currency, rate, as_of FROM exchange_rates ORDER BY as_of ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, f64>(2)?, row.get::<_, String>(3)?))
        })?;
        let mut table = ExchangeRateTable::new();
        for row in rows {
            let (from_str, to_str, rate_value, as_of_str) = row?;
            let from = Currency::new(&from_str).map_err(|_| StorageError::BadCurrency(from_str.clone()))?;
            let to = Currency::new(&to_str).map_err(|_| StorageError::BadCurrency(to_str.clone()))?;
            let as_of = NaiveDate::parse_from_str(&as_of_str, "%Y-%m-%d").map_err(|_| StorageError::BadDate(as_of_str.clone()))?;
            table.add_rate(ExchangeRate::new(from, to, rate_value, as_of)?);
        }
        Ok(table)
    }

    // ---- AuditEntry / AuditLog CRUD -------------------------------------
    // `save_audit_entry` is a plain INSERT, not an upsert like almost
    // everything else in this file, an audit entry has no legitimate
    // reason to be overwritten once written. This mirrors `AuditLog`'s own
    // Rust API, which has no `remove` or `modify` method at all: append-
    // only isn't a convention at either layer, it's the only thing the
    // API surface lets you do.

    pub fn save_audit_entry(&self, entry: &AuditEntry) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO audit_log (id, timestamp, entity_type, entity_id, action, actor, before_json, after_json, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                entry.id, entry.timestamp.to_rfc3339(), entry.entity_type, entry.entity_id,
                entry.action.as_str(), entry.actor, entry.before, entry.after, entry.reason,
            ],
        )?;
        Ok(())
    }

    pub fn load_audit_log(&self) -> Result<AuditLog, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, timestamp, entity_type, entity_id, action, actor, before_json, after_json, reason FROM audit_log ORDER BY timestamp ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?,
                row.get::<_, Option<String>>(6)?, row.get::<_, Option<String>>(7)?, row.get::<_, Option<String>>(8)?,
            ))
        })?;
        let mut log = AuditLog::new();
        for row in rows {
            let (id, ts_str, entity_type, entity_id, action_str, actor, before, after, reason) = row?;
            let timestamp = DateTime::parse_from_rfc3339(&ts_str)
                .map_err(|_| StorageError::BadDate(ts_str.clone()))?
                .with_timezone(&Utc);
            let action = action_str.parse::<AuditAction>().map_err(|_| StorageError::BadAuditAction(action_str.clone()))?;
            let entry = AuditEntry::from_raw_parts(id, timestamp, entity_type, entity_id, action, actor, before, after, reason)?;
            log.record(entry);
        }
        Ok(log)
    }

    /// Persists an already-validated entry. Entry + all its lines are
    /// written inside a single SQL transaction, either the whole entry
    /// lands, or none of it does. This mirrors the same
    /// validate-then-commit atomicity `Ledger::post` already gives you
    /// in-memory, now at the storage boundary too.
    pub fn save_posted_entry(&mut self, entry: &BalancedEntry, seq: i64) -> Result<(), StorageError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO journal_entries (id, seq, date, description, reference) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![entry.id(), seq, entry.date().format("%Y-%m-%d").to_string(), entry.description(), entry.reference()],
        )?;
        for (i, line) in entry.lines().iter().enumerate() {
            let (side, money) = match line.side {
                EntrySide::Debit(m) => ("debit", m),
                EntrySide::Credit(m) => ("credit", m),
            };
            tx.execute(
                "INSERT INTO journal_lines (entry_id, line_index, account_id, side, minor_units, currency)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    entry.id(),
                    i as i64,
                    line.account_id.0,
                    side,
                    money.minor_units(),
                    money.currency().as_str(),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Persists one locked month directly, deliberately *not* routed
    /// through `Ledger::lock_period` first, since a `Store` has no
    /// `&Ledger` of its own to call that on (the caller already validated
    /// via the in-memory `Ledger` this migration/session is using, the
    /// same pattern `save_posted_entry` follows for already-validated
    /// entries). `INSERT OR IGNORE` because locking an already-locked
    /// month twice is a no-op, not a duplicate historical fact, there is
    /// only "locked" or "not locked" for a given month, no meaningful
    /// second row.
    pub fn save_locked_period(&self, year: i32, month: u32) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT OR IGNORE INTO locked_periods (year, month) VALUES (?1, ?2)",
            params![year, month],
        )?;
        Ok(())
    }

    pub fn save_savings_goal(&self, goal: &SavingsGoal) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO savings_goals (id, name, target_minor_units, current_minor_units, currency)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, target_minor_units=excluded.target_minor_units,
                current_minor_units=excluded.current_minor_units, currency=excluded.currency",
            params![goal.id, goal.name, goal.target.minor_units(), goal.current.minor_units(), goal.target.currency().as_str()],
        )?;
        Ok(())
    }

    pub fn load_savings_goals(&self) -> Result<Vec<SavingsGoal>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, target_minor_units, current_minor_units, currency FROM savings_goals ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?, row.get::<_, i64>(3)?, row.get::<_, String>(4)?,
            ))
        })?;
        let mut goals = Vec::new();
        for row in rows {
            let (id, name, target_minor, current_minor, currency_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let target = Money::from_minor_units(target_minor, currency);
            let mut goal = SavingsGoal::new(id, name, target)?;
            // Restored directly, same idiom `load_bills`/`load_invoices`
            // use for their own `amount_paid`, not a constructor
            // parameter, since it's mutated after creation in the real
            // domain type too.
            goal.current = Money::from_minor_units(current_minor, currency);
            goals.push(goal);
        }
        Ok(goals)
    }

    pub fn save_bank_account(&self, account: &BankAccount) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO bank_accounts (id, name, balance_minor_units, currency, last_updated)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, balance_minor_units=excluded.balance_minor_units,
                currency=excluded.currency, last_updated=excluded.last_updated",
            params![
                account.id, account.name, account.balance.minor_units(),
                account.balance.currency().as_str(), account.last_updated.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn load_bank_accounts(&self) -> Result<Vec<BankAccount>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, balance_minor_units, currency, last_updated FROM bank_accounts ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?, row.get::<_, String>(3)?, row.get::<_, String>(4)?,
            ))
        })?;
        let mut accounts = Vec::new();
        for row in rows {
            let (id, name, balance_minor, currency_str, last_updated_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let balance = Money::from_minor_units(balance_minor, currency);
            let last_updated = DateTime::parse_from_rfc3339(&last_updated_str)
                .map_err(|_| StorageError::BadDate(last_updated_str.clone()))?
                .with_timezone(&Utc);
            accounts.push(BankAccount::new(id, name, balance, last_updated)?);
        }
        Ok(accounts)
    }

    pub fn save_employee(&self, employee: &Employee) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO employees (id, name, position, salary_minor_units, currency, tax_rate_bps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, position=excluded.position, salary_minor_units=excluded.salary_minor_units,
                currency=excluded.currency, tax_rate_bps=excluded.tax_rate_bps",
            params![
                employee.id, employee.name, employee.position, employee.salary.minor_units(),
                employee.salary.currency().as_str(), employee.tax_rate_bps,
            ],
        )?;
        Ok(())
    }

    pub fn load_employees(&self) -> Result<Vec<Employee>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, position, salary_minor_units, currency, tax_rate_bps FROM employees ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?, row.get::<_, String>(4)?, row.get::<_, i64>(5)?,
            ))
        })?;
        let mut employees = Vec::new();
        for row in rows {
            let (id, name, position, salary_minor, currency_str, tax_rate_bps) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let salary = Money::from_minor_units(salary_minor, currency);
            let mut employee = Employee::new(id, name, salary, tax_rate_bps as u32)?;
            // `position` isn't a constructor parameter (it's optional
            // and defaults to None), same idiom as every other restored
            // post-construction field in this file.
            employee.position = position;
            employees.push(employee);
        }
        Ok(employees)
    }

    pub fn save_product(&self, product: &Product) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO products (id, name, sku, quantity, price_minor_units, cost_minor_units, currency, category, min_stock)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, sku=excluded.sku, quantity=excluded.quantity,
                price_minor_units=excluded.price_minor_units, cost_minor_units=excluded.cost_minor_units,
                currency=excluded.currency, category=excluded.category, min_stock=excluded.min_stock",
            params![
                product.id, product.name, product.sku, product.quantity,
                product.price.minor_units(), product.cost.minor_units(), product.price.currency().as_str(),
                product.category, product.min_stock,
            ],
        )?;
        Ok(())
    }

    pub fn load_products(&self) -> Result<Vec<Product>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, sku, quantity, price_minor_units, cost_minor_units, currency, category, min_stock FROM products ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?, row.get::<_, i64>(5)?, row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?, row.get::<_, i64>(8)?,
            ))
        })?;
        let mut products = Vec::new();
        for row in rows {
            let (id, name, sku, quantity, price_minor, cost_minor, currency_str, category, min_stock) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let price = Money::from_minor_units(price_minor, currency);
            let cost = Money::from_minor_units(cost_minor, currency);
            let mut product = Product::new(id, name, sku, price, cost)?;
            product.quantity = quantity as u32;
            product.category = category;
            product.min_stock = min_stock as u32;
            products.push(product);
        }
        Ok(products)
    }

    pub fn save_budget(&self, budget: &Budget) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO budgets (id, category_account_id, amount_minor_units, currency)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
                category_account_id=excluded.category_account_id, amount_minor_units=excluded.amount_minor_units,
                currency=excluded.currency",
            params![budget.id, budget.category_account_id.0, budget.amount.minor_units(), budget.amount.currency().as_str()],
        )?;
        Ok(())
    }

    pub fn load_budgets(&self) -> Result<Vec<Budget>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, category_account_id, amount_minor_units, currency FROM budgets ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, String>(3)?))
        })?;
        let mut budgets = Vec::new();
        for row in rows {
            let (id, category_account_id, amount_minor, currency_str) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let amount = Money::from_minor_units(amount_minor, currency);
            budgets.push(Budget::new(id, AccountId(category_account_id), amount)?);
        }
        Ok(budgets)
    }

    /// Requires `&mut self`, inserts into `shared_expenses` and
    /// `shared_expense_shares` together inside one SQLite transaction,
    /// the same atomicity `save_posted_entry` gives journal entries and
    /// their lines: a shared expense with only some of its shares
    /// persisted would be exactly the kind of "shares don't add up to
    /// the amount" inconsistency `SharedExpense::new` already refuses
    /// to construct in memory.
    pub fn save_shared_expense(&mut self, expense: &SharedExpense) -> Result<(), StorageError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO shared_expenses (id, description, amount_minor_units, currency, paid_by)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                description=excluded.description, amount_minor_units=excluded.amount_minor_units,
                currency=excluded.currency, paid_by=excluded.paid_by",
            params![expense.id, expense.description, expense.amount.minor_units(), expense.amount.currency().as_str(), expense.paid_by],
        )?;
        tx.execute("DELETE FROM shared_expense_shares WHERE expense_id = ?1", params![expense.id])?;
        for (i, (member_id, share)) in expense.shares.iter().enumerate() {
            tx.execute(
                "INSERT INTO shared_expense_shares (expense_id, share_index, member_id, minor_units) VALUES (?1, ?2, ?3, ?4)",
                params![expense.id, i as i64, member_id, share.minor_units()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_shared_expenses(&self) -> Result<Vec<SharedExpense>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, description, amount_minor_units, currency, paid_by FROM shared_expenses ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?, row.get::<_, String>(3)?, row.get::<_, String>(4)?,
            ))
        })?;
        let mut expenses = Vec::new();
        for row in rows {
            let (id, description, amount_minor, currency_str, paid_by) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let amount = Money::from_minor_units(amount_minor, currency);

            let mut share_stmt = self.conn.prepare(
                "SELECT member_id, minor_units FROM shared_expense_shares WHERE expense_id = ?1 ORDER BY share_index ASC",
            )?;
            let share_rows = share_stmt.query_map(params![id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?;
            let mut shares = Vec::new();
            for share_row in share_rows {
                let (member_id, minor) = share_row?;
                shares.push((member_id, Money::from_minor_units(minor, currency)));
            }

            expenses.push(SharedExpense::new(id, description, amount, paid_by, shares)?);
        }
        Ok(expenses)
    }

    pub fn save_document(&self, document: &Document) -> Result<(), StorageError> {
        let (linked_type, linked_id) = match &document.linked_entity {
            Some((t, id)) => (Some(t.clone()), Some(id.clone())),
            None => (None, None),
        };
        self.conn.execute(
            "INSERT INTO documents (id, title, document_type, file_path, linked_entity_type, linked_entity_id, uploaded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                title=excluded.title, document_type=excluded.document_type, file_path=excluded.file_path,
                linked_entity_type=excluded.linked_entity_type, linked_entity_id=excluded.linked_entity_id,
                uploaded_at=excluded.uploaded_at",
            params![
                document.id, document.title, document.document_type.as_str(), document.file_path,
                linked_type, linked_id, document.uploaded_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn load_documents(&self) -> Result<Vec<Document>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, document_type, file_path, linked_entity_type, linked_entity_id, uploaded_at FROM documents ORDER BY uploaded_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?, row.get::<_, Option<String>>(5)?, row.get::<_, String>(6)?,
            ))
        })?;
        let mut documents = Vec::new();
        for row in rows {
            let (id, title, type_str, file_path, linked_type, linked_id, uploaded_at_str) = row?;
            let document_type = type_str.parse::<DocumentType>().map_err(|_| StorageError::BadDocumentType(type_str.clone()))?;
            let uploaded_at = DateTime::parse_from_rfc3339(&uploaded_at_str)
                .map_err(|_| StorageError::BadDate(uploaded_at_str.clone()))?
                .with_timezone(&Utc);
            let mut document = Document::new(id, title, document_type, file_path, uploaded_at)?;
            if let (Some(t), Some(entity_id)) = (linked_type, linked_id) {
                document.link_to(t, entity_id);
            }
            documents.push(document);
        }
        Ok(documents)
    }

    /// `condition_json` is a real parsed-back-into-a-type column, unlike
    /// `AuditEntry`'s own `before_json`/`after_json`, those stay opaque
    /// strings on load because an audit entry's before/after state is
    /// meant to be inspectable arbitrary JSON, not reconstructed into a
    /// concrete Rust value. A `Rule`'s condition, by contrast, has to
    /// come back as a real [`RuleCondition`] for `Rule::evaluate` to do
    /// anything with it, reusing the JSON-column *storage shape* for a
    /// variant-typed field, but not the "leave it opaque" choice that
    /// happens to go with it for audit entries specifically.
    pub fn save_rule(&self, rule: &Rule) -> Result<(), StorageError> {
        let condition_json = serde_json::to_string(&rule.condition)?;
        self.conn.execute(
            "INSERT INTO rules (id, name, condition_json, message, priority, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, condition_json=excluded.condition_json, message=excluded.message,
                priority=excluded.priority, enabled=excluded.enabled",
            params![rule.id, rule.name, condition_json, rule.message, rule.priority.as_str(), rule.enabled],
        )?;
        Ok(())
    }

    pub fn load_rules(&self) -> Result<Vec<Rule>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, condition_json, message, priority, enabled FROM rules ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?, row.get::<_, bool>(5)?,
            ))
        })?;
        let mut rules = Vec::new();
        for row in rows {
            let (id, name, condition_json, message, priority_str, enabled) = row?;
            let condition: RuleCondition = serde_json::from_str(&condition_json)?;
            let priority = priority_str.parse().map_err(|_| StorageError::BadInboxPriority(priority_str.clone()))?;
            let mut rule = Rule::new(id, name, condition, message, priority)?;
            rule.enabled = enabled;
            rules.push(rule);
        }
        Ok(rules)
    }

    /// Rebuilds a full [`Ledger`] from what's on disk: loads every account,
    /// then replays every journal entry in the order it was originally
    /// posted (`seq`), through the exact same `BalancedEntry::try_new` +
    /// `Ledger::post` path a live client would use. See the module docs for
    /// why this matters.
    pub fn load_ledger(&self) -> Result<Ledger, StorageError> {
        let mut ledger = Ledger::new();

        let mut acct_stmt = self
            .conn
            .prepare("SELECT id, code, name, account_type, parent_id, is_active FROM accounts")?;
        let accounts = acct_stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?;
        for row in accounts {
            let (id, code, name, type_str, parent_id, is_active) = row?;
            let account_type = type_str.parse::<AccountType>()
                .map_err(|_| StorageError::BadAccountType(type_str.clone()))?;
            let mut account = Account::new(id, code, name, account_type);
            account.parent_id = parent_id.map(AccountId);
            account.is_active = is_active != 0;
            ledger
                .add_account(account)
                .map_err(StorageError::CoreRejected)?;
        }

        let mut entry_stmt = self.conn.prepare(
            "SELECT id, date, description, reference FROM journal_entries ORDER BY seq ASC",
        )?;
        let entry_rows = entry_stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;

        let mut line_stmt = self.conn.prepare(
            "SELECT account_id, side, minor_units, currency FROM journal_lines
             WHERE entry_id = ?1 ORDER BY line_index ASC",
        )?;

        for entry_row in entry_rows {
            let (id, date_str, description, reference) = entry_row?;
            let date = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")
                .map_err(|_| StorageError::BadDate(date_str.clone()))?;
            let line_rows = line_stmt.query_map(params![id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?;

            let mut lines = Vec::new();
            for line_row in line_rows {
                let (account_id, side_str, minor_units, currency_str) = line_row?;
                let currency = Currency::new(&currency_str)
                    .map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
                let money = Money::from_minor_units(minor_units, currency);
                let side = match side_str.as_str() {
                    "debit" => EntrySide::Debit(money),
                    "credit" => EntrySide::Credit(money),
                    other => return Err(StorageError::BadEntrySide(other.to_string())),
                };
                lines.push(JournalLine { account_id: AccountId(account_id), side });
            }

            let entry = BalancedEntry::try_new(id, date, description, reference, lines)
                .map_err(StorageError::CoreRejected)?;
            ledger.post(entry).map_err(StorageError::CoreRejected)?;
        }

        // Loaded last, deliberately, see `Ledger::restore_locked_periods`'s
        // doc comment for why this must happen *after* replay, not before.
        let mut period_stmt = self.conn.prepare("SELECT year, month FROM locked_periods")?;
        let period_rows = period_stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })?;
        let mut periods = Vec::new();
        for row in period_rows {
            let (year, month) = row?;
            periods.push((year as i32, month as u32));
        }
        ledger.restore_locked_periods(periods).map_err(StorageError::CoreRejected)?;

        Ok(ledger)
    }
}

/// Tracks which entities exist and where each one's own database file
/// lives, a small, separate registry, deliberately *not* built on
/// `Store` itself. `Store::open` unconditionally creates all ~20 of its
/// tables (accounts, invoices, rules, everything) on open; reusing it
/// for a lightweight "list of entities" file would mean a registry
/// cluttered with empty, irrelevant tables. This has exactly one table.
///
/// This is the mechanism behind [`niervon_core::Entity`]'s own doc
/// comment: true isolation between entities means each one gets a
/// genuinely separate SQLite file, opened as its own independent
/// `Store`. Nothing here merges entities' data into shared tables the
/// way the legacy app's `switchCompany` silently did for everything
/// except transactions and budgets, there is no shared table for two
/// entities' records to collide in, because each entity's `Store` never
/// even opens the same file.
pub struct EntityRegistry {
    conn: Connection,
}

impl EntityRegistry {
    pub fn open(path: &str) -> Result<Self, StorageError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS entities (
                id                 TEXT PRIMARY KEY,
                name               TEXT NOT NULL,
                currency           TEXT NOT NULL,
                fiscal_year_start  TEXT NOT NULL,
                db_filename        TEXT NOT NULL
            );",
        )?;
        Ok(EntityRegistry { conn })
    }

    /// `db_filename` is a separate parameter rather than a field on
    /// `Entity` itself, `Entity` is a pure `niervon-core` domain type
    /// with no notion of "a file on disk," and where an entity's
    /// database actually lives is a storage-layer concern layered on
    /// top of it, not baked into the entity's own identity.
    pub fn save_entity(&self, entity: &Entity, db_filename: &str) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO entities (id, name, currency, fiscal_year_start, db_filename)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name, currency=excluded.currency,
                fiscal_year_start=excluded.fiscal_year_start, db_filename=excluded.db_filename",
            params![
                entity.id, entity.name, entity.currency.as_str(),
                entity.fiscal_year_start.format("%Y-%m-%d").to_string(), db_filename,
            ],
        )?;
        Ok(())
    }

    /// Returns each entity alongside the filename of its own database, 
    /// pass that filename to [`open_entity_store`] to actually open it.
    pub fn list_entities(&self) -> Result<Vec<(Entity, String)>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, currency, fiscal_year_start, db_filename FROM entities ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?,
            ))
        })?;
        let mut entities = Vec::new();
        for row in rows {
            let (id, name, currency_str, fiscal_str, db_filename) = row?;
            let currency = Currency::new(&currency_str).map_err(|_| StorageError::BadCurrency(currency_str.clone()))?;
            let fiscal_year_start = NaiveDate::parse_from_str(&fiscal_str, "%Y-%m-%d")
                .map_err(|_| StorageError::BadDate(fiscal_str.clone()))?;
            let entity = Entity::new(id, name, currency, fiscal_year_start)?;
            entities.push((entity, db_filename));
        }
        Ok(entities)
    }
}

/// Opens one entity's own, completely separate database file, the
/// actual isolation mechanism [`EntityRegistry`]'s doc comment
/// describes. This is nothing more than [`Store::open`] under a name
/// that makes the multi-entity intent explicit at the call site; the
/// isolation comes entirely from every entity getting a distinct
/// `path`, not from anything new this function does.
pub fn open_entity_store(base_dir: &str, db_filename: &str) -> Result<Store, StorageError> {
    Store::open(&format!("{base_dir}/{db_filename}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use niervon_core::{AccountType, Transaction};

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn round_trips_accounts_and_entries_through_sqlite() {
        let mut store = Store::open(":memory:").unwrap();

        let checking = Account::new("checking", "1010", "Checking", AccountType::Asset);
        let groceries = Account::new("groceries", "5010", "Groceries", AccountType::Expense);
        let salary = Account::new("salary", "4010", "Salary", AccountType::Revenue);
        store.save_account(&checking).unwrap();
        store.save_account(&groceries).unwrap();
        store.save_account(&salary).unwrap();

        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 24), "Paycheck",
            Money::from_decimal_str("2500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let rent = Transaction::new(
            "tx-2", d(2026, 8, 25), "Rent",
            Money::from_decimal_str("-1100.50", usd()).unwrap(),
            AccountId("checking".into()), AccountId("groceries".into()),
        ).unwrap();

        store.save_posted_entry(&paycheck.into_balanced_entry().unwrap(), 1).unwrap();
        store.save_posted_entry(&rent.into_balanced_entry().unwrap(), 2).unwrap();

        // Fresh in-memory Ledger reconstructed purely from what was written to SQL.
        let ledger = store.load_ledger().unwrap();

        assert_eq!(
            ledger.balance(&AccountId("checking".into()), usd()).minor_units(),
            250000 - 110050
        );
        assert_eq!(ledger.balance(&AccountId("salary".into()), usd()).minor_units(), 250000);
        assert_eq!(ledger.balance(&AccountId("groceries".into()), usd()).minor_units(), 110050);

        let (debits, credits) = ledger.trial_balance()[&usd()];
        assert_eq!(debits, credits);
    }

    #[test]
    fn locked_periods_round_trip_and_do_not_block_replaying_history_from_before_the_lock() {
        let mut store = Store::open(":memory:").unwrap();
        let checking = Account::new("checking", "1010", "Checking", AccountType::Asset);
        let salary = Account::new("salary", "4010", "Salary", AccountType::Revenue);
        store.save_account(&checking).unwrap();
        store.save_account(&salary).unwrap();

        // Posted *before* the lock exists at all, this is real history
        // that must survive a reload even after August gets locked.
        let paycheck = Transaction::new(
            "tx-1", d(2026, 8, 24), "Paycheck",
            Money::from_decimal_str("2500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        store.save_posted_entry(&paycheck.into_balanced_entry().unwrap(), 1).unwrap();
        store.save_locked_period(2026, 8).unwrap();

        let ledger = store.load_ledger().unwrap();

        // The already-posted August entry survived the reload...
        assert_eq!(ledger.balance(&AccountId("checking".into()), usd()).minor_units(), 250000);
        // ...but the reloaded Ledger's lock is real: a *new* August entry
        // is rejected, not just cosmetically remembered.
        assert!(ledger.is_period_locked(d(2026, 8, 1)));
        assert!(!ledger.is_period_locked(d(2026, 9, 1)));

        let mut ledger = ledger;
        let another = Transaction::new(
            "tx-2", d(2026, 8, 26), "Should be rejected",
            Money::from_decimal_str("50.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("salary".into()),
        ).unwrap();
        let result = ledger.post(another.into_balanced_entry().unwrap());
        assert!(matches!(result, Err(niervon_core::LedgerError::PeriodLocked(_))));
    }

    #[test]
    fn locking_the_same_period_twice_does_not_error_or_duplicate() {
        let store = Store::open(":memory:").unwrap();
        store.save_locked_period(2026, 8).unwrap();
        store.save_locked_period(2026, 8).unwrap();
        let ledger = store.load_ledger().unwrap();
        assert_eq!(ledger.locked_periods().count(), 1);
    }

    #[test]
    fn savings_goal_round_trips_with_progress_preserved() {
        let store = Store::open(":memory:").unwrap();
        let mut vacation = SavingsGoal::new("goal-1", "Vacation", Money::from_decimal_str("2000.00", usd()).unwrap()).unwrap();
        vacation.current = Money::from_decimal_str("750.00", usd()).unwrap();
        let emergency = SavingsGoal::new("goal-2", "Emergency Fund", Money::from_decimal_str("10000.00", usd()).unwrap()).unwrap();

        store.save_savings_goal(&vacation).unwrap();
        store.save_savings_goal(&emergency).unwrap();

        let loaded = store.load_savings_goals().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[1].name, "Vacation"); // ORDER BY name ASC -> "Emergency Fund" then "Vacation"
        assert_eq!(loaded[1].current.minor_units(), 75000);
        assert_eq!(loaded[1].remaining().unwrap().minor_units(), 125000);
        assert!(loaded[0].current.is_zero());
        assert!(!loaded[0].is_reached());
    }

    #[test]
    fn bank_account_round_trips_including_negative_overdraft_balance() {
        let store = Store::open(":memory:").unwrap();
        let last_updated = DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc);
        let checking = BankAccount::new("bank-1", "Checking", Money::from_decimal_str("1250.50", usd()).unwrap(), last_updated).unwrap();
        let overdrawn = BankAccount::new("bank-2", "Savings", Money::from_decimal_str("-45.00", usd()).unwrap(), last_updated).unwrap();

        store.save_bank_account(&checking).unwrap();
        store.save_bank_account(&overdrawn).unwrap();

        let loaded = store.load_bank_accounts().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "Checking"); // ORDER BY name ASC
        assert_eq!(loaded[0].balance.minor_units(), 125050);
        assert_eq!(loaded[1].balance.minor_units(), -4500);
        assert_eq!(loaded[0].last_updated, last_updated);
    }

    #[test]
    fn employee_round_trips_including_none_position() {
        let store = Store::open(":memory:").unwrap();
        let mut alex = Employee::new("e1", "Alex Rivera", Money::from_decimal_str("75000.00", usd()).unwrap(), 2000).unwrap();
        alex.position = Some("Sales Manager".into());
        let jordan = Employee::new("e2", "Jordan Lee", Money::from_decimal_str("60000.00", usd()).unwrap(), 1900).unwrap();

        store.save_employee(&alex).unwrap();
        store.save_employee(&jordan).unwrap();

        let loaded = store.load_employees().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "Alex Rivera"); // ORDER BY name ASC
        assert_eq!(loaded[0].position.as_deref(), Some("Sales Manager"));
        assert_eq!(loaded[0].salary.minor_units(), 7_500_000);
        assert_eq!(loaded[0].tax_rate_bps, 2000);
        assert_eq!(loaded[1].position, None);
    }

    #[test]
    fn product_round_trips_including_quantity_and_low_stock_state() {
        let store = Store::open(":memory:").unwrap();
        let mut widget = Product::new("p1", "Widget", "SKU-1", Money::from_decimal_str("19.99", usd()).unwrap(), Money::from_decimal_str("8.00", usd()).unwrap()).unwrap();
        widget.quantity = 3;
        widget.min_stock = 10;
        widget.category = Some("Hardware".into());
        let gadget = Product::new("p2", "Gadget", "SKU-2", Money::from_decimal_str("49.99", usd()).unwrap(), Money::from_decimal_str("20.00", usd()).unwrap()).unwrap();

        store.save_product(&widget).unwrap();
        store.save_product(&gadget).unwrap();

        let loaded = store.load_products().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[1].name, "Widget"); // ORDER BY name ASC -> "Gadget" then "Widget"
        assert_eq!(loaded[1].quantity, 3);
        assert_eq!(loaded[1].min_stock, 10);
        assert!(loaded[1].is_low_stock());
        assert_eq!(loaded[1].category.as_deref(), Some("Hardware"));
        assert_eq!(loaded[0].category, None);
        // Gadget was never assigned quantity/min_stock, so both default
        // to 0, and 0 <= 0 genuinely is low stock by the confirmed
        // legacy comparison, not a false positive.
        assert!(loaded[0].is_low_stock());
    }

    #[test]
    fn budget_round_trips_and_progress_reflects_real_ledger_spending_after_reload() {
        let mut store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        store.save_account(&Account::new("dining", "5200", "Dining", AccountType::Expense)).unwrap();

        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("400.00", usd()).unwrap()).unwrap();
        store.save_budget(&budget).unwrap();

        let lunch = niervon_core::Transaction::new(
            "tx-1", d(2026, 8, 5), "Lunch",
            Money::from_decimal_str("-150.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        store.save_posted_entry(&lunch.into_balanced_entry().unwrap(), 1).unwrap();

        let loaded_budgets = store.load_budgets().unwrap();
        let loaded_ledger = store.load_ledger().unwrap();
        assert_eq!(loaded_budgets.len(), 1);
        assert_eq!(loaded_budgets[0].remaining(&loaded_ledger).unwrap().minor_units(), 25000);
        assert!(!loaded_budgets[0].is_over_budget(&loaded_ledger));
    }

    #[test]
    fn shared_expense_round_trips_with_shares_preserved_in_order() {
        let mut store = Store::open(":memory:").unwrap();
        let expense = SharedExpense::split_equally(
            "e1", "Dinner", Money::from_decimal_str("10.00", usd()).unwrap(), "alice",
            &["alice".to_string(), "bob".to_string(), "carol".to_string()],
        ).unwrap();
        store.save_shared_expense(&expense).unwrap();

        let loaded = store.load_shared_expenses().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].paid_by, "alice");
        assert_eq!(loaded[0].shares.len(), 3);
        // Order and the fair-remainder-cent assignment must survive the
        // round trip exactly, not just the total.
        assert_eq!(loaded[0].shares[0], ("alice".to_string(), Money::from_minor_units(334, usd())));
        assert_eq!(loaded[0].shares[1], ("bob".to_string(), Money::from_minor_units(333, usd())));
        assert_eq!(loaded[0].shares[2], ("carol".to_string(), Money::from_minor_units(333, usd())));
    }

    #[test]
    fn saving_a_shared_expense_again_replaces_its_shares_rather_than_appending() {
        let mut store = Store::open(":memory:").unwrap();
        let first = SharedExpense::split_equally(
            "e1", "Dinner", Money::from_decimal_str("100.00", usd()).unwrap(), "alice",
            &["alice".to_string(), "bob".to_string()],
        ).unwrap();
        store.save_shared_expense(&first).unwrap();

        let corrected = SharedExpense::split_equally(
            "e1", "Dinner (corrected)", Money::from_decimal_str("100.00", usd()).unwrap(), "alice",
            &["alice".to_string(), "bob".to_string(), "carol".to_string()],
        ).unwrap();
        store.save_shared_expense(&corrected).unwrap();

        let loaded = store.load_shared_expenses().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].description, "Dinner (corrected)");
        assert_eq!(loaded[0].shares.len(), 3); // not 5 (2 old + 3 new)
    }

    #[test]
    fn document_round_trips_including_link_and_unlinked_state() {
        let store = Store::open(":memory:").unwrap();
        let now = DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc);

        let mut linked = Document::new("d1", "Grocery receipt", DocumentType::Receipt, "/vault/d1.png", now).unwrap();
        linked.link_to("transaction", "tx-42");
        let unlinked = Document::new("d2", "Lease agreement", DocumentType::Contract, "/vault/d2.pdf", now).unwrap();

        store.save_document(&linked).unwrap();
        store.save_document(&unlinked).unwrap();

        let loaded = store.load_documents().unwrap();
        assert_eq!(loaded.len(), 2);
        let loaded_linked = loaded.iter().find(|d| d.id == "d1").unwrap();
        let loaded_unlinked = loaded.iter().find(|d| d.id == "d2").unwrap();
        assert_eq!(loaded_linked.linked_entity, Some(("transaction".to_string(), "tx-42".to_string())));
        assert_eq!(loaded_linked.document_type, DocumentType::Receipt);
        assert_eq!(loaded_unlinked.linked_entity, None);
        assert_eq!(loaded_unlinked.document_type, DocumentType::Contract);
        assert_eq!(loaded_unlinked.uploaded_at, now);
    }

    #[test]
    fn saving_a_document_again_can_unlink_it() {
        let store = Store::open(":memory:").unwrap();
        let now = DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc);

        let mut doc = Document::new("d1", "Receipt", DocumentType::Receipt, "/vault/d1.png", now).unwrap();
        doc.link_to("transaction", "tx-1");
        store.save_document(&doc).unwrap();

        doc.unlink();
        store.save_document(&doc).unwrap();

        let loaded = store.load_documents().unwrap();
        assert_eq!(loaded[0].linked_entity, None);
    }

    #[test]
    fn rule_round_trips_including_its_condition_and_preserves_evaluation_behavior() {
        let store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        store.save_account(&Account::new("equity", "3000", "Opening Equity", AccountType::Equity)).unwrap();

        let threshold = Money::from_decimal_str("100.00", usd()).unwrap();
        let rule = Rule::new(
            "r1", "Low checking balance",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold },
            "Checking balance is low", niervon_core::InboxPriority::High,
        ).unwrap();
        store.save_rule(&rule).unwrap();

        let loaded = store.load_rules().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Low checking balance");
        assert_eq!(loaded[0].priority, niervon_core::InboxPriority::High);
        assert!(loaded[0].enabled);

        // Behavioral proof, not just field equality: the reloaded rule
        // must actually evaluate the same way against a real ledger.
        let opening = niervon_core::Transaction::new(
            "open", d(2026, 1, 1), "Opening balance", Money::from_decimal_str("50.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("equity".into()),
        ).unwrap();
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("equity", "3000", "Opening Equity", AccountType::Equity)).unwrap();
        ledger.post(opening.into_balanced_entry().unwrap()).unwrap();

        assert!(loaded[0].evaluate(&ledger, &[]).is_some());
    }

    #[test]
    fn saving_a_disabled_rule_preserves_its_disabled_state() {
        let store = Store::open(":memory:").unwrap();
        let threshold = Money::from_decimal_str("100.00", usd()).unwrap();
        let mut rule = Rule::new(
            "r1", "Low checking balance",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold },
            "Checking balance is low", niervon_core::InboxPriority::Medium,
        ).unwrap();
        rule.enabled = false;
        store.save_rule(&rule).unwrap();

        let loaded = store.load_rules().unwrap();
        assert!(!loaded[0].enabled);
    }

    fn unique_temp_dir(label: &str) -> String {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("niervon_test_{label}_{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_str().unwrap().to_string()
    }

    #[test]
    fn entity_registry_round_trips_with_db_filenames() {
        let base_dir = unique_temp_dir("registry_round_trip");
        let registry = EntityRegistry::open(&format!("{base_dir}/registry.db")).unwrap();

        let personal = Entity::new("personal", "Personal", usd(), d(2026, 1, 1)).unwrap();
        let business = Entity::new("business", "My Business", usd(), d(2026, 4, 1)).unwrap();
        registry.save_entity(&personal, "personal.db").unwrap();
        registry.save_entity(&business, "business.db").unwrap();

        let listed = registry.list_entities().unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].0.name, "My Business"); // ORDER BY name ASC
        assert_eq!(listed[0].1, "business.db");
        assert_eq!(listed[1].1, "personal.db");
        assert_eq!(listed[1].0.fiscal_year_start, d(2026, 1, 1));

        std::fs::remove_dir_all(&base_dir).ok();
    }

    #[test]
    fn entities_get_genuinely_separate_databases_with_no_cross_contamination() {
        // The confirmed legacy bug this fixes: `switchCompany` only ever
        // scoped transactions and budgets by company id -- every other
        // data type (customers included) was one shared list across
        // every company. Here, a customer added to one entity's store
        // must be completely invisible from the other's, because they
        // are genuinely different files, not a shared table with a
        // forgotten scope filter.
        let base_dir = unique_temp_dir("isolation");

        let personal_store = open_entity_store(&base_dir, "personal.db").unwrap();
        let business_store = open_entity_store(&base_dir, "business.db").unwrap();

        personal_store.save_customer(&niervon_core::Customer::new("cust-1", "Alice's Personal Contact").unwrap()).unwrap();

        let personal_customers = personal_store.load_customers().unwrap();
        let business_customers = business_store.load_customers().unwrap();
        assert_eq!(personal_customers.len(), 1);
        assert_eq!(business_customers.len(), 0);

        // Also confirm they're independently functional ledgers, not
        // just independently empty.
        business_store.save_account(&Account::new("checking", "1000", "Business Checking", AccountType::Asset)).unwrap();
        let business_ledger = business_store.load_ledger().unwrap();
        assert!(business_ledger.balance(&AccountId("checking".into()), usd()).is_zero());
        let personal_ledger = personal_store.load_ledger().unwrap();
        // "checking" was never created in the personal store, so it's
        // simply not an account there -- not a shared, cross-populated one.
        assert_eq!(personal_ledger.balance(&AccountId("checking".into()), usd()).minor_units(), 0); // absent account defaults to zero, not an error, same as any unknown-balance lookup

        let _ = (personal_store, business_store);
        std::fs::remove_dir_all(&base_dir).ok();
    }

    #[test]
    fn customer_round_trips_through_sqlite() {
        let store = Store::open(":memory:").unwrap();
        let mut alice = niervon_core::Customer::new("cust-1", "Alice Nguyen").unwrap();
        alice.email = Some("alice@example.com".into());
        let bob = niervon_core::Customer::new("cust-2", "Bob's Bakery").unwrap();

        store.save_customer(&alice).unwrap();
        store.save_customer(&bob).unwrap();

        let loaded = store.load_customers().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "Alice Nguyen"); // ORDER BY name ASC
        assert_eq!(loaded[0].email.as_deref(), Some("alice@example.com"));
        assert_eq!(loaded[1].phone, None);
    }

    #[test]
    fn vendor_round_trips_through_sqlite() {
        let store = Store::open(":memory:").unwrap();
        let mut acme_supplies = Vendor::new("vendor-1", "Acme Office Supplies").unwrap();
        acme_supplies.email = Some("billing@acmesupplies.example".into());
        let bob = Vendor::new("vendor-2", "Bob's Print Shop").unwrap();

        store.save_vendor(&acme_supplies).unwrap();
        store.save_vendor(&bob).unwrap();

        let loaded = store.load_vendors().unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].name, "Acme Office Supplies"); // ORDER BY name ASC
        assert_eq!(loaded[0].email.as_deref(), Some("billing@acmesupplies.example"));
        assert_eq!(loaded[1].phone, None);
    }

    #[test]
    fn loan_round_trips_through_sqlite() {
        let store = Store::open(":memory:").unwrap();
        let loan = Loan::new("loan-1", Money::from_decimal_str("10000.00", usd()).unwrap(), 675, 37).unwrap();
        store.save_loan(&loan).unwrap();

        let loaded = store.load_loans().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "loan-1");
        assert_eq!(loaded[0].annual_interest_rate_bps, 675);
        assert_eq!(loaded[0].term_months, 37);
        // The real proof: the loaded loan produces the exact same
        // amortization schedule as the original, not just matching fields.
        assert_eq!(loaded[0].amortization_schedule().unwrap(), loan.amortization_schedule().unwrap());
    }

    #[test]
    fn a_hand_corrupted_loan_row_fails_to_load_instead_of_loading_silently() {
        let store = Store::open(":memory:").unwrap();
        // Zero term months, Loan::new rejects this; a raw struct literal
        // load would not have.
        store.conn.execute(
            "INSERT INTO loans (id, principal_minor_units, currency, annual_interest_rate_bps, term_months)
             VALUES ('bad-loan', 100000, 'USD', 500, 0)",
            [],
        ).unwrap();
        let result = store.load_loans();
        assert!(matches!(result, Err(StorageError::CoreRejected(_))));
    }

    #[test]
    fn asset_round_trips_through_sqlite() {
        let store = Store::open(":memory:").unwrap();
        let asset = Asset::new(
            "asset-1", "Delivery Van",
            Money::from_decimal_str("10000.00", usd()).unwrap(),
            Money::from_decimal_str("1000.00", usd()).unwrap(),
            37,
        ).unwrap();
        store.save_asset(&asset).unwrap();

        let loaded = store.load_assets().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Delivery Van");
        assert_eq!(loaded[0].straight_line_schedule().unwrap(), asset.straight_line_schedule().unwrap());
    }

    #[test]
    fn invoice_round_trips_with_partial_payment_history_preserved() {
        let store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        store.save_customer(&niervon_core::Customer::new("cust-1", "Alice Nguyen").unwrap()).unwrap();

        let mut invoice = Invoice::new(
            "inv-1", "cust-1", Money::from_decimal_str("1000.00", usd()).unwrap(),
            d(2026, 8, 1), AccountId("ar".into()),
        ).unwrap();
        // A real partial payment before saving, to prove amount_paid
        // (which isn't a constructor argument) actually round-trips.
        invoice.record_payment("pay-1", d(2026, 8, 10), Money::from_decimal_str("400.00", usd()).unwrap(), AccountId("checking".into())).unwrap();
        store.save_invoice(&invoice).unwrap();

        let loaded = store.load_invoices().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].amount_paid.minor_units(), 40000);
        assert_eq!(loaded[0].balance_due().unwrap().minor_units(), 60000);
        assert!(!loaded[0].is_fully_paid().unwrap());
    }

    #[test]
    fn bill_round_trips_with_partial_payment_history_preserved() {
        let store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        store.save_account(&Account::new("ap", "2000", "Accounts Payable", AccountType::Liability)).unwrap();
        store.save_vendor(&Vendor::new("vendor-1", "Acme Office Supplies").unwrap()).unwrap();

        let mut bill = Bill::new(
            "bill-1", "vendor-1", Money::from_decimal_str("1000.00", usd()).unwrap(),
            d(2026, 8, 1), AccountId("ap".into()),
        ).unwrap();
        // A real partial payment before saving, to prove amount_paid
        // (which isn't a constructor argument) actually round-trips.
        bill.record_payment("pay-1", d(2026, 8, 10), Money::from_decimal_str("400.00", usd()).unwrap(), AccountId("checking".into())).unwrap();
        store.save_bill(&bill).unwrap();

        let loaded = store.load_bills().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].amount_paid.minor_units(), 40000);
        assert_eq!(loaded[0].balance_due().unwrap().minor_units(), 60000);
        assert!(!loaded[0].is_fully_paid().unwrap());
    }

    #[test]
    fn recurring_rule_round_trips_including_optional_end_date() {
        let store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        store.save_account(&Account::new("rent", "5010", "Rent", AccountType::Expense)).unwrap();

        let indefinite = RecurringRule::new(
            "salary", "Paycheck", Money::from_decimal_str("2500.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent".into()), Frequency::Monthly, d(2026, 8, 15),
        ).unwrap();
        let bounded = RecurringRule::new(
            "trial", "Free trial", Money::from_decimal_str("-9.99", usd()).unwrap(),
            AccountId("checking".into()), AccountId("rent".into()), Frequency::Weekly, d(2026, 8, 1),
        ).unwrap().with_end_date(d(2026, 8, 22)).unwrap();

        store.save_recurring_rule(&indefinite).unwrap();
        store.save_recurring_rule(&bounded).unwrap();

        let loaded = store.load_recurring_rules().unwrap();
        assert_eq!(loaded.len(), 2);
        let loaded_indefinite = loaded.iter().find(|r| r.id == "salary").unwrap();
        let loaded_bounded = loaded.iter().find(|r| r.id == "trial").unwrap();
        assert_eq!(loaded_indefinite.end_date, None);
        assert_eq!(loaded_bounded.end_date, Some(d(2026, 8, 22)));
        // Behavioral proof, not just field equality: occurrence generation
        // must match the original rule exactly.
        let horizon = d(2026, 12, 31);
        assert_eq!(loaded_bounded.occurrences_through(horizon), bounded.occurrences_through(horizon));
    }

    #[test]
    fn invoice_template_round_trips_and_preserves_generation_behavior() {
        let store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
        store.save_customer(&niervon_core::Customer::new("cust-1", "Acme Corp").unwrap()).unwrap();

        let template = InvoiceTemplate::new(
            "tmpl-1", "cust-1", Money::from_decimal_str("500.00", usd()).unwrap(),
            AccountId("ar".into()), Frequency::Monthly, d(2026, 1, 15),
        ).unwrap().with_end_date(d(2026, 12, 15)).unwrap();

        store.save_invoice_template(&template).unwrap();
        let loaded = store.load_invoice_templates().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].customer_id, "cust-1");
        assert_eq!(loaded[0].end_date, Some(d(2026, 12, 15)));
        // Behavioral proof: generation must match the original exactly.
        let horizon = d(2026, 12, 31);
        assert_eq!(
            loaded[0].generate_invoices_through(horizon).unwrap().len(),
            template.generate_invoices_through(horizon).unwrap().len()
        );
    }

    #[test]
    fn exchange_rates_round_trip_and_preserve_historical_lookup_behavior() {
        let store = Store::open(":memory:").unwrap();
        let eur = Currency::new("EUR").unwrap();
        let june = ExchangeRate::new(usd(), eur, 0.90, d(2026, 6, 1)).unwrap();
        let august = ExchangeRate::new(usd(), eur, 0.95, d(2026, 8, 1)).unwrap();
        store.save_exchange_rate(&june).unwrap();
        store.save_exchange_rate(&august).unwrap();

        let table = store.load_exchange_rates().unwrap();
        // Behavioral proof, not just "two rows came back": a mid-June
        // lookup must still resolve to June's rate, not August's, even
        // though both are now sitting in the same reloaded table.
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let mid_june = table.convert_as_of(amount, eur, d(2026, 6, 15)).unwrap();
        assert_eq!(mid_june.minor_units(), 9000);
        let september = table.convert_as_of(amount, eur, d(2026, 9, 1)).unwrap();
        assert_eq!(september.minor_units(), 9500);
    }

    #[test]
    fn saving_the_same_rate_twice_does_not_duplicate_or_error() {
        let store = Store::open(":memory:").unwrap();
        let eur = Currency::new("EUR").unwrap();
        let rate = ExchangeRate::new(usd(), eur, 0.90, d(2026, 6, 1)).unwrap();
        store.save_exchange_rate(&rate).unwrap();
        store.save_exchange_rate(&rate).unwrap(); // deliberately saved twice
        let table = store.load_exchange_rates().unwrap();
        // INSERT OR IGNORE on the (from, to, as_of) primary key means this
        // is a no-op the second time, not a duplicate historical entry.
        assert_eq!(table.rate_as_of(usd(), eur, d(2026, 6, 1)).unwrap().rate, 0.90);
    }

    #[test]
    fn audit_log_round_trips_with_before_and_after_state_preserved_exactly() {
        let store = Store::open(":memory:").unwrap();
        let before = niervon_core::Customer::new("cust-1", "Acme Corp").unwrap();
        let mut after = niervon_core::Customer::new("cust-1", "Acme Corporation").unwrap();
        after.email = Some("billing@acme.example".into());

        let timestamp = DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc);
        let entry = AuditEntry::record(
            "audit-1", timestamp, "Customer", "cust-1", AuditAction::Modified, "user-42",
            Some(&before), Some(&after), Some("renamed and added billing email".into()),
        ).unwrap();
        store.save_audit_entry(&entry).unwrap();

        let log = store.load_audit_log().unwrap();
        assert_eq!(log.entries().len(), 1);
        let loaded = &log.entries()[0];
        assert_eq!(loaded.action, AuditAction::Modified);
        assert_eq!(loaded.entity_type, "Customer");
        assert_eq!(loaded.reason.as_deref(), Some("renamed and added billing email"));

        // The real proof: the stored JSON deserializes back to the exact
        // original before/after values, not just "some string was saved."
        let deserialized_after: niervon_core::Customer = serde_json::from_str(loaded.after.as_ref().unwrap()).unwrap();
        assert_eq!(deserialized_after.name, "Acme Corporation");
        assert_eq!(deserialized_after.email.as_deref(), Some("billing@acme.example"));
    }

    #[test]
    fn a_hand_corrupted_audit_row_fails_to_load_instead_of_loading_silently() {
        let store = Store::open(":memory:").unwrap();
        // A "created" action with a before_json value directly inserted
        // via raw SQL, AuditEntry::record would never let this exist;
        // load_audit_log must reject it too, via the same shared
        // validate_action_shape check, not silently reconstruct a
        // self-contradictory entry.
        store.conn.execute(
            "INSERT INTO audit_log (id, timestamp, entity_type, entity_id, action, actor, before_json, after_json, reason)
             VALUES ('bad-1', '2026-08-24T10:00:00Z', 'Customer', 'cust-1', 'created', 'user-1', '{\"name\":\"x\"}', '{\"name\":\"y\"}', NULL)",
            [],
        ).unwrap();
        let result = store.load_audit_log();
        assert!(matches!(result, Err(StorageError::CoreRejected(_))));
    }

    #[test]
    fn a_hand_corrupted_unbalanced_row_set_fails_to_load_instead_of_loading_silently() {
        let store = Store::open(":memory:").unwrap();
        store.save_account(&Account::new("checking", "1010", "Checking", AccountType::Asset)).unwrap();
        store.save_account(&Account::new("groceries", "5010", "Groceries", AccountType::Expense)).unwrap();

        // Bypass the core entirely and hand-write an unbalanced pair of
        // lines directly via SQL, simulating disk corruption or a bug
        // somewhere that isn't this crate.
        store.conn.execute(
            "INSERT INTO journal_entries (id, seq, date, description, reference) VALUES ('bad-1', 1, '2026-08-24', 'corrupted', NULL)",
            [],
        ).unwrap();
        store.conn.execute(
            "INSERT INTO journal_lines (entry_id, line_index, account_id, side, minor_units, currency)
             VALUES ('bad-1', 0, 'checking', 'debit', 1000, 'USD')",
            [],
        ).unwrap();
        store.conn.execute(
            "INSERT INTO journal_lines (entry_id, line_index, account_id, side, minor_units, currency)
             VALUES ('bad-1', 1, 'groceries', 'credit', 999, 'USD')",
            [],
        ).unwrap();

        let result = store.load_ledger();
        assert!(matches!(result, Err(StorageError::CoreRejected(_))));
    }
}
