//! Borderless Overview sections: live summaries, detailed gauges, and history.

use iocraft::prelude::*;

use crate::{
    backend::frame::{Meter, OverviewFrame},
    ui::{
        components::{
            gauge::{Gauge, RenderedGauge},
            sparkline::{RenderedSparkline, Sparkline},
        },
        layout::{BODY_INSET, OverviewLayout, last_n},
        overview_state::{OverviewPanel, OverviewUi, PanelMode},
        theme::Theme,
    },
};

/// The framed summaries use single-cell characters. Truncate them without
/// allowing their length to affect the section's layout.
fn fit_summary(summary: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if summary.chars().count() <= width {
        return summary.to_string();
    }
    let prefix: String = summary.chars().take(width - 1).collect();
    format!("{}…", prefix.trim_end_matches([' ', '·']))
}

fn heading(
    title: &str,
    summary: &str,
    mode: PanelMode,
    focused: bool,
    width: u32,
    theme: Theme,
) -> AnyElement<'static> {
    let disclosure = if mode == PanelMode::Folded {
        "▸ "
    } else {
        "▾ "
    };
    // The title has a two-cell disclosure prefix and two cells before the summary.
    let budget = (width as usize).saturating_sub(title.len() + 4);
    let status = if mode == PanelMode::Live && budget >= 35 {
        "  history off"
    } else {
        ""
    };
    let summary = fit_summary(summary, budget - status.len());
    let title = MixedTextContent::new(title.to_string()).weight(Weight::Bold);
    let title = if focused {
        title
            .color(theme.accent)
            .decoration(TextDecoration::Underline)
    } else {
        title
    };
    let contents = vec![
        MixedTextContent::new(disclosure),
        title,
        MixedTextContent::new(format!("  {summary}{status}")),
    ];
    element! {
        View(height: 1u32, flex_shrink: 0.0, overflow: Overflow::Hidden) {
            MixedText(wrap: TextWrap::NoWrap, contents)
        }
    }
    .into_any()
}

/// Reserve the chart rows even when no history has arrived.
fn history(
    data: &[u64],
    max: u64,
    width: usize,
    height: usize,
    theme: Theme,
) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let rows = height as u32;
    element! {
        View(height: rows) {
            Sparkline(sparkline: Some(RenderedSparkline {
                data: last_n(data, width),
                max,
                height,
                fg: theme.history_fg,
                bg: theme.history_bg,
            }))
        }
    }
    .into_any()
}

fn meter_cell(m: &Meter, width: usize, spark_height: usize, theme: Theme) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let w = width as u32;
    let spark =
        (spark_height > 0).then(|| history(&m.spark, m.spark_max, width, spark_height, theme));
    element! {
        View(flex_direction: FlexDirection::Column, width: w, overflow: Overflow::Hidden) {
            View(height: 1u32) {
                Text(content: m.title.clone(), wrap: TextWrap::NoWrap)
            }
            View(height: 1u32) {
                Gauge(gauge: Some(RenderedGauge {
                    ratio: m.ratio,
                    width,
                    height: 1,
                    fg: theme.gauge_fg,
                    bg: theme.gauge_bg,
                }))
            }
            #(spark)
        }
    }
    .into_any()
}

fn pair_row(
    left: &Meter,
    right: &Meter,
    lay: &OverviewLayout,
    spark_height: usize,
    theme: Theme,
) -> AnyElement<'static> {
    let left = meter_cell(left, lay.half_width, spark_height, theme);
    let right = meter_cell(right, lay.half_width, spark_height, theme);
    #[expect(clippy::cast_possible_truncation)]
    let gap = lay.gap as u32;
    element! {
        View(flex_direction: FlexDirection::Row) {
            #(vec![left])
            View(width: gap)
            #(vec![right])
        }
    }
    .into_any()
}

/// Keep E/P/S pairing independent so an odd E count never pairs with a P.
fn cluster_blocks(
    f: &OverviewFrame,
    lay: &OverviewLayout,
    spark_height: usize,
    theme: Theme,
) -> AnyElement<'static> {
    let rows: Vec<_> = [&f.e_meters, &f.p_meters, &f.s_meters]
        .into_iter()
        .flat_map(|group| group.chunks(2))
        .map(|pair| match pair {
            [a, b] => pair_row(a, b, lay, spark_height, theme),
            [a] => meter_cell(a, lay.inner_width, spark_height, theme),
            _ => unreachable!("chunks(2) yields one or two elements"),
        })
        .collect();
    element! {
        View(flex_direction: FlexDirection::Column) {
            #(rows)
        }
    }
    .into_any()
}

pub(crate) fn overview(
    f: &OverviewFrame,
    lay: &OverviewLayout,
    ui: OverviewUi,
    theme: Theme,
) -> AnyElement<'static> {
    let sections = OverviewPanel::ALL.map(|panel| {
        let mode = ui.mode(panel);
        let spark_height = mode.history_rows(lay.spark_height);
        let (title, summary) = match panel {
            OverviewPanel::Cpu => ("CPU Clusters", &f.cpu_summary),
            OverviewPanel::GpuAne => ("GPU & ANE", &f.gpu_summary),
            OverviewPanel::Package => ("Package", &f.package.summary),
            OverviewPanel::MemorySwap => ("Memory & SWAP", &f.memory_summary),
        };
        #[expect(clippy::cast_possible_truncation)]
        let width = lay.width as u32;
        let header = heading(title, summary, mode, ui.focus == panel, width, theme);
        let body = if mode == PanelMode::Folded {
            None
        } else {
            match panel {
                OverviewPanel::Cpu => Some(cluster_blocks(f, lay, spark_height, theme)),
                OverviewPanel::GpuAne => Some(pair_row(&f.gpu, &f.ane, lay, spark_height, theme)),
                OverviewPanel::Package => (spark_height > 0).then(|| history(&f.package.spark, f.package.spark_max, lay.inner_width, spark_height, theme)),
                OverviewPanel::MemorySwap => Some(pair_row(&f.ram, &f.swap, lay, spark_height, theme)),
            }
        };
        #[expect(clippy::cast_possible_truncation)]
        let height = lay.panel_height(panel, mode) as u32;
        element! {
            View(flex_direction: FlexDirection::Column, width, height, flex_shrink: 0.0, overflow: Overflow::Hidden) {
                #(vec![header])
                View(flex_direction: FlexDirection::Column, padding_left: BODY_INSET) { #(body) }
            }
        }
        .into_any()
    });
    element! {
        View(flex_direction: FlexDirection::Column) { #(sections) }
    }
    .into_any()
}
