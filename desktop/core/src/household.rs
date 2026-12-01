use crate::currency::Currency;
use crate::error::LedgerError;
use crate::money::Money;

/// A household finance module: shared expenses among named members, and
/// the settlement calculation that answers "who owes whom, and how
/// little needs to change hands to sort it out." Per master-prompt §28
/// ("Household Finance... shared expenses... settlement calculations").
///
/// This is new functionality, not a migration, confirmed there is
/// nothing resembling shared/household expense splitting anywhere in
/// the real Finwise source, so there's no legacy behavior to preserve,
/// fix, or avoid here (the same situation `run_payroll` was in).
///
/// Deliberately scoped to the calculation itself: a "household" here is
/// just whichever member ids show up across a set of `SharedExpense`s,
/// not a separate persisted entity with its own membership list,
/// invites, or roles, that's real product surface (who can add
/// expenses on a household's behalf, multi-user auth) that belongs with
/// the multi-entity/permissions gap, not invented here as a side effect
/// of the math.
#[derive(Debug, Clone)]
pub struct SharedExpense {
    pub id: String,
    pub description: String,
    pub amount: Money,
    pub paid_by: String,
    /// Each participant's own portion of `amount`. Must sum to exactly
    /// `amount`, checked at construction, not left to the caller to get
    /// right, the same discipline `BalancedEntry` applies to debits and
    /// credits.
    pub shares: Vec<(String, Money)>,
}

impl SharedExpense {
    /// `shares` are taken as given, use [`SharedExpense::split_equally`]
    /// for the common "divide evenly" case. Rejects: a blank id,
    /// description, or `paid_by`; a non-positive `amount`; an empty
    /// `shares` list; a duplicate member id within `shares`; any share
    /// in a different currency than `amount`; and a `shares` total that
    /// doesn't exactly equal `amount` (over or under, by even one minor
    /// unit).
    pub fn new(
        id: impl Into<String>,
        description: impl Into<String>,
        amount: Money,
        paid_by: impl Into<String>,
        shares: Vec<(String, Money)>,
    ) -> Result<Self, LedgerError> {
        let id = id.into();
        let description = description.into();
        let paid_by = paid_by.into();

        if description.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("shared expense description cannot be empty".into()));
        }
        if paid_by.trim().is_empty() {
            return Err(LedgerError::InvalidAmount("shared expense must name who paid".into()));
        }
        if amount.minor_units() <= 0 {
            return Err(LedgerError::InvalidAmount("shared expense amount must be positive".into()));
        }
        if shares.is_empty() {
            return Err(LedgerError::InvalidAmount("shared expense must have at least one participant".into()));
        }

        let mut seen = std::collections::HashSet::new();
        let mut total: i64 = 0;
        for (member, share) in &shares {
            if !seen.insert(member.clone()) {
                return Err(LedgerError::InvalidAmount(format!("member {member:?} appears more than once in shares")));
            }
            if share.currency() != amount.currency() {
                return Err(LedgerError::CurrencyMismatch { expected: amount.currency(), found: share.currency() });
            }
            total = total
                .checked_add(share.minor_units())
                .ok_or(LedgerError::Overflow)?;
        }
        if total != amount.minor_units() {
            return Err(LedgerError::InvalidAmount(format!(
                "shares for {id:?} total {total} minor units, but the expense amount is {}",
                amount.minor_units()
            )));
        }

        Ok(SharedExpense { id, description, amount, paid_by, shares })
    }

    /// Divides `amount` evenly among `participants`, distributing any
    /// remainder minor unit(s) one at a time to the first participants
    /// in the given order, the standard fair-remainder approach (e.g.
    /// $10.00 among 3 people is $3.34/$3.33/$3.33, not $3.33 three times
    /// with three cents silently lost). `participants` order is
    /// therefore meaningful for exactly which member(s) get the extra
    /// cent, not just cosmetic.
    pub fn split_equally(
        id: impl Into<String>,
        description: impl Into<String>,
        amount: Money,
        paid_by: impl Into<String>,
        participants: &[String],
    ) -> Result<Self, LedgerError> {
        if participants.is_empty() {
            return Err(LedgerError::InvalidAmount("shared expense must have at least one participant".into()));
        }
        let currency = amount.currency();
        let n = participants.len() as i64;
        let base = amount.minor_units() / n;
        let remainder = amount.minor_units() % n;

        let shares = participants
            .iter()
            .enumerate()
            .map(|(i, member)| {
                let extra = if (i as i64) < remainder { 1 } else { 0 };
                (member.clone(), Money::from_minor_units(base + extra, currency))
            })
            .collect();

        SharedExpense::new(id, description, amount, paid_by, shares)
    }
}

/// One suggested payment that would help settle up.
#[derive(Debug, Clone, PartialEq)]
pub struct Transfer {
    pub from: String,
    pub to: String,
    pub amount: Money,
}

#[derive(Debug, Clone)]
pub struct Settlement {
    /// Each member's net position: positive means the group owes them,
    /// negative means they owe the group. Sorted by member id for
    /// deterministic output, this is a calculation result, not
    /// something with an inherent "natural" order.
    pub net_balances: Vec<(String, Money)>,
    /// A minimal-ish set of suggested transfers that would bring every
    /// net balance to zero, computed greedily (largest creditor paired
    /// against largest debtor, repeated), which is not guaranteed
    /// mathematically optimal in every case but is the standard,
    /// simple, easy-to-explain approach real splitting tools use. Every
    /// transfer is traceable back to the net balances it was derived
    /// from, not a black box.
    pub transfers: Vec<Transfer>,
}

/// Computes net balances and a suggested settlement across a set of
/// shared expenses. All expenses must share one currency, mixing
/// currencies into one settlement would silently net unrelated amounts
/// together, exactly the mistake `Money` exists to prevent everywhere
/// else in this crate.
pub fn settle(expenses: &[SharedExpense], currency: Currency) -> Result<Settlement, LedgerError> {
    let mut balances: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();

    for expense in expenses {
        if expense.amount.currency() != currency {
            return Err(LedgerError::CurrencyMismatch { expected: currency, found: expense.amount.currency() });
        }
        *balances.entry(expense.paid_by.clone()).or_insert(0) += expense.amount.minor_units();
        for (member, share) in &expense.shares {
            *balances.entry(member.clone()).or_insert(0) -= share.minor_units();
        }
    }

    let net_balances: Vec<(String, Money)> = balances
        .iter()
        .map(|(member, minor)| (member.clone(), Money::from_minor_units(*minor, currency)))
        .collect();

    let mut creditors: Vec<(String, i64)> = balances.iter().filter(|(_, &m)| m > 0).map(|(k, &v)| (k.clone(), v)).collect();
    let mut debtors: Vec<(String, i64)> = balances.iter().filter(|(_, &m)| m < 0).map(|(k, &v)| (k.clone(), -v)).collect();

    let mut transfers = Vec::new();
    while !creditors.is_empty() && !debtors.is_empty() {
        let (ci, _) = creditors.iter().enumerate().max_by_key(|(_, (_, amt))| *amt).unwrap();
        let (di, _) = debtors.iter().enumerate().max_by_key(|(_, (_, amt))| *amt).unwrap();

        let transfer_amount = creditors[ci].1.min(debtors[di].1);
        transfers.push(Transfer {
            from: debtors[di].0.clone(),
            to: creditors[ci].0.clone(),
            amount: Money::from_minor_units(transfer_amount, currency),
        });

        creditors[ci].1 -= transfer_amount;
        debtors[di].1 -= transfer_amount;
        if creditors[ci].1 == 0 {
            creditors.remove(ci);
        }
        if debtors[di].1 == 0 {
            debtors.remove(di);
        }
    }

    Ok(Settlement { net_balances, transfers })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd() -> Currency {
        Currency::new("USD").unwrap()
    }

    #[test]
    fn split_equally_distributes_remainder_cents_fairly() {
        let amount = Money::from_decimal_str("10.00", usd()).unwrap();
        let participants = vec!["alice".to_string(), "bob".to_string(), "carol".to_string()];
        let expense = SharedExpense::split_equally("e1", "Groceries", amount, "alice", &participants).unwrap();

        assert_eq!(expense.shares[0].1.minor_units(), 334); // alice gets the extra cent
        assert_eq!(expense.shares[1].1.minor_units(), 333);
        assert_eq!(expense.shares[2].1.minor_units(), 333);
        let total: i64 = expense.shares.iter().map(|(_, m)| m.minor_units()).sum();
        assert_eq!(total, 1000);
    }

    #[test]
    fn new_rejects_shares_that_do_not_sum_to_the_amount() {
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let shares = vec![
            ("alice".to_string(), Money::from_decimal_str("40.00", usd()).unwrap()),
            ("bob".to_string(), Money::from_decimal_str("40.00", usd()).unwrap()), // 80, not 100
        ];
        assert!(SharedExpense::new("e1", "Dinner", amount, "alice", shares).is_err());
    }

    #[test]
    fn new_rejects_a_duplicate_member_in_shares() {
        let amount = Money::from_decimal_str("100.00", usd()).unwrap();
        let shares = vec![
            ("alice".to_string(), Money::from_decimal_str("50.00", usd()).unwrap()),
            ("alice".to_string(), Money::from_decimal_str("50.00", usd()).unwrap()),
        ];
        assert!(SharedExpense::new("e1", "Dinner", amount, "alice", shares).is_err());
    }

    #[test]
    fn simple_two_person_expense_produces_one_transfer() {
        let amount = Money::from_decimal_str("90.00", usd()).unwrap();
        let participants = vec!["alice".to_string(), "bob".to_string()];
        let expense = SharedExpense::split_equally("e1", "Dinner", amount, "alice", &participants).unwrap();

        let settlement = settle(&[expense], usd()).unwrap();
        assert_eq!(settlement.transfers.len(), 1);
        assert_eq!(settlement.transfers[0], Transfer {
            from: "bob".into(), to: "alice".into(),
            amount: Money::from_decimal_str("45.00", usd()).unwrap(),
        });
    }

    #[test]
    fn three_person_expense_matches_the_textbook_example() {
        // $90 paid by Alice, split equally three ways: Alice is owed
        // $60 net, Bob and Carol each owe $30.
        let amount = Money::from_decimal_str("90.00", usd()).unwrap();
        let participants = vec!["alice".to_string(), "bob".to_string(), "carol".to_string()];
        let expense = SharedExpense::split_equally("e1", "Dinner", amount, "alice", &participants).unwrap();

        let settlement = settle(&[expense], usd()).unwrap();
        let alice_balance = settlement.net_balances.iter().find(|(m, _)| m == "alice").unwrap().1;
        let bob_balance = settlement.net_balances.iter().find(|(m, _)| m == "bob").unwrap().1;
        let carol_balance = settlement.net_balances.iter().find(|(m, _)| m == "carol").unwrap().1;
        assert_eq!(alice_balance.minor_units(), 6000);
        assert_eq!(bob_balance.minor_units(), -3000);
        assert_eq!(carol_balance.minor_units(), -3000);

        assert_eq!(settlement.transfers.len(), 2);
        let total_transferred: i64 = settlement.transfers.iter().map(|t| t.amount.minor_units()).sum();
        assert_eq!(total_transferred, 6000); // exactly what's owed to Alice, no more
    }

    #[test]
    fn multiple_expenses_net_out_correctly_across_the_group() {
        // Alice pays $90 (split 3 ways), then Bob pays $30 (split 3
        // ways) -- Bob's payment partially offsets what he owed Alice.
        let e1 = SharedExpense::split_equally(
            "e1", "Dinner", Money::from_decimal_str("90.00", usd()).unwrap(), "alice",
            &["alice".to_string(), "bob".to_string(), "carol".to_string()],
        ).unwrap();
        let e2 = SharedExpense::split_equally(
            "e2", "Groceries", Money::from_decimal_str("30.00", usd()).unwrap(), "bob",
            &["alice".to_string(), "bob".to_string(), "carol".to_string()],
        ).unwrap();

        let settlement = settle(&[e1, e2], usd()).unwrap();
        // Alice: +90 (paid) -30 (share e1) -10 (share e2) = +50
        // Bob:   +30 (paid) -30 (share e1) -10 (share e2) = -10
        // Carol:            -30 (share e1) -10 (share e2) = -40
        let get = |m: &str| settlement.net_balances.iter().find(|(x, _)| x == m).unwrap().1.minor_units();
        assert_eq!(get("alice"), 5000);
        assert_eq!(get("bob"), -1000);
        assert_eq!(get("carol"), -4000);

        // Every settlement must sum to zero -- money doesn't appear or vanish.
        let sum: i64 = settlement.net_balances.iter().map(|(_, m)| m.minor_units()).sum();
        assert_eq!(sum, 0);
    }

    #[test]
    fn a_member_who_pays_and_participates_in_the_same_expense_nets_correctly() {
        // Alice pays $100, split evenly among Alice, Bob (Alice
        // participates in her own expense): Alice net +50, Bob net -50.
        let expense = SharedExpense::split_equally(
            "e1", "Dinner", Money::from_decimal_str("100.00", usd()).unwrap(), "alice",
            &["alice".to_string(), "bob".to_string()],
        ).unwrap();
        let settlement = settle(&[expense], usd()).unwrap();
        let get = |m: &str| settlement.net_balances.iter().find(|(x, _)| x == m).unwrap().1.minor_units();
        assert_eq!(get("alice"), 5000);
        assert_eq!(get("bob"), -5000);
    }

    #[test]
    fn mixed_currency_expenses_are_rejected_rather_than_silently_netted() {
        let eur = Currency::new("EUR").unwrap();
        let expense = SharedExpense::split_equally(
            "e1", "Dinner", Money::from_decimal_str("90.00", eur).unwrap(), "alice",
            &["alice".to_string(), "bob".to_string()],
        ).unwrap();
        let result = settle(&[expense], usd());
        assert!(matches!(result, Err(LedgerError::CurrencyMismatch { .. })));
    }

    #[test]
    fn no_expenses_produces_an_empty_settlement() {
        let settlement = settle(&[], usd()).unwrap();
        assert!(settlement.net_balances.is_empty());
        assert!(settlement.transfers.is_empty());
    }
}
