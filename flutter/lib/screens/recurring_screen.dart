import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';

const _frequencies = ['weekly', 'monthly', 'yearly'];

/// Two tabs — recurring transactions (rent, subscriptions, anything
/// that hits a plain account) and recurring invoices (subscription
/// billing to a customer). "Generate" on either is deliberately a
/// repeatable, idempotent action rather than something that runs once
/// silently: see `NiervonService.generateTransactionsFromRecurringRule`/
/// `generateInvoicesFromTemplate`'s own doc comments for why calling it
/// twice with the same date is safe and expected to post nothing new
/// the second time — this screen shows the actual count posted each
/// call so that idempotency is visible, not just true underneath.
class RecurringScreen extends StatelessWidget {
  const RecurringScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Recurring'),
          bottom: const TabBar(tabs: [Tab(text: 'Transactions'), Tab(text: 'Invoices')]),
        ),
        body: ListenableBuilder(
          listenable: service,
          builder: (context, _) {
            final currency = service.activeEntity?.currency ?? 'USD';
            final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
            return TabBarView(
              children: [
                _RecurringRulesTab(
                  rules: service.recurringRules,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onGenerate: (rule) => _generateFromRule(context, rule),
                ),
                _InvoiceTemplatesTab(
                  templates: service.invoiceTemplates,
                  customers: service.customers,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onGenerate: (template) => _generateFromTemplate(context, template),
                ),
              ],
            );
          },
        ),
        floatingActionButton: Builder(
          builder: (context) {
            final tabIndex = DefaultTabController.of(context).index;
            return FloatingActionButton(
              onPressed: () => tabIndex == 0 ? _createRule(context) : _createTemplate(context),
              child: const Icon(Icons.add),
            );
          },
        ),
      ),
    );
  }

  Future<void> _createRule(BuildContext context) async {
    final result = await showDialog<_NewRuleInput>(
      context: context,
      builder: (_) => _CreateRecurringRuleDialog(
        accounts: service.accounts,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.createRecurringRule(
      id: 'rule-${DateTime.now().millisecondsSinceEpoch}',
      description: result.description,
      amountMinorUnits: result.amountMinorUnits,
      accountId: result.accountId,
      categoryAccountId: result.categoryAccountId,
      frequency: result.frequency,
      startDate: result.startDate,
      endDate: result.endDate,
    );
  }

  Future<void> _createTemplate(BuildContext context) async {
    if (service.customers.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Add a customer first.')),
      );
      return;
    }
    final result = await showDialog<_NewTemplateInput>(
      context: context,
      builder: (_) => _CreateInvoiceTemplateDialog(
        customers: service.customers,
        accounts: service.accounts,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.createInvoiceTemplate(
      id: 'tmpl-${DateTime.now().millisecondsSinceEpoch}',
      customerId: result.customerId,
      amountMinorUnits: result.amountMinorUnits,
      receivableAccountId: result.receivableAccountId,
      frequency: result.frequency,
      startDate: result.startDate,
      endDate: result.endDate,
    );
  }

  Future<void> _generateFromRule(BuildContext context, rust.RecurringRuleSummary rule) async {
    final through = await showDialog<String>(context: context, builder: (_) => const _ThroughDateDialog());
    if (through == null) return;
    final count = await service.generateTransactionsFromRecurringRule(ruleId: rule.id, through: through);
    if (!context.mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(count == 0 ? 'Nothing new to post — already up to date.' : 'Posted $count transaction(s).')),
    );
  }

  Future<void> _generateFromTemplate(BuildContext context, rust.InvoiceTemplateSummary template) async {
    if (service.accounts.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Add a revenue account first.')),
      );
      return;
    }
    final result = await showDialog<_GenerateTemplateInput>(
      context: context,
      builder: (_) => _GenerateFromTemplateDialog(accounts: service.accounts),
    );
    if (result == null) return;
    final count = await service.generateInvoicesFromTemplate(
      templateId: template.id,
      revenueAccountId: result.revenueAccountId,
      through: result.through,
    );
    if (!context.mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(count == 0 ? 'Nothing new to post — already up to date.' : 'Generated $count invoice(s).')),
    );
  }
}

class _RecurringRulesTab extends StatelessWidget {
  const _RecurringRulesTab({
    required this.rules,
    required this.currency,
    required this.currencyDecimals,
    required this.onGenerate,
  });
  final List<rust.RecurringRuleSummary> rules;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.RecurringRuleSummary rule) onGenerate;

  @override
  Widget build(BuildContext context) {
    if (rules.isEmpty) {
      return const Center(child: Text('No recurring transactions set up yet.'));
    }
    return ListView.builder(
      itemCount: rules.length,
      itemBuilder: (context, index) {
        final rule = rules[index];
        return ListTile(
          leading: const Icon(Icons.repeat),
          title: Text(rule.description),
          subtitle: Text(
            '${formatMinorUnits(rule.amountMinorUnits, currency, decimalDigits: currencyDecimals)} · ${rule.frequency}',
          ),
          trailing: TextButton(onPressed: () => onGenerate(rule), child: const Text('Generate')),
        );
      },
    );
  }
}

class _InvoiceTemplatesTab extends StatelessWidget {
  const _InvoiceTemplatesTab({
    required this.templates,
    required this.customers,
    required this.currency,
    required this.currencyDecimals,
    required this.onGenerate,
  });
  final List<rust.InvoiceTemplateSummary> templates;
  final List<rust.CustomerSummary> customers;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.InvoiceTemplateSummary template) onGenerate;

  @override
  Widget build(BuildContext context) {
    if (templates.isEmpty) {
      return const Center(child: Text('No recurring invoices set up yet.'));
    }
    return ListView.builder(
      itemCount: templates.length,
      itemBuilder: (context, index) {
        final template = templates[index];
        final customerName = customers
            .firstWhere(
              (c) => c.id == template.customerId,
              orElse: () =>
                  rust.CustomerSummary(id: template.customerId, name: template.customerId, email: null, phone: null),
            )
            .name;
        return ListTile(
          leading: const Icon(Icons.repeat),
          title: Text(customerName),
          subtitle: Text(
            '${formatMinorUnits(template.amountMinorUnits, currency, decimalDigits: currencyDecimals)} · ${template.frequency}',
          ),
          trailing: TextButton(onPressed: () => onGenerate(template), child: const Text('Generate')),
        );
      },
    );
  }
}

class _NewRuleInput {
  _NewRuleInput({
    required this.description,
    required this.amountMinorUnits,
    required this.accountId,
    required this.categoryAccountId,
    required this.frequency,
    required this.startDate,
    this.endDate,
  });
  final String description;
  final int amountMinorUnits;
  final String accountId;
  final String categoryAccountId;
  final String frequency;
  final String startDate;
  final String? endDate;
}

class _CreateRecurringRuleDialog extends StatefulWidget {
  const _CreateRecurringRuleDialog({required this.accounts, required this.currencyDecimals});
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_CreateRecurringRuleDialog> createState() => _CreateRecurringRuleDialogState();
}

class _CreateRecurringRuleDialogState extends State<_CreateRecurringRuleDialog> {
  final _formKey = GlobalKey<FormState>();
  final _descriptionController = TextEditingController();
  final _amountController = TextEditingController();
  late final TextEditingController _startDateController;
  final _endDateController = TextEditingController();
  String? _accountId;
  String? _categoryAccountId;
  String _frequency = 'monthly';

  @override
  void initState() {
    super.initState();
    _startDateController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _descriptionController.dispose();
    _amountController.dispose();
    _startDateController.dispose();
    _endDateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New recurring transaction'),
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
                decoration: const InputDecoration(labelText: 'Amount (negative for an expense)', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true, signed: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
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
                decoration: const InputDecoration(labelText: 'Category account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _categoryAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _frequency,
                decoration: const InputDecoration(labelText: 'Frequency'),
                items: _frequencies.map((f) => DropdownMenuItem(value: f, child: Text(f))).toList(),
                onChanged: (value) => setState(() => _frequency = value ?? _frequency),
              ),
              TextFormField(
                controller: _startDateController,
                decoration: const InputDecoration(labelText: 'Start date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              TextFormField(
                controller: _endDateController,
                decoration: const InputDecoration(labelText: 'End date (YYYY-MM-DD, optional)'),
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
              description: _descriptionController.text.trim(),
              amountMinorUnits: parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!,
              accountId: _accountId!,
              categoryAccountId: _categoryAccountId!,
              frequency: _frequency,
              startDate: _startDateController.text.trim(),
              endDate: _endDateController.text.trim().isEmpty ? null : _endDateController.text.trim(),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class _NewTemplateInput {
  _NewTemplateInput({
    required this.customerId,
    required this.amountMinorUnits,
    required this.receivableAccountId,
    required this.frequency,
    required this.startDate,
    this.endDate,
  });
  final String customerId;
  final int amountMinorUnits;
  final String receivableAccountId;
  final String frequency;
  final String startDate;
  final String? endDate;
}

class _CreateInvoiceTemplateDialog extends StatefulWidget {
  const _CreateInvoiceTemplateDialog({required this.customers, required this.accounts, required this.currencyDecimals});
  final List<rust.CustomerSummary> customers;
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_CreateInvoiceTemplateDialog> createState() => _CreateInvoiceTemplateDialogState();
}

class _CreateInvoiceTemplateDialogState extends State<_CreateInvoiceTemplateDialog> {
  final _formKey = GlobalKey<FormState>();
  final _amountController = TextEditingController();
  late final TextEditingController _startDateController;
  final _endDateController = TextEditingController();
  String? _customerId;
  String? _receivableAccountId;
  String _frequency = 'monthly';

  @override
  void initState() {
    super.initState();
    _startDateController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _amountController.dispose();
    _startDateController.dispose();
    _endDateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New recurring invoice'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              DropdownButtonFormField<String>(
                value: _customerId,
                decoration: const InputDecoration(labelText: 'Customer'),
                items: widget.customers.map((c) => DropdownMenuItem(value: c.id, child: Text(c.name))).toList(),
                onChanged: (value) => setState(() => _customerId = value),
                validator: (value) => value == null ? 'Required' : null,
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
              DropdownButtonFormField<String>(
                value: _receivableAccountId,
                decoration: const InputDecoration(labelText: 'Receivable account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _receivableAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _frequency,
                decoration: const InputDecoration(labelText: 'Frequency'),
                items: _frequencies.map((f) => DropdownMenuItem(value: f, child: Text(f))).toList(),
                onChanged: (value) => setState(() => _frequency = value ?? _frequency),
              ),
              TextFormField(
                controller: _startDateController,
                decoration: const InputDecoration(labelText: 'Start date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              TextFormField(
                controller: _endDateController,
                decoration: const InputDecoration(labelText: 'End date (YYYY-MM-DD, optional)'),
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
            Navigator.of(context).pop(_NewTemplateInput(
              customerId: _customerId!,
              amountMinorUnits:
                  parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              receivableAccountId: _receivableAccountId!,
              frequency: _frequency,
              startDate: _startDateController.text.trim(),
              endDate: _endDateController.text.trim().isEmpty ? null : _endDateController.text.trim(),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class _ThroughDateDialog extends StatefulWidget {
  const _ThroughDateDialog();

  @override
  State<_ThroughDateDialog> createState() => _ThroughDateDialogState();
}

class _ThroughDateDialogState extends State<_ThroughDateDialog> {
  final _formKey = GlobalKey<FormState>();
  late final TextEditingController _throughController;

  @override
  void initState() {
    super.initState();
    _throughController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _throughController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Generate through'),
      content: Form(
        key: _formKey,
        child: TextFormField(
          controller: _throughController,
          decoration: const InputDecoration(labelText: 'Through date (YYYY-MM-DD)'),
          validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
          autofocus: true,
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            Navigator.of(context).pop(_throughController.text.trim());
          },
          child: const Text('Generate'),
        ),
      ],
    );
  }
}

class _GenerateTemplateInput {
  _GenerateTemplateInput({required this.revenueAccountId, required this.through});
  final String revenueAccountId;
  final String through;
}

class _GenerateFromTemplateDialog extends StatefulWidget {
  const _GenerateFromTemplateDialog({required this.accounts});
  final List<rust.AccountSummary> accounts;

  @override
  State<_GenerateFromTemplateDialog> createState() => _GenerateFromTemplateDialogState();
}

class _GenerateFromTemplateDialogState extends State<_GenerateFromTemplateDialog> {
  final _formKey = GlobalKey<FormState>();
  late final TextEditingController _throughController;
  String? _revenueAccountId;

  @override
  void initState() {
    super.initState();
    _throughController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _throughController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Generate invoices through'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            DropdownButtonFormField<String>(
              value: _revenueAccountId,
              decoration: const InputDecoration(labelText: 'Revenue account'),
              items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
              onChanged: (value) => setState(() => _revenueAccountId = value),
              validator: (value) => value == null ? 'Required' : null,
            ),
            TextFormField(
              controller: _throughController,
              decoration: const InputDecoration(labelText: 'Through date (YYYY-MM-DD)'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            Navigator.of(context).pop(_GenerateTemplateInput(
              revenueAccountId: _revenueAccountId!,
              through: _throughController.text.trim(),
            ));
          },
          child: const Text('Generate'),
        ),
      ],
    );
  }
}
