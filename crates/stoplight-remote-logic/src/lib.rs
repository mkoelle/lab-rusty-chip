//! Hardware-independent logic for the stoplight remote, unit-tested on the host.
//!
//! - [`ring`] turns touch-ring voltages into scroll steps and taps.
//! - [`battery`] turns battery voltage into a percentage, with charging and low-battery states.
//! - [`ui`] turns ring and button input into requests for the controller, and decides what to show.

pub mod battery;
pub mod ring;
pub mod ui;
