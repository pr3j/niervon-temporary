import 'package:flutter/material.dart';

import '../src/rust/api.dart' as rust;
import '../utils.dart';
import 'money_text.dart';

class PaymentInput {
  PaymentInput({required this.date, required this.amountMinorUnits, required this.cashAccountId});
  final String date;
  final int amountMinorUnits;
  final String cashAccountId;
}

/// Records a payment against either an invoice (money coming in) or a
/// bill (money going out) — same shape either direction, only the
/// caller's label and which `niervon-api` method it calls differ. See
/// `CustomersInvoicesScreen`/`VendorsBillsScreen` for the two call
/// sites. Public (not screen-private) specifically so both can use the
/// same widget — Dart's `_`-prefix privacy is per-file, so this
/// couldn't have stayed nested inside either screen without silently
/// duplicating it (an earlier draft of this app tried exactly that
/// before it was caught and fixed).
class RecordPaymentDialog extends StatefulWidget {
  const RecordPaymentDialog({
    super.key,
    required this.accounts,
    required this.maxMinorUnits,
    required this.currencyDecimals,
  });
  final List<rust.AccountSummary> accounts;
  final int maxMinorUnits;
  final int currencyDecimals;

  @override
  State<RecordPaymentDialog> createState() => _RecordPaymentDialogState();
}

class _RecordPaymentDialogState extends State<RecordPaymentDialog> {
  final _formKey = GlobalKey<FormState>();
  final _amountController = TextEditingController();
  late final TextEditingController _dateController;
  String? _cashAccountId;

  @override
  void initState() {
    super.initState();
    _dateController = TextEditingController(text: todayIso());
    _amountController.text = minorUnitsToEditableString(widget.maxMinorUnits, widget.currencyDecimals);
  }

  @override
  void dispose() {
    _amountController.dispose();
    _dateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Record payment'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextFormField(
              controller: _amountController,
              decoration: const InputDecoration(labelText: 'Amount', prefixText: r'$'),
              keyboardType: const TextInputType.numberWithOptions(decimal: true),
              validator: (value) {
                final parsed =
                    value == null ? null : parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals);
                if (parsed == null || parsed <= 0) return 'Enter a valid amount';
                if (parsed > widget.maxMinorUnits) return 'Cannot exceed the balance due';
                return null;
              },
            ),
            TextFormField(
              controller: _dateController,
              decoration: const InputDecoration(labelText: 'Date (YYYY-MM-DD)'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
            ),
            DropdownButtonFormField<String>(
              value: _cashAccountId,
              decoration: const InputDecoration(labelText: 'Paid into/from'),
              items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
              onChanged: (value) => setState(() => _cashAccountId = value),
              validator: (value) => value == null ? 'Required' : null,
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            Navigator.of(context).pop(PaymentInput(
              date: _dateController.text.trim(),
              amountMinorUnits:
                  parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              cashAccountId: _cashAccountId!,
            ));
          },
          child: const Text('Record'),
        ),
      ],
    );
  }
}
