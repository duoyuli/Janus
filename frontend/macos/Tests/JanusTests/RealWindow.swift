import Testing

/// The tests that put a window on the screen. They run in a virtual machine (`just test-mac-window`,
/// frontend/macos/e2e/window_tests.py), so none opens on the desktop of whoever runs the tests, and
/// `just test-mac` leaves them out; CI runs them with the rest. A test that orders a window in belongs
/// here, in an `extension RealWindow` (`ConventionTests` checks it).
@Suite struct RealWindow {}
