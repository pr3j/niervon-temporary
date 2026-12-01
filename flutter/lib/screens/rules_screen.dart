import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../widgets/money_text.dart';

const _priorities = ['low', 'medium', 'high'];

/// The Automation / Rule Engine surface from master-prompt §13, scoped
/// to what `niervon-api` currently exposes: account-balance threshold
/// rules only (`create_account_balance_rule`) — budget-percent rules
/// exist in `niervon_core::RuleCondition` but have no creation function
/// wired through this layer yet, so this screen doesn't offer them
/// rather than pretend to. Every rule shown here is read via
/// `list_rules`, which evaluates only and never mutates anything on its
/// own (see that method's — and `niervon_core::evaluate_rules`'s — own
/// doc comments); this screen is purely "define the rule," not "the
/// rule ran and did something."
class RulesScreen extends StatelessWidget {
  const RulesScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Rules')),
      body: ListenableBuilder(
        listenable: service,
        builder: (context, _) {
          if (service.rules.isEmpty) {
            return const Center(child: Text('No rules yet — add one to get notified automatically.'));
          }
          return ListView.builder(
            itemCount: service.rules.length,
            itemBuilder: (context, index) {
              final rule = service.rules[index];
              return ListTile(
                leading: Icon(Icons.circle, size: 12, color: _priorityColor(rule.priority)),
                title: Text(rule.name),
                subtitle: Text('${rule.conditionSummary}\n${rule.message}'),
                isThreeLine: true,
                trailing: rule.enabled ? null : const Text('Disabled', style: TextStyle(color: Colors.grey)),
              );
            },
          );
        },
      ),
      floatingActionButton: FloatingActionButton(
        onPressed: () => _createRule(context),
        tooltip: 'Add rule',
        child: const Icon(Icons.add),
      ),
    );
  }

  Color _priorityColor(String priority) => switch (priority) {
        'high' => Colors.red,
        'medium' => Colors.orange,
        _ => Colors.blueGrey,
      };

  Future<void> _createRule(BuildContext context) async {
    if (service.accounts.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Add an account first.')),
      );
      return;
    }
    final result = await showDialog<_NewRuleInput>(
      context: context,
      builder: (_) => _CreateRuleDialog(
        accounts: service.accounts,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.createAccountBalanceRule(
      id: 'rule-${DateTime.now().millisecondsSinceEpoch}',
      name: result.name,
      accountId: result.accountId,
      thresholdMinorUnits: result.thresholdMinorUnits,
      below: result.below,
      message: result.message,
      priority: result.priority,
    );
  }
}

class _NewRuleInput {
  _NewRuleInput({
    required this.name,
    required this.accountId,
    required this.thresholdMinorUnits,
    required this.below,
    required this.message,
    required this.priority,
  });
  final String name;
  final String accountId;
  final int thresholdMinorUnits;
  final bool below;
  final String message;
  final String priority;
}

class _CreateRuleDialog extends StatefulWidget {
  const _CreateRuleDialog({required this.accounts, required this.currencyDecimals});
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_CreateRuleDialog> createState() => _CreateRuleDialogState();
}

class _CreateRuleDialogState extends State<_CreateRuleDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _thresholdController = TextEditingController();
  final _messageController = TextEditingController();
  String? _accountId;
  bool _below = true;
  String _priority = 'medium';

  @override
  void dispose() {
    _nameController.dispose();
    _thresholdController.dispose();
    _messageController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New rule'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _nameController,
                decoration: const InputDecoration(labelText: 'Rule name'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _accountId,
                decoration: const InputDecoration(labelText: 'Account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _accountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              SegmentedButton<bool>(
                segments: const [
                  ButtonSegment(value: true, label: Text('Falls below')),
                  ButtonSegment(value: false, label: Text('Rises above')),
                ],
                selected: {_below},
                onSelectionChanged: (selection) => setState(() => _below = selection.first),
              ),
              const SizedBox(height: 8),
              TextFormField(
                controller: _thresholdController,
                decoration: const InputDecoration(labelText: 'Threshold', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _messageController,
                decoration: const InputDecoration(labelText: 'Message shown in the inbox'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _priority,
                decoration: const InputDecoration(labelText: 'Priority'),
                items: _priorities.map((p) => DropdownMenuItem(value: p, child: Text(p))).toList(),
                onChanged: (value) => setState(() => _priority = value ?? _priority),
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
            Navigator.of(context).pop(_NewRuleInput(
              name: _nameController.text.trim(),
              accountId: _accountId!,
              thresholdMinorUnits:
                  parseDollarsToMinorUnits(_thresholdController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              below: _below,
              message: _messageController.text.trim(),
              priority: _priority,
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}
