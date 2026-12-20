//! What tests of the Solos, and of the service above them, share: a test database that checks
//! the Loops it stores as well as the library's setup objects, and a look at a Loop's clock. Always
//! compiled, used only by tests (`testkit_is_used_only_by_tests`).

use crate::Solos;
use crate::loops::LoopDef;
use janus_base::layout::Layout;
use janus_store::ConfigKind;
use janus_store::shape::round_trip;
use serde_json::Value;

/// What is wrong with a stored object of `kind`, as far as the Solos and the parts below know its
/// shape: a Loop read back as its struct, the rest as the library checks them.
pub fn check(kind: ConfigKind, data: &Value) -> Vec<String> {
    match kind {
        ConfigKind::Loop => round_trip::<LoopDef>(data),
        _ => janus_library::shape::check(kind, data),
    }
}

/// The database of `layout` for a test (`janus_store::testkit::db`), checking every setup object
/// written (`check`).
pub fn db(layout: &Layout) -> janus_store::Db {
    janus_store::testkit::db(layout, check)
}

/// `f` of whether Loop `id` is awake, run while its clock is held: what changes with a wake's end
/// cannot change meanwhile.
pub fn with_loop_clock<T>(solos: &Solos, id: &str, f: impl FnOnce(bool) -> T) -> T {
    let timers = solos.loops.timers.lock().unwrap();
    f(timers.get(id).is_some_and(|t| t.wake.is_some()))
}
