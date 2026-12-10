//! A status in a word or two and the colour it is drawn in, as every view sends it.

use crate::base::wire::wire_enum;
use serde::Serialize;

wire_enum! {
    /// The colour a status is drawn in; the text says the same.
    pub enum Tone {
        Gray = "gray",
        Blue = "blue",
        Green = "green",
        Amber = "amber",
        Red = "red",
        Violet = "violet",
    }
}

/// A status in a word or two, and its colour.
#[derive(Clone, Debug, Serialize)]
pub struct Pill {
    pub text: String,
    pub tone: Tone,
}
