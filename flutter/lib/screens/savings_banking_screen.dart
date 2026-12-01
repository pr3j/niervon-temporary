import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';

/// Two tabs for the same reason every other paired screen in this app
/// uses them (see `CustomersInvoicesScreen`) — related but distinct
/// lists. Deliberately does **not** offer a "contribute to goal" action:
/// `niervon_core::SavingsGoal` has no such method (its `current` field
/// was migrated as-is from Finwise, where it was never actually updated
/// by anything real — see `NIERVON_HANDBOOK.md` §5) and how a
/// contribution should move through the ledger is a real, unmade
/// product decision, not something to invent here just because a
/// screen exists. Bank account balances, by contrast, are honest
/// manual entry (`update_bank_account_balance`) — not a fake "sync,"
/// matching what that method's own doc comment says about the legacy
/// app's fake `syncBankAccount`.
class SavingsBankingScreen extends StatelessWidget {
  const SavingsBankingScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Savings & Banking'),
          bottom: const TabBar(tabs: [Tab(text: 'Savings Goals'), Tab(text: 'Bank Accounts')]),
        ),
        body: ListenableBuilder(
          listenable: service,
          builder: (context, _) {
            final currency = service.activeEntity?.currency ?? 'USD';
            final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
            return TabBarView(
              children: [
                _SavingsGoalsTab(goals: service.savingsGoals, currency: currency, currencyDecimals: currencyDecimals),
                _BankAccountsTab(
                  accounts: service.bankAccounts,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onUpdateBalance: (account) => _updateBalance(context, account),
                ),
              ],
            );
          },
        ),
        floatingActionButton: Builder(
          builder: (context) {
            final tabIndex = DefaultTabController.of(context).index;
            return FloatingActionButton(
              onPressed: () => tabIndex == 0 ? _createSavingsGoal(context) : _createBankAccount(context),
              child: const Icon(Icons.add),
            );
          },
        ),
      ),
    );
  }

  Future<void> _createSavingsGoal(BuildContext context) async {
    final result = await showDialog<_NewGoalInput>(
      context: context,
      builder: (_) => _CreateGoalDialog(currencyDecimals: service.activeEntity?.currencyDecimals ?? 2),
    );
    if (result == null) return;
    await service.createSavingsGoal(
      id: slugify(result.name),
      name: result.name,
      targetMinorUnits: result.targetMinorUnits,
    );
  }

  Future<void> _createBankAccount(BuildContext context) async {
    final result = await showDialog<_NewBankAccountInput>(
      context: context,
      builder: (_) => _CreateBankAccountDialog(currencyDecimals: service.activeEntity?.currencyDecimals ?? 2),
    );
    if (result == null) return;
    await service.createBankAccount(
      id: slugify(result.name),
      name: result.name,
      balanceMinorUnits: result.balanceMinorUnits,
    );
  }

  Future<void> _updateBalance(BuildContext context, rust.BankAccountSummary account) async {
    final newBalance = await showDialog<int>(
      context: context,
      builder: (_) => _UpdateBalanceDialog(
        account: account,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (newBalance == null) return;
    await service.updateBankAccountBalance(id: account.id, newBalanceMinorUnits: newBalance);
  }
}

class _SavingsGoalsTab extends StatelessWidget {
  const _SavingsGoalsTab({required this.goals, required this.currency, required this.currencyDecimals});
  final List<rust.SavingsGoalSummary> goals;
  final String currency;
  final int currencyDecimals;

  @override
  Widget build(BuildContext context) {
    if (goals.isEmpty) {
      return const Center(child: Text('No savings goals yet.'));
    }
    return ListView.builder(
      itemCount: goals.length,
      itemBuilder: (context, index) {
        final goal = goals[index];
        final progress = goal.targetMinorUnits == 0 ? 0.0 : (goal.currentMinorUnits / goal.targetMinorUnits).clamp(0.0, 1.0);
        return ListTile(
          leading: Icon(goal.isReached ? Icons.check_circle : Icons.savings_outlined,
              color: goal.isReached ? Colors.green : null),
          title: Text(goal.name),
          subtitle: Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                LinearProgressIndicator(value: progress),
                const SizedBox(height: 4),
                Text(
                  '${formatMinorUnits(goal.currentMinorUnits, currency, decimalDigits: currencyDecimals)} of '
                  '${formatMinorUnits(goal.targetMinorUnits, currency, decimalDigits: currencyDecimals)}',
                ),
              ],
            ),
          ),
          isThreeLine: true,
        );
      },
    );
  }
}

class _BankAccountsTab extends StatelessWidget {
  const _BankAccountsTab({
    required this.accounts,
    required this.currency,
    required this.currencyDecimals,
    required this.onUpdateBalance,
  });
  final List<rust.BankAccountSummary> accounts;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.BankAccountSummary account) onUpdateBalance;

  @override
  Widget build(BuildContext context) {
    if (accounts.isEmpty) {
      return const Center(child: Text('No bank accounts tracked yet.'));
    }
    return ListView.builder(
      itemCount: accounts.length,
      itemBuilder: (context, index) {
        final account = accounts[index];
        return ListTile(
          leading: const Icon(Icons.account_balance_wallet_outlined),
          title: Text(account.name),
          subtitle: Text(formatMinorUnits(account.balanceMinorUnits, currency, decimalDigits: currencyDecimals)),
          trailing: TextButton(onPressed: () => onUpdateBalance(account), child: const Text('Update balance')),
        );
      },
    );
  }
}

class _NewGoalInput {
  _NewGoalInput({required this.name, required this.targetMinorUnits});
  final String name;
  final int targetMinorUnits;
}

class _CreateGoalDialog extends StatefulWidget {
  const _CreateGoalDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_CreateGoalDialog> createState() => _CreateGoalDialogState();
}

class _CreateGoalDialogState extends State<_CreateGoalDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _targetController = TextEditingController();

  @override
  void dispose() {
    _nameController.dispose();
    _targetController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New savings goal'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextFormField(
              controller: _nameController,
              decoration: const InputDecoration(labelText: 'Goal name'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              autofocus: true,
            ),
            TextFormField(
              controller: _targetController,
              decoration: const InputDecoration(labelText: 'Target', prefixText: r'$'),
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
            Navigator.of(context).pop(_NewGoalInput(
              name: _nameController.text.trim(),
              targetMinorUnits:
                  parseDollarsToMinorUnits(_targetController.text, decimalDigits: widget.currencyDecimals)!.abs(),
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}

class _NewBankAccountInput {
  _NewBankAccountInput({required this.name, required this.balanceMinorUnits});
  final String name;
  final int balanceMinorUnits;
}

class _CreateBankAccountDialog extends StatefulWidget {
  const _CreateBankAccountDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_CreateBankAccountDialog> createState() => _CreateBankAccountDialogState();
}

class _CreateBankAccountDialogState extends State<_CreateBankAccountDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _balanceController = TextEditingController();

  @override
  void dispose() {
    _nameController.dispose();
    _balanceController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New bank account'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextFormField(
              controller: _nameController,
              decoration: const InputDecoration(labelText: 'Account name'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              autofocus: true,
            ),
            TextFormField(
              controller: _balanceController,
              decoration: const InputDecoration(labelText: 'Current balance', prefixText: r'$'),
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
            Navigator.of(context).pop(_NewBankAccountInput(
              name: _nameController.text.trim(),
              balanceMinorUnits:
                  parseDollarsToMinorUnits(_balanceController.text, decimalDigits: widget.currencyDecimals)!.abs(),
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}

class _UpdateBalanceDialog extends StatefulWidget {
  const _UpdateBalanceDialog({required this.account, required this.currencyDecimals});
  final rust.BankAccountSummary account;
  final int currencyDecimals;

  @override
  State<_UpdateBalanceDialog> createState() => _UpdateBalanceDialogState();
}

class _UpdateBalanceDialogState extends State<_UpdateBalanceDialog> {
  final _formKey = GlobalKey<FormState>();
  late final TextEditingController _balanceController;

  @override
  void initState() {
    super.initState();
    _balanceController =
        TextEditingController(text: minorUnitsToEditableString(widget.account.balanceMinorUnits, widget.currencyDecimals));
  }

  @override
  void dispose() {
    _balanceController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text('Update ${widget.account.name} balance'),
      content: Form(
        key: _formKey,
        child: TextFormField(
          controller: _balanceController,
          decoration: const InputDecoration(labelText: 'New balance', prefixText: r'$'),
          keyboardType: const TextInputType.numberWithOptions(decimal: true),
          validator: (value) => (value == null ||
                  parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
              ? 'Enter a valid amount'
              : null,
          autofocus: true,
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            Navigator.of(context)
                .pop(parseDollarsToMinorUnits(_balanceController.text, decimalDigits: widget.currencyDecimals));
          },
          child: const Text('Update'),
        ),
      ],
    );
  }
}
