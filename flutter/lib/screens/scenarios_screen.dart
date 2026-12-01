import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';

/// Per master-prompt §11: "duplicate a financial state and modify
/// assumptions without altering actual data." Every number this screen
/// shows for a scenario is computed by replaying its hypothetical
/// transactions against the *current* real ledger (see
/// `NiervonService.getScenarioPosition`'s own doc comment) — never by
/// mutating anything real, and never by reading a frozen snapshot from
/// whenever the scenario was first created.
class ScenariosScreen extends StatelessWidget {
  const ScenariosScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Scenarios')),
      body: ListenableBuilder(
        listenable: service,
        builder: (context, _) {
          if (service.scenarios.isEmpty) {
            return const Center(child: Text('No what-if scenarios yet — try "What if I buy a laptop?"'));
          }
          return ListView.builder(
            itemCount: service.scenarios.length,
            itemBuilder: (context, index) {
              final scenario = service.scenarios[index];
              return ListTile(
                leading: const Icon(Icons.explore_outlined),
                title: Text(scenario.name),
                subtitle: Text(
                  scenario.transactionCount == 0
                      ? 'No hypothetical transactions yet'
                      : '${scenario.transactionCount} hypothetical transaction(s)',
                ),
                trailing: const Icon(Icons.chevron_right),
                onTap: () => Navigator.of(context).push(
                  MaterialPageRoute(builder: (_) => ScenarioDetailScreen(service: service, scenario: scenario)),
                ),
              );
            },
          );
        },
      ),
      floatingActionButton: FloatingActionButton(
        onPressed: () => _createScenario(context),
        tooltip: 'New scenario',
        child: const Icon(Icons.add),
      ),
    );
  }

  Future<void> _createScenario(BuildContext context) async {
    final name = await showDialog<String>(context: context, builder: (_) => const _CreateScenarioDialog());
    if (name == null) return;
    await service.createScenario(id: slugify(name), name: name);
  }
}

class _CreateScenarioDialog extends StatefulWidget {
  const _CreateScenarioDialog();

  @override
  State<_CreateScenarioDialog> createState() => _CreateScenarioDialogState();
}

class _CreateScenarioDialogState extends State<_CreateScenarioDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();

  @override
  void dispose() {
    _nameController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New scenario'),
      content: Form(
        key: _formKey,
        child: TextFormField(
          controller: _nameController,
          decoration: const InputDecoration(labelText: 'e.g. "What if I buy a laptop?"'),
          validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
          autofocus: true,
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            Navigator.of(context).pop(_nameController.text.trim());
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class ScenarioDetailScreen extends StatefulWidget {
  const ScenarioDetailScreen({super.key, required this.service, required this.scenario});

  final NiervonService service;
  final rust.ScenarioSummary scenario;

  @override
  State<ScenarioDetailScreen> createState() => _ScenarioDetailScreenState();
}

class _ScenarioDetailScreenState extends State<ScenarioDetailScreen> {
  rust.FinancialPositionSummary? _position;
  rust.FinancialPositionSummary? _realPosition;
  bool _loading = true;
  String? _diffAccountId;
  int? _diffResult;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() => _loading = true);
    final position = await widget.service.getScenarioPosition(widget.scenario.id);
    final realPosition = await widget.service.getFinancialPosition();
    if (!mounted) return;
    setState(() {
      _position = position;
      _realPosition = realPosition;
      _loading = false;
    });
  }

  Future<void> _addTransaction(BuildContext context) async {
    final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;
    final result = await showDialog<_HypotheticalTransactionInput>(
      context: context,
      builder: (_) => _AddHypotheticalTransactionDialog(accounts: widget.service.accounts, currencyDecimals: currencyDecimals),
    );
    if (result == null) return;
    await widget.service.applyTransactionToScenario(
      scenarioId: widget.scenario.id,
      transactionId: 'htx-${DateTime.now().millisecondsSinceEpoch}',
      date: result.date,
      description: result.description,
      amountMinorUnits: result.amountMinorUnits,
      accountId: result.accountId,
      categoryAccountId: result.categoryAccountId,
    );
    if (!mounted) return;
    await _load();
  }

  Future<void> _checkDiff() async {
    if (_diffAccountId == null) return;
    final diff = await widget.service.getScenarioAccountDiff(scenarioId: widget.scenario.id, accountId: _diffAccountId!);
    if (!mounted) return;
    setState(() => _diffResult = diff);
  }

  @override
  Widget build(BuildContext context) {
    final currency = widget.service.activeEntity?.currency ?? 'USD';
    final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;

    return Scaffold(
      appBar: AppBar(title: Text(widget.scenario.name)),
      body: _loading
          ? const Center(child: CircularProgressIndicator())
          : ListView(
              padding: const EdgeInsets.all(16),
              children: [
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('If this scenario happened', style: Theme.of(context).textTheme.titleMedium),
                        const SizedBox(height: 8),
                        if (_position != null) ...[
                          _ScenarioRow(
                            label: 'Total assets',
                            value: formatMinorUnits(_position!.totalAssetsMinorUnits, currency, decimalDigits: currencyDecimals),
                          ),
                          _ScenarioRow(
                            label: 'Total liabilities',
                            value: formatMinorUnits(_position!.totalLiabilitiesMinorUnits, currency,
                                decimalDigits: currencyDecimals),
                          ),
                        ],
                        if (_realPosition != null) ...[
                          const Divider(),
                          Text('Reality (unchanged)', style: Theme.of(context).textTheme.bodySmall),
                          _ScenarioRow(
                            label: 'Total assets',
                            value: formatMinorUnits(_realPosition!.totalAssetsMinorUnits, currency,
                                decimalDigits: currencyDecimals),
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: 16),
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('Check the difference for one account', style: Theme.of(context).textTheme.titleMedium),
                        const SizedBox(height: 8),
                        DropdownButtonFormField<String>(
                          value: _diffAccountId,
                          decoration: const InputDecoration(labelText: 'Account'),
                          items: widget.service.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                          onChanged: (value) => setState(() {
                            _diffAccountId = value;
                            _diffResult = null;
                          }),
                        ),
                        const SizedBox(height: 8),
                        Align(
                          alignment: Alignment.centerRight,
                          child: FilledButton(onPressed: _diffAccountId == null ? null : _checkDiff, child: const Text('Check')),
                        ),
                        if (_diffResult != null)
                          Padding(
                            padding: const EdgeInsets.only(top: 8),
                            child: Text(
                              'Difference: ${formatMinorUnits(_diffResult!, currency, decimalDigits: currencyDecimals)}',
                              style: const TextStyle(fontWeight: FontWeight.bold),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => _addTransaction(context),
        icon: const Icon(Icons.add),
        label: const Text('Hypothetical transaction'),
      ),
    );
  }
}

class _ScenarioRow extends StatelessWidget {
  const _ScenarioRow({required this.label, required this.value});
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [Text(label), Text(value)],
      ),
    );
  }
}

class _HypotheticalTransactionInput {
  _HypotheticalTransactionInput({
    required this.date,
    required this.description,
    required this.amountMinorUnits,
    required this.accountId,
    required this.categoryAccountId,
  });
  final String date;
  final String description;
  final int amountMinorUnits;
  final String accountId;
  final String categoryAccountId;
}

class _AddHypotheticalTransactionDialog extends StatefulWidget {
  const _AddHypotheticalTransactionDialog({required this.accounts, required this.currencyDecimals});
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_AddHypotheticalTransactionDialog> createState() => _AddHypotheticalTransactionDialogState();
}

class _AddHypotheticalTransactionDialogState extends State<_AddHypotheticalTransactionDialog> {
  final _formKey = GlobalKey<FormState>();
  final _descriptionController = TextEditingController();
  final _amountController = TextEditingController();
  late final TextEditingController _dateController;
  String? _accountId;
  String? _categoryAccountId;
  bool _isExpense = true;

  @override
  void initState() {
    super.initState();
    _dateController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _descriptionController.dispose();
    _amountController.dispose();
    _dateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Hypothetical transaction'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              SegmentedButton<bool>(
                segments: const [
                  ButtonSegment(value: true, label: Text('Expense')),
                  ButtonSegment(value: false, label: Text('Income')),
                ],
                selected: {_isExpense},
                onSelectionChanged: (selection) => setState(() => _isExpense = selection.first),
              ),
              const SizedBox(height: 8),
              TextFormField(
                controller: _descriptionController,
                decoration: const InputDecoration(labelText: 'Description'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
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
                controller: _dateController,
                decoration: const InputDecoration(labelText: 'Date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _accountId,
                decoration: const InputDecoration(labelText: 'Account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _accountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _categoryAccountId,
                decoration: const InputDecoration(labelText: 'Category'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _categoryAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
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
            var minorUnits =
                parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs();
            if (_isExpense) minorUnits = -minorUnits;
            Navigator.of(context).pop(_HypotheticalTransactionInput(
              date: _dateController.text.trim(),
              description: _descriptionController.text.trim(),
              amountMinorUnits: minorUnits,
              accountId: _accountId!,
              categoryAccountId: _categoryAccountId!,
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}
