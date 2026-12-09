//! Hardware-independent logic for the stoplight remote, unit-tested on the host.
//!
//! - [`ring`] turns touch-ring voltages into scroll steps and taps.
//! - [`battery`] turns battery voltage into a percentage, with charging and low-battery states.
//! - [`lights`] keeps track of the stoplights in range and picks the one to talk to.
//! - [`ui`] turns ring and button input into requests for that light, and decides what to show.
//!   Its menus list only what that light can do.

pub mod battery;
pub mod lights;
pub mod ring;
pub mod ui;
