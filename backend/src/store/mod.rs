//! The queries of what Janus keeps in SQLite (`db`), on the database of `janus_store`; its data
//! upgrades are `janus_migrations`. The registered shape of every object it stores is the
//! composition root's (`app::data_shape`): it names the features' types, which this layer does not
//! know.

pub(crate) mod db;
#[cfg(test)]
mod tests;
