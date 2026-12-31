//! What an agent makes a page with: the libraries a page loads from `_lib/` with no network (`libs`), and the
//! guide with its starting pages (`guide`).
//! Nothing here knows of a session, a record
//! or a setting, so whatever publishes pages can use it.

pub mod guide;
pub mod libs;
