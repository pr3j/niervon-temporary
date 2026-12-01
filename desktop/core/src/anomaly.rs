use crate::error::LedgerError;
use crate::transaction::Transaction;

/// Per master-prompt §19: "Build deterministic/statistical anomaly
/// detection where appropriate... AI can help explain anomalies, but the
/// underlying detection should be based on actual data and explicit
/// algorithms." This ports the one part of the old app's "fraud detection"
/// that Phase 1 discovery found was actually real, a genuine standard-
/// deviation outlier check (`App.tsx:1747`), rather than the file it lived
/// in, which also had the fake Blockchain/Quantum buttons sitting next to
/// it. AI may narrate *why* a flagged transaction looks unusual; it must
/// never be the thing deciding that it does.
#[derive(Debug, Clone, PartialEq)]
pub struct Anomaly {
    pub transaction_id: String,
    pub amount_minor_units: i64,
    /// How many standard deviations from the group's mean this amount
    /// sits. Signed: a large positive z-score is an unusually large
    /// inflow or unusually small (or reversed-sign) outflow relative to
    /// the group; a large negative z-score is the opposite. `abs()` is
    /// what determines whether something gets flagged at all.
    pub z_score: f64,
}

/// Flags transactions whose amount deviates from the group's mean by more
/// than `threshold_std_devs` standard deviations.
///
/// The one place this function uses floating point is the standard
/// deviation itself, `sqrt()` has no exact rational form, and that's
/// unavoidable for *this kind* of calculation the way an exact rounding
/// rule is for money: statistics is answering "how unusual is this," not
/// "what is owed," so approximate floating point is the right tool here in
/// a way it never is for a balance. All transactions must share a currency;
/// mixing currencies into one distribution would silently compare
/// unrelated numbers, which is exactly the kind of mistake `Money` exists
/// to prevent everywhere else in this crate.
///
/// **A real, known limitation, found by this module's own tests rather
/// than hidden from them:** because each point's own value contributes to
/// the mean and standard deviation it's then compared against, a single
/// very extreme outlier can inflate the computed spread enough to mask a
/// second, more moderate one, and for a group of `n` points, no single
/// point's z-score can mathematically exceed `sqrt(n)`, however extreme
/// the value. Both are standard properties of single-pass z-score
/// detection, not bugs in this implementation. A more robust
/// (e.g. MAD-based, or iterative) detector is future work if that
/// matters for a given use, this one is the honest, simple version.
pub fn detect_amount_anomalies(
    transactions: &[&Transaction],
    threshold_std_devs: f64,
) -> Result<Vec<Anomaly>, LedgerError> {
    if transactions.len() < 2 {
        // No meaningful variance with fewer than two points, nothing to
        // compare against, so nothing can be flagged.
        return Ok(Vec::new());
    }

    let currency = transactions[0].amount.currency();
    for t in transactions {
        if t.amount.currency() != currency {
            return Err(LedgerError::CurrencyMismatch { expected: currency, found: t.amount.currency() });
        }
    }

    let amounts: Vec<f64> = transactions.iter().map(|t| t.amount.minor_units() as f64).collect();
    let n = amounts.len() as f64;
    let mean = amounts.iter().sum::<f64>() / n;
    let variance = amounts.iter().map(|a| (a - mean).powi(2)).sum::<f64>() / n;
    let std_dev = variance.sqrt();

    if std_dev == 0.0 {
        // Every amount in the group is identical: zero variance, so
        // nothing deviates from the mean at all.
        return Ok(Vec::new());
    }

    let mut anomalies: Vec<Anomaly> = transactions
        .iter()
        .zip(amounts.iter())
        .filter_map(|(t, &amount)| {
            let z = (amount - mean) / std_dev;
            if z.abs() > threshold_std_devs {
                Some(Anomaly { transaction_id: t.id.clone(), amount_minor_units: t.amount.minor_units(), z_score: z })
            } else {
                None
            }
        })
        .collect();

    // Most severe first, this is the ordering a "financial inbox"
    // attention list (master-prompt §14) actually wants.
    anomalies.sort_by(|a, b| b.z_score.abs().partial_cmp(&a.z_score.abs()).unwrap());
    Ok(anomalies)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use crate::account::AccountId;
    use crate::currency::Currency;
    use crate::money::Money;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }
    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn tx(id: &str, amount: &str) -> Transaction {
        Transaction::new(
            id, d(2026, 8, 1), "test",
            Money::from_decimal_str(amount, usd()).unwrap(),
            AccountId("checking".into()), AccountId("groceries".into()),
        ).unwrap()
    }

    #[test]
    fn a_clear_outlier_among_similar_amounts_is_flagged() {
        // Note the group size: for n points, no single z-score can exceed
        // sqrt(n) when that point's own value feeds into the mean/std it's
        // compared against (see the doc comment above). n=9 caps the
        // maximum possible |z| at exactly 3.0, so a 3.0 threshold could
        // never be crossed no matter how extreme the outlier, this test
        // uses a large enough baseline group that the bound isn't the
        // thing being tested by accident.
        let mut txs: Vec<Transaction> = (0..20)
            .map(|i| tx(&format!("t{i}"), if i % 2 == 0 { "-50.00" } else { "-52.00" }))
            .collect();
        txs.push(tx("outlier", "-2500.00"));
        let refs: Vec<&Transaction> = txs.iter().collect();

        let anomalies = detect_amount_anomalies(&refs, 3.0).unwrap();
        assert_eq!(anomalies.len(), 1);
        assert_eq!(anomalies[0].transaction_id, "outlier");
    }

    #[test]
    fn similar_amounts_produce_no_anomalies() {
        let txs = [tx("t1", "-50.00"), tx("t2", "-51.00"), tx("t3", "-49.50"), tx("t4", "-50.50")];
        let refs: Vec<&Transaction> = txs.iter().collect();
        let anomalies = detect_amount_anomalies(&refs, 3.0).unwrap();
        assert!(anomalies.is_empty());
    }

    #[test]
    fn fewer_than_two_transactions_never_panics_and_returns_empty() {
        assert!(detect_amount_anomalies(&[], 3.0).unwrap().is_empty());
        let single = tx("t1", "-50.00");
        assert!(detect_amount_anomalies(&[&single], 3.0).unwrap().is_empty());
    }

    #[test]
    fn identical_amounts_have_zero_variance_and_flag_nothing() {
        let txs = [tx("t1", "-50.00"), tx("t2", "-50.00"), tx("t3", "-50.00")];
        let refs: Vec<&Transaction> = txs.iter().collect();
        // Would divide by zero if the std_dev==0 guard weren't there.
        let anomalies = detect_amount_anomalies(&refs, 3.0).unwrap();
        assert!(anomalies.is_empty());
    }

    #[test]
    fn a_large_unexpected_inflow_is_flagged_same_as_a_large_outflow() {
        // Twenty typical -$50 expenses, then one huge unexpected +$3000
        // inflow (e.g. a refund or misdirected deposit), should trip the
        // same detector, not just large outflows. Group size chosen the
        // same way as the test above, for the same sqrt(n) reason.
        let mut txs: Vec<Transaction> = (0..20).map(|i| tx(&format!("t{i}"), "-50.00")).collect();
        txs.push(tx("refund", "3000.00"));
        let refs: Vec<&Transaction> = txs.iter().collect();

        let anomalies = detect_amount_anomalies(&refs, 3.0).unwrap();
        assert_eq!(anomalies.len(), 1);
        assert_eq!(anomalies[0].transaction_id, "refund");
        assert!(anomalies[0].z_score > 0.0); // positive: unusually high relative to the group
    }

    #[test]
    fn lowering_the_threshold_flags_more_moderate_deviations() {
        let txs = [
            tx("t1", "-50.00"), tx("t2", "-51.00"), tx("t3", "-49.00"),
            tx("t4", "-50.00"), tx("t5", "-90.00"), // moderately unusual, not extreme
        ];
        let refs: Vec<&Transaction> = txs.iter().collect();

        let strict = detect_amount_anomalies(&refs, 3.0).unwrap();
        let lenient = detect_amount_anomalies(&refs, 1.0).unwrap();
        assert!(lenient.len() >= strict.len());
        assert!(lenient.iter().any(|a| a.transaction_id == "t5"));
    }

    #[test]
    fn mixed_currencies_are_rejected_rather_than_silently_compared() {
        let eur = Currency::new("EUR").unwrap();
        let usd_tx = tx("t1", "-50.00");
        let eur_tx = Transaction::new(
            "t2", d(2026, 8, 1), "test", Money::from_decimal_str("-50.00", eur).unwrap(),
            AccountId("checking".into()), AccountId("groceries".into()),
        ).unwrap();
        let refs = vec![&usd_tx, &eur_tx];
        let result = detect_amount_anomalies(&refs, 3.0);
        assert!(matches!(result, Err(LedgerError::CurrencyMismatch { .. })));
    }

    #[test]
    fn results_are_sorted_most_severe_first() {
        // Two distinct outliers, sized (and verified) so neither masks the
        // other into invisibility, a single very extreme outlier can
        // inflate the computed spread enough to hide a moderate one (see
        // the doc comment on `detect_amount_anomalies`); these magnitudes
        // are chosen so both genuinely clear the threshold.
        let mut txs: Vec<Transaction> = (0..40).map(|i| tx(&format!("t{i}"), "-50.00")).collect();
        txs.push(tx("moderate", "-300.00"));
        txs.push(tx("extreme", "-350.00"));
        let refs: Vec<&Transaction> = txs.iter().collect();

        let anomalies = detect_amount_anomalies(&refs, 1.0).unwrap();
        assert_eq!(anomalies.len(), 2);
        assert_eq!(anomalies[0].transaction_id, "extreme");
        assert_eq!(anomalies[1].transaction_id, "moderate");
        assert!(anomalies[0].z_score.abs() > anomalies[1].z_score.abs());
    }
}
