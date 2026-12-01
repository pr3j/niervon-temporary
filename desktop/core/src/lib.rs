//! Niervon core: a deterministic financial engine.
//!
//! Per the project's architectural principle, this crate is the *only*
//! place authoritative financial math happens. UI layers, AI layers, and
//! API layers call into this crate and render/explain its verified
//! results, they never compute a balance, a total, or a conversion
//! themselves. See `NIERVON_PHASE1_DISCOVERY.md` and the Phase 2
//! architecture notes for the reasoning behind each type here.

pub mod account;
pub mod anomaly;
pub mod asset;
pub mod audit;
pub mod bank_account;
pub mod bill;
pub mod budget;
pub mod currency;
pub mod customer;
pub mod document;
pub mod employee;
pub mod entity;
pub mod error;
pub mod exchange;
pub mod forecast;
pub mod health;
pub mod household;
pub mod inbox;
pub mod invoice;
pub mod invoice_template;
pub mod ledger;
pub mod loan;
pub mod money;
pub mod payroll;
pub mod product;
pub mod reconciliation;
pub mod recurring;
pub mod report;
pub mod rule;
pub mod savings_goal;
pub mod scenario;
pub mod transaction;
pub mod vendor;

pub use account::{Account, AccountId, AccountType, NormalBalance, ParseAccountTypeError};
pub use anomaly::{detect_amount_anomalies, Anomaly};
pub use asset::{Asset, DepreciationEntry};
pub use audit::{AuditAction, AuditEntry, AuditLog, ParseAuditActionError};
pub use bank_account::BankAccount;
pub use bill::Bill;
pub use budget::Budget;
pub use currency::{Currency, CurrencyError};
pub use customer::Customer;
pub use document::{Document, DocumentType, ParseDocumentTypeError};
pub use employee::Employee;
pub use entity::{Entity, Permission, Role};
pub use error::{CurrencyImbalance, LedgerError};
pub use exchange::{currency_gain_loss, ExchangeRate, ExchangeRateTable};
pub use forecast::{forecast_cash_flow, CashFlowForecast, ProjectedBalance, ProjectionKind};
pub use health::{debt_to_asset_ratio, liquidity_months, savings_rate, HealthMetric, HEALTH_ENGINE_VERSION};
pub use household::{settle, SharedExpense, Settlement, Transfer};
pub use inbox::{build_financial_inbox, InboxItem, InboxItemKind, InboxPriority, ParseInboxPriorityError};
pub use invoice::Invoice;
pub use invoice_template::InvoiceTemplate;
pub use ledger::{BalancedEntry, EntrySide, JournalLine, Ledger};
pub use loan::{AmortizationPayment, Loan};
pub use money::Money;
pub use payroll::{run_payroll, PayrollResult};
pub use product::Product;
pub use reconciliation::{reconcile, MatchedPair, ReconciliationReport, StatementLine};
pub use recurring::{Frequency, ParseFrequencyError, RecurringRule};
pub use report::{FinancialPosition, IncomeStatement, StatementLine as ReportStatementLine};
pub use rule::{evaluate_rules, Rule, RuleCondition, RuleTrigger};
pub use savings_goal::SavingsGoal;
pub use scenario::Scenario;
pub use transaction::Transaction;
pub use vendor::Vendor;
