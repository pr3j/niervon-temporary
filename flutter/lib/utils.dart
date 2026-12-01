/// Small helpers shared across screens that create their own ids and
/// default dates — factored out here rather than copied per screen, the
/// same reasoning as `parseDollarsToMinorUnits` in `widgets/money_text.dart`.
library;

/// A simple, readable id derived from a name and the current time. Real
/// id generation (collision handling, editing an id later) is a real
/// product decision, not invented here — see `entity_selection_screen.dart`'s
/// original `_CreateEntityDialog`, where this pattern first appeared.
String slugify(String name) =>
    '${name.toLowerCase().replaceAll(RegExp(r'[^a-z0-9]+'), '-')}-${DateTime.now().millisecondsSinceEpoch}';

/// Today's date as `YYYY-MM-DD`, matching the plain date-string
/// convention every `niervon-api` date parameter expects.
String todayIso() {
  final now = DateTime.now();
  return '${now.year.toString().padLeft(4, '0')}-${now.month.toString().padLeft(2, '0')}-${now.day.toString().padLeft(2, '0')}';
}
