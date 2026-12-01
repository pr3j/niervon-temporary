# Bridging niervon-api into this Flutter app

## What's real here, and what isn't yet

Everything in `lib/` that is **not** under `lib/src/rust/` is real,
hand-written Dart application code: screens, navigation, simple state
management. It was written without a Flutter/Dart toolchain available to
compile or run it against — treat it as a careful first draft, not
something that's been verified the way every line of the Rust workspace
in this repository has (every Rust crate here has real `cargo test`
coverage; this Flutter app has none yet, because there was no Flutter
SDK available to run it with).

What does **not** exist yet, anywhere in this repository: the generated
bridge code (`lib/src/rust/...`) that this app's screens import to
actually call into `niervon-api`. `flutter_rust_bridge_codegen` produces
that from the plain Rust functions in `../../api/src/lib.rs` — it has
to be run on a machine that has the Flutter SDK, a working Rust
toolchain new enough for `flutter_rust_bridge_codegen` itself (newer
than what was available in the sandbox this was built in), and this
project's actual dependencies resolved.

This file is what a real machine needs to do to make the imports in
`lib/main.dart` and `lib/screens/*.dart` resolve to real, generated
code instead of a stub.

## Steps

1. **Install prerequisites** (if you don't have them already):
   - Flutter SDK (stable channel) — https://docs.flutter.dev/get-started/install
   - Rust (stable, via rustup — not an old distro-packaged Rust; this
     needs a reasonably current toolchain)
   - `flutter_rust_bridge_codegen`:
     ```
     cargo install flutter_rust_bridge_codegen
     ```

2. **Check the codegen tool's version and match it in `pubspec.yaml`**:
   ```
   flutter_rust_bridge_codegen --version
   ```
   Whatever that prints, set the exact same version (not just a `^`
   range) for `flutter_rust_bridge:` in `pubspec.yaml` before
   generating — a mismatch here is the single most common
   flutter_rust_bridge setup failure.

3. **Generate the bridge**, run from this directory (`mobile/flutter/`):
   ```
   flutter_rust_bridge_codegen generate \
     --rust-input ../../api/src/lib.rs \
     --rust-root ../../api \
     --dart-output lib/src/rust
   ```
   This reads every `pub fn` and `pub struct`/`pub enum` in
   `niervon-api` (see that crate's own module doc comment — it's
   deliberately kept to plain, flat, `flutter_rust_bridge`-friendly
   signatures for exactly this step) and produces:
   - `lib/src/rust/api.dart` — typed Dart functions and classes
     mirroring `niervon-api`'s public surface (`EntitySummary`,
     `AccountSummary`, `NiervonSession`, etc.)
   - `lib/src/rust/frb_generated.dart` — the actual FFI glue
   - A `rust/` Cargo project embedded in this Flutter project that
     builds `niervon-api` (and transitively `niervon-core` +
     `niervon-storage`) for each target platform

4. **Run `flutter pub get`**, then build normally:
   ```
   flutter pub get
   flutter run
   ```

## After generation, a few things worth checking by hand

- `NiervonSession` in `niervon-api` is a plain Rust struct with `&self`/
  `&mut self` methods — `flutter_rust_bridge_codegen` should generate it
  as an opaque Dart class you construct once via `NiervonSession.open(...)`
  and call methods on. If it instead generates free functions taking a
  session handle, the calls in `lib/services/niervon_service.dart` will
  need the object-call syntax adjusted to match — the codegen tool's
  exact output shape for stateful Rust structs has changed across
  versions.
- `RuleCondition` (used by `create_account_balance_rule`'s underlying
  type and returned inside `Rule` from `list_rules`) is a Rust enum with
  struct-like variants — confirm it generated as a sealed Dart class
  hierarchy (the normal `flutter_rust_bridge` output for this shape) and
  adjust any `switch` on it in the UI accordingly.
- All money in this API crosses the bridge as `int` minor units (cents,
  or the relevant currency's smallest unit), never as a floating-point
  amount — see `niervon-api`'s own doc comment for why. Format for
  display in Dart (divide by `10^decimals` for the currency), don't
  silently pass minor units to a widget expecting dollars.
