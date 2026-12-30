#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(feature = "graph")]
pub mod auth;
pub mod calendar;
#[cfg(feature = "demo")]
pub mod demo;
#[cfg(feature = "graph")]
pub mod graph;
pub mod language;
#[cfg(feature = "demo")]
pub mod mailbox;
pub mod model;
#[cfg(all(windows, feature = "demo"))]
pub mod ui;

#[cfg(feature = "demo")]
pub mod html;
#[cfg(feature = "demo")]
pub mod options;
