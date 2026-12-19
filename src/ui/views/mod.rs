//! Per-tab view builders for the iocraft UI.
//!
//! Each view is a plain function that turns an owned `Frame` sub-struct plus the
//! frontend [`OverviewLayout`](crate::ui::layout) geometry into an
//! `AnyElement<'static>`. One module per tab: splash, Overview, CPU, GPU, Memory
//! and SoC.

pub(crate) mod cpu;
pub(crate) mod gpu;
pub(crate) mod memory;
pub(crate) mod overview;
pub(crate) mod soc;
pub(crate) mod splash;

#[cfg(test)]
mod tests;

use iocraft::prelude::*;

use crate::{
    backend::frame::FreqTable,
    ui::{
        components::sparkline::{RenderedSparkline, Sparkline},
        theme::Theme,
    },
};

/// Frequency-table label column width (the original `label_width = 10`, shared by the
/// CPU and GPU `Frequencies` tables).
const FREQ_TABLE_LABEL_WIDTH: usize = 10;

/// Paint the allocated chart area even when samples cover only part of it.
fn history_area(
    data: Vec<u64>,
    max: u64,
    width: usize,
    height: usize,
    theme: Theme,
) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let (w, h) = (width as u32, height as u32);
    element! {
        View(width: w, height: h, background_color: theme.history_bg) {
            Sparkline(sparkline: Some(RenderedSparkline {
                data,
                max,
                height,
                fg: theme.history_fg,
                bg: theme.history_bg,
            }))
        }
    }
    .into_any()
}

/// A single-row sparkline in a fixed-width slot: the last cell is an
/// unpainted gap before the gauge.
pub(crate) fn spark_slot(
    data: Vec<u64>,
    max: u64,
    slot: usize,
    theme: Theme,
) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let w = slot as u32;
    let chart = history_area(data, max, slot.saturating_sub(1), 1, theme);
    element! {
        View(width: w) { #(vec![chart]) }
    }
    .into_any()
}

/// A fixed-width, left-aligned text column (no wrap).
pub(crate) fn text_col(content: String, width: usize, color: Color) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let w = width as u32;
    element! {
        View(width: w) {
            Text(content: content, color: color, wrap: TextWrap::NoWrap)
        }
    }
    .into_any()
}

/// One row of a `Frequencies`/SoC-style 2-col table: `[label `width`][1 gap][value
/// bold]` (a 1-column gap).
pub(crate) fn two_col_row(label: &str, value: &str, label_w: usize) -> AnyElement<'static> {
    let lbl = text_col(label.to_string(), label_w, Color::Reset);
    element! {
        View(flex_direction: FlexDirection::Row) {
            #(vec![lbl])
            Text(content: " ", wrap: TextWrap::NoWrap)
            Text(content: value.to_string(), weight: Weight::Bold, wrap: TextWrap::NoWrap)
        }
    }
    .into_any()
}

/// The frequency table body shared by the CPU and GPU tabs.
pub(crate) fn freq_table_body(ft: &FreqTable) -> AnyElement<'static> {
    let rows: Vec<AnyElement<'static>> = ft
        .rows
        .iter()
        .map(|(l, r)| two_col_row(l, r, FREQ_TABLE_LABEL_WIDTH))
        .collect();
    element! {
        View(flex_direction: FlexDirection::Column) { #(rows) }
    }
    .into_any()
}
