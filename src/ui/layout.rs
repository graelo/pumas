//! Frontend geometry for the tab views.
//!
//! iocraft cannot expose a flex-allocated width at element-*build* time, so the
//! leaf widgets (gauge/sparkline/line_gauge) take explicit dimensions. This
//! module turns the viewport size and [`OverviewFrame`] shape into per-cell
//! dimensions. The backend [`Frame`] stays independent of terminal size.
//!
//! [`Frame`]: crate::backend::frame::Frame

use crate::backend::frame::OverviewFrame;

/// 2-column gap between paired halves.
pub(crate) const GAP: usize = 2;

/// Overview content height for a given history size and cluster spacing.
fn overview_rows(cluster_bands: usize, spark_rows: usize, cluster_gap: u32) -> usize {
    let meter_bands = cluster_bands + 2; // CPU bands, GPU/ANE, and Memory/SWAP
    let borders = 4 * 2; // two border rows per stacked panel
    let meter_rows = 2 + spark_rows; // title, gauge, and history
    let package_rows = 1 + spark_rows; // Package shares a row with Thermals
    borders
        + meter_bands * meter_rows
        + package_rows
        + cluster_bands.saturating_sub(1) * cluster_gap as usize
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
pub(crate) struct OverviewLayout {
    /// Total terminal width.
    pub width: usize,
    /// Width inside a full-width panel's left/right borders (`width - 2`). Also
    /// the width of a single (un-paired) cluster cell and its gauge/sparkline.
    pub inner_width: usize,
    /// Width of one half-cell in a paired row (`(inner_width - GAP) / 2`).
    /// Used for paired clusters and the GPU/ANE and RAM/SWAP halves.
    pub half_width: usize,
    /// Gap between the two halves of a paired row.
    pub gap: usize,
    /// Height in rows of each Overview sparkline.
    pub spark_height: usize,
    /// Blank rows between CPU cluster bands (one normally, zero when compact).
    pub cluster_gap: u32,
    /// Outer width of the Package panel (`7/10` of `width`).
    pub package_width: usize,
    /// Package sparkline width (`package_width - 2`, inside its borders).
    pub package_inner: usize,
    /// Outer width of the Thermals panel (`3/10` of `width`).
    pub thermals_width: usize,
}

impl OverviewLayout {
    /// Compute geometry for the dimensions below the tab bar and the given
    /// numbers of efficiency, performance, and super clusters.
    fn new(width: usize, rows: usize, n_e: usize, n_p: usize, n_s: usize) -> Self {
        let inner_width = width.saturating_sub(2);
        let half_width = inner_width.saturating_sub(GAP) / 2;

        let cluster_bands = num_blocks_for(n_e) + num_blocks_for(n_p) + num_blocks_for(n_s);
        // Drop whitespace before cutting chart rows. Below the compact minimum,
        // keep one chart row and let the viewport scroll.
        let (spark_height, cluster_gap) = [(4, 1), (3, 1), (3, 0), (2, 1), (2, 0), (1, 1)]
            .into_iter()
            .find(|&(spark, gap)| overview_rows(cluster_bands, spark, gap) <= rows)
            .unwrap_or((1, 0));

        // Package + Thermals share the row 7/10 vs 3/10 (the original Ratio).
        let package_width = width * 7 / 10;
        let thermals_width = width.saturating_sub(package_width);

        Self {
            width,
            inner_width,
            half_width,
            gap: GAP,
            spark_height,
            cluster_gap,
            package_width,
            package_inner: package_width.saturating_sub(2),
            thermals_width,
        }
    }

    /// Compute the geometry directly from an [`OverviewFrame`].
    pub(crate) fn for_frame(width: usize, rows: usize, f: &OverviewFrame) -> Self {
        Self::new(
            width,
            rows,
            f.e_meters.len(),
            f.p_meters.len(),
            f.s_meters.len(),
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
/// The sparkline emits exactly 8 cells; the `+1` is one trailing space before
/// the gauge so the gauge column-aligns with the original.
const HISTORY_SLOT: usize = 9;

/// Geometry of one CPU core row.
///
/// Layout: `[id 5][activity: sparkline 8+1, line_gauge][frequency: "freq:" 6,
/// sparkline 8+1, value 10, line_gauge]`. The two halves split the post-id
/// remainder via a 1:2 / 1:2 split, which gives the **first**
/// (activity) half the odd column (verified empirically).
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
    /// Compute the row geometry for a cluster panel of total outer `width`
    /// (i.e. the terminal width; the rows sit inside the panel's `±1` borders).
    pub(crate) fn new(width: usize) -> Self {
        let content = width.saturating_sub(2); // inside the cluster L/R borders
        let other = content.saturating_sub(ID_WIDTH);
        // 1:2 / 1:2 split: the activity half takes the odd column.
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
/// Two rows inside the block's 1-cell margin: top = activity | frequency, bottom =
/// power | peak. Each `|` is a 1:2 / 1:2 split of the inner width.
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
        let inner = width.saturating_sub(2); // inside the GPU block L/R borders
        let act_w = inner.div_ceil(2);
        let freq_w = inner - act_w;
        let power_w = inner.div_ceil(2);
        let peak_w = inner - power_w;
        Self {
            act_spark_slot: HISTORY_SLOT,
            act_gauge_w: act_w.saturating_sub(HISTORY_SLOT),
            freq_label_w: FREQ_LABEL_WIDTH,
            freq_spark_slot: HISTORY_SLOT,
            freq_value_w: FREQ_VALUE_WIDTH,
            freq_gauge_w: freq_w.saturating_sub(FREQ_LABEL_WIDTH + HISTORY_SLOT + FREQ_VALUE_WIDTH),
            power_spark_slot: HISTORY_SLOT,
            power_value_w: power_w.saturating_sub(HISTORY_SLOT),
            peak_w,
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
    fn paired_halves_plus_gap_fill_inner_width() {
        // At width 120 each paired cluster half is 58 wide with a 2-col gap.
        let l = OverviewLayout::new(120, 33, 0, 2, 1);
        assert_eq!(l.inner_width, 118);
        assert_eq!(l.half_width, 58);
        assert_eq!(l.half_width * 2 + l.gap, l.inner_width);
    }

    #[test]
    fn package_and_thermals_split_seven_three() {
        let l = OverviewLayout::new(120, 33, 0, 2, 1);
        assert_eq!(l.package_width, 84);
        assert_eq!(l.thermals_width, 36);
        assert_eq!(l.package_width + l.thermals_width, 120);
        assert_eq!(l.package_inner, 82);
    }

    #[test]
    fn overview_graphs_adapt_to_body_rows() {
        // Two cluster bands, three other history bands, and one cluster gap.
        for (rows, expected) in [
            (0, (1, 0)),
            (21, (1, 0)),
            (22, (1, 0)),
            (23, (1, 1)),
            (26, (1, 1)),
            (27, (2, 0)),
            (28, (2, 1)),
            (31, (2, 1)),
            (32, (3, 0)),
            (33, (3, 1)),
            (37, (3, 1)),
            (38, (4, 1)),
            (100, (4, 1)),
        ] {
            let layout = OverviewLayout::new(120, rows, 0, 2, 1);
            assert_eq!(
                (layout.spark_height, layout.cluster_gap),
                expected,
                "{rows} rows"
            );
        }
    }

    #[test]
    fn overview_height_accounts_for_separately_paired_cluster_kinds() {
        // Zero, one, and three CPU bands (E/P/S pair independently).
        assert_eq!(OverviewLayout::new(120, 33, 0, 0, 0).spark_height, 4);
        assert_eq!(OverviewLayout::new(120, 33, 0, 1, 0).spark_height, 4);
        assert_eq!(OverviewLayout::new(120, 33, 1, 1, 1).spark_height, 2);
    }

    #[test]
    fn cpu_row_geometry_at_120() {
        // content = 118, other = 113, activity half = 57 (odd col), freq = 56.
        // Verified empirically.
        let l = CpuRowLayout::new(120);
        assert_eq!(l.id_w, 5);
        assert_eq!(l.act_spark_slot, 9);
        assert_eq!(l.act_gauge_w, 48); // 57 - 9
        assert_eq!(l.freq_label_w, 6);
        assert_eq!(l.freq_spark_slot, 9);
        assert_eq!(l.freq_value_w, 10);
        assert_eq!(l.freq_gauge_w, 31); // 56 - 6 - 9 - 10

        // The whole row tiles the 118-col content area exactly.
        let activity = l.act_spark_slot + l.act_gauge_w; // 57
        let frequency = l.freq_label_w + l.freq_spark_slot + l.freq_value_w + l.freq_gauge_w; // 56
        assert_eq!(l.id_w + activity + frequency, 118);
    }

    #[test]
    fn cpu_line_gauge_bar_widths_subtract_label_and_gap() {
        let l = CpuRowLayout::new(120);
        // Activity label varies 4..6 cols; bar = gauge_area - label - 1.
        assert_eq!(l.act_bar("0.0%".len()), 43); // 48 - 4 - 1
        assert_eq!(l.act_bar("100.0%".len()), 41); // 48 - 6 - 1
        // Freq default label "{:3.0}%" is always 4 cols.
        assert_eq!(l.freq_bar("  0%".chars().count()), 26); // 31 - 4 - 1
        assert_eq!(l.freq_bar("100%".chars().count()), 26);
    }

    #[test]
    fn gpu_geometry_at_120() {
        // inner = 118 (even): each half = 59.
        let g = GpuLayout::new(120);
        assert_eq!(g.act_spark_slot, 9);
        assert_eq!(g.act_gauge_w, 50); // 59 - 9
        assert_eq!(g.freq_gauge_w, 34); // 59 - 6 - 9 - 10
        assert_eq!(g.power_spark_slot, 9);
        assert_eq!(g.power_value_w, 50); // 59 - 9
        assert_eq!(g.peak_w, 59);
        // Top row tiles the 118-col inner exactly.
        let activity = g.act_spark_slot + g.act_gauge_w; // 59
        let frequency = g.freq_label_w + g.freq_spark_slot + g.freq_value_w + g.freq_gauge_w; // 59
        assert_eq!(activity + frequency, 118);
        // Freq bar subtracts the 4-col default label + 1 gap.
        assert_eq!(g.freq_bar(4), 29); // 34 - 4 - 1
        assert_eq!(g.act_bar("1.1%".len()), 45); // 50 - 4 - 1
    }
}
