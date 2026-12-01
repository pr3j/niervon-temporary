import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../widgets/money_text.dart';

/// The one `niervon-api` area that had zero Flutter UI even after this
/// project's own earlier claim that "every area has a screen" — found
/// and fixed while building the custom-split feature, not caught
/// earlier. Two tabs: the expenses themselves, and the settlement
/// calculation over all of them (`getSettlement`, a pure read — see
/// that method's own doc comment for why it isn't cached in service
/// state the way `sharedExpenses` itself is).
class HouseholdScreen extends StatefulWidget {
  const HouseholdScreen({super.key, required this.service});

  final NiervonService service;

  @override
  State<HouseholdScreen> createState() => _HouseholdScreenState();
}

class _HouseholdScreenState extends State<HouseholdScreen> {
  rust.SettlementSummary? _settlement;
  bool _loadingSettlement = false;

  @override
  void initState() {
    super.initState();
    _loadSettlement();
  }

  Future<void> _loadSettlement() async {
    setState(() => _loadingSettlement = true);
    final settlement = await widget.service.getSettlement();
    if (!mounted) return;
    setState(() {
      _settlement = settlement;
      _loadingSettlement = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Household'),
          bottom: const TabBar(tabs: [Tab(text: 'Expenses'), Tab(text: 'Settle Up')]),
        ),
        body: ListenableBuilder(
          listenable: widget.service,
          builder: (context, _) {
            final currency = widget.service.activeEntity?.currency ?? 'USD';
            final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;
            return TabBarView(
              children: [
                _ExpensesTab(
                  expenses: widget.service.sharedExpenses,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                ),
                _SettleUpTab(
                  settlement: _settlement,
                  loading: _loadingSettlement,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onRefresh: _loadSettlement,
                ),
              ],
            );
          },
        ),
        floatingActionButton: Builder(
          builder: (context) {
            final tabIndex = DefaultTabController.of(context).index;
            if (tabIndex != 0) return const SizedBox.shrink();
            return FloatingActionButton(
              onPressed: () => _addExpense(context),
              tooltip: 'Add shared expense',
              child: const Icon(Icons.add),
            );
          },
        ),
      ),
    );
  }

  Future<void> _addExpense(BuildContext context) async {
    final splitType = await showModalBottomSheet<String>(
      context: context,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              leading: const Icon(Icons.balance),
              title: const Text('Equal split'),
              subtitle: const Text('Divide evenly among everyone'),
              onTap: () => Navigator.of(context).pop('equal'),
            ),
            ListTile(
              leading: const Icon(Icons.tune),
              title: const Text('Custom split'),
              subtitle: const Text('Set each person\'s share yourself'),
              onTap: () => Navigator.of(context).pop('custom'),
            ),
          ],
        ),
      ),
    );
    if (splitType == null || !context.mounted) return;

    if (splitType == 'equal') {
      final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;
      final result = await showDialog<_EqualSplitInput>(
        context: context,
        builder: (_) => _EqualSplitDialog(currencyDecimals: currencyDecimals),
      );
      if (result == null) return;
      await widget.service.createSharedExpenseEqualSplit(
        id: 'exp-${DateTime.now().millisecondsSinceEpoch}',
        description: result.description,
        amountMinorUnits: result.amountMinorUnits,
        paidBy: result.paidBy,
        participants: result.participants,
      );
    } else {
      final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;
      final result = await showDialog<_CustomSplitInput>(
        context: context,
        builder: (_) => _CustomSplitDialog(currencyDecimals: currencyDecimals),
      );
      if (result == null) return;
      await widget.service.createSharedExpenseCustomSplit(
        id: 'exp-${DateTime.now().millisecondsSinceEpoch}',
        description: result.description,
        amountMinorUnits: result.amountMinorUnits,
        paidBy: result.paidBy,
        memberIds: result.memberIds,
        shareMinorUnits: result.shareMinorUnits,
      );
    }
    if (!context.mounted) return;
    await _loadSettlement(); // sharedExpenses updates via the service's own refresh(); the settlement calc needs its own reload
  }
}

class _ExpensesTab extends StatelessWidget {
  const _ExpensesTab({required this.expenses, required this.currency, required this.currencyDecimals});
  final List<rust.SharedExpenseSummary> expenses;
  final String currency;
  final int currencyDecimals;

  @override
  Widget build(BuildContext context) {
    if (expenses.isEmpty) {
      return const Center(child: Text('No shared expenses yet.'));
    }
    return ListView.builder(
      itemCount: expenses.length,
      itemBuilder: (context, index) {
        final expense = expenses[index];
        final shareText = expense.shares
            .map((s) => '${s.member}: ${formatMinorUnits(s.amountMinorUnits, currency, decimalDigits: currencyDecimals)}')
            .join(' · ');
        return ListTile(
          leading: const Icon(Icons.receipt_long_outlined),
          title: Text(expense.description),
          subtitle: Text(
            'Paid by ${expense.paidBy} · ${formatMinorUnits(expense.amountMinorUnits, currency, decimalDigits: currencyDecimals)}\n$shareText',
          ),
          isThreeLine: true,
        );
      },
    );
  }
}

class _SettleUpTab extends StatelessWidget {
  const _SettleUpTab({
    required this.settlement,
    required this.loading,
    required this.currency,
    required this.currencyDecimals,
    required this.onRefresh,
  });
  final rust.SettlementSummary? settlement;
  final bool loading;
  final String currency;
  final int currencyDecimals;
  final Future<void> Function() onRefresh;

  @override
  Widget build(BuildContext context) {
    if (loading) {
      return const Center(child: CircularProgressIndicator());
    }
    final result = settlement;
    if (result == null || (result.netBalances.isEmpty && result.transfers.isEmpty)) {
      return RefreshIndicator(
        onRefresh: onRefresh,
        child: ListView(
          children: const [
            SizedBox(height: 120),
            Center(child: Text('Nothing to settle yet.')),
          ],
        ),
      );
    }
    return RefreshIndicator(
      onRefresh: onRefresh,
      child: ListView(
        children: [
          const Padding(
            padding: EdgeInsets.fromLTRB(16, 16, 16, 4),
            child: Text('Net balances', style: TextStyle(fontWeight: FontWeight.bold)),
          ),
          ...result.netBalances.map((balance) => ListTile(
                leading: Icon(
                  balance.amountMinorUnits >= 0 ? Icons.arrow_downward : Icons.arrow_upward,
                  color: balance.amountMinorUnits >= 0 ? Colors.green : Colors.red,
                ),
                title: Text(balance.member),
                trailing: Text(
                  formatMinorUnits(balance.amountMinorUnits.abs(), currency, decimalDigits: currencyDecimals),
                  style: TextStyle(color: balance.amountMinorUnits >= 0 ? Colors.green : Colors.red),
                ),
                subtitle: Text(balance.amountMinorUnits >= 0 ? 'is owed' : 'owes'),
              )),
          const Divider(),
          const Padding(
            padding: EdgeInsets.fromLTRB(16, 8, 16, 4),
            child: Text('Suggested transfers', style: TextStyle(fontWeight: FontWeight.bold)),
          ),
          if (result.transfers.isEmpty)
            const Padding(padding: EdgeInsets.all(16), child: Text('Everyone is settled up.'))
          else
            ...result.transfers.map((transfer) => ListTile(
                  leading: const Icon(Icons.arrow_forward),
                  title: Text('${transfer.from} → ${transfer.to}'),
                  trailing: Text(formatMinorUnits(transfer.amountMinorUnits, currency, decimalDigits: currencyDecimals)),
                )),
        ],
      ),
    );
  }
}

class _EqualSplitInput {
  _EqualSplitInput({
    required this.description,
    required this.amountMinorUnits,
    required this.paidBy,
    required this.participants,
  });
  final String description;
  final int amountMinorUnits;
  final String paidBy;
  final List<String> participants;
}

class _EqualSplitDialog extends StatefulWidget {
  const _EqualSplitDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_EqualSplitDialog> createState() => _EqualSplitDialogState();
}

class _EqualSplitDialogState extends State<_EqualSplitDialog> {
  final _formKey = GlobalKey<FormState>();
  final _descriptionController = TextEditingController();
  final _amountController = TextEditingController();
  final _paidByController = TextEditingController();
  final _participantsController = TextEditingController();

  @override
  void dispose() {
    _descriptionController.dispose();
    _amountController.dispose();
    _paidByController.dispose();
    _participantsController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Equal split'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _descriptionController,
                decoration: const InputDecoration(labelText: 'Description'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
                autofocus: true,
              ),
              TextFormField(
                controller: _amountController,
                decoration: const InputDecoration(labelText: 'Amount', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _paidByController,
                decoration: const InputDecoration(labelText: 'Paid by'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              TextFormField(
                controller: _participantsController,
                decoration: const InputDecoration(labelText: 'Split among (comma-separated names)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            final participants = _participantsController.text.split(',').map((s) => s.trim()).where((s) => s.isNotEmpty).toList();
            Navigator.of(context).pop(_EqualSplitInput(
              description: _descriptionController.text.trim(),
              amountMinorUnits:
                  parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              paidBy: _paidByController.text.trim(),
              participants: participants,
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}

class _CustomSplitInput {
  _CustomSplitInput({
    required this.description,
    required this.amountMinorUnits,
    required this.paidBy,
    required this.memberIds,
    required this.shareMinorUnits,
  });
  final String description;
  final int amountMinorUnits;
  final String paidBy;
  final List<String> memberIds;
  final List<int> shareMinorUnits;
}

class _ShareRow {
  _ShareRow() : nameController = TextEditingController(), amountController = TextEditingController();
  final TextEditingController nameController;
  final TextEditingController amountController;

  void dispose() {
    nameController.dispose();
    amountController.dispose();
  }
}

/// The one form in this app where server-side validation alone
/// (`niervon_core::SharedExpense::new` rejects shares that don't sum to
/// the total) would be a poor experience — getting several rows of
/// amounts to add up exactly is genuinely fiddly, so this dialog checks
/// the same rule client-side and shows a running total, rather than
/// only finding out after submitting.
class _CustomSplitDialog extends StatefulWidget {
  const _CustomSplitDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_CustomSplitDialog> createState() => _CustomSplitDialogState();
}

class _CustomSplitDialogState extends State<_CustomSplitDialog> {
  final _formKey = GlobalKey<FormState>();
  final _descriptionController = TextEditingController();
  final _amountController = TextEditingController();
  final _paidByController = TextEditingController();
  final List<_ShareRow> _rows = [_ShareRow(), _ShareRow()];

  @override
  void dispose() {
    _descriptionController.dispose();
    _amountController.dispose();
    _paidByController.dispose();
    for (final row in _rows) {
      row.dispose();
    }
    super.dispose();
  }

  int? get _totalAmount => parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals);

  int get _sharesTotal {
    var total = 0;
    for (final row in _rows) {
      total += parseDollarsToMinorUnits(row.amountController.text, decimalDigits: widget.currencyDecimals) ?? 0;
    }
    return total;
  }

  @override
  Widget build(BuildContext context) {
    final total = _totalAmount;
    final sharesTotal = _sharesTotal;
    final matches = total != null && total == sharesTotal;

    return AlertDialog(
      title: const Text('Custom split'),
      content: SingleChildScrollView(
        child: Form(
          key: _formKey,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _descriptionController,
                decoration: const InputDecoration(labelText: 'Description'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
                autofocus: true,
              ),
              TextFormField(
                controller: _amountController,
                decoration: const InputDecoration(labelText: 'Total amount', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                onChanged: (_) => setState(() {}),
                validator: (value) =>
                    (value == null || parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                        ? 'Enter a valid amount'
                        : null,
              ),
              TextFormField(
                controller: _paidByController,
                decoration: const InputDecoration(labelText: 'Paid by'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              const SizedBox(height: 12),
              const Align(alignment: Alignment.centerLeft, child: Text('Shares', style: TextStyle(fontWeight: FontWeight.bold))),
              for (final row in _rows)
                Padding(
                  padding: const EdgeInsets.only(top: 8),
                  child: Row(
                    children: [
                      Expanded(
                        child: TextFormField(
                          controller: row.nameController,
                          decoration: const InputDecoration(labelText: 'Name'),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: TextFormField(
                          controller: row.amountController,
                          decoration: const InputDecoration(labelText: 'Share', prefixText: r'$'),
                          keyboardType: const TextInputType.numberWithOptions(decimal: true),
                          onChanged: (_) => setState(() {}),
                        ),
                      ),
                      IconButton(
                        icon: const Icon(Icons.remove_circle_outline),
                        onPressed: _rows.length <= 1
                            ? null
                            : () => setState(() {
                                  row.dispose();
                                  _rows.remove(row);
                                }),
                      ),
                    ],
                  ),
                ),
              Align(
                alignment: Alignment.centerLeft,
                child: TextButton.icon(
                  icon: const Icon(Icons.add),
                  label: const Text('Add person'),
                  onPressed: () => setState(() => _rows.add(_ShareRow())),
                ),
              ),
              const SizedBox(height: 4),
              Text(
                'Shares total: ${minorUnitsToEditableString(sharesTotal, widget.currencyDecimals)}'
                '${total != null ? ' of ${minorUnitsToEditableString(total, widget.currencyDecimals)}' : ''}',
                style: TextStyle(color: matches ? Colors.green : Colors.orange, fontWeight: FontWeight.bold),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: !matches
              ? null
              : () {
                  if (!_formKey.currentState!.validate()) return;
                  final memberIds = <String>[];
                  final shares = <int>[];
                  for (final row in _rows) {
                    final name = row.nameController.text.trim();
                    final amount = parseDollarsToMinorUnits(row.amountController.text, decimalDigits: widget.currencyDecimals);
                    if (name.isEmpty || amount == null) continue;
                    memberIds.add(name);
                    shares.add(amount);
                  }
                  Navigator.of(context).pop(_CustomSplitInput(
                    description: _descriptionController.text.trim(),
                    amountMinorUnits: total,
                    paidBy: _paidByController.text.trim(),
                    memberIds: memberIds,
                    shareMinorUnits: shares,
                  ));
                },
          child: const Text('Add'),
        ),
      ],
    );
  }
}
