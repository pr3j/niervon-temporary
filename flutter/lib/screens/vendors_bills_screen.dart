import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';
import '../widgets/record_payment_dialog.dart';

/// Accounts payable — the mirror of `CustomersInvoicesScreen`, same
/// shape for the same reason: who the business owes money to, and
/// what's been billed. See `niervon-api`'s `create_bill` doc comment
/// for why every bill here always corresponds to a real posted
/// recognition entry (Debit Expense, Credit Payable) at issue time —
/// the same "recognition entry, not just a record" discipline
/// `create_invoice` established on the receivable side.
class VendorsBillsScreen extends StatelessWidget {
  const VendorsBillsScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Vendors & Bills'),
          bottom: const TabBar(tabs: [Tab(text: 'Vendors'), Tab(text: 'Bills')]),
        ),
        body: ListenableBuilder(
          listenable: service,
          builder: (context, _) {
            final currency = service.activeEntity?.currency ?? 'USD';
            final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
            return TabBarView(
              children: [
                _VendorsTab(vendors: service.vendors),
                _BillsTab(
                  bills: service.bills,
                  vendors: service.vendors,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onRecordPayment: (bill) => _recordPayment(context, bill),
                ),
              ],
            );
          },
        ),
        floatingActionButton: Builder(
          builder: (context) {
            final tabIndex = DefaultTabController.of(context).index;
            return FloatingActionButton(
              onPressed: () => tabIndex == 0 ? _createVendor(context) : _createBill(context),
              child: const Icon(Icons.add),
            );
          },
        ),
      ),
    );
  }

  Future<void> _createVendor(BuildContext context) async {
    final name = await showDialog<String>(context: context, builder: (_) => const _CreateVendorDialog());
    if (name == null) return;
    await service.createVendor(id: slugify(name), name: name);
  }

  Future<void> _createBill(BuildContext context) async {
    if (service.vendors.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Add a vendor first.')),
      );
      return;
    }
    final result = await showDialog<_NewBillInput>(
      context: context,
      builder: (_) => _CreateBillDialog(
        vendors: service.vendors,
        accounts: service.accounts,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.createBill(
      id: 'bill-${DateTime.now().millisecondsSinceEpoch}',
      vendorId: result.vendorId,
      amountMinorUnits: result.amountMinorUnits,
      issueDate: result.issueDate,
      payableAccountId: result.payableAccountId,
      expenseAccountId: result.expenseAccountId,
      dueDate: result.dueDate,
    );
  }

  Future<void> _recordPayment(BuildContext context, rust.BillSummary bill) async {
    final result = await showDialog<PaymentInput>(
      context: context,
      builder: (_) => RecordPaymentDialog(
        accounts: service.accounts,
        maxMinorUnits: bill.balanceDueMinorUnits,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.recordBillPayment(
      billId: bill.id,
      paymentId: 'pay-${DateTime.now().millisecondsSinceEpoch}',
      date: result.date,
      amountMinorUnits: result.amountMinorUnits,
      cashAccountId: result.cashAccountId,
    );
  }
}

class _VendorsTab extends StatelessWidget {
  const _VendorsTab({required this.vendors});
  final List<rust.VendorSummary> vendors;

  @override
  Widget build(BuildContext context) {
    if (vendors.isEmpty) {
      return const Center(child: Text('No vendors yet — add one to start recording bills.'));
    }
    return ListView.builder(
      itemCount: vendors.length,
      itemBuilder: (context, index) {
        final vendor = vendors[index];
        return ListTile(
          leading: const Icon(Icons.storefront_outlined),
          title: Text(vendor.name),
          subtitle: (vendor.email != null || vendor.phone != null || vendor.address != null)
              ? Text([vendor.email, vendor.phone, vendor.address].whereType<String>().join(' · '))
              : null,
        );
      },
    );
  }
}

class _BillsTab extends StatelessWidget {
  const _BillsTab({
    required this.bills,
    required this.vendors,
    required this.currency,
    required this.currencyDecimals,
    required this.onRecordPayment,
  });

  final List<rust.BillSummary> bills;
  final List<rust.VendorSummary> vendors;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.BillSummary bill) onRecordPayment;

  @override
  Widget build(BuildContext context) {
    if (bills.isEmpty) {
      return const Center(child: Text('No bills yet.'));
    }
    return ListView.builder(
      itemCount: bills.length,
      itemBuilder: (context, index) {
        final bill = bills[index];
        final vendorName = vendors
            .firstWhere(
              (v) => v.id == bill.vendorId,
              orElse: () =>
                  rust.VendorSummary(id: bill.vendorId, name: bill.vendorId, email: null, phone: null, address: null),
            )
            .name;
        return ListTile(
          title: Text(vendorName),
          subtitle: Text(
            bill.isFullyPaid
                ? 'Paid in full · received ${bill.issueDate}'
                : 'Owe ${formatMinorUnits(bill.balanceDueMinorUnits, currency, decimalDigits: currencyDecimals)} · received ${bill.issueDate}',
          ),
          trailing: bill.isFullyPaid
              ? const Icon(Icons.check_circle, color: Colors.green)
              : TextButton(onPressed: () => onRecordPayment(bill), child: const Text('Record payment')),
        );
      },
    );
  }
}

class _CreateVendorDialog extends StatefulWidget {
  const _CreateVendorDialog();

  @override
  State<_CreateVendorDialog> createState() => _CreateVendorDialogState();
}

class _CreateVendorDialogState extends State<_CreateVendorDialog> {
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
      title: const Text('Add vendor'),
      content: Form(
        key: _formKey,
        child: TextFormField(
          controller: _nameController,
          decoration: const InputDecoration(labelText: 'Name'),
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
          child: const Text('Add'),
        ),
      ],
    );
  }
}

class _NewBillInput {
  _NewBillInput({
    required this.vendorId,
    required this.amountMinorUnits,
    required this.issueDate,
    required this.payableAccountId,
    required this.expenseAccountId,
    this.dueDate,
  });
  final String vendorId;
  final int amountMinorUnits;
  final String issueDate;
  final String payableAccountId;
  final String expenseAccountId;
  final String? dueDate;
}

class _CreateBillDialog extends StatefulWidget {
  const _CreateBillDialog({required this.vendors, required this.accounts, required this.currencyDecimals});
  final List<rust.VendorSummary> vendors;
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_CreateBillDialog> createState() => _CreateBillDialogState();
}

class _CreateBillDialogState extends State<_CreateBillDialog> {
  final _formKey = GlobalKey<FormState>();
  final _amountController = TextEditingController();
  late final TextEditingController _issueDateController;
  final _dueDateController = TextEditingController();
  String? _vendorId;
  String? _payableAccountId;
  String? _expenseAccountId;

  @override
  void initState() {
    super.initState();
    _issueDateController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _amountController.dispose();
    _issueDateController.dispose();
    _dueDateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New bill'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              DropdownButtonFormField<String>(
                value: _vendorId,
                decoration: const InputDecoration(labelText: 'Vendor'),
                items: widget.vendors.map((v) => DropdownMenuItem(value: v.id, child: Text(v.name))).toList(),
                onChanged: (value) => setState(() => _vendorId = value),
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
              TextFormField(
                controller: _issueDateController,
                decoration: const InputDecoration(labelText: 'Received date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              TextFormField(
                controller: _dueDateController,
                decoration: const InputDecoration(labelText: 'Due date (YYYY-MM-DD, optional)'),
              ),
              DropdownButtonFormField<String>(
                value: _payableAccountId,
                decoration: const InputDecoration(labelText: 'Payable account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _payableAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _expenseAccountId,
                decoration: const InputDecoration(labelText: 'Expense account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _expenseAccountId = value),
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
            Navigator.of(context).pop(_NewBillInput(
              vendorId: _vendorId!,
              amountMinorUnits:
                  parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              issueDate: _issueDateController.text.trim(),
              payableAccountId: _payableAccountId!,
              expenseAccountId: _expenseAccountId!,
              dueDate: _dueDateController.text.trim().isEmpty ? null : _dueDateController.text.trim(),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}
