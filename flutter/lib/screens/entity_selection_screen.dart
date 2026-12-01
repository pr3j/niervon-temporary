import 'package:flutter/material.dart';

import '../services/niervon_service.dart';
import '../src/rust/api.dart' as rust;
import 'dashboard_screen.dart';

/// The app's real front door — before anything else, pick which set of
/// books to open. See `niervon_core::Entity`'s doc comment for why this
/// screen exists at all rather than the app just opening "the" database:
/// each entity here is a genuinely separate file, not a switchable view
/// over shared data.
class EntitySelectionScreen extends StatefulWidget {
  const EntitySelectionScreen({super.key, required this.service});

  final NiervonService service;

  @override
  State<EntitySelectionScreen> createState() => _EntitySelectionScreenState();
}

class _EntitySelectionScreenState extends State<EntitySelectionScreen> {
  late Future<List<rust.EntitySummary>> _entitiesFuture;

  @override
  void initState() {
    super.initState();
    _entitiesFuture = widget.service.listEntities();
  }

  void _refresh() {
    setState(() {
      _entitiesFuture = widget.service.listEntities();
    });
  }

  Future<void> _openEntity(rust.EntitySummary entity) async {
    await widget.service.openEntity(entity);
    if (!mounted) return;
    Navigator.of(context).push(
      MaterialPageRoute(builder: (_) => DashboardScreen(service: widget.service)),
    );
  }

  Future<void> _createEntity() async {
    final result = await showDialog<_NewEntityInput>(
      context: context,
      builder: (_) => const _CreateEntityDialog(),
    );
    if (result == null) return;

    final entity = await widget.service.createEntity(
      id: result.id,
      name: result.name,
      currencyCode: result.currencyCode,
      fiscalYearStart: result.fiscalYearStart,
    );
    _refresh();
    if (!mounted) return;
    await _openEntity(entity);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Niervon')),
      body: FutureBuilder<List<rust.EntitySummary>>(
        future: _entitiesFuture,
        builder: (context, snapshot) {
          if (snapshot.connectionState != ConnectionState.done) {
            return const Center(child: CircularProgressIndicator());
          }
          if (snapshot.hasError) {
            return Center(child: Text('Could not load entities: ${snapshot.error}'));
          }
          final entities = snapshot.data ?? const [];
          if (entities.isEmpty) {
            return Center(
              child: Padding(
                padding: const EdgeInsets.all(24),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Text('No books yet — create your first one to get started.'),
                    const SizedBox(height: 16),
                    FilledButton(onPressed: _createEntity, child: const Text('Create a book')),
                  ],
                ),
              ),
            );
          }
          return ListView.builder(
            itemCount: entities.length,
            itemBuilder: (context, index) {
              final entity = entities[index];
              return ListTile(
                title: Text(entity.name),
                subtitle: Text('${entity.currency} · fiscal year starts ${entity.fiscalYearStart}'),
                onTap: () => _openEntity(entity),
              );
            },
          );
        },
      ),
      floatingActionButton: FloatingActionButton(
        onPressed: _createEntity,
        tooltip: 'Create a new book',
        child: const Icon(Icons.add),
      ),
    );
  }
}

class _NewEntityInput {
  _NewEntityInput({required this.id, required this.name, required this.currencyCode, required this.fiscalYearStart});
  final String id;
  final String name;
  final String currencyCode;
  final String fiscalYearStart;
}

class _CreateEntityDialog extends StatefulWidget {
  const _CreateEntityDialog();

  @override
  State<_CreateEntityDialog> createState() => _CreateEntityDialogState();
}

class _CreateEntityDialogState extends State<_CreateEntityDialog> {
  final _formKey = GlobalKey<FormState>();
  final _nameController = TextEditingController();
  final _currencyController = TextEditingController(text: 'USD');
  final _fiscalYearController = TextEditingController(text: '${DateTime.now().year}-01-01');

  @override
  void dispose() {
    _nameController.dispose();
    _currencyController.dispose();
    _fiscalYearController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Create a book'),
      content: Form(
        key: _formKey,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextFormField(
              controller: _nameController,
              decoration: const InputDecoration(labelText: 'Name (e.g. Personal, My Business)'),
              validator: (value) => (value == null || value.trim().isEmpty) ? 'Required' : null,
            ),
            TextFormField(
              controller: _currencyController,
              decoration: const InputDecoration(labelText: 'Currency code (e.g. USD)'),
              textCapitalization: TextCapitalization.characters,
              maxLength: 3,
              validator: (value) => (value == null || value.trim().length != 3) ? 'Enter a 3-letter code' : null,
            ),
            TextFormField(
              controller: _fiscalYearController,
              decoration: const InputDecoration(labelText: 'Fiscal year start (YYYY-MM-DD)'),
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
            // A simple, readable id derived from the name and current
            // time — real id generation (collision handling, editing an
            // entity's id later) is exactly the kind of thing that needs
            // a moment's real product thought, not invented here.
            final id = '${_nameController.text.trim().toLowerCase().replaceAll(RegExp(r'[^a-z0-9]+'), '-')}-${DateTime.now().millisecondsSinceEpoch}';
            Navigator.of(context).pop(_NewEntityInput(
              id: id,
              name: _nameController.text.trim(),
              currencyCode: _currencyController.text.trim().toUpperCase(),
              fiscalYearStart: _fiscalYearController.text.trim(),
            ));
          },
          child: const Text('Create'),
        ),
      ],
    );
  }
}
