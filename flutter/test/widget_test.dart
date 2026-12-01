// Smoke check for the app widget.
//
// A full `pumpWidget(NiervonApp(...))` builds EntitySelectionScreen,
// whose state calls into the generated Rust bridge (RustLib) — loading
// that native library in the host test harness is its own setup step,
// so this test stays at the widget-construction level.

import 'package:flutter_test/flutter_test.dart';
import 'package:niervon/main.dart';
import 'package:niervon/services/niervon_service.dart';

void main() {
  test('app widget is constructible', () {
    // The only thing the app type guarantees by existence is that it
    // takes a service; constructing it must not touch Rust, screens, or
    // plugins.
    expect(NiervonApp(service: NiervonService()), isNotNull);
  });
}
