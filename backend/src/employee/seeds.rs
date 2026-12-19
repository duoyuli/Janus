//! The default digital employees built into Janus (`janus_assets::EMPLOYEE_FILES`), read once.
//! Only data: creating and updating the employees from them is `sync_seeds`'s.

use janus_model::employee::seeds::EmployeeSeed;

pub(crate) static SEEDS: std::sync::LazyLock<Vec<EmployeeSeed>> =
    std::sync::LazyLock::new(|| EmployeeSeed::all(janus_assets::EMPLOYEE_FILES));
