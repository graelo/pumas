//! SoC tab.
//!
//! One foldable panel containing a two-column table with a fixed-width label
//! and a bold value. The rows are session-static —
//! built once by [`render_soc_rows`](crate::backend::frame::render_soc_rows) and
//! threaded through as a one-time prop, not per-frame.

use iocraft::prelude::*;

use crate::{
    backend::frame::SocRows,
    ui::{
        components::panel::{DetailStack, PanelStyle},
        panel_state::TabPanels,
        theme::Theme,
        views::two_col_row,
    },
};

/// SoC table label column width (20 columns).
const SOC_LABEL_WIDTH: usize = 20;

pub(crate) fn body_rows(rows: &SocRows) -> [(&'static str, usize); 1] {
    [("soc", rows.rows.len())]
}

pub(crate) fn soc(
    rows: &SocRows,
    width: usize,
    theme: Theme,
    state: &TabPanels,
    style: PanelStyle,
) -> AnyElement<'static> {
    let specs = body_rows(rows);
    let mut stack = DetailStack::new(state, specs.len(), width, style, theme);
    let [panel] = specs;
    stack.push(panel, "SoC Information", "", || {
        let body: Vec<_> = rows
            .rows
            .iter()
            .map(|(l, r)| two_col_row(l, r, SOC_LABEL_WIDTH))
            .collect();
        element! {
            View(flex_direction: FlexDirection::Column) { #(body) }
        }
        .into_any()
    });
    stack.finish()
}
