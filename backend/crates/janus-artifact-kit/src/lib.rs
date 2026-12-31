//! What an agent makes a page with, and what looks a finished one over: the libraries a page loads from
//! `_lib/` with no network (`libs`), the guide with its starting pages (`guide`), the checks (`check`), and how they
//! read a page (`html`).
//! A page and its files go in as text and text comes out: nothing here knows of a session, a record
//! or a setting, so whatever publishes pages can use it.

pub mod check;
pub mod guide;
pub mod html;
pub mod libs;
