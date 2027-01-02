//! For tests of other packages that run a script end to end.

use std::path::PathBuf;

/// The helper `cargo test` builds (`target/debug/janus-code-mode`), for tests that run scripts.
pub fn helper() -> PathBuf {
    janus_base::testkit::built(&super::file_name())
}
