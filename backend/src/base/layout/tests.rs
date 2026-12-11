//! The layout: what it recognizes.

use super::*;
use crate::agent::record::{RecordKind, SoloKind};
use crate::base::testkit::{resolved_dir, write};

/// Only outputs are served and only stored attachments are sent; a path that leads out does
/// not count, and anything at the top of the home outside `TOP` is someone else's.
#[test]
fn it_recognizes_only_what_janus_stored() {
    let home = resolved_dir("layout-recognize");
    let layout = Layout::new(&home);
    let run = layout.record(RecordKind::Goal, "r1");
    let report = run.outputs("T1").join("T1-a1-report.md");
    let image = layout.record(RecordKind::Solo(SoloKind::Chat), "c1").attachments().join("1.png");
    write(&report, "done");
    write(&image, "png");
    write(&layout.db(), "");
    assert!(layout.is_output(&report));
    let whole = run.changes().join("run-0123456789ab.diff");
    write(&whole, "diff");
    assert!(layout.is_output(&whole), "the whole run's diff");
    assert!(!layout.is_output(&run.changes().join("../../../../janus.db")));
    assert!(!layout.is_output(&layout.db()), "the database is not an output");
    assert!(!layout.is_output(&run.outputs("T1").join("../../../../janus.db")));
    assert!(layout.is_attachment(&image) && !layout.is_attachment(&report));
    write(&home.join("signing/cert.pem"), "");
    write(&home.join(".DS_Store"), "");
    assert_eq!(layout.foreign(), ["signing"]);
    let _ = std::fs::remove_dir_all(&home);
}
