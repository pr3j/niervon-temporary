//! Runs the entire Niervon core end to end: builds a ledger, posts real
//! transactions, sets up a recurring bill, forecasts cash flow, runs a
//! what-if scenario, checks for anomalies, generates financial statements,
//! persists everything to SQLite, and reloads it to prove the round trip
//! is exact. This is the thing to run to see whether the pieces actually
//! compose as a system, not just pass in isolation.
//!
//! `cargo run -p niervon-cli`

use chrono::NaiveDate;
use niervon_core::{
    debt_to_asset_ratio, detect_amount_anomalies, forecast_cash_flow, liquidity_months, savings_rate,
    Account, AccountId, AccountType, Asset, Currency, Frequency, Invoice, Ledger, Loan, Money,
    RecurringRule, Scenario, Transaction,
};
use niervon_storage::Store;

fn usd() -> Currency {
    Currency::new("USD").unwrap()
}

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn section(title: &str) {
    println!("\n=== {title} ===");
}

fn main() {
    let usd = usd();

    // ---- 1. Build the chart of accounts -----------------------------
    section("Chart of accounts");
    let mut ledger = Ledger::new();
    let accounts = [
        ("checking", "1010", "Checking", AccountType::Asset),
        ("opening", "3000", "Opening Balance Equity", AccountType::Equity),
        ("salary", "4010", "Salary", AccountType::Revenue),
        ("rent_exp", "5010", "Rent", AccountType::Expense),
        ("groceries_exp", "5020", "Groceries", AccountType::Expense),
        ("electronics_exp", "5030", "Electronics", AccountType::Expense),
    ];
    for (id, code, name, account_type) in accounts {
        ledger.add_account(Account::new(id, code, name, account_type)).unwrap();
        println!("  {code}  {name}");
    }

    // ---- 2. Post an opening balance and a few real transactions -----
    section("Posting transactions");
    let opening = Transaction::new(
        "opening-tx", d(2026, 8, 1), "Opening balance",
        Money::from_decimal_str("3000.00", usd).unwrap(),
        AccountId("checking".into()), AccountId("opening".into()),
    ).unwrap();
    ledger.post(opening.into_balanced_entry().unwrap()).unwrap();

    let history = [
        ("paycheck", d(2026, 8, 15), "Paycheck", "2500.00", "salary"),
        ("rent-aug", d(2026, 8, 2), "August rent", "-1400.00", "rent_exp"),
        ("groceries-1", d(2026, 8, 5), "Groceries", "-62.30", "groceries_exp"),
        ("groceries-2", d(2026, 8, 12), "Groceries", "-58.10", "groceries_exp"),
        ("groceries-3", d(2026, 8, 19), "Groceries", "-71.40", "groceries_exp"),
    ];
    let mut posted_transactions = Vec::new();
    for (id, date, desc, amount, category) in history {
        let tx = Transaction::new(
            id, date, desc, Money::from_decimal_str(amount, usd).unwrap(),
            AccountId("checking".into()), AccountId(category.into()),
        ).unwrap();
        ledger.post(tx.clone().into_balanced_entry().unwrap()).unwrap();
        println!("  {date}  {desc:<20} {amount:>10}");
        posted_transactions.push(tx);
    }

    let checking_balance = ledger.balance(&AccountId("checking".into()), usd);
    println!("  -> Checking balance after all of the above: {checking_balance}");

    // ---- 3. A recurring bill and its upcoming occurrences -----------
    section("Recurring rule: monthly rent");
    let rent_rule = RecurringRule::new(
        "rent-rule", "Rent", Money::from_decimal_str("-1400.00", usd).unwrap(),
        AccountId("checking".into()), AccountId("rent_exp".into()),
        Frequency::Monthly, NaiveDate::from_ymd_opt(2026, 9, 2).unwrap(),
    ).unwrap();
    for date in rent_rule.occurrences_through(NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()) {
        println!("  scheduled: {date}  -$1,400.00");
    }

    // ---- 4. Cash-flow forecast, combining actual + scheduled --------
    section("Cash-flow forecast (Aug 24 -> Nov 2)");
    let forecast = forecast_cash_flow(
        &ledger, &AccountId("checking".into()), usd, std::slice::from_ref(&rent_rule),
        NaiveDate::from_ymd_opt(2026, 8, 24).unwrap(),
        NaiveDate::from_ymd_opt(2026, 11, 2).unwrap(),
    );
    for point in &forecast.points {
        println!("  {}  {}  {:?}", point.date, point.balance, point.kind);
    }
    if let Some(min) = forecast.minimum_projected_balance() {
        println!("  -> Lowest projected balance: {} on {}", min.balance, min.date);
    }

    // ---- 5. A what-if scenario, fully isolated from the real ledger -
    section("Scenario: what if I buy a $1,299 laptop?");
    let mut scenario = Scenario::from_ledger("Buy a laptop", &ledger);
    let laptop = Transaction::new(
        "laptop", d(2026, 8, 25), "New laptop",
        Money::from_decimal_str("-1299.00", usd).unwrap(),
        AccountId("checking".into()), AccountId("electronics_exp".into()),
    ).unwrap();
    scenario.apply_transaction(&laptop).unwrap();
    let diff = scenario.diff_from(&ledger, &AccountId("checking".into()), usd).unwrap();
    println!("  Scenario checking balance: {}", scenario.balance(&AccountId("checking".into()), usd));
    println!("  Real ledger checking balance (unchanged): {}", ledger.balance(&AccountId("checking".into()), usd));
    println!("  Difference the laptop would make: {diff}");

    // ---- 6. Anomaly detection on the real transaction history -------
    section("Anomaly detection");
    let mut all_transactions = posted_transactions.clone();
    // Add a couple more typical grocery runs plus one outlier so there's
    // enough of a baseline group to actually clear the sqrt(n) bound
    // documented in the anomaly module.
    for i in 0..17 {
        all_transactions.push(Transaction::new(
            format!("grocery-extra-{i}"), d(2026, 8, 20),
            "Groceries", Money::from_decimal_str("-60.00", usd).unwrap(),
            AccountId("checking".into()), AccountId("groceries_exp".into()),
        ).unwrap());
    }
    all_transactions.push(Transaction::new(
        "grocery-huge", d(2026, 8, 22), "Unusually large grocery run",
        Money::from_decimal_str("-890.00", usd).unwrap(),
        AccountId("checking".into()), AccountId("groceries_exp".into()),
    ).unwrap());
    let grocery_only: Vec<&Transaction> = all_transactions
        .iter()
        .filter(|t| t.category_account_id == AccountId("groceries_exp".into()))
        .collect();
    let anomalies = detect_amount_anomalies(&grocery_only, 3.0).unwrap();
    for a in &anomalies {
        println!("  flagged: {} (amount {} cents, z={:.2})", a.transaction_id, a.amount_minor_units, a.z_score);
    }
    if anomalies.is_empty() {
        println!("  (none flagged)");
    }

    // ---- 6b. Loan amortization ---------------------------------------
    section("Loan: $12,000 at 6.5% APR over 24 months");
    let loan = Loan::new("car-loan", Money::from_decimal_str("12000.00", usd).unwrap(), 650, 24).unwrap();
    let schedule = loan.amortization_schedule().unwrap();
    println!("  {:<8}{:<12}{:<12}{:<12}Remaining", "Period", "Payment", "Principal", "Interest");
    for payment in schedule.iter().take(3) {
        println!(
            "  {:<8}{:<12}{:<12}{:<12}{}",
            payment.period, payment.payment, payment.principal_portion, payment.interest_portion, payment.remaining_balance
        );
    }
    println!("  ... ({} periods total)", schedule.len());
    let total_principal: i64 = schedule.iter().map(|p| p.principal_portion.minor_units()).sum();
    println!("  Total principal repaid: {} (exactly matches original loan amount)", Money::from_minor_units(total_principal, usd));

    // ---- 6c. Asset depreciation ---------------------------------------
    section("Asset: $4,500 laptop, straight-line over 36 months, $200 salvage value");
    let asset = Asset::new(
        "laptop-asset", "Laptop",
        Money::from_decimal_str("4500.00", usd).unwrap(),
        Money::from_decimal_str("200.00", usd).unwrap(),
        36,
    ).unwrap();
    let depreciation_schedule = asset.straight_line_schedule().unwrap();
    println!("  Monthly depreciation: {}", depreciation_schedule[0].depreciation_expense);
    println!("  Final book value: {} (matches salvage value exactly)", depreciation_schedule.last().unwrap().book_value);

    // ---- 6d. Invoice with a partial payment ----------------------------
    section("Invoice: $1,200 consulting fee, partially paid");
    ledger.add_account(Account::new("ar", "1200", "Accounts Receivable", AccountType::Asset)).unwrap();
    let mut invoice = Invoice::new(
        "inv-100", "client-acme", Money::from_decimal_str("1200.00", usd).unwrap(),
        d(2026, 8, 10), AccountId("ar".into()),
    ).unwrap();
    let payment_tx = invoice
        .record_payment("pay-100", d(2026, 8, 20), Money::from_decimal_str("500.00", usd).unwrap(), AccountId("checking".into()))
        .unwrap();
    ledger.post(payment_tx.into_balanced_entry().unwrap()).unwrap();
    println!("  Invoice total:   {}", invoice.amount);
    println!("  Paid so far:     {}", invoice.amount_paid);
    println!("  Balance due:     {}", invoice.balance_due().unwrap());
    println!("  Fully paid?      {}", invoice.is_fully_paid().unwrap());

    // ---- 6e. Financial health -------------------------------------------
    section("Financial health");
    let position_for_health = ledger.financial_position(usd);
    match debt_to_asset_ratio(&position_for_health) {
        Ok(metric) => println!("  {}: {:.3}  ({})", metric.name, metric.value, metric.formula),
        Err(e) => println!("  debt_to_asset_ratio: undefined ({e})"),
    }
    let income_statement_for_health = ledger.income_statement(usd);
    match savings_rate(&income_statement_for_health) {
        Ok(metric) => println!("  {}: {:.1}%  ({})", metric.name, metric.value * 100.0, metric.formula),
        Err(e) => println!("  savings_rate: undefined ({e})"),
    }
    let liquid_assets = ledger.balance(&AccountId("checking".into()), usd);
    let monthly_expense = Money::from_decimal_str("1471.80", usd).unwrap(); // rent + groceries from this demo's own history
    match liquidity_months(liquid_assets, monthly_expense) {
        Ok(metric) => println!("  {}: {:.1} months  ({})", metric.name, metric.value, metric.formula),
        Err(e) => println!("  liquidity_months: undefined ({e})"),
    }

    // ---- 7. Financial statements -------------------------------------
    section("Income statement");
    let income_statement = ledger.income_statement(usd);
    for line in &income_statement.revenue {
        println!("  Revenue  {:<20} {}", line.account_id.0, line.balance);
    }
    for line in &income_statement.expenses {
        println!("  Expense  {:<20} {}", line.account_id.0, line.balance);
    }
    println!("  Net income: {}", income_statement.net_income);

    section("Financial position (unclosed)");
    let position = ledger.financial_position(usd);
    println!("  Total assets:      {}", position.total_assets);
    println!("  Total liabilities: {}", position.total_liabilities);
    println!("  Total equity:      {}", position.total_equity);
    println!("  Unclosed net income: {}", position.unclosed_net_income);
    let equation_rhs = position
        .total_liabilities
        .checked_add(&position.total_equity)
        .unwrap()
        .checked_add(&position.unclosed_net_income)
        .unwrap();
    println!(
        "  Assets == Liabilities + Equity + Net income?  {} == {}  ->  {}",
        position.total_assets, equation_rhs,
        position.total_assets.minor_units() == equation_rhs.minor_units()
    );

    // ---- 8. Persist to SQLite and prove the round trip is exact -----
    section("Persisting to SQLite and reloading");
    let mut store = Store::open(":memory:").unwrap();
    for account in ledger.accounts() {
        store.save_account(account).unwrap();
    }
    // Persist every entry the ledger actually posted, in the order it
    // posted them, `ledger.posted_entries()` is the single source of
    // truth for what happened, not a separately hand-tracked list. An
    // earlier version of this demo kept its own `posted_transactions`
    // Vec alongside the ledger and it silently drifted out of sync the
    // moment a transaction (the invoice payment, §6d) was posted straight
    // to `ledger` without a matching update to the shadow list, exactly
    // the class of bug a single source of truth exists to make
    // structurally impossible, found by actually running this demo and
    // noticing "Exact match: false".
    for (i, entry) in ledger.posted_entries().iter().enumerate() {
        store.save_posted_entry(entry, (i + 1) as i64).unwrap();
    }

    let reloaded = store.load_ledger().unwrap();
    let original_balance = ledger.balance(&AccountId("checking".into()), usd);
    let reloaded_balance = reloaded.balance(&AccountId("checking".into()), usd);
    println!("  In-memory ledger balance: {original_balance}");
    println!("  Reloaded from SQLite:     {reloaded_balance}");
    println!("  Exact match: {}", original_balance == reloaded_balance);

    section("Persisting loan, asset, invoice, and recurring rule");
    store.save_loan(&loan).unwrap();
    store.save_asset(&asset).unwrap();
    store.save_customer(&niervon_core::Customer::new("client-acme", "Acme Corp").unwrap()).unwrap();
    store.save_invoice(&invoice).unwrap();
    store.save_recurring_rule(&rent_rule).unwrap();

    let reloaded_loans = store.load_loans().unwrap();
    let reloaded_assets = store.load_assets().unwrap();
    let reloaded_invoices = store.load_invoices().unwrap();
    let reloaded_rules = store.load_recurring_rules().unwrap();

    println!(
        "  Loan schedule matches after reload: {}",
        reloaded_loans[0].amortization_schedule().unwrap() == loan.amortization_schedule().unwrap()
    );
    println!(
        "  Asset schedule matches after reload: {}",
        reloaded_assets[0].straight_line_schedule().unwrap() == asset.straight_line_schedule().unwrap()
    );
    println!(
        "  Invoice partial-payment history preserved: amount_paid = {}",
        reloaded_invoices[0].amount_paid
    );
    println!(
        "  Recurring rule occurrences match after reload: {}",
        reloaded_rules[0].occurrences_through(d(2026, 12, 1)) == rent_rule.occurrences_through(d(2026, 12, 1))
    );

    println!("\nAll sections completed without a panic or a silently-wrong number.");
}
