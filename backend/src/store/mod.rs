//! What Janus keeps in SQLite: the database (`db`) and its data upgrades (`migrations`). The
//! registered shape of every object it stores is the composition root's (`app::data_shape`):
//! it names the features' types, which this layer does not know.

pub(crate) mod db;
pub(crate) mod migrations;
