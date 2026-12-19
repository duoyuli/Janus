//! Where a record keeps its files: what is an output and what an attachment.

use super::*;
use janus_base::layout::Layout;
use janus_base::testkit::{resolved_dir, write};

/// Only outputs are served and only stored attachments are sent; a path that leads out does
/// not count.
#[test]
fn it_recognizes_only_what_janus_stored() {
    let home = resolved_dir("layout-recognize");
    let layout = Layout::new(&home);
    let run = RecordKind::Goal.dirs(&layout, "r1");
    let report = run.outputs("T1").join("T1-a1-report.md");
    let image = RecordKind::Solo(SoloKind::Chat).dirs(&layout, "c1").attachments().join("1.png");
    write(&report, "done");
    write(&image, "png");
    write(&layout.db(), "");
    assert!(is_output(&layout, &report));
    let whole = run.changes().join("run-0123456789ab.diff");
    write(&whole, "diff");
    assert!(is_output(&layout, &whole), "the whole run's diff");
    assert!(!is_output(&layout, &run.changes().join("../../../../janus.db")));
    assert!(!is_output(&layout, &layout.db()), "the database is not an output");
    assert!(!is_output(&layout, &run.outputs("T1").join("../../../../janus.db")));
    assert!(is_attachment(&layout, &image) && !is_attachment(&layout, &report));
    let _ = std::fs::remove_dir_all(&home);
}
