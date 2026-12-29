import Testing

/// `just test-mac-window` selects this suite from the full VM run (`just test-mac`).
/// A test that puts a window on screen belongs in an `extension RealWindow` (`ConventionTests` checks it).
/// One at a time: they share which window is the key one.
@Suite(.serialized) struct RealWindow {}
