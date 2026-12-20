//! What tests of the packages above need of the model and the service never asks: always compiled,
//! used only by tests (`testkit_is_used_only_by_tests`).

use crate::employee::seeds::EmployeeSeed;
use crate::seats::Seats;
use std::path::Path;
use std::sync::LazyLock;

/// How many of `seats` are taken now.
pub fn seats_taken(seats: &Seats) -> usize {
    seats.st.lock().unwrap().open
}

/// Today's default digital employees, as the service hands them to the kernel and the upgrade: read
/// from the files of `janus-assets` when a test first asks, not built in, so a change to one
/// rebuilds no test. Each is listed by its file name, in no particular order; a file whose id is not
/// its name, or that does not read, fails the test that asks.
pub fn default_employees() -> &'static [EmployeeSeed] {
    static DEFAULTS: LazyLock<Vec<EmployeeSeed>> = LazyLock::new(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../janus-assets/employees");
        let mut ids: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".md").map(str::to_owned))
            .collect();
        ids.sort();
        ids.iter()
            .map(|id| {
                let text = std::fs::read_to_string(dir.join(format!("{id}.md"))).unwrap();
                // Read once for the whole test process, like the bytes built into the service.
                let avatar: &'static [u8] = std::fs::read(dir.join(format!("{id}.png"))).unwrap().leak();
                let seed = EmployeeSeed::parse(&text, avatar).unwrap_or_else(|err| panic!("employees/{id}.md：{err}"));
                assert_eq!(&seed.file.id, id, "employees/{id}.md: the id is the file's name");
                seed
            })
            .collect()
    });
    &DEFAULTS
}
