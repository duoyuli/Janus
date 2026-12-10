//! What Janus keeps in SQLite: the database (`db`), its data upgrades (`migrations`) and the
//! registered shape of every object it stores (`data_shape`).

pub(crate) mod data_shape;
pub(crate) mod db;
pub(crate) mod migrations;
