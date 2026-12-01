import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../widgets/money_text.dart';

/// Historical/period reporting — the Flutter side of
/// `Ledger::income_statement_between`/`financial_position_as_of` (see
/// those methods' own doc comments in `niervon-core` for why an income
/// statement takes a date *range* while a balance sheet takes a single
/// as-of date: one covers a period, the other is a snapshot, matching
/// real accounting practice rather than forcing the same shape on both).
/// The dashboard's own cards stay unfiltered (all activity to date) —
/// this screen is where someone asks "what did March look like" or
/// "what did things look like on the 15th" specifically.
class ReportsScreen extends StatefulWidget {
  const ReportsScreen({super.key, required this.service});

  final NiervonService service;

  @override
  State<ReportsScreen> createState() => _ReportsScreenState();
}

class _ReportsScreenState extends State<ReportsScreen> {
  final _startController = TextEditingController();
  final _endController = TextEditingController();
  final _asOfController = TextEditingController();

  rust.IncomeStatementSummary? _statement;
  rust.FinancialPositionSummary? _position;
  bool _loadingStatement = false;
  bool _loadingPosition = false;

  @override
  void dispose() {
    _startController.dispose();
    _endController.dispose();
    _asOfController.dispose();
    super.dispose();
  }

  Future<void> _runIncomeStatement() async {
    setState(() => _loadingStatement = true);
    final start = _startController.text.trim();
    final end = _endController.text.trim();
    final result = await widget.service.getIncomeStatementBetween(
      start: start.isEmpty ? null : start,
      end: end.isEmpty ? null : end,
    );
    if (!mounted) return;
    setState(() {
      _statement = result;
      _loadingStatement = false;
    });
  }

  Future<void> _runFinancialPosition() async {
    setState(() => _loadingPosition = true);
    final asOf = _asOfController.text.trim();
    final result = await widget.service.getFinancialPositionAsOf(asOf: asOf.isEmpty ? null : asOf);
    if (!mounted) return;
    setState(() {
      _position = result;
      _loadingPosition = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final currency = widget.service.activeEntity?.currency ?? 'USD';
    final currencyDecimals = widget.service.activeEntity?.currencyDecimals ?? 2;

    return Scaffold(
      appBar: AppBar(title: const Text('Reports')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text('Income statement for a period', style: Theme.of(context).textTheme.titleMedium),
                  const SizedBox(height: 4),
                  const Text('Leave either date blank for an open-ended range.', style: TextStyle(fontSize: 12)),
                  const SizedBox(height: 12),
                  Row(
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _startController,
                          decoration: const InputDecoration(labelText: 'From (YYYY-MM-DD)'),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Expanded(
                        child: TextField(
                          controller: _endController,
                          decoration: const InputDecoration(labelText: 'To (YYYY-MM-DD)'),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton(
                      onPressed: _loadingStatement ? null : _runIncomeStatement,
                      child: _loadingStatement
                          ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2))
                          : const Text('Run'),
                    ),
                  ),
                  if (_statement != null) ...[
                    const Divider(),
                    _ReportRow(
                      label: 'Revenue',
                      value: formatMinorUnits(_statement!.totalRevenueMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _ReportRow(
                      label: 'Expenses',
                      value: formatMinorUnits(_statement!.totalExpensesMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _ReportRow(
                      label: 'Net income',
                      value: formatMinorUnits(_statement!.netIncomeMinorUnits, currency, decimalDigits: currencyDecimals),
                      bold: true,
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
                  Text('Financial position as of a date', style: Theme.of(context).textTheme.titleMedium),
                  const SizedBox(height: 4),
                  const Text('Leave blank for the latest state — a balance sheet is a snapshot, not a range.',
                      style: TextStyle(fontSize: 12)),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _asOfController,
                    decoration: const InputDecoration(labelText: 'As of (YYYY-MM-DD)'),
                  ),
                  const SizedBox(height: 8),
                  Align(
                    alignment: Alignment.centerRight,
                    child: FilledButton(
                      onPressed: _loadingPosition ? null : _runFinancialPosition,
                      child: _loadingPosition
                          ? const SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2))
                          : const Text('Run'),
                    ),
                  ),
                  if (_position != null) ...[
                    const Divider(),
                    _ReportRow(
                      label: 'Total assets',
                      value: formatMinorUnits(_position!.totalAssetsMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _ReportRow(
                      label: 'Total liabilities',
                      value:
                          formatMinorUnits(_position!.totalLiabilitiesMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _ReportRow(
                      label: 'Total equity',
                      value: formatMinorUnits(_position!.totalEquityMinorUnits, currency, decimalDigits: currencyDecimals),
                    ),
                    _ReportRow(
                      label: 'Unclosed net income',
                      value: formatMinorUnits(_position!.unclosedNetIncomeMinorUnits, currency,
                          decimalDigits: currencyDecimals),
                      bold: true,
                    ),
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ReportRow extends StatelessWidget {
  const _ReportRow({required this.label, required this.value, this.bold = false});
  final String label;
  final String value;
  final bool bold;

  @override
  Widget build(BuildContext context) {
    final style = bold ? const TextStyle(fontWeight: FontWeight.bold) : null;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: [
          Text(label, style: style),
          Text(value, style: style),
        ],
      ),
    );
  }
}
