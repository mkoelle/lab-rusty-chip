//! Hardware-independent logic for the 3D-printed RGB stoplight lamp, a second stoplight
//! alongside the mains-powered one. See `projects/stoplight_lamp`.
//!
//! - [`show`]: the lamp's modes, the signal modes plus color modes, as one color per lens.
//! - [`pixels`]: which WS2812B pixels sit behind which lens, their colors and a current limit.
//! - [`button`]: one button that tells a short press from a long one.
//! - [`follow`]: which stoplight to copy in [`Mode::Mirror`](stoplight_logic::modes::Mode::Mirror),
//!   and going dark when it stops talking.
//!
//! `no_std`, like `stoplight-logic`, and unit-tested on the host (`mise run test`).
#![cfg_attr(not(test), no_std)]

pub mod button;
pub mod follow;
pub mod music;
pub mod pixels;
pub mod show;
