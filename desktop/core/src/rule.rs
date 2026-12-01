use crate::account::AccountId;
use crate::audit::{AuditAction, AuditEntry};
use crate::budget::Budget;
use crate::error::LedgerError;
use crate::inbox::InboxPriority;
use crate::ledger::Ledger;
use crate::money::Money;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Per master-prompt §13 ("Financial Autopilot / Rule Engine... Rules
/// should support: events, conditions, actions... Do not silently
/// perform dangerous financial mutations. Require confirmation for
/// consequential actions."):
///
/// This is deliberately an *evaluation* engine, not an *execution*
/// engine: a [`Rule`] observes the ledger and budgets and reports
/// whether its condition holds; it never mutates anything. There is no
/// action type here that posts a transaction, changes a budget, or
/// otherwise touches real data. §13's own examples ("create allocation
/// suggestion," "create an alert," "create a warning") are all
/// *informational* outputs, and that's exactly what [`RuleTrigger`] is:
/// something for a person (or an AI assistant under §26's "require
/// explicit approval" rule) to look at and decide what to do about, not
/// something the engine acts on unsupervised.
///
/// Two integration points plug this into systems that already existed
/// rather than growing a parallel one:
/// - [`AuditAction::RuleExecuted`] was already defined in `audit.rs`
///   with nothing in this crate that produced it; [`RuleTrigger::to_audit_entry`]
///   is what finally uses it, giving rule firings the same real audit
///   trail every other consequential fact in this crate gets.
/// - "Rule results" is explicitly one of master-prompt §14's Financial
///   Inbox categories; see `inbox.rs`'s `InboxItemKind::RuleTriggered`
///   for how a fired rule becomes an inbox item, using the priority the
///   rule's own author assigned rather than a single hardcoded severity
///   for every rule regardless of what it's about.
///
/// What this doesn't attempt: a real event system (§8's "financial
/// event model", salary received, invoice due, etc.) or scheduling
/// ("check this every day"). Every condition here is evaluated
/// on-demand, against current state, by whoever calls `evaluate_rules`;
/// building a background scheduler or an event bus is separate,
/// larger infrastructure work, not part of the WHEN/IF/THEN evaluation
/// logic itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RuleCondition {
    AccountBalanceBelow { account_id: AccountId, threshold: Money },
    AccountBalanceAbove { account_id: AccountId, threshold: Money },
    /// `percent` is on the same 0-100 scale `Budget::progress`'s
    /// `HealthMetric::value` gets multiplied up to for display, see
    /// that type's own doc comment for why the stored ratio itself is
    /// 0.0-1.0, not pre-multiplied.
    BudgetPercentAtLeast { budget_id: String, percent: f64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub condition: RuleCondition,
    pub message: String,
    pub priority: InboxPriority,
    pub enabled: bool,
}

impl Rule {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        condition: RuleCondition,
        message: impl Into<String>,
        priority: InboxPriority,
    ) -> Result<Self, LedgerError> {
        let name = name.into();
        let message = message.into();
        if name.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("rule name cannot be empty".into()));
        }
        if message.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("rule message cannot be empty".into()));
        }
        Ok(Rule { id: id.into(), name, condition, message, priority, enabled: true })
    }

    /// Checks this rule's condition against current state. Returns
    /// `None` for a disabled rule without even evaluating the
    /// condition, disabling a rule means it's off, not "off except it
    /// still quietly checks itself."
    pub fn evaluate(&self, ledger: &Ledger, budgets: &[Budget]) -> Option<RuleTrigger> {
        if !self.enabled {
            return None;
        }

        let (triggered, observed) = match &self.condition {
            RuleCondition::AccountBalanceBelow { account_id, threshold } => {
                let balance = ledger.balance(account_id, threshold.currency());
                (balance.minor_units() < threshold.minor_units(), balance.to_string())
            }
            RuleCondition::AccountBalanceAbove { account_id, threshold } => {
                let balance = ledger.balance(account_id, threshold.currency());
                (balance.minor_units() > threshold.minor_units(), balance.to_string())
            }
            RuleCondition::BudgetPercentAtLeast { budget_id, percent } => match budgets.iter().find(|b| &b.id == budget_id) {
                Some(budget) => {
                    let percent_used = budget.progress(ledger).value * 100.0;
                    (percent_used >= *percent, format!("{percent_used:.0}%"))
                }
                None => (false, "budget not found".to_string()),
            },
        };

        if triggered {
            Some(RuleTrigger {
                rule_id: self.id.clone(),
                rule_name: self.name.clone(),
                message: self.message.clone(),
                observed_value: observed,
                priority: self.priority,
            })
        } else {
            None
        }
    }
}

/// The result of one rule's condition holding true, an informational
/// fact for a person or the inbox to see, never a mutation carried out
/// on their behalf.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleTrigger {
    pub rule_id: String,
    pub rule_name: String,
    pub message: String,
    pub observed_value: String,
    pub priority: InboxPriority,
}

impl RuleTrigger {
    /// `before` is the rule's own condition context (what was being
    /// checked), `after` is what was actually observed when it fired, 
    /// `AuditAction::RuleExecuted` requires both, the same as
    /// `Modified`/`Approved`/`Reconciled`/`Categorized` do (see
    /// `validate_action_shape`), so this can't be a bare "it fired"
    /// record with no state either side of it.
    pub fn to_audit_entry(&self, id: impl Into<String>, timestamp: DateTime<Utc>, actor: impl Into<String>) -> Result<AuditEntry, LedgerError> {
        let before = serde_json::json!({ "rule_id": self.rule_id, "rule_name": self.rule_name });
        let after = serde_json::json!({ "message": self.message, "observed_value": self.observed_value });
        AuditEntry::record(id, timestamp, "rule", self.rule_id.clone(), AuditAction::RuleExecuted, actor, Some(&before), Some(&after), None)
    }
}

/// Evaluates every rule against current state and returns the triggers
/// for whichever ones fired, order matches `rules`' own order, and
/// disabled rules are silently skipped (see `Rule::evaluate`).
pub fn evaluate_rules(rules: &[Rule], ledger: &Ledger, budgets: &[Budget]) -> Vec<RuleTrigger> {
    rules.iter().filter_map(|rule| rule.evaluate(ledger, budgets)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountType};
    use crate::currency::Currency;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn ledger_with_balance(balance_minor: i64) -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("equity", "3000", "Opening Equity", AccountType::Equity)).unwrap();
        if balance_minor != 0 {
            let amount = Money::from_minor_units(balance_minor, usd());
            let opening = crate::transaction::Transaction::new(
                "open", chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), "Opening balance",
                amount, AccountId("checking".into()), AccountId("equity".into()),
            ).unwrap();
            ledger.post(opening.into_balanced_entry().unwrap()).unwrap();
        }
        ledger
    }

    #[test]
    fn rejects_blank_name_or_message() {
        let condition = RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold: Money::zero(usd()) };
        assert!(Rule::new("r1", "", condition.clone(), "msg", InboxPriority::Medium).is_err());
        assert!(Rule::new("r1", "Low balance", condition, "", InboxPriority::Medium).is_err());
    }

    #[test]
    fn account_balance_below_fires_when_true() {
        let ledger = ledger_with_balance(5_000); // $50.00
        let threshold = Money::from_decimal_str("100.00", usd()).unwrap();
        let rule = Rule::new(
            "r1", "Low checking balance",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold },
            "Checking balance is low", InboxPriority::High,
        ).unwrap();

        let trigger = rule.evaluate(&ledger, &[]).unwrap();
        assert_eq!(trigger.rule_id, "r1");
        assert_eq!(trigger.priority, InboxPriority::High);
    }

    #[test]
    fn account_balance_below_does_not_fire_when_false() {
        let ledger = ledger_with_balance(50_000); // $500.00
        let threshold = Money::from_decimal_str("100.00", usd()).unwrap();
        let rule = Rule::new(
            "r1", "Low checking balance",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold },
            "Checking balance is low", InboxPriority::High,
        ).unwrap();
        assert!(rule.evaluate(&ledger, &[]).is_none());
    }

    #[test]
    fn a_disabled_rule_never_fires_even_if_its_condition_holds() {
        let ledger = ledger_with_balance(0);
        let threshold = Money::from_decimal_str("100.00", usd()).unwrap();
        let mut rule = Rule::new(
            "r1", "Low checking balance",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold },
            "Checking balance is low", InboxPriority::High,
        ).unwrap();
        rule.enabled = false;
        assert!(rule.evaluate(&ledger, &[]).is_none());
    }

    #[test]
    fn budget_percent_at_least_fires_using_real_budget_progress() {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("dining", "5200", "Dining", AccountType::Expense)).unwrap();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("100.00", usd()).unwrap()).unwrap();
        let spend = crate::transaction::Transaction::new(
            "tx-1", chrono::NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(), "Dinner",
            Money::from_decimal_str("-95.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(spend.into_balanced_entry().unwrap()).unwrap();

        let rule = Rule::new(
            "r1", "Dining budget warning",
            RuleCondition::BudgetPercentAtLeast { budget_id: "b1".into(), percent: 90.0 },
            "Dining budget is nearly spent", InboxPriority::Medium,
        ).unwrap();

        let trigger = rule.evaluate(&ledger, &[budget]).unwrap();
        assert_eq!(trigger.observed_value, "95%");
    }

    #[test]
    fn budget_percent_at_least_does_not_fire_for_an_unknown_budget_id() {
        let ledger = ledger_with_balance(0);
        let rule = Rule::new(
            "r1", "Nonexistent budget rule",
            RuleCondition::BudgetPercentAtLeast { budget_id: "no-such-budget".into(), percent: 50.0 },
            "message", InboxPriority::Low,
        ).unwrap();
        assert!(rule.evaluate(&ledger, &[]).is_none());
    }

    #[test]
    fn evaluate_rules_returns_only_the_ones_that_fired_in_order() {
        let ledger = ledger_with_balance(5_000);
        let low = Money::from_decimal_str("100.00", usd()).unwrap();
        let high = Money::from_decimal_str("1000000.00", usd()).unwrap();
        let rule_a = Rule::new("a", "A", RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold: low }, "low", InboxPriority::High).unwrap();
        let rule_b = Rule::new("b", "B", RuleCondition::AccountBalanceAbove { account_id: AccountId("checking".into()), threshold: high }, "impossible", InboxPriority::Low).unwrap();

        let triggers = evaluate_rules(&[rule_a, rule_b], &ledger, &[]);
        assert_eq!(triggers.len(), 1);
        assert_eq!(triggers[0].rule_id, "a");
    }

    #[test]
    fn to_audit_entry_produces_a_valid_rule_executed_entry() {
        let ledger = ledger_with_balance(5_000);
        let threshold = Money::from_decimal_str("100.00", usd()).unwrap();
        let rule = Rule::new(
            "r1", "Low checking balance",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold },
            "Checking balance is low", InboxPriority::High,
        ).unwrap();
        let trigger = rule.evaluate(&ledger, &[]).unwrap();

        let now = DateTime::parse_from_rfc3339("2026-08-24T10:00:00Z").unwrap().with_timezone(&Utc);
        let entry = trigger.to_audit_entry("audit-1", now, "system").unwrap();
        assert_eq!(entry.action, AuditAction::RuleExecuted);
        assert_eq!(entry.entity_type, "rule");
        assert_eq!(entry.entity_id, "r1");
        assert!(entry.before.is_some());
        assert!(entry.after.is_some());
    }
}
