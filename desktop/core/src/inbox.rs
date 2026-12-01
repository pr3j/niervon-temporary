use crate::anomaly::Anomaly;
use crate::budget::Budget;
use crate::ledger::Ledger;
use crate::money::Money;
use crate::reconciliation::ReconciliationReport;
use serde::{Deserialize, Serialize};

/// Per master-prompt §14 ("Financial Inbox... a unified attention
/// center"): this is the aggregator, not another detector. Every signal
/// it surfaces is computed by something that already exists elsewhere
/// in this crate, [`crate::anomaly::detect_amount_anomalies`],
/// [`crate::reconciliation::reconcile`], and [`Budget::progress`], this
/// module's only job is combining and prioritizing their output into
/// one list, the way §14 describes: "collect things requiring user
/// review."
///
/// Deliberately out of scope, named rather than silently skipped:
/// - Approve/Reject/Edit/Merge/Ignore/Snooze (§14's own workflow list)
///   are UI/client-level actions on an item, not a fact about the
///   ledger this crate computes, there's no "snoozed" state to
///   persist here.
/// - "Uncategorized transactions" (also in §14's list) isn't a category
///   this module can produce: `Transaction` requires a
///   `category_account_id` at construction, so an uncategorized
///   transaction simply can't exist in this crate's data model to
///   begin with, a stronger guarantee than detecting the problem after
///   the fact.
/// - "Detected subscriptions" and "duplicate detection" are real,
///   separate detectors this crate doesn't have yet, not something this
///   aggregator quietly half-builds to fill out the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InboxPriority {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unrecognized inbox priority: {0:?}")]
pub struct ParseInboxPriorityError(String);

impl InboxPriority {
    pub fn as_str(&self) -> &'static str {
        match self {
            InboxPriority::Low => "low",
            InboxPriority::Medium => "medium",
            InboxPriority::High => "high",
        }
    }
}

impl std::str::FromStr for InboxPriority {
    type Err = ParseInboxPriorityError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "low" => Ok(InboxPriority::Low),
            "medium" => Ok(InboxPriority::Medium),
            "high" => Ok(InboxPriority::High),
            _ => Err(ParseInboxPriorityError(s.to_string())),
        }
    }
}

#[derive(Debug, Clone)]
pub enum InboxItemKind {
    Anomaly(Anomaly),
    UnmatchedTransaction { transaction_id: String },
    UnmatchedStatementLine { statement_line_id: String },
    ReconciliationDiscrepancy { discrepancy: Money },
    BudgetWarning { budget_id: String, percent_used: f64 },
    RuleTriggered(crate::rule::RuleTrigger),
}

#[derive(Debug, Clone)]
pub struct InboxItem {
    pub kind: InboxItemKind,
    pub priority: InboxPriority,
    pub summary: String,
}

/// Combines already-computed signals into one attention list, sorted
/// highest priority first (stable within a tier, items keep the
/// relative order they were passed in). Callers run the underlying
/// detectors themselves (`detect_amount_anomalies`, `reconcile`,
/// `evaluate_rules`) and pass the results in, rather than this function
/// re-running them, each detector has its own parameters (threshold,
/// date tolerance, which rules apply) that only the caller knows the
/// right values for.
///
/// Budget thresholds (90%/100%) are confirmed from the real Finwise
/// source (`App.tsx` line 2926: `percentage >= 90 && percentage < 100`
/// → warning, `>= 100` → error), reused exactly rather than picked
/// arbitrarily, since it's real, sensible, already-shipped behavior,
/// not a bug like several other things this migration found.
pub fn build_financial_inbox(
    anomalies: &[Anomaly],
    reconciliation: Option<&ReconciliationReport>,
    budgets: &[Budget],
    rule_triggers: &[crate::rule::RuleTrigger],
    ledger: &Ledger,
) -> Vec<InboxItem> {
    let mut items = Vec::new();

    for anomaly in anomalies {
        items.push(InboxItem {
            summary: format!(
                "Transaction {} looks unusual ({:.1} standard deviations from the group's typical amount)",
                anomaly.transaction_id, anomaly.z_score
            ),
            kind: InboxItemKind::Anomaly(anomaly.clone()),
            priority: InboxPriority::High,
        });
    }

    if let Some(report) = reconciliation {
        for transaction_id in &report.unmatched_transactions {
            items.push(InboxItem {
                summary: format!("Transaction {transaction_id} hasn't cleared on the statement yet"),
                kind: InboxItemKind::UnmatchedTransaction { transaction_id: transaction_id.clone() },
                priority: InboxPriority::Medium,
            });
        }
        for statement_line_id in &report.unmatched_statement_lines {
            items.push(InboxItem {
                summary: format!("Statement line {statement_line_id} has no matching transaction"),
                kind: InboxItemKind::UnmatchedStatementLine { statement_line_id: statement_line_id.clone() },
                priority: InboxPriority::Medium,
            });
        }
        if !report.discrepancy.is_zero() {
            items.push(InboxItem {
                summary: format!("Reconciliation discrepancy of {}", report.discrepancy),
                kind: InboxItemKind::ReconciliationDiscrepancy { discrepancy: report.discrepancy },
                priority: InboxPriority::High,
            });
        }
    }

    for budget in budgets {
        let progress = budget.progress(ledger);
        let percent_used = progress.value * 100.0;
        if percent_used >= 100.0 {
            items.push(InboxItem {
                summary: format!("Budget {} exceeded ({:.0}% used)", budget.id, percent_used),
                kind: InboxItemKind::BudgetWarning { budget_id: budget.id.clone(), percent_used },
                priority: InboxPriority::High,
            });
        } else if percent_used >= 90.0 {
            items.push(InboxItem {
                summary: format!("Budget {} is at {:.0}%", budget.id, percent_used),
                kind: InboxItemKind::BudgetWarning { budget_id: budget.id.clone(), percent_used },
                priority: InboxPriority::Medium,
            });
        }
    }

    for trigger in rule_triggers {
        items.push(InboxItem {
            summary: format!("{}: {} ({})", trigger.rule_name, trigger.message, trigger.observed_value),
            priority: trigger.priority,
            kind: InboxItemKind::RuleTriggered(trigger.clone()),
        });
    }

    items.sort_by(|a, b| b.priority.cmp(&a.priority));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, AccountId, AccountType};
    use crate::currency::Currency;
    use crate::reconciliation::{reconcile, StatementLine};
    use crate::transaction::Transaction;
    use chrono::NaiveDate;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn ledger_with_dining() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.add_account(Account::new("checking", "1000", "Checking", AccountType::Asset)).unwrap();
        ledger.add_account(Account::new("dining", "5200", "Dining", AccountType::Expense)).unwrap();
        ledger
    }

    #[test]
    fn empty_inputs_produce_an_empty_inbox() {
        let ledger = ledger_with_dining();
        let inbox = build_financial_inbox(&[], None, &[], &[], &ledger);
        assert!(inbox.is_empty());
    }

    #[test]
    fn anomalies_appear_as_high_priority_items() {
        let ledger = ledger_with_dining();
        let anomaly = Anomaly { transaction_id: "tx-1".into(), amount_minor_units: -250_000, z_score: 4.2 };
        let inbox = build_financial_inbox(&[anomaly], None, &[], &[], &ledger);
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].priority, InboxPriority::High);
        assert!(matches!(inbox[0].kind, InboxItemKind::Anomaly(_)));
    }

    #[test]
    fn budget_at_exactly_ninety_percent_is_a_medium_warning_below_it_is_silent() {
        let mut ledger = ledger_with_dining();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("100.00", usd()).unwrap()).unwrap();

        let spend_89 = Transaction::new(
            "tx-1", d(2026, 8, 1), "Dining", Money::from_decimal_str("-89.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(spend_89.into_balanced_entry().unwrap()).unwrap();
        let inbox = build_financial_inbox(&[], None, &[budget.clone()], &[], &ledger);
        assert!(inbox.is_empty(), "89% should not trigger a warning");

        let extra = Transaction::new(
            "tx-2", d(2026, 8, 2), "Dining", Money::from_decimal_str("-1.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(extra.into_balanced_entry().unwrap()).unwrap();
        let inbox = build_financial_inbox(&[], None, &[budget], &[], &ledger);
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].priority, InboxPriority::Medium);
    }

    #[test]
    fn budget_at_or_over_one_hundred_percent_is_a_high_priority_item() {
        let mut ledger = ledger_with_dining();
        let budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("100.00", usd()).unwrap()).unwrap();

        let overspend = Transaction::new(
            "tx-1", d(2026, 8, 1), "Dining", Money::from_decimal_str("-140.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(overspend.into_balanced_entry().unwrap()).unwrap();

        let inbox = build_financial_inbox(&[], None, &[budget], &[], &ledger);
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].priority, InboxPriority::High);
        assert!(inbox[0].summary.contains("exceeded"));
    }

    #[test]
    fn reconciliation_signals_surface_with_expected_priorities() {
        let ledger = ledger_with_dining();
        let matched_tx = Transaction::new(
            "tx-1", d(2026, 8, 1), "Coffee", Money::from_decimal_str("-5.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        let unmatched_tx = Transaction::new(
            "tx-2", d(2026, 8, 2), "Lunch", Money::from_decimal_str("-15.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        let statement = vec![
            StatementLine { id: "line-1".into(), date: d(2026, 8, 1), description: "Coffee".into(), amount: Money::from_decimal_str("-5.00", usd()).unwrap() },
            StatementLine { id: "line-2".into(), date: d(2026, 8, 3), description: "Bank fee".into(), amount: Money::from_decimal_str("-3.00", usd()).unwrap() },
        ];
        let report = reconcile(
            &[matched_tx, unmatched_tx],
            &statement,
            Money::from_decimal_str("-23.00", usd()).unwrap(),
            Money::from_decimal_str("-20.00", usd()).unwrap(),
            2,
        ).unwrap();
        assert!(!report.is_fully_reconciled()); // sanity-check the fixture itself

        let inbox = build_financial_inbox(&[], Some(&report), &[], &[], &ledger);
        let unmatched_tx_items = inbox.iter().filter(|i| matches!(i.kind, InboxItemKind::UnmatchedTransaction { .. })).count();
        let unmatched_line_items = inbox.iter().filter(|i| matches!(i.kind, InboxItemKind::UnmatchedStatementLine { .. })).count();
        let discrepancy_items: Vec<_> = inbox.iter().filter(|i| matches!(i.kind, InboxItemKind::ReconciliationDiscrepancy { .. })).collect();
        assert_eq!(unmatched_tx_items, 1);
        assert_eq!(unmatched_line_items, 1);
        assert_eq!(discrepancy_items.len(), 1);
        assert_eq!(discrepancy_items[0].priority, InboxPriority::High);
    }

    #[test]
    fn a_fully_reconciled_report_adds_no_discrepancy_item() {
        let ledger = ledger_with_dining();
        let tx = Transaction::new(
            "tx-1", d(2026, 8, 1), "Coffee", Money::from_decimal_str("-5.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        let statement = vec![StatementLine {
            id: "line-1".into(), date: d(2026, 8, 1), description: "Coffee".into(),
            amount: Money::from_decimal_str("-5.00", usd()).unwrap(),
        }];
        let balance = Money::from_decimal_str("-5.00", usd()).unwrap();
        let report = reconcile(&[tx], &statement, balance, balance, 2).unwrap();
        assert!(report.is_fully_reconciled());

        let inbox = build_financial_inbox(&[], Some(&report), &[], &[], &ledger);
        assert!(inbox.is_empty());
    }

    #[test]
    fn results_are_sorted_high_priority_first() {
        let mut ledger = ledger_with_dining();
        let over_budget = Budget::new("b1", AccountId("dining".into()), Money::from_decimal_str("50.00", usd()).unwrap()).unwrap();
        let spend = Transaction::new(
            "tx-1", d(2026, 8, 1), "Dining", Money::from_decimal_str("-60.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(spend.into_balanced_entry().unwrap()).unwrap();

        let statement = vec![StatementLine {
            id: "line-1".into(), date: d(2026, 8, 5), description: "Unrelated".into(),
            amount: Money::from_decimal_str("-9.00", usd()).unwrap(),
        }];
        let report = reconcile(&[], &statement, Money::from_decimal_str("-9.00", usd()).unwrap(), Money::zero(usd()), 2).unwrap();

        let inbox = build_financial_inbox(&[], Some(&report), &[over_budget], &[], &ledger);
        // High-priority items (budget exceeded) should come before the
        // medium-priority unmatched statement line.
        let priorities: Vec<_> = inbox.iter().map(|i| i.priority).collect();
        assert!(priorities.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(priorities[0], InboxPriority::High);
    }

    #[test]
    fn a_fired_rule_surfaces_as_an_inbox_item_with_its_own_priority() {
        use crate::rule::{Rule, RuleCondition};

        let mut ledger = ledger_with_dining();
        let spend = Transaction::new(
            "tx-1", d(2026, 8, 1), "Big dinner", Money::from_decimal_str("-200.00", usd()).unwrap(),
            AccountId("checking".into()), AccountId("dining".into()),
        ).unwrap();
        ledger.post(spend.into_balanced_entry().unwrap()).unwrap();

        let rule = Rule::new(
            "r1", "Checking overdrawn",
            RuleCondition::AccountBalanceBelow { account_id: AccountId("checking".into()), threshold: Money::zero(usd()) },
            "Checking account is overdrawn", InboxPriority::High,
        ).unwrap();
        let triggers = crate::rule::evaluate_rules(&[rule], &ledger, &[]);
        assert_eq!(triggers.len(), 1);

        let inbox = build_financial_inbox(&[], None, &[], &triggers, &ledger);
        assert_eq!(inbox.len(), 1);
        assert!(matches!(inbox[0].kind, InboxItemKind::RuleTriggered(_)));
        assert_eq!(inbox[0].priority, InboxPriority::High);
        assert!(inbox[0].summary.contains("Checking overdrawn"));
    }
}
