import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';

/// Both are pure calculators in `niervon-core` — no ledger posting, see
/// `niervon-api`'s own doc comments on `create_loan`/`create_asset` —
/// so this screen is "create the record, then look at the schedule
/// it computes," not a workflow with payments or postings of its own.
/// Two tabs for the same reason `CustomersInvoicesScreen` and
/// `VendorsBillsScreen` use them: related working context, not
/// unrelated data that happens to share a screen.
class LoansAssetsScreen extends StatelessWidget {
  const LoansAssetsScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Loans & Assets'),
          bottom: const TabBar(tabs: [Tab(text: 'Loans'), Tab(text: 'Assets')]),
        ),
        body: ListenableBuilder(
          listenable: service,
          builder: (context, _) {
            final currency = service.activeEntity?.currency ?? 'USD';
            final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
            return TabBarView(
              children: [
                _LoansTab(
                  loans: service.loans,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onTap: (loan) => _openLoanSchedule(context, loan, currency, currencyDecimals),
                ),
                _AssetsTab(
                  assets: service.assets,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onTap: (asset) => _openAssetSchedule(context, asset, currency, currencyDecimals),
                ),
              ],
            );
          },
        ),
        floatingActionButton: Builder(
          builder: (context) {
            final tabIndex = DefaultTabController.of(context).index;
            return FloatingActionButton(
              onPressed: () => tabIndex == 0 ? _createLoan(context) : _createAsset(context),
              child: const Icon(Icons.add),
            );
          },
        ),
      ),
    );
  }

  Future<void> _createLoan(BuildContext context) async {
    final result = await showDialog<_NewLoanInput>(
      context: context,
      builder: (_) => _CreateLoanDialog(currencyDecimals: service.activeEntity?.currencyDecimals ?? 2),
    );
    if (result == null) return;
    await service.createLoan(
      id: result.label,
      principalMinorUnits: result.principalMinorUnits,
      annualInterestRateBps: result.annualInterestRateBps,
      termMonths: result.termMonths,
    );
  }

  Future<void> _createAsset(BuildContext context) async {
    final result = await showDialog<_NewAssetInput>(
      context: context,
      builder: (_) => _CreateAssetDialog(currencyDecimals: service.activeEntity?.currencyDecimals ?? 2),
    );
    if (result == null) return;
    await service.createAsset(
      id: slugify(result.name),
      name: result.name,
      purchaseCostMinorUnits: result.purchaseCostMinorUnits,
      salvageValueMinorUnits: result.salvageValueMinorUnits,
      usefulLifeMonths: result.usefulLifeMonths,
    );
  }

  Future<void> _openLoanSchedule(
    BuildContext context,
    rust.LoanSummary loan,
    String currency,
    int currencyDecimals,
  ) async {
    final schedule = await service.getAmortizationSchedule(loan.id);
    if (!context.mounted) return;
    Navigator.of(context).push(MaterialPageRoute(
      builder: (_) => _AmortizationScheduleScreen(
        title: loan.id,
        schedule: schedule,
        currency: currency,
        currencyDecimals: currencyDecimals,
      ),
    ));
  }

  Future<void> _openAssetSchedule(
    BuildContext context,
    rust.AssetSummary asset,
    String currency,
    int currencyDecimals,
  ) async {
    final schedule = await service.getDepreciationSchedule(asset.id);
    if (!context.mounted) return;
    Navigator.of(context).push(MaterialPageRoute(
      builder: (_) => _DepreciationScheduleScreen(
        title: asset.name,
        schedule: schedule,
        currency: currency,
        currencyDecimals: currencyDecimals,
      ),
    ));
  }
}

class _LoansTab extends StatelessWidget {
  const _LoansTab({required this.loans, required this.currency, required this.currencyDecimals, required this.onTap});
  final List<rust.LoanSummary> loans;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.LoanSummary loan) onTap;

  @override
  Widget build(BuildContext context) {
    if (loans.isEmpty) {
      return const Center(child: Text('No loans tracked yet.'));
    }
    return ListView.builder(
      itemCount: loans.length,
      itemBuilder: (context, index) {
        final loan = loans[index];
        return ListTile(
          leading: const Icon(Icons.request_quote_outlined),
          title: Text(loan.id),
          subtitle: Text(
            '${formatMinorUnits(loan.principalMinorUnits, currency, decimalDigits: currencyDecimals)} · '
            '${(loan.annualInterestRateBps / 100).toStringAsFixed(2)}% · ${loan.termMonths} months',
          ),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => onTap(loan),
        );
      },
    );
  }
}

class _AssetsTab extends StatelessWidget {
  const _AssetsTab({required this.assets, required this.currency, required this.currencyDecimals, required this.onTap});
  final List<rust.AssetSummary> assets;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.AssetSummary asset) onTap;

  @override
  Widget build(BuildContext context) {
    if (assets.isEmpty) {
      return const Center(child: Text('No assets tracked yet.'));
    }
    return ListView.builder(
      itemCount: assets.length,
      itemBuilder: (context, index) {
        final asset = assets[index];
        return ListTile(
          leading: const Icon(Icons.inventory_2_outlined),
          title: Text(asset.name),
          subtitle: Text(
            '${formatMinorUnits(asset.purchaseCostMinorUnits, currency, decimalDigits: currencyDecimals)} · '
            '${asset.usefulLifeMonths} months to '
            '${formatMinorUnits(asset.salvageValueMinorUnits, currency, decimalDigits: currencyDecimals)} salvage',
          ),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => onTap(asset),
        );
      },
    );
  }
}

class _AmortizationScheduleScreen extends StatelessWidget {
  const _AmortizationScheduleScreen({
    required this.title,
    required this.schedule,
    required this.currency,
    required this.currencyDecimals,
  });
  final String title;
  final List<rust.AmortizationPaymentSummary> schedule;
  final String currency;
  final int currencyDecimals;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(title)),
      body: ListView.separated(
        itemCount: schedule.length,
        separatorBuilder: (_, __) => const Divider(height: 1),
        itemBuilder: (context, index) {
          final payment = schedule[index];
          return ListTile(
            leading: CircleAvatar(child: Text('${payment.period}')),
            title: Text(formatMinorUnits(payment.paymentMinorUnits, currency, decimalDigits: currencyDecimals)),
            subtitle: Text(
              'Principal ${formatMinorUnits(payment.principalPortionMinorUnits, currency, decimalDigits: currencyDecimals)} · '
              'Interest ${formatMinorUnits(payment.interestPortionMinorUnits, currency, decimalDigits: currencyDecimals)}',
            ),
            trailing: Text(
              formatMinorUnits(payment.remainingBalanceMinorUnits, currency, decimalDigits: currencyDecimals),
              style: const TextStyle(fontWeight: FontWeight.w600),
            ),
          );
        },
      ),
    );
  }
}

class _DepreciationScheduleScreen extends StatelessWidget {
  const _DepreciationScheduleScreen({
    required this.title,
    required this.schedule,
    required this.currency,
    required this.currencyDecimals,
  });
  final String title;
  final List<rust.DepreciationEntrySummary> schedule;
  final String currency;
  final int currencyDecimals;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(title)),
      body: ListView.separated(
        itemCount: schedule.length,
        separatorBuilder: (_, __) => const Divider(height: 1),
        itemBuilder: (context, index) {
          final entry = schedule[index];
          return ListTile(
            leading: CircleAvatar(child: Text('${entry.period}')),
            title: Text(
              'Depreciation: ${formatMinorUnits(entry.depreciationExpenseMinorUnits, currency, decimalDigits: currencyDecimals)}',
            ),
            subtitle: Text(
              'Accumulated ${formatMinorUnits(entry.accumulatedDepreciationMinorUnits, currency, decimalDigits: currencyDecimals)}',
            ),
            trailing: Text(
              formatMinorUnits(entry.bookValueMinorUnits, currency, decimalDigits: currencyDecimals),
              style: const TextStyle(fontWeight: FontWeight.w600),
            ),
          );
        },
      ),
    );
  }
}

class _NewLoanInput {
  _NewLoanInput({
    required this.label,
    required this.principalMinorUnits,
    required this.annualInterestRateBps,
    required this.termMonths,
  });
  final String label;
  final int principalMinorUnits;
  final int annualInterestRateBps;
  final int termMonths;
}

/// Unlike `Customer`/`Vendor`, `LoanSummary` has no separate display
/// `name` field — its `id` *is* what a list shows. So the label typed
/// here is used directly as the id (trimmed, not run through
/// `slugify`, which would append an ugly millisecond timestamp that'd
/// be visible in the UI forever). `storage::save_loan` upserts on a
/// conflicting id (`ON CONFLICT(id) DO UPDATE` — checked directly), so
/// reusing a label edits the existing loan rather than erroring or
/// silently duplicating.
class _CreateLoanDialog extends StatefulWidget {
  const _CreateLoanDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_CreateLoanDialog> createState() => _CreateLoanDialogState();
}

class _CreateLoanDialogState extends State<_CreateLoanDialog> {
  final _formKey = GlobalKey<FormState>();
  final _labelController = TextEditingController();
  final _principalController = TextEditingController();
  final _rateController = TextEditingController();
  final _termController = TextEditingController();

  @override
  void dispose() {
    _labelController.dispose();
    _principalController.dispose();
    _rateController.dispose();
    _termController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New loan'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _labelController,
                decoration: const InputDecoration(labelText: 'Label (e.g. "Car loan")'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
                autofocus: true,
              ),
              TextFormField(
                controller: _principalController,
                decoration: const InputDecoration(labelText: 'Principal', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _rateController,
                decoration: const InputDecoration(labelText: 'Annual interest rate (%)'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null || double.tryParse(value.trim()) == null)
                    ? 'Enter a valid percentage'
                    : null,
              ),
              TextFormField(
                controller: _termController,
                decoration: const InputDecoration(labelText: 'Term (months)'),
                keyboardType: TextInputType.number,
                validator: (value) =>
                    (value == null || int.tryParse(value.trim()) == null) ? 'Enter a whole number of months' : null,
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
            // Rate entered as a percentage (e.g. "6.75") -> basis
            // points, matching `niervon-api`'s `annual_interest_rate_bps`
            // convention (675 bps == 6.75%). Rounds to the nearest whole
            // basis point rather than truncating.
            final ratePercent = double.parse(_rateController.text.trim());
            final rateBps = (ratePercent * 100).round();
            Navigator.of(context).pop(_NewLoanInput(
              label: _labelController.text.trim(),
              principalMinorUnits:
                  parseDollarsToMinorUnits(_principalController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              annualInterestRateBps: rateBps,
              termMonths: int.parse(_termController.text.trim()),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}

class _NewAssetInput {
  _NewAssetInput({
    required this.name,
    required this.purchaseCostMinorUnits,
    required this.salvageValueMinorUnits,
    required this.usefulLifeMonths,
  });
  final String name;
  final int purchaseCostMinorUnits;
  final int salvageValueMinorUnits;
  final int usefulLifeMonths;
}

class _CreateAssetDialog extends StatefulWidget {
  const _CreateAssetDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_CreateAssetDialog> createState() => _CreateAssetDialogState();
}

class _CreateAssetDialogState extends State<_CreateAssetDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _costController = TextEditingController();
  final _salvageController = TextEditingController(text: '0');
  final _lifeController = TextEditingController();

  @override
  void dispose() {
    _nameController.dispose();
    _costController.dispose();
    _salvageController.dispose();
    _lifeController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New asset'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _nameController,
                decoration: const InputDecoration(labelText: 'Name'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
                autofocus: true,
              ),
              TextFormField(
                controller: _costController,
                decoration: const InputDecoration(labelText: 'Purchase cost', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _salvageController,
                decoration: const InputDecoration(labelText: 'Salvage value', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _lifeController,
                decoration: const InputDecoration(labelText: 'Useful life (months)'),
                keyboardType: TextInputType.number,
                validator: (value) =>
                    (value == null || int.tryParse(value.trim()) == null) ? 'Enter a whole number of months' : null,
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
            Navigator.of(context).pop(_NewAssetInput(
              name: _nameController.text.trim(),
              purchaseCostMinorUnits:
                  parseDollarsToMinorUnits(_costController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              salvageValueMinorUnits:
                  parseDollarsToMinorUnits(_salvageController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              usefulLifeMonths: int.parse(_lifeController.text.trim()),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}
