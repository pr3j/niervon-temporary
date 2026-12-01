import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../widgets/money_text.dart';

const _accountTypes = ['asset', 'liability', 'equity', 'revenue', 'expense'];

class AccountsScreen extends StatelessWidget {
  const AccountsScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Accounts')),
      body: ListenableBuilder(
        listenable: service,
        builder: (context, _) {
          final currency = service.activeEntity?.currency ?? 'USD';
          final currencyDecimals = service.activeEntity?.currencyDecimals ?? 2;
          if (service.accounts.isEmpty) {
            return const Center(child: Text('No accounts yet — add one to get started.'));
          }
          return ListView.builder(
            itemCount: service.accounts.length,
            itemBuilder: (context, index) {
              final account = service.accounts[index];
              return ListTile(
                title: Text(account.name),
                subtitle: Text('${account.code} · ${account.accountType}'),
                trailing: Text(
                  formatMinorUnits(account.balanceMinorUnits, currency, decimalDigits: currencyDecimals),
                  style: const TextStyle(fontWeight: FontWeight.w600),
                ),
              );
            },
          );
        },
      ),
      floatingActionButton: FloatingActionButton(
        onPressed: () => _createAccount(context),
        tooltip: 'Add account',
        child: const Icon(Icons.add),
      ),
    );
  }

  Future<void> _createAccount(BuildContext context) async {
    final result = await showDialog<_NewAccountInput>(
      context: context,
      builder: (_) => const _CreateAccountDialog(),
    );
    if (result == null) return;
    await service.createAccount(
      id: result.id,
      code: result.code,
      name: result.name,
      accountType: result.accountType,
    );
  }
}

class _NewAccountInput {
  _NewAccountInput({required this.id, required this.code, required this.name, required this.accountType});
  final String id;
  final String code;
  final String name;
  final String accountType;
}

class _CreateAccountDialog extends StatefulWidget {
  const _CreateAccountDialog();

  @override
  State<_CreateAccountDialog> createState() => _CreateAccountDialogState();
}

class _CreateAccountDialogState extends State<_CreateAccountDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _codeController = TextEditingController();
  String _accountType = 'asset';

  @override
  void dispose() {
    _nameController.dispose();
    _codeController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Add account'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextFormField(
              controller: _nameController,
              decoration: const InputDecoration(labelText: 'Name (e.g. Checking)'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
            ),
            TextFormField(
              controller: _codeController,
              decoration: const InputDecoration(labelText: 'Account code (e.g. 1010)'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
            ),
            DropdownButtonFormField<String>(
              value: _accountType,
              decoration: const InputDecoration(labelText: 'Type'),
              items: _accountTypes.map((t) => DropdownMenuItem(value: t, child: Text(t))).toList(),
              onChanged: (value) => setState(() => _accountType = value ?? _accountType),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(), child: const Text('Cancel')),
        FilledButton(
          onPressed: () {
            if (!_formKey.currentState!.validate()) return;
            final name = _nameController.text.trim();
            final id = '${name.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]+'), '-')}-${DateTime.now().millisecondsSinceEpoch}';
            Navigator.of(context).pop(_NewAccountInput(
              id: id,
              code: _codeController.text.trim(),
              name: name,
              accountType: _accountType,
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}
