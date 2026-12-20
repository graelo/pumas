//! Ui.
//!
//! The iocraft frontend: [`app_root::PumasApp`] drives the render loop, fed by
//! the backend `Frame` data plane. Tabs live under [`views`], shared widgets
//! under [`components`], and all pixel geometry is computed in [`layout`].

pub(crate) mod app_root;
pub(crate) mod components;
pub(crate) mod layout;
mod navigation;
mod overview_state;
mod panel_state;
pub(crate) mod session;
pub(crate) mod settings;
pub(crate) mod theme;
mod viewport;
pub(crate) mod views;

#[cfg(test)]
mod snapshot;
