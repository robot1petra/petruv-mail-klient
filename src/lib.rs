#![deny(unsafe_op_in_unsafe_fn)]
pub mod auth;
pub mod calendar;
pub mod connection;
#[cfg(windows)]
mod credentials;
pub mod demo;
pub mod graph;
pub mod language;
pub mod mailbox;
pub mod model;
#[cfg(windows)]
pub mod ui;

pub mod html;
#[cfg(any(test, windows))]
mod inline;
#[cfg(windows)]
pub mod isolated;
pub mod options;

pub mod inspection;
