//! Borderless Overview sections: live summaries, detailed gauges, and history.

use iocraft::prelude::*;

use crate::{
    backend::frame::{Meter, OverviewFrame},
    ui::{
        components::{
            gauge::{Gauge, RenderedGauge},
            panel::{Heading, panel, stack},
            sparkline::{RenderedSparkline, Sparkline},
        },
        layout::{OverviewLayout, last_n},
        overview_state::{OverviewPanel, OverviewUi, PanelMode},
        theme::Theme,
    },
};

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
    spaced: bool,
    theme: Theme,
) -> AnyElement<'static> {
    let sections = OverviewPanel::ALL.map(|section| {
        let mode = ui.mode(section);
        let spark_height = mode.history_rows(lay.spark_height);
        let (title, summary) = match section {
            OverviewPanel::Cpu => ("CPU Clusters", &f.cpu_summary),
            OverviewPanel::GpuAne => ("GPU & ANE", &f.gpu_summary),
            OverviewPanel::Package => ("Package", &f.package.summary),
            OverviewPanel::MemorySwap => ("Memory & SWAP", &f.memory_summary),
        };
        let heading = Heading {
            title,
            summary,
            mode,
            focused: ui.focus == section,
        };
        let body = if mode == PanelMode::Folded {
            None
        } else {
            match section {
                OverviewPanel::Cpu => Some(cluster_blocks(f, lay, spark_height, theme)),
                OverviewPanel::GpuAne => Some(pair_row(&f.gpu, &f.ane, lay, spark_height, theme)),
                OverviewPanel::Package => (spark_height > 0).then(|| {
                    history(
                        &f.package.spark,
                        f.package.spark_max,
                        lay.inner_width,
                        spark_height,
                        theme,
                    )
                }),
                OverviewPanel::MemorySwap => {
                    Some(pair_row(&f.ram, &f.swap, lay, spark_height, theme))
                }
            }
        };
        panel(
            heading,
            body,
            lay.width,
            lay.panel_height(section, mode),
            theme,
        )
    });
    stack(Vec::from(sections), spaced)
}
