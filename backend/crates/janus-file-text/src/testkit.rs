//! For tests of other packages that read a file end to end.

use std::path::PathBuf;

/// The helper `cargo test` builds (`target/debug/janus-file-text`).
pub fn helper() -> PathBuf {
    janus_base::testkit::built(&super::file_name())
}
