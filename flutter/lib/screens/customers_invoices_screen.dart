import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';
import '../widgets/record_payment_dialog.dart';

/// Accounts receivable, in one screen: who owes the business money, and
/// what's been invoiced. Two tabs rather than two separate screens
/// because a customer and their invoices are the same working context
/// — see `niervon-api`'s own `create_invoice`/`record_invoice_payment`
/// doc comments for why every invoice here always corresponds to a
/// real posted recognition entry, not just a saved record.
class CustomersInvoicesScreen extends StatelessWidget {
  const CustomersInvoicesScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: 2,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Customers & Invoices'),
          bottom: const TabBar(tabs: [Tab(text: 'Customers'), Tab(text: 'Invoices')]),
        ),
        body: ListenableBuilder(
          listenable: service,
          builder: (context, _) {
            final currency = service.activeEntity?.currency ?? 'USD';
            final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
            return TabBarView(
              children: [
                _CustomersTab(customers: service.customers),
                _InvoicesTab(
                  invoices: service.invoices,
                  customers: service.customers,
                  currency: currency,
                  currencyDecimals: currencyDecimals,
                  onRecordPayment: (invoice) => _recordPayment(context, invoice),
                ),
              ],
            );
          },
        ),
        floatingActionButton: Builder(
          builder: (context) {
            final tabIndex = DefaultTabController.of(context).index;
            return FloatingActionButton(
              onPressed: () => tabIndex == 0 ? _createCustomer(context) : _createInvoice(context),
              child: const Icon(Icons.add),
            );
          },
        ),
      ),
    );
  }

  Future<void> _createCustomer(BuildContext context) async {
    final name = await showDialog<String>(context: context, builder: (_) => const _CreateCustomerDialog());
    if (name == null) return;
    await service.createCustomer(id: slugify(name), name: name);
  }

  Future<void> _createInvoice(BuildContext context) async {
    if (service.customers.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Add a customer first.')),
      );
      return;
    }
    final result = await showDialog<_NewInvoiceInput>(
      context: context,
      builder: (_) => _CreateInvoiceDialog(
        customers: service.customers,
        accounts: service.accounts,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.createInvoice(
      id: 'inv-${DateTime.now().millisecondsSinceEpoch}',
      customerId: result.customerId,
      amountMinorUnits: result.amountMinorUnits,
      issueDate: result.issueDate,
      receivableAccountId: result.receivableAccountId,
      revenueAccountId: result.revenueAccountId,
      dueDate: result.dueDate,
    );
  }

  Future<void> _recordPayment(BuildContext context, rust.InvoiceSummary invoice) async {
    final result = await showDialog<PaymentInput>(
      context: context,
      builder: (_) => RecordPaymentDialog(
        accounts: service.accounts,
        maxMinorUnits: invoice.balanceDueMinorUnits,
        currencyDecimals: service.activeEntity?.currencyDecimals ?? 2,
      ),
    );
    if (result == null) return;
    await service.recordInvoicePayment(
      invoiceId: invoice.id,
      paymentId: 'pay-${DateTime.now().millisecondsSinceEpoch}',
      date: result.date,
      amountMinorUnits: result.amountMinorUnits,
      cashAccountId: result.cashAccountId,
    );
  }
}

class _CustomersTab extends StatelessWidget {
  const _CustomersTab({required this.customers});
  final List<rust.CustomerSummary> customers;

  @override
  Widget build(BuildContext context) {
    if (customers.isEmpty) {
      return const Center(child: Text('No customers yet — add one to start invoicing.'));
    }
    return ListView.builder(
      itemCount: customers.length,
      itemBuilder: (context, index) {
        final customer = customers[index];
        return ListTile(
          leading: const Icon(Icons.person_outline),
          title: Text(customer.name),
          subtitle: (customer.email != null || customer.phone != null)
              ? Text([customer.email, customer.phone].whereType<String>().join(' · '))
              : null,
        );
      },
    );
  }
}

class _InvoicesTab extends StatelessWidget {
  const _InvoicesTab({
    required this.invoices,
    required this.customers,
    required this.currency,
    required this.currencyDecimals,
    required this.onRecordPayment,
  });

  final List<rust.InvoiceSummary> invoices;
  final List<rust.CustomerSummary> customers;
  final String currency;
  final int currencyDecimals;
  final void Function(rust.InvoiceSummary invoice) onRecordPayment;

  @override
  Widget build(BuildContext context) {
    if (invoices.isEmpty) {
      return const Center(child: Text('No invoices yet.'));
    }
    return ListView.builder(
      itemCount: invoices.length,
      itemBuilder: (context, index) {
        final invoice = invoices[index];
        final customerName = customers
            .firstWhere(
              (c) => c.id == invoice.customerId,
              orElse: () =>
                  rust.CustomerSummary(id: invoice.customerId, name: invoice.customerId, email: null, phone: null),
            )
            .name;
        return ListTile(
          title: Text(customerName),
          subtitle: Text(
            invoice.isFullyPaid
                ? 'Paid in full · issued ${invoice.issueDate}'
                : 'Due ${formatMinorUnits(invoice.balanceDueMinorUnits, currency, decimalDigits: currencyDecimals)} · issued ${invoice.issueDate}',
          ),
          trailing: invoice.isFullyPaid
              ? const Icon(Icons.check_circle, color: Colors.green)
              : TextButton(onPressed: () => onRecordPayment(invoice), child: const Text('Record payment')),
        );
      },
    );
  }
}

class _CreateCustomerDialog extends StatefulWidget {
  const _CreateCustomerDialog();

  @override
  State<_CreateCustomerDialog> createState() => _CreateCustomerDialogState();
}

class _CreateCustomerDialogState extends State<_CreateCustomerDialog> {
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
      title: const Text('Add customer'),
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

class _NewInvoiceInput {
  _NewInvoiceInput({
    required this.customerId,
    required this.amountMinorUnits,
    required this.issueDate,
    required this.receivableAccountId,
    required this.revenueAccountId,
    this.dueDate,
  });
  final String customerId;
  final int amountMinorUnits;
  final String issueDate;
  final String receivableAccountId;
  final String revenueAccountId;
  final String? dueDate;
}

class _CreateInvoiceDialog extends StatefulWidget {
  const _CreateInvoiceDialog({required this.customers, required this.accounts, required this.currencyDecimals});
  final List<rust.CustomerSummary> customers;
  final List<rust.AccountSummary> accounts;
  final int currencyDecimals;

  @override
  State<_CreateInvoiceDialog> createState() => _CreateInvoiceDialogState();
}

class _CreateInvoiceDialogState extends State<_CreateInvoiceDialog> {
  final _formKey = GlobalKey<FormState>();
  final _amountController = TextEditingController();
  late final TextEditingController _issueDateController;
  final _dueDateController = TextEditingController();
  String? _customerId;
  String? _receivableAccountId;
  String? _revenueAccountId;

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
      title: const Text('New invoice'),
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
              TextFormField(
                controller: _issueDateController,
                decoration: const InputDecoration(labelText: 'Issue date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              TextFormField(
                controller: _dueDateController,
                decoration: const InputDecoration(labelText: 'Due date (YYYY-MM-DD, optional)'),
              ),
              DropdownButtonFormField<String>(
                value: _receivableAccountId,
                decoration: const InputDecoration(labelText: 'Receivable account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _receivableAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _revenueAccountId,
                decoration: const InputDecoration(labelText: 'Revenue account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _revenueAccountId = value),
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
            Navigator.of(context).pop(_NewInvoiceInput(
              customerId: _customerId!,
              amountMinorUnits:
                  parseDollarsToMinorUnits(_amountController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              issueDate: _issueDateController.text.trim(),
              receivableAccountId: _receivableAccountId!,
              revenueAccountId: _revenueAccountId!,
              dueDate: _dueDateController.text.trim().isEmpty ? null : _dueDateController.text.trim(),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}
