import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import '../utils.dart';
import '../widgets/money_text.dart';

/// One list, not tabs — unlike Customers/Invoices or Vendors/Bills,
/// there's no separate *stored* list of past payroll runs to browse
/// (`run_payroll_for_employee` returns a `PayrollResultSummary` once,
/// it isn't saved anywhere as a queryable record — see that method's own
/// doc comment on why it looks the employee up by id rather than taking
/// loose figures). So "run payroll" is an action on an employee, not a
/// second tab of history.
class EmployeesPayrollScreen extends StatelessWidget {
  const EmployeesPayrollScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Employees & Payroll')),
      body: ListenableBuilder(
        listenable: service,
        builder: (context, _) {
          if (service.employees.isEmpty) {
            return const Center(child: Text('No employees yet.'));
          }
          final currency = service.activeEntity?.currency ?? 'USD';
          final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
          return ListView.builder(
            itemCount: service.employees.length,
            itemBuilder: (context, index) {
              final employee = service.employees[index];
              return ListTile(
                leading: const Icon(Icons.badge_outlined),
                title: Text(employee.name),
                subtitle: Text(
                  '${employee.position ?? 'No position set'} · '
                  '${formatMinorUnits(employee.salaryMinorUnits, currency, decimalDigits: currencyDecimals)} · '
                  '${(employee.taxRateBps / 100).toStringAsFixed(2)}% tax',
                ),
                trailing: FilledButton.tonal(
                  onPressed: () => _runPayroll(context, employee),
                  child: const Text('Run payroll'),
                ),
              );
            },
          );
        },
      ),
      floatingActionButton: FloatingActionButton(
        onPressed: () => _createEmployee(context),
        tooltip: 'Add employee',
        child: const Icon(Icons.add),
      ),
    );
  }

  Future<void> _createEmployee(BuildContext context) async {
    final result = await showDialog<_NewEmployeeInput>(
      context: context,
      builder: (_) => _CreateEmployeeDialog(currencyDecimals: service.activeEntity?.currencyDecimals ?? 2),
    );
    if (result == null) return;
    await service.createEmployee(
      id: slugify(result.name),
      name: result.name,
      salaryMinorUnits: result.salaryMinorUnits,
      taxRateBps: result.taxRateBps,
      position: result.position,
    );
  }

  Future<void> _runPayroll(BuildContext context, rust.EmployeeSummary employee) async {
    if (service.accounts.length < 3) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Running payroll needs at least 3 accounts: expense, cash, and tax payable.')),
      );
      return;
    }
    final result = await showDialog<_RunPayrollInput>(
      context: context,
      builder: (_) => _RunPayrollDialog(employee: employee, accounts: service.accounts),
    );
    if (result == null) return;
    final payrollResult = await service.runPayrollForEmployee(
      employeeId: employee.id,
      payrollId: 'payroll-${DateTime.now().millisecondsSinceEpoch}',
      date: result.date,
      salaryExpenseAccountId: result.salaryExpenseAccountId,
      cashAccountId: result.cashAccountId,
      taxPayableAccountId: result.taxPayableAccountId,
    );
    if (payrollResult == null || !context.mounted) return;
    final currency = service.activeEntity?.currency ?? 'USD';
    final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(
      content: Text(
        'Paid ${employee.name}: net '
        '${formatMinorUnits(payrollResult.netPayMinorUnits, currency, decimalDigits: currencyDecimals)} '
        '(gross ${formatMinorUnits(payrollResult.grossPayMinorUnits, currency, decimalDigits: currencyDecimals)}, '
        'tax withheld ${formatMinorUnits(payrollResult.taxWithheldMinorUnits, currency, decimalDigits: currencyDecimals)})',
      ),
    ));
  }
}

class _NewEmployeeInput {
  _NewEmployeeInput({required this.name, required this.salaryMinorUnits, required this.taxRateBps, this.position});
  final String name;
  final int salaryMinorUnits;
  final int taxRateBps;
  final String? position;
}

class _CreateEmployeeDialog extends StatefulWidget {
  const _CreateEmployeeDialog({required this.currencyDecimals});
  final int currencyDecimals;

  @override
  State<_CreateEmployeeDialog> createState() => _CreateEmployeeDialogState();
}

class _CreateEmployeeDialogState extends State<_CreateEmployeeDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _positionController = TextEditingController();
  final _salaryController = TextEditingController();
  final _taxRateController = TextEditingController();

  @override
  void dispose() {
    _nameController.dispose();
    _positionController.dispose();
    _salaryController.dispose();
    _taxRateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Add employee'),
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
                controller: _positionController,
                decoration: const InputDecoration(labelText: 'Position (optional)'),
              ),
              TextFormField(
                controller: _salaryController,
                decoration: const InputDecoration(labelText: 'Salary per pay period', prefixText: r'$'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null ||
                        parseDollarsToMinorUnits(value, decimalDigits: widget.currencyDecimals) == null)
                    ? 'Enter a valid amount'
                    : null,
              ),
              TextFormField(
                controller: _taxRateController,
                decoration: const InputDecoration(labelText: 'Tax withholding rate (%)'),
                keyboardType: const TextInputType.numberWithOptions(decimal: true),
                validator: (value) => (value == null || double.tryParse(value.trim()) == null)
                    ? 'Enter a valid percentage'
                    : null,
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
            final ratePercent = double.parse(_taxRateController.text.trim());
            Navigator.of(context).pop(_NewEmployeeInput(
              name: _nameController.text.trim(),
              salaryMinorUnits:
                  parseDollarsToMinorUnits(_salaryController.text, decimalDigits: widget.currencyDecimals)!.abs(),
              taxRateBps: (ratePercent * 100).round(),
              position: _positionController.text.trim().isEmpty ? null : _positionController.text.trim(),
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}

class _RunPayrollInput {
  _RunPayrollInput({
    required this.date,
    required this.salaryExpenseAccountId,
    required this.cashAccountId,
    required this.taxPayableAccountId,
  });
  final String date;
  final String salaryExpenseAccountId;
  final String cashAccountId;
  final String taxPayableAccountId;
}

class _RunPayrollDialog extends StatefulWidget {
  const _RunPayrollDialog({required this.employee, required this.accounts});
  final rust.EmployeeSummary employee;
  final List<rust.AccountSummary> accounts;

  @override
  State<_RunPayrollDialog> createState() => _RunPayrollDialogState();
}

class _RunPayrollDialogState extends State<_RunPayrollDialog> {
  final _formKey = GlobalKey<FormState>();
  late final TextEditingController _dateController;
  String? _salaryExpenseAccountId;
  String? _cashAccountId;
  String? _taxPayableAccountId;

  @override
  void initState() {
    super.initState();
    _dateController = TextEditingController(text: todayIso());
  }

  @override
  void dispose() {
    _dateController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: Text('Run payroll for ${widget.employee.name}'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _dateController,
                decoration: const InputDecoration(labelText: 'Pay date (YYYY-MM-DD)'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _salaryExpenseAccountId,
                decoration: const InputDecoration(labelText: 'Salary expense account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _salaryExpenseAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _cashAccountId,
                decoration: const InputDecoration(labelText: 'Cash account (paid from)'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _cashAccountId = value),
                validator: (value) => value == null ? 'Required' : null,
              ),
              DropdownButtonFormField<String>(
                value: _taxPayableAccountId,
                decoration: const InputDecoration(labelText: 'Tax payable account'),
                items: widget.accounts.map((a) => DropdownMenuItem(value: a.id, child: Text(a.name))).toList(),
                onChanged: (value) => setState(() => _taxPayableAccountId = value),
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
            Navigator.of(context).pop(_RunPayrollInput(
              date: _dateController.text.trim(),
              salaryExpenseAccountId: _salaryExpenseAccountId!,
              cashAccountId: _cashAccountId!,
              taxPayableAccountId: _taxPayableAccountId!,
            ));
          },
          child: const Text('Run'),
        ),
      ],
    );
  }
}
