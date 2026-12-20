//! Ui.
//!
//! The iocraft frontend: [`app_root::PumasApp`] drives the render loop, fed by
//! the JSONL stream decoded in [`telemetry`]. Tabs live under [`views`], shared
//! widgets under [`components`], and terminal geometry under [`layout`].

pub(crate) mod app_root;
pub(crate) mod components;
pub(crate) mod layout;
mod navigation;
mod overview_state;
mod panel_state;
pub(crate) mod session;
pub(crate) mod settings;
pub(crate) mod telemetry;
pub(crate) mod theme;
mod viewport;
pub(crate) mod views;
mod visibility;

#[cfg(test)]
mod snapshot;
