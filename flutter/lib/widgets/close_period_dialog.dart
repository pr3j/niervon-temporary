import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import 'money_text.dart';

/// A dialog, not a full screen — `close_period` is a single
/// confirm-and-role-check action, not something with a list to browse
/// (see `NIERVON_HANDBOOK.md` §7b for why this shape was chosen over a
/// screen). No role picker here — role now lives on the session,
/// decided once at `NiervonService.openEntity` (the way a real login
/// would decide it), not re-asked per action. An earlier version of
/// this dialog *did* ask for a role here, back when `close_period` took
/// `role` as a per-call parameter — removed once every mutator in the
/// app needed the same gating and a per-action role picker on every
/// single dialog stopped making any sense (see `NIERVON_HANDBOOK.md`'s
/// entry on the Role/Permission scope decision for the full history).
///
/// The exact shape of the Dart exception `flutter_rust_bridge` generates
/// for `ApiError::PermissionDenied` vs `ApiError::InvalidInput` isn't
/// something this session could verify (`BRIDGE_SETUP.md` hasn't been
/// run in either session — see §5/§7c). Rather than guess at a specific
/// generated exception class name and risk a `catch` clause that
/// silently never matches, this catches broadly and shows the
/// exception's own message text, which is real and accurate either way
/// (`ApiError`'s `#[error(...)]` attributes are what produce that text).
/// With the Flutter client currently always opening as `'owner'` (see
/// `openEntity`'s own doc comment), this denial path can't actually
/// trigger today — kept anyway because the Rust side can genuinely
/// return it, and "the client happens not to exercise this today" isn't
/// the same guarantee as "this can never happen."
Future<void> showClosePeriodDialog(BuildContext context, NiervonService service) async {
  if (service.accounts.isEmpty) {
    ScaffoldMessenger.of(context).showSnackBar(
      const SnackBar(content: Text('Add a retained earnings account first.')),
    );
    return;
  }
  final input = await showDialog<_ClosePeriodInput>(
    context: context,
    builder: (_) => _ClosePeriodDialog(accounts: service.accounts),
  );
  if (input == null || !context.mounted) return;

  rust.ClosePeriodSummary? result;
  try {
    result = await service.closePeriod(
      retainedEarningsAccountId: input.retainedEarningsAccountId,
      closingDate: input.closingDate,
      id: 'close-${DateTime.now().millisecondsSinceEpoch}',
    );
  } catch (error) {
    if (!context.mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('Could not close the period: $error')));
    return;
  }
  if (result == null || !context.mounted) return;

  final currency = service.activeEntity?.currency ?? 'USD';
  final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
  ScaffoldMessenger.of(context).showSnackBar(SnackBar(
    content: Text(
      'Period closed. Net income of '
      '${formatMinorUnits(result.netIncomeMinorUnits, currency, decimalDigits: currencyDecimals)} '
      'rolled into retained earnings.',
    ),
  ));
}

class _ClosePeriodInput {
  _ClosePeriodInput({required this.retainedEarningsAccountId, required this.closingDate});
  final String retainedEarningsAccountId;
  final String closingDate;
}

class _ClosePeriodDialog extends StatefulWidget {
  const _ClosePeriodDialog({required this.accounts});
  final List<rust.AccountSummary> accounts;

  @override
  State<_ClosePeriodDialog> createState() => _ClosePeriodDialogState();
}

class _ClosePeriodDialogState extends State<_ClosePeriodDialog> {
  final _formKey = GlobalKey<FormState>();
  late final TextEditingController _closingDateController;
  String? _retainedEarningsAccountId;

  @override
  void initState() {
    super.initState();
    _closingDateController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _closingDateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Close period'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Text(
              'Rolls net income or loss into retained earnings and zeroes revenue/expense balances for a fresh period.',
              style: TextStyle(fontSize: 13),
            ),
            const SizedBox(height: 12),
            DropdownButtonFormField<String>(
              value: _retainedEarningsAccountId,
              decoration: const InputDecoration(labelText: 'Retained earnings account'),
              items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
              onChanged: (value) => setState(() => _retainedEarningsAccountId = value),
              validator: (value) => value == null ? 'Required' : null,
            ),
            TextFormField(
              controller: _closingDateController,
              decoration: const InputDecoration(labelText: 'Closing date (YYYY-MM-DD)'),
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
            Navigator.of(context).pop(_ClosePeriodInput(
              retainedEarningsAccountId: _retainedEarningsAccountId!,
              closingDate: _closingDateController.text.trim(),
            ));
          },
          child: const Text('Close period'),
        ),
      ],
    );
  }
}
