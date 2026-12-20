//! Frontend geometry for the tab views.
//!
//! iocraft cannot expose a flex-allocated width at element-*build* time, so the
//! leaf widgets (gauge/sparkline/line_gauge) take explicit dimensions. This
//! module turns the viewport size and [`OverviewFrame`] shape into per-cell
//! dimensions. The prepared [`Frame`] stays independent of terminal size.
//!
//! [`Frame`]: crate::ui::telemetry::frame::Frame

use std::ops::Range;

use crate::ui::telemetry::frame::OverviewFrame;

use crate::ui::{
    overview_state::{OverviewPanel, OverviewUi, PanelMode},
    panel_state::section_ranges,
};

/// The left rail is part of the panel, not additional padding.
pub(crate) const PANEL_RAIL_WIDTH: u32 = 1;

/// Available to the heading and body after accounting for the rail.
pub(crate) fn panel_content_width(width: usize) -> usize {
    width.saturating_sub(PANEL_RAIL_WIDTH as usize)
}

/// 2-column gap between paired halves.
const GAP: usize = 2;

/// Includes the heading, which stays visible in every state.
fn panel_rows(
    panel: OverviewPanel,
    mode: PanelMode,
    cluster_bands: usize,
    spark_rows: usize,
) -> usize {
    if mode == PanelMode::Folded {
        return 1;
    }
    let history = mode.history_rows(spark_rows);
    let meter_rows = 2 + history; // title, gauge, and history
    1 + match panel {
        OverviewPanel::Cpu => cluster_bands * meter_rows,
        OverviewPanel::GpuAne | OverviewPanel::MemorySwap => meter_rows,
        OverviewPanel::Package => history, // the live reading is in the heading
    }
}

/// Number of horizontal blocks for `n` clusters: `ceil(n / 2)` (the clusters
/// are paired two-up).
pub(crate) fn num_blocks_for(n: usize) -> usize {
    n.div_ceil(2)
}

/// Return the last `n` values of `data` (the original draws each sparkline from
/// `as_slice_last_n(area.width)`; the backend ships full history, so the view
/// trims here to its allocated width).
pub(crate) fn last_n(data: &[u64], n: usize) -> Vec<u64> {
    let start = data.len().saturating_sub(n);
    data[start..].to_vec()
}

/// Computed Overview geometry. All widths/heights are in terminal cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OverviewLayout<'a> {
    /// Visible panes in reading order, shared by sizing, rendering, and focus.
    pub panels: &'a [OverviewPanel],
    /// Total terminal width.
    pub width: usize,
    /// Width of an unpaired CPU band or the package chart.
    pub content_width: usize,
    /// Widths of the paired clusters and GPU/ANE and RAM/SWAP halves.
    pub left_width: usize,
    pub right_width: usize,
    /// Gap between the two halves of a paired row.
    pub gap: usize,
    /// Height in rows of each Overview sparkline.
    pub spark_height: usize,
    /// Whether to leave one blank row between panes.
    pub spaced: bool,
    cluster_bands: usize,
}

impl<'a> OverviewLayout<'a> {
    /// Compute geometry for the dimensions below the tab bar and the given
    /// numbers of efficiency, performance, and super clusters.
    fn new(
        width: usize,
        rows: usize,
        cluster_counts: [usize; 3],
        spaced: bool,
        panels: &'a [OverviewPanel],
    ) -> Self {
        let content_width = panel_content_width(width);
        let gap = GAP.min(content_width);
        let paired = content_width - gap;
        let left_width = paired.div_ceil(2);

        let cluster_bands = cluster_counts.into_iter().map(num_blocks_for).sum();
        // Headings remain visible even when folded, so their gaps always count.
        let gap_rows = usize::from(spaced) * panels.len().saturating_sub(1);
        let pane_rows = rows.saturating_sub(gap_rows);
        // Size against selected panes in their expanded state, so folding or
        // hiding history frees rows without resizing the other charts.
        let spark_height = [4, 3, 2]
            .into_iter()
            .find(|&spark| {
                panels
                    .iter()
                    .map(|&panel| panel_rows(panel, PanelMode::History, cluster_bands, spark))
                    .sum::<usize>()
                    <= pane_rows
            })
            .unwrap_or(1);

        Self {
            panels,
            width,
            content_width,
            left_width,
            right_width: paired - left_width,
            gap,
            spark_height,
            spaced,
            cluster_bands,
        }
    }

    pub(crate) fn panel_height(&self, panel: OverviewPanel, mode: PanelMode) -> usize {
        panel_rows(panel, mode, self.cluster_bands, self.spark_height)
    }

    /// The rendered row ranges, shared by focus navigation and view construction.
    pub(crate) fn sections(&self, ui: OverviewUi) -> Vec<Range<usize>> {
        section_ranges(
            self.panels
                .iter()
                .map(|&panel| self.panel_height(panel, ui.mode(panel))),
            self.spaced,
        )
    }

    /// Compute the geometry directly from an [`OverviewFrame`].
    pub(crate) fn for_frame(
        width: usize,
        rows: usize,
        f: &OverviewFrame,
        spaced: bool,
        panels: &'a [OverviewPanel],
    ) -> Self {
        Self::new(
            width,
            rows,
            [f.e_meters.len(), f.p_meters.len(), f.s_meters.len()],
            spaced,
            panels,
        )
    }
}

// ─── CPU/GPU row geometry ───────────────────────────

/// CPU id column width (5 columns).
const ID_WIDTH: usize = 5;

/// `freq:` label column width (6 columns).
const FREQ_LABEL_WIDTH: usize = 6;

/// Frequency value column width (10 columns, e.g. `"1085 MHz "`).
const FREQ_VALUE_WIDTH: usize = 10;

/// Sparkline history slot: 8 data cells + 1 trailing space.
/// The chart spans 8 cells even before those samples arrive. The final space
/// is an unpainted gap before the gauge.
const HISTORY_SLOT: usize = 9;

/// Geometry of one CPU core row.
///
/// Layout: `[id 5][activity: sparkline 8+1, line_gauge][frequency: "freq:" 6,
/// sparkline 8+1, value 10, line_gauge]`. The two halves split the post-id
/// remainder evenly, with the extra column going to activity on odd widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CpuRowLayout {
    /// Id column width (always [`ID_WIDTH`]).
    pub id_w: usize,
    /// Activity sparkline slot (always [`HISTORY_SLOT`]).
    pub act_spark_slot: usize,
    /// Activity line-gauge area width (`activity_half - HISTORY_SLOT`).
    pub act_gauge_w: usize,
    /// `freq:` label column (always [`FREQ_LABEL_WIDTH`]).
    pub freq_label_w: usize,
    /// Frequency sparkline slot (always [`HISTORY_SLOT`]).
    pub freq_spark_slot: usize,
    /// Frequency value column (always [`FREQ_VALUE_WIDTH`]).
    pub freq_value_w: usize,
    /// Frequency line-gauge area width
    /// (`frequency_half - FREQ_LABEL_WIDTH - HISTORY_SLOT - FREQ_VALUE_WIDTH`).
    pub freq_gauge_w: usize,
}

impl CpuRowLayout {
    /// Compute the row geometry for a cluster panel of total `width`.
    pub(crate) fn new(width: usize) -> Self {
        let other = panel_content_width(width).saturating_sub(ID_WIDTH);
        let act_w = other.div_ceil(2);
        let freq_w = other - act_w;
        Self {
            id_w: ID_WIDTH,
            act_spark_slot: HISTORY_SLOT,
            act_gauge_w: act_w.saturating_sub(HISTORY_SLOT),
            freq_label_w: FREQ_LABEL_WIDTH,
            freq_spark_slot: HISTORY_SLOT,
            freq_value_w: FREQ_VALUE_WIDTH,
            freq_gauge_w: freq_w.saturating_sub(FREQ_LABEL_WIDTH + HISTORY_SLOT + FREQ_VALUE_WIDTH),
        }
    }

    /// Activity line-gauge **bar** width: fills `area - label - 1`
    /// (label + the always-present 1-col gap).
    pub(crate) fn act_bar(&self, label_len: usize) -> usize {
        self.act_gauge_w.saturating_sub(label_len + 1)
    }

    /// Frequency line-gauge **bar** width (`freq_gauge_w - label - 1`). The freq
    /// label is the original default `"{:3.0}%"` (always 4 cols), but we derive
    /// from the actual length for safety.
    pub(crate) fn freq_bar(&self, label_len: usize) -> usize {
        self.freq_gauge_w.saturating_sub(label_len + 1)
    }
}

/// Geometry of the single GPU block.
///
/// Two rows: top = activity | frequency, bottom = power | peak.
/// The left half gets the extra column on odd widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GpuLayout {
    /// Activity sparkline slot ([`HISTORY_SLOT`]).
    pub act_spark_slot: usize,
    /// Activity line-gauge area width.
    pub act_gauge_w: usize,
    /// `freq:` label column.
    pub freq_label_w: usize,
    /// Frequency sparkline slot.
    pub freq_spark_slot: usize,
    /// Frequency value column.
    pub freq_value_w: usize,
    /// Frequency line-gauge area width.
    pub freq_gauge_w: usize,
    /// Power sparkline slot.
    pub power_spark_slot: usize,
    /// Power value area width (`power_half - HISTORY_SLOT`).
    pub power_value_w: usize,
    /// Peak text area width (the right half of the bottom row).
    pub peak_w: usize,
}

impl GpuLayout {
    /// Compute the GPU block geometry for a block of total outer `width`.
    pub(crate) fn new(width: usize) -> Self {
        let content_width = panel_content_width(width);
        let left = content_width.div_ceil(2);
        let right = content_width - left;
        Self {
            act_spark_slot: HISTORY_SLOT,
            act_gauge_w: left.saturating_sub(HISTORY_SLOT),
            freq_label_w: FREQ_LABEL_WIDTH,
            freq_spark_slot: HISTORY_SLOT,
            freq_value_w: FREQ_VALUE_WIDTH,
            freq_gauge_w: right.saturating_sub(FREQ_LABEL_WIDTH + HISTORY_SLOT + FREQ_VALUE_WIDTH),
            power_spark_slot: HISTORY_SLOT,
            power_value_w: left.saturating_sub(HISTORY_SLOT),
            peak_w: right,
        }
    }

    /// Activity line-gauge bar width (`act_gauge_w - label - 1`).
    pub(crate) fn act_bar(&self, label_len: usize) -> usize {
        self.act_gauge_w.saturating_sub(label_len + 1)
    }

    /// Frequency line-gauge bar width (`freq_gauge_w - label - 1`).
    pub(crate) fn freq_bar(&self, label_len: usize) -> usize {
        self.freq_gauge_w.saturating_sub(label_len + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_blocks_for_is_ceil_half() {
        assert_eq!(num_blocks_for(0), 0);
        assert_eq!(num_blocks_for(1), 1);
        assert_eq!(num_blocks_for(2), 1);
        assert_eq!(num_blocks_for(3), 2);
        assert_eq!(num_blocks_for(4), 2);
    }

    #[test]
    fn last_n_trims_to_tail() {
        assert_eq!(last_n(&[1, 2, 3, 4, 5], 3), vec![3, 4, 5]);
        // Fewer points than requested -> all of them.
        assert_eq!(last_n(&[1, 2], 5), vec![1, 2]);
        assert_eq!(last_n(&[], 4), Vec::<u64>::new());
    }

    #[test]
    fn paired_halves_plus_gap_fill_panel_width() {
        let l = OverviewLayout::new(120, 28, [0, 2, 1], false, &OverviewPanel::ALL);
        assert_eq!(l.content_width, 119);
        assert_eq!((l.left_width, l.right_width), (59, 58));
        assert_eq!(l.left_width + l.gap + l.right_width, l.content_width);
    }

    #[test]
    fn overview_graphs_adapt_to_body_rows() {
        // Two CPU bands and three other history bands. Spaced mode needs
        // three additional rows to achieve the same chart height.
        for (rows, compact, spaced) in [
            (0, 1, 1),
            (16, 1, 1),
            (22, 2, 1),
            (25, 2, 2),
            (27, 3, 2),
            (30, 3, 3),
            (32, 4, 3),
            (35, 4, 4),
            (100, 4, 4),
        ] {
            for (is_spaced, expected) in [(false, compact), (true, spaced)] {
                let layout =
                    OverviewLayout::new(120, rows, [0, 2, 1], is_spaced, &OverviewPanel::ALL);
                assert_eq!(
                    layout.spark_height, expected,
                    "{rows} rows, spaced={is_spaced}"
                );
            }
        }
    }

    #[test]
    fn overview_sizes_only_selected_panes_before_accounting_for_folds() {
        let panels = [OverviewPanel::Package, OverviewPanel::MemorySwap];
        let layout = OverviewLayout::new(120, 13, [1, 1, 1], true, &panels);
        assert_eq!(layout.spark_height, 4);
        let mut ui = OverviewUi::default();
        assert_eq!(layout.sections(ui), [0..5, 6..13]);
        ui.focus = OverviewPanel::Package;
        ui.set_folded(true);
        assert_eq!(layout.sections(ui), [0..1, 2..9]);
    }

    #[test]
    fn overview_height_accounts_for_separately_paired_cluster_kinds() {
        // Zero, one, and three CPU bands (E/P/S pair independently).
        assert_eq!(
            OverviewLayout::new(120, 28, [0, 0, 0], false, &OverviewPanel::ALL).spark_height,
            4
        );
        assert_eq!(
            OverviewLayout::new(120, 28, [0, 1, 0], false, &OverviewPanel::ALL).spark_height,
            4
        );
        assert_eq!(
            OverviewLayout::new(120, 28, [1, 1, 1], false, &OverviewPanel::ALL).spark_height,
            2
        );
    }

    #[test]
    fn cpu_row_geometry_at_120() {
        // After the rail and ID, activity and frequency get 57 columns each.
        let l = CpuRowLayout::new(120);
        assert_eq!(l.id_w, 5);
        assert_eq!(l.act_spark_slot, 9);
        assert_eq!(l.act_gauge_w, 48); // 57 - 9
        assert_eq!(l.freq_label_w, 6);
        assert_eq!(l.freq_spark_slot, 9);
        assert_eq!(l.freq_value_w, 10);
        assert_eq!(l.freq_gauge_w, 32); // 57 - 6 - 9 - 10

        let activity = l.act_spark_slot + l.act_gauge_w;
        let frequency = l.freq_label_w + l.freq_spark_slot + l.freq_value_w + l.freq_gauge_w;
        assert_eq!(l.id_w + activity + frequency, 119);
    }

    #[test]
    fn cpu_line_gauge_bar_widths_subtract_label_and_gap() {
        let l = CpuRowLayout::new(120);
        // Activity label varies 4..6 cols; bar = gauge_area - label - 1.
        assert_eq!(l.act_bar("0.0%".len()), 43); // 48 - 4 - 1
        assert_eq!(l.act_bar("100.0%".len()), 41); // 48 - 6 - 1
        // Freq default label "{:3.0}%" is always 4 cols.
        assert_eq!(l.freq_bar("  0%".chars().count()), 27); // 32 - 4 - 1
        assert_eq!(l.freq_bar("100%".chars().count()), 27);
    }

    #[test]
    fn gpu_geometry_at_120() {
        // The left half gets 60 columns, the right half gets 59.
        let g = GpuLayout::new(120);
        assert_eq!(g.act_spark_slot, 9);
        assert_eq!(g.act_gauge_w, 51); // 60 - 9
        assert_eq!(g.freq_gauge_w, 34); // 59 - 6 - 9 - 10
        assert_eq!(g.power_spark_slot, 9);
        assert_eq!(g.power_value_w, 51); // 60 - 9
        assert_eq!(g.peak_w, 59);
        let activity = g.act_spark_slot + g.act_gauge_w;
        let frequency = g.freq_label_w + g.freq_spark_slot + g.freq_value_w + g.freq_gauge_w;
        assert_eq!(activity + frequency, 119);
        // Freq bar subtracts the 4-col default label + 1 gap.
        assert_eq!(g.freq_bar(4), 29); // 34 - 4 - 1
        assert_eq!(g.act_bar("1.1%".len()), 46); // 51 - 4 - 1
    }
}
