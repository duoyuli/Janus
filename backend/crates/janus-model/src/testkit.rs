//! What tests of the packages above need of the model and the service never asks: always compiled,
//! used only by tests (`testkit_is_used_only_by_tests`).

use crate::seats::Seats;

/// How many of `seats` are taken now.
pub fn seats_taken(seats: &Seats) -> usize {
    seats.st.lock().unwrap().open
}
