import 'package:flutter/material.dart';

import '../services/niervon_service.dart';

const _documentTypes = [
  'receipt',
  'invoice',
  'contract',
  'warranty',
  'loan_agreement',
  'tax_document',
  'bank_statement',
  'asset_document',
  'business_document',
  'other',
];

/// Metadata only, matching `niervon_core::Document`'s own scope (see
/// `niervon-api`'s `create_document` doc comment) — `filePath` is a
/// plain text reference to wherever the file actually lives, not a
/// file upload. Building real file-picker integration (platform file
/// dialogs, actual bytes moving anywhere) is a separate, larger piece
/// of work this screen doesn't attempt; the field is a text field on
/// purpose, not an oversight.
class DocumentsScreen extends StatelessWidget {
  const DocumentsScreen({super.key, required this.service});

  final NiervonService service;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Documents')),
      body: ListenableBuilder(
        listenable: service,
        builder: (context, _) {
          if (service.documents.isEmpty) {
            return const Center(child: Text('No documents linked yet.'));
          }
          return ListView.builder(
            itemCount: service.documents.length,
            itemBuilder: (context, index) {
              final document = service.documents[index];
              return ListTile(
                leading: Icon(_iconFor(document.documentType)),
                title: Text(document.title),
                subtitle: Text(
                  document.linkedEntityType != null
                      ? '${document.documentType.replaceAll('_', ' ')} · linked to ${document.linkedEntityType}'
                      : document.documentType.replaceAll('_', ' '),
                ),
              );
            },
          );
        },
      ),
      floatingActionButton: FloatingActionButton(
        onPressed: () => _createDocument(context),
        tooltip: 'Add document',
        child: const Icon(Icons.add),
      ),
    );
  }

  IconData _iconFor(String documentType) => switch (documentType) {
        'receipt' => Icons.receipt_outlined,
        'invoice' => Icons.request_page_outlined,
        'contract' => Icons.description_outlined,
        'warranty' => Icons.verified_outlined,
        'loan_agreement' => Icons.request_quote_outlined,
        'tax_document' => Icons.account_balance_outlined,
        'bank_statement' => Icons.account_balance_wallet_outlined,
        'asset_document' => Icons.inventory_2_outlined,
        'business_document' => Icons.business_center_outlined,
        _ => Icons.insert_drive_file_outlined,
      };

  Future<void> _createDocument(BuildContext context) async {
    final result = await showDialog<_NewDocumentInput>(context: context, builder: (_) => const _CreateDocumentDialog());
    if (result == null) return;
    await service.createDocument(
      id: 'doc-${DateTime.now().millisecondsSinceEpoch}',
      title: result.title,
      documentType: result.documentType,
      filePath: result.filePath,
      linkedEntityType: result.linkedEntityType,
      linkedEntityId: result.linkedEntityId,
    );
  }
}

class _NewDocumentInput {
  _NewDocumentInput({
    required this.title,
    required this.documentType,
    required this.filePath,
    this.linkedEntityType,
    this.linkedEntityId,
  });
  final String title;
  final String documentType;
  final String filePath;
  final String? linkedEntityType;
  final String? linkedEntityId;
}

class _CreateDocumentDialog extends StatefulWidget {
  const _CreateDocumentDialog();

  @override
  State<_CreateDocumentDialog> createState() => _CreateDocumentDialogState();
}

class _CreateDocumentDialogState extends State<_CreateDocumentDialog> {
  final _formKey = GlobalKey<FormState>();
  final _titleController = TextEditingController();
  final _filePathController = TextEditingController();
  final _linkedTypeController = TextEditingController();
  final _linkedIdController = TextEditingController();
  String _documentType = 'other';

  @override
  void dispose() {
    _titleController.dispose();
    _filePathController.dispose();
    _linkedTypeController.dispose();
    _linkedIdController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Add document'),
      content: Form(
        key: _formKey,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextFormField(
                controller: _titleController,
                decoration: const InputDecoration(labelText: 'Title'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
                autofocus: true,
              ),
              DropdownButtonFormField<String>(
                value: _documentType,
                decoration: const InputDecoration(labelText: 'Type'),
                items: _documentTypes
                    .map((t) => DropdownMenuItem(value: t, child: Text(t.replaceAll('_', ' '))))
                    .toList(),
                onChanged: (value) => setState(() => _documentType = value ?? _documentType),
              ),
              TextFormField(
                controller: _filePathController,
                decoration: const InputDecoration(labelText: 'File path or reference'),
                validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
              ),
              const SizedBox(height: 8),
              const Align(
                alignment: Alignment.centerLeft,
                child: Text('Link to a record (optional — fill both or leave both blank)', style: TextStyle(fontSize: 12)),
              ),
              TextFormField(
                controller: _linkedTypeController,
                decoration: const InputDecoration(labelText: 'Linked record type (e.g. "transaction")'),
              ),
              TextFormField(
                controller: _linkedIdController,
                decoration: const InputDecoration(labelText: 'Linked record id'),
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
            final linkedType = _linkedTypeController.text.trim();
            final linkedId = _linkedIdController.text.trim();
            // Mirrors `create_document`'s own "both or neither" rule --
            // checked here too so the dialog surfaces a clear message
            // instead of relying solely on the Rust side to reject it.
            if (linkedType.isEmpty != linkedId.isEmpty) {
              ScaffoldMessenger.of(context).showSnackBar(
                const SnackBar(content: Text('Fill in both the linked record type and id, or leave both blank.')),
              );
              return;
            }
            Navigator.of(context).pop(_NewDocumentInput(
              title: _titleController.text.trim(),
              documentType: _documentType,
              filePath: _filePathController.text.trim(),
              linkedEntityType: linkedType.isEmpty ? null : linkedType,
              linkedEntityId: linkedId.isEmpty ? null : linkedId,
            ));
          },
          child: const Text('Add'),
        ),
      ],
    );
  }
}
