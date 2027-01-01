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
pub mod phishing;
#[cfg(all(windows, feature = "phishing-cache"))]
mod private_cache;

pub mod inspection;

#[cfg(test)]
#[test]
fn browser_calls_use_the_windows_shell_execute_backend() {
    // Guard both halves of the integration without opening a browser in tests.
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.lines().any(|line| line.starts_with("open = ")
        && line.contains("\"shellexecute-on-windows\"")));
    for source in [include_str!("auth.rs"), include_str!("ui.rs")] {
        let calls: Vec<_> = source.split("open::").skip(1).collect();
        assert!(!calls.is_empty());
        assert!(calls.iter().all(|call| call.starts_with("that_detached(")));
    }
}
