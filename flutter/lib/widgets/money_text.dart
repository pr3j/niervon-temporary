import 'package:intl/intl.dart';

/// Formats an amount in minor units (cents, or the relevant currency's
/// smallest unit — see `niervon-api`'s own doc comment on why every
/// amount crosses the bridge this way) as a human-readable string.
/// `decimalDigits` should come from the active entity's
/// `EntitySummary.currencyDecimals` (2 for USD, 0 for JPY, 3 for KWD,
/// ...) rather than being assumed — this used to hardcode 2 for every
/// currency until `currency_decimals` was added to `EntitySummary` on
/// the Rust side specifically to close that gap; see that field's own
/// doc comment. Defaults to 2 only for call sites that genuinely have
/// no entity context yet (there shouldn't be many).
String formatMinorUnits(int minorUnits, String currencyCode, {int decimalDigits = 2}) {
  final divisor = _pow10(decimalDigits);
  final amount = minorUnits / divisor;
  final format = NumberFormat.currency(name: currencyCode, decimalDigits: decimalDigits);
  return format.format(amount);
}

int _pow10(int exponent) {
  var result = 1;
  for (var i = 0; i < exponent; i++) {
    result *= 10;
  }
  return result;
}

/// A plain, editable decimal string for pre-filling a `TextFormField`
/// with a starting amount (e.g. `"19.99"`, or `"1234"` for a
/// zero-decimal currency) — like `formatMinorUnits` but without a
/// currency symbol or thousands grouping, neither of which belongs in
/// an editable field's default text. Uses integer division/modulo
/// rather than a float divide, for the same reason
/// `parseDollarsToMinorUnits`'s own doc comment gives for avoiding
/// float arithmetic elsewhere in this app. Assumes a non-negative
/// `minorUnits`, which is true of every call site that needs this
/// (prefilling a payment amount or an account balance) — not general
/// enough to also handle a negative prefill correctly.
String minorUnitsToEditableString(int minorUnits, int decimalDigits) {
  if (decimalDigits == 0) return '$minorUnits';
  final divisor = _pow10(decimalDigits);
  final whole = minorUnits ~/ divisor;
  final fraction = (minorUnits % divisor).abs();
  return '$whole.${fraction.toString().padLeft(decimalDigits, '0')}';
}

/// Parses a plain decimal text field (e.g. `"19.99"`, `"-5"`, or
/// `"1234"` for a zero-decimal currency) into minor units as an integer
/// — never via a float multiply, since `double.parse('19.99') * 100` can
/// land on `1998.9999999999998` for some inputs, exactly the class of
/// bug `niervon_core::Money` exists to rule out everywhere else in this
/// project. Originally written inline in `AddTransactionScreen`;
/// factored out here once several other screens needed the same logic,
/// so there's one place to get it right rather than several copies that
/// could quietly drift apart. Returns `null` if `raw` isn't parseable as
/// a plain decimal for the given `decimalDigits` — callers should
/// validate the field before calling this, but this is defensive rather
/// than assuming a caller always will.
///
/// `decimalDigits` should come from the active entity's
/// `EntitySummary.currencyDecimals`, same as `formatMinorUnits` — fixed
/// to actually take this parameter (previously always assumed 2, an
/// asymmetry with `formatMinorUnits` this function's own doc comment
/// used to flag explicitly; every call site across every dialog in the
/// app now threads `currencyDecimals` through rather than a handful
/// being fixed and the rest left inconsistent). For a zero-decimal
/// currency (`decimalDigits == 0`), a typed fractional part is treated
/// as invalid input (returns `null`) rather than silently truncated —
/// silently dropping digits the person typed could hide a real mistake
/// (e.g. meaning a different currency's amount) more easily than a
/// validation message would. The same principle applies the other
/// direction too: typing *more* fractional digits than the currency
/// supports (e.g. `"12.345"` for a 2-decimal currency) is also rejected
/// rather than quietly kept to the first `decimalDigits` of them and the
/// rest dropped — this codebase's own reason for representing money as
/// integer minor units everywhere (see `niervon_core::Money`) is exactly
/// to avoid this class of silent precision loss, so the input side
/// shouldn't reintroduce it.
int? parseDollarsToMinorUnits(String raw, {int decimalDigits = 2}) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty) return null;
  final negative = trimmed.startsWith('-');
  final unsigned = negative ? trimmed.substring(1) : trimmed;
  final parts = unsigned.split('.');
  if (parts.length > 2) return null;
  final wholeText = parts[0].isEmpty ? '0' : parts[0];
  final wholePart = int.tryParse(wholeText);
  if (wholePart == null) return null;

  var fractionalPart = 0;
  if (parts.length > 1 && parts[1].isNotEmpty) {
    if (decimalDigits == 0) return null; // a fraction was typed for a currency that has none
    if (parts[1].length > decimalDigits) return null; // more precision than this currency supports
    final fractionalText = parts[1].padRight(decimalDigits, '0');
    final parsed = int.tryParse(fractionalText);
    if (parsed == null) return null;
    fractionalPart = parsed;
  }

  final minorUnits = wholePart * _pow10(decimalDigits) + fractionalPart;
  return negative ? -minorUnits : minorUnits;
}
