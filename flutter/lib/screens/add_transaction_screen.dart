import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../widgets/money_text.dart';

/// Records one plain, single-category transaction — see
/// `niervon-api`'s own doc comment on `record_transaction` for what
/// this does and doesn't cover yet (no split transactions, no
/// multi-line manual entries here).
class AddTransactionScreen extends StatefulWidget {
  const AddTransactionScreen({super.key, required this.service});

  final NiervonService service;

  @override
  State<AddTransactionScreen> createState() => _AddTransactionScreenState();
}

class _AddTransactionScreenState extends State<AddTransactionScreen> {
  final _formKey = GlobalKey<FormState>();
  final _descriptionController = TextEditingController();
  final _amountController = TextEditingController();
  late final TextEditingController _dateController;
  String? _sourceAccountId;
  String? _categoryAccountId;
  bool _isExpense = true;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    final today = DateTime.now();
    final formatted = '${today.year.toString().padLeft(4, '0')}-${today.month.toString().padLeft(2, '0')}-${today.day.toString().padLeft(2, '0')}';
    _dateController = TextEditingController(text: formatted);
  }

  @override
  void dispose() {
    _descriptionController.dispose();
    _amountController.dispose();
    _dateController.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (!_formKey.currentState!.validate()) return;
    if (_sourceAccountId == null || _categoryAccountId == null) return;

    setState(() => _saving = true);
    try {
      // See `parseDollarsToMinorUnits`'s doc comment for why this isn't
      // a float multiply, and why `decimalDigits` is threaded through
      // rather than assumed.
      final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;
      final parsed = parseDollarsToMinorUnits(_amountController.text, decimalDigits: currencyDecimals);
      var minorUnits = parsed ?? 0; // form validation below already guarantees non-null in practice
      if (_isExpense) minorUnits = -minorUnits.abs();

      await widget.service.recordTransaction(
        id: 'tx-${DateTime.now().millisecondsSinceEpoch}',
        date: _dateController.text.trim(),
        description: _descriptionController.text.trim(),
        amountMinorUnits: minorUnits,
        sourceAccountId: _sourceAccountId!,
        categoryAccountId: _categoryAccountId!,
      );
      if (mounted) Navigator.of(context).pop();
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final accounts = widget.service.accounts;

    return Scaffold(
      appBar: AppBar(title: const Text('Add transaction')),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: Form(
          key: _formKey,
          child: ListView(
            children: [
              SegmentedButton<bool>(
                segments: const [
                  ButtonSegment(value: true, label: Text('Expense')),
                  ButtonSegment(value: false, label: Text('Income')),
                ],
                selected: {_isExpense},
                onSelectionChanged: (selection) => setState(() => _isExpense = selection.first),
              ),
              const SizedBox(height: 16),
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
                        parseDollarsToMinorUnits(value, decimalDigits: widget.service.activeEntity?.currencyDecimals ?? 2) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _dateController,
                decoration: const InputDecoration(labelText: 'Date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              const SizedBox(height: 16),
              DropdownButtonFormField<String>(
                value: _sourceAccountId,
                decoration: InputDecoration(labelText: _isExpense ? 'Paid from' : 'Deposited to'),
                items: accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _sourceAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _categoryAccountId,
                decoration: const InputDecoration(labelText: 'Category'),
                items: accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _categoryAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              const SizedBox(height: 24),
              FilledButton(
                onPressed: _saving ? null : _submit,
                child: _saving
                    ? const SizedBox(width: 20, height: 20, child: CircularProgressIndicator(strokeWidth: 2))
                    : const Text('Save'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
