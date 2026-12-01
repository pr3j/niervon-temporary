use crate::error::LedgerError;
use crate::money::Money;
use crate::transaction::Transaction;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// One line from an external bank/card statement, what actually cleared,
/// as reported by the institution, independent of what the ledger thinks
/// happened. Per master-prompt §15: this is compared *against* the ledger,
/// never merged into it silently.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatementLine {
    pub id: String,
    pub date: NaiveDate,
    pub description: String,
    pub amount: Money,
}

#[derive(Debug, Clone)]
pub struct MatchedPair {
    pub transaction_id: String,
    pub statement_line_id: String,
    /// Absolute day difference between the ledger's recorded date and the
    /// date it actually cleared, 0 for a same-day match, useful signal
    /// even when a match succeeds (a consistently large gap across many
    /// matches might mean recorded dates are systematically off).
    pub day_difference: i64,
}

#[derive(Debug, Clone)]
pub struct ReconciliationReport {
    pub matched: Vec<MatchedPair>,
    /// In the ledger, but nothing on the statement matched it, could be
    /// legitimately not yet cleared, or could be wrong.
    pub unmatched_transactions: Vec<String>,
    /// On the statement, but nothing in the ledger matched it, a fee,
    /// interest charge, or transaction never recorded.
    pub unmatched_statement_lines: Vec<String>,
    pub ledger_balance: Money,
    pub statement_ending_balance: Money,
    /// `ledger_balance - statement_ending_balance`. Zero means they agree;
    /// this is the actual bottom-line answer reconciliation exists to give.
    pub discrepancy: Money,
}

impl ReconciliationReport {
    pub fn is_fully_reconciled(&self) -> bool {
        self.unmatched_transactions.is_empty()
            && self.unmatched_statement_lines.is_empty()
            && self.discrepancy.is_zero()
    }
}

/// Matches ledger transactions against statement lines by exact amount
/// (never fuzzy, a $50.01 charge is never treated as "close enough" to a
/// $50.00 one) within `date_tolerance_days` of each other, and reports a
/// balance discrepancy against `statement_ending_balance`.
///
/// Matching is duplicate-safe: if two transactions share the same amount
/// (a common real case, two identical coffee purchases), each candidate
/// statement line is matched to at most one transaction and vice versa.
/// Among the possible matches for a given amount, the pair with the
/// smallest date difference is preferred first, so duplicates pair up in
/// the way a human doing this by hand actually would.
pub fn reconcile(
    transactions: &[Transaction],
    statement_lines: &[StatementLine],
    statement_ending_balance: Money,
    ledger_balance: Money,
    date_tolerance_days: i64,
) -> Result<ReconciliationReport, LedgerError> {
    let currency = ledger_balance.currency();

    // Build every plausible (transaction, statement_line) pairing: same
    // amount, same currency, within tolerance, then greedily consume the
    // closest-date pairs first so duplicate amounts resolve sensibly.
    // Transaction.date is `NaiveDate`, not a string to parse, there is no
    // "unparseable date" failure mode to guard against here anymore.
    let mut possible_pairs: Vec<(usize, usize, i64)> = Vec::new(); // (tx_index, line_index, day_diff)
    for (ti, t) in transactions.iter().enumerate() {
        if t.amount.currency() != currency {
            continue; // a mismatched-currency transaction can't reconcile against this statement at all
        }
        for (li, line) in statement_lines.iter().enumerate() {
            if line.amount.currency() != currency || line.amount.minor_units() != t.amount.minor_units() {
                continue;
            }
            let day_diff = (t.date - line.date).num_days().abs();
            if day_diff <= date_tolerance_days {
                possible_pairs.push((ti, li, day_diff));
            }
        }
    }
    possible_pairs.sort_by_key(|&(_, _, day_diff)| day_diff);

    let mut used_transactions = vec![false; transactions.len()];
    let mut used_lines = vec![false; statement_lines.len()];
    let mut matched = Vec::new();

    for (ti, li, day_diff) in possible_pairs {
        if used_transactions[ti] || used_lines[li] {
            continue;
        }
        used_transactions[ti] = true;
        used_lines[li] = true;
        matched.push(MatchedPair {
            transaction_id: transactions[ti].id.clone(),
            statement_line_id: statement_lines[li].id.clone(),
            day_difference: day_diff,
        });
    }

    let unmatched_transactions: Vec<String> = transactions
        .iter()
        .enumerate()
        .filter(|(i, _)| !used_transactions[*i])
        .map(|(_, t)| t.id.clone())
        .collect();
    let unmatched_statement_lines: Vec<String> = statement_lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !used_lines[*i])
        .map(|(_, l)| l.id.clone())
        .collect();

    let discrepancy = ledger_balance.checked_sub(&statement_ending_balance)?;

    Ok(ReconciliationReport {
        matched,
        unmatched_transactions,
        unmatched_statement_lines,
        ledger_balance,
        statement_ending_balance,
        discrepancy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::AccountId;
    use crate::currency::Currency;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn tx(id: &str, date: NaiveDate, amount: &str) -> Transaction {
        Transaction::new(
            id, date, "test", Money::from_decimal_str(amount, usd()).unwrap(),
            AccountId("checking".into()), AccountId("category".into()),
        ).unwrap()
    }
    fn line(id: &str, date: NaiveDate, amount: &str) -> StatementLine {
        StatementLine { id: id.into(), date, description: "test".into(), amount: Money::from_decimal_str(amount, usd()).unwrap() }
    }

    #[test]
    fn a_perfectly_matching_statement_reconciles_cleanly() {
        let transactions = vec![
            tx("t1", d(2026, 8, 1), "-50.00"),
            tx("t2", d(2026, 8, 2), "-30.00"),
        ];
        let statement = vec![
            line("s1", d(2026, 8, 1), "-50.00"),
            line("s2", d(2026, 8, 2), "-30.00"),
        ];
        let balance = Money::from_decimal_str("920.00", usd()).unwrap();
        let report = reconcile(&transactions, &statement, balance, balance, 3).unwrap();

        assert_eq!(report.matched.len(), 2);
        assert!(report.unmatched_transactions.is_empty());
        assert!(report.unmatched_statement_lines.is_empty());
        assert!(report.is_fully_reconciled());
    }

    #[test]
    fn a_transaction_not_yet_cleared_is_reported_unmatched() {
        let transactions = vec![tx("t1", d(2026, 8, 1), "-50.00"), tx("t2", d(2026, 8, 5), "-20.00")];
        let statement = vec![line("s1", d(2026, 8, 1), "-50.00")]; // t2 hasn't cleared yet
        let balance = Money::from_decimal_str("950.00", usd()).unwrap();
        let report = reconcile(&transactions, &statement, balance, balance, 3).unwrap();

        assert_eq!(report.matched.len(), 1);
        assert_eq!(report.unmatched_transactions, vec!["t2".to_string()]);
        assert!(report.unmatched_statement_lines.is_empty());
    }

    #[test]
    fn a_bank_fee_never_recorded_is_reported_as_an_unmatched_statement_line() {
        let transactions = vec![tx("t1", d(2026, 8, 1), "-50.00")];
        let statement = vec![line("s1", d(2026, 8, 1), "-50.00"), line("fee", d(2026, 8, 3), "-4.95")];
        let balance = Money::from_decimal_str("950.00", usd()).unwrap();
        let report = reconcile(&transactions, &statement, balance, balance, 3).unwrap();

        assert_eq!(report.matched.len(), 1);
        assert_eq!(report.unmatched_statement_lines, vec!["fee".to_string()]);
    }

    #[test]
    fn duplicate_amounts_match_one_to_one_not_many_to_many() {
        // Two identical -$12.00 coffee purchases on different days, and
        // two statement lines with the same amount, must pair up
        // 1:1 (closest date first), not both statement lines matching
        // the same transaction or vice versa.
        let transactions = vec![
            tx("t1", d(2026, 8, 1), "-12.00"),
            tx("t2", d(2026, 8, 3), "-12.00"),
        ];
        let statement = vec![
            line("s1", d(2026, 8, 3), "-12.00"), // closer to t2
            line("s2", d(2026, 8, 1), "-12.00"), // closer to t1
        ];
        let balance = Money::from_decimal_str("976.00", usd()).unwrap();
        let report = reconcile(&transactions, &statement, balance, balance, 5).unwrap();

        assert_eq!(report.matched.len(), 2);
        assert!(report.unmatched_transactions.is_empty());
        assert!(report.unmatched_statement_lines.is_empty());
        // Confirm the actual pairing, not just the count, t1 with s2 (both Aug 1), t2 with s1 (both Aug 3).
        let pair_for_t1 = report.matched.iter().find(|m| m.transaction_id == "t1").unwrap();
        assert_eq!(pair_for_t1.statement_line_id, "s2");
        assert_eq!(pair_for_t1.day_difference, 0);
    }

    #[test]
    fn a_balance_discrepancy_is_reported_exactly() {
        let transactions = vec![tx("t1", d(2026, 8, 1), "-50.00")];
        let statement = vec![line("s1", d(2026, 8, 1), "-50.00")];
        let ledger_balance = Money::from_decimal_str("950.00", usd()).unwrap();
        let statement_balance = Money::from_decimal_str("945.00", usd()).unwrap(); // $5 off
        let report = reconcile(&transactions, &statement, statement_balance, ledger_balance, 3).unwrap();

        assert_eq!(report.discrepancy.minor_units(), 500);
        assert!(!report.is_fully_reconciled());
    }

    #[test]
    fn a_close_but_not_exact_amount_never_matches() {
        // $50.01 must never be treated as "close enough" to $50.00, exact
        // amount match only, per the module's own documented guarantee.
        let transactions = vec![tx("t1", d(2026, 8, 1), "-50.01")];
        let statement = vec![line("s1", d(2026, 8, 1), "-50.00")];
        let balance = Money::from_decimal_str("949.99", usd()).unwrap();
        let report = reconcile(&transactions, &statement, balance, balance, 3).unwrap();

        assert!(report.matched.is_empty());
        assert_eq!(report.unmatched_transactions.len(), 1);
        assert_eq!(report.unmatched_statement_lines.len(), 1);
    }

    #[test]
    fn a_match_outside_the_date_tolerance_is_rejected() {
        let transactions = vec![tx("t1", d(2026, 8, 1), "-50.00")];
        let statement = vec![line("s1", d(2026, 8, 10), "-50.00")]; // 9 days later
        let balance = Money::from_decimal_str("950.00", usd()).unwrap();
        let report = reconcile(&transactions, &statement, balance, balance, 3).unwrap();

        assert!(report.matched.is_empty());
    }
}
