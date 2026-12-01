import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../widgets/close_period_dialog.dart';
import '../widgets/money_text.dart';
import 'accounts_screen.dart';
import 'add_transaction_screen.dart';
import 'customers_invoices_screen.dart';
import 'documents_screen.dart';
import 'employees_payroll_screen.dart';
import 'household_screen.dart';
import 'loans_assets_screen.dart';
import 'recurring_screen.dart';
import 'reports_screen.dart';
import 'rules_screen.dart';
import 'savings_banking_screen.dart';
import 'scenarios_screen.dart';
import 'vendors_bills_screen.dart';

/// The Command Center, per master-prompt §38: not just "balance, income,
/// expenses, chart" — current state, attention items, and a way to act,
/// on one screen. Everything shown here is a live number from
/// `NiervonService.refresh()`, not a locally-computed approximation.
class DashboardScreen extends StatelessWidget {
  const DashboardScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(service.activeEntity?.name ?? 'Niervon')),
      // A drawer rather than a growing row of AppBar icons — this app's
      // navigable surface has grown well past what fits legibly as
      // icons, and will keep growing (see NIERVON_HANDBOOK.md §7b for
      // what's still queued). Every entry here corresponds to a real,
      // built screen — no stub links to screens that don't exist yet,
      // per master-prompt §47.
      drawer: _NiervonDrawer(service: service),
      body: ListenableBuilder(
        listenable: service,
        builder: (context, _) {
          final position = service.position;
          final statement = service.incomeStatement;
          final currency = service.activeEntity?.currency ?? 'USD';
          final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;

          if (position == null || statement == null) {
            return const Center(child: CircularProgressIndicator());
          }

          return RefreshIndicator(
            onRefresh: service.refresh,
            child: ListView(
              padding: const EdgeInsets.all(16),
              children: [
                _SectionCard(
                  title: 'Current state',
                  children: [
                    _StatRow(
                      label: 'Net position (assets − liabilities)',
                      value: formatMinorUnits(
                        position.totalAssetsMinorUnits - position.totalLiabilitiesMinorUnits,
                        currency,
                        decimalDigits: currencyDecimals,
                      ),
                    ),
                    _StatRow(
                      label: 'Total assets',
                      value: formatMinorUnits(position.totalAssetsMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _StatRow(
                      label: 'Total liabilities',
                      value:
                          formatMinorUnits(position.totalLiabilitiesMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                _SectionCard(
                  title: 'Income & expenses',
                  // No date range shown here on purpose — see
                  // `niervon_core::report`'s own doc comments: these
                  // totals are not period-scoped yet (a real, open,
                  // documented gap), so labeling this "this month" would
                  // be a claim the underlying number doesn't back up.
                  subtitle: 'Since this book was opened — not yet scoped to a period',
                  children: [
                    _StatRow(
                      label: 'Revenue',
                      value: formatMinorUnits(statement.totalRevenueMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _StatRow(
                      label: 'Expenses',
                      value: formatMinorUnits(statement.totalExpensesMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _StatRow(
                      label: 'Net income',
                      value: formatMinorUnits(statement.netIncomeMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                _SectionCard(
                  title: 'Needs attention',
                  children: service.inbox.isEmpty
                      ? [const Text('Nothing needs attention right now.')]
                      : service.inbox.map((item) => _InboxRow(item: item)).toList(),
                ),
                const SizedBox(height: 12),
                _SectionCard(
                  title: 'Budgets',
                  trailing: IconButton(
                    icon: const Icon(Icons.add_circle_outline),
                    tooltip: 'Add budget',
                    onPressed: () => _createBudget(context),
                  ),
                  children: service.budgets.isEmpty
                      ? [const Text('No budgets set yet.')]
                      : service.budgets
                          .map((budget) => _StatRow(
                                label: budget.id,
                                value:
                                    '${formatMinorUnits(budget.spentMinorUnits, currency, decimalDigits: currencyDecimals)} / ${formatMinorUnits(budget.amountMinorUnits, currency, decimalDigits: currencyDecimals)}  (${budget.percentUsed.toStringAsFixed(0)}%)',
                              ))
                          .toList(),
                ),
              ],
            ),
          );
        },
      ),
      floatingActionButton: FloatingActionButton.extended(
        icon: const Icon(Icons.add),
        label: const Text('Add transaction'),
        onPressed: () => Navigator.of(context).push(
          MaterialPageRoute(builder: (_) => AddTransactionScreen(service: service)),
        ),
      ),
    );
  }

  Future<void> _createBudget(BuildContext context) async {
    final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
    final result = await showDialog<_NewBudgetInput>(
      context: context,
      builder: (_) => _CreateBudgetDialog(accounts: service.accounts, currencyDecimals: currencyDecimals),
    );
    if (result == null) return;
    await service.createBudget(
      id: result.id,
      categoryAccountId: result.categoryAccountId,
      amountMinorUnits: result.amountMinorUnits,
    );
  }
}

class _NewBudgetInput {
  _NewBudgetInput({required this.id, required this.categoryAccountId, required this.amountMinorUnits});
  final String id;
  final String categoryAccountId;
  final int amountMinorUnits;
}

class _CreateBudgetDialog extends StatefulWidget {
  const _CreateBudgetDialog({required this.accounts, required this.currencyDecimals});
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_CreateBudgetDialog> createState() => _CreateBudgetDialogState();
}

class _CreateBudgetDialogState extends State<_CreateBudgetDialog> {
  final _formKey = GlobalKey<FormState>();
  final _amountController = TextEditingController();
  String? _categoryAccountId;

  @override
  void dispose() {
    _amountController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Add budget'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            DropdownButtonFormField<String>(
              value: _categoryAccountId,
              decoration: const InputDecoration(labelText: 'Category'),
              items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
              onChanged: (value) => setState(() => _categoryAccountId = value),
              validator: (value) => value == null ? 'Required' : null,
            ),
            TextFormField(
              controller: _amountController,
              decoration: const InputDecoration(labelText: 'Monthly limit', prefixText: r'$'),
              keyboardType: const TextInputType.numberWithOptions(decimal: true),
              validator: (value) => (value == null ||
                      parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                  ? 'Enter a valid amount'
                  : null,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            Navigator.of(context).pop(_NewBudgetInput(
              id: 'budget-${DateTime.now().millisecondsSinceEpoch}',
              categoryAccountId: _categoryAccountId!,
              amountMinorUnits:
                  parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs(),
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}

/// The app's side navigation — see the doc comment where this is
/// attached to `DashboardScreen.drawer` for why a drawer rather than
/// AppBar icons.
class _NiervonDrawer extends StatelessWidget {
  const _NiervonDrawer({required this.service});
  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Drawer(
      child: ListView(
        padding: EdgeInsets.zero,
        children: [
          DrawerHeader(
            child: Align(
              alignment: Alignment.bottomLeft,
              child: Text(service.activeEntity?.name ?? 'Niervon', style: Theme.of(context).textTheme.titleLarge),
            ),
          ),
          ListTile(
            leading: const Icon(Icons.account_balance),
            title: const Text('Accounts'),
            onTap: () => _openReplacingDrawer(context, AccountsScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.receipt_long),
            title: const Text('Customers & Invoices'),
            onTap: () => _openReplacingDrawer(context, CustomersInvoicesScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.local_shipping),
            title: const Text('Vendors & Bills'),
            onTap: () => _openReplacingDrawer(context, VendorsBillsScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.rule),
            title: const Text('Rules'),
            onTap: () => _openReplacingDrawer(context, RulesScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.request_quote_outlined),
            title: const Text('Loans & Assets'),
            onTap: () => _openReplacingDrawer(context, LoansAssetsScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.badge_outlined),
            title: const Text('Employees & Payroll'),
            onTap: () => _openReplacingDrawer(context, EmployeesPayrollScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.savings_outlined),
            title: const Text('Savings & Banking'),
            onTap: () => _openReplacingDrawer(context, SavingsBankingScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.repeat),
            title: const Text('Recurring'),
            onTap: () => _openReplacingDrawer(context, RecurringScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.folder_outlined),
            title: const Text('Documents'),
            onTap: () => _openReplacingDrawer(context, DocumentsScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.groups_outlined),
            title: const Text('Household'),
            onTap: () => _openReplacingDrawer(context, HouseholdScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.bar_chart_outlined),
            title: const Text('Reports'),
            onTap: () => _openReplacingDrawer(context, ReportsScreen(service: service)),
          ),
          ListTile(
            leading: const Icon(Icons.explore_outlined),
            title: const Text('Scenarios'),
            onTap: () => _openReplacingDrawer(context, ScenariosScreen(service: service)),
          ),
          const Divider(),
          ListTile(
            leading: const Icon(Icons.event_available_outlined),
            title: const Text('Close period'),
            onTap: () {
              Navigator.of(context).pop(); // close the drawer first
              showClosePeriodDialog(context, service);
            },
          ),
        ],
      ),
    );
  }

  void _openReplacingDrawer(BuildContext context, Widget screen) {
    Navigator.of(context).pop(); // close the drawer first
    Navigator.of(context).push(MaterialPageRoute(builder: (_) => screen));
  }
}

class _SectionCard extends StatelessWidget {
  const _SectionCard({required this.title, required this.children, this.subtitle, this.trailing});

  final String title;
  final String? subtitle;
  final Widget? trailing;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Text(title, style: Theme.of(context).textTheme.titleMedium),
                if (trailing != null) trailing!,
              ],
            ),
            if (subtitle != null) ...[
              const SizedBox(height: 2),
              Text(subtitle!, style: Theme.of(context).textTheme.bodySmall),
            ],
            const SizedBox(height: 12),
            ...children,
          ],
        ),
      ),
    );
  }
}

class _StatRow extends StatelessWidget {
  const _StatRow({required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          Expanded(child: Text(label)),
          Text(value, style: const TextStyle(fontWeight: FontWeight.w600)),
        ],
      ),
    );
  }
}

class _InboxRow extends StatelessWidget {
  const _InboxRow({required this.item});

  final rust.InboxItemSummary item;

  @override
  Widget build(BuildContext context) {
    final Color color = switch (item.priority) {
      'high' => Colors.red,
      'medium' => Colors.orange,
      _ => Colors.blueGrey,
    };
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        children: [
          Icon(Icons.circle, size: 10, color: color),
          const SizedBox(width: 8),
          Expanded(child: Text(item.summary)),
        ],
      ),
    );
  }
}
