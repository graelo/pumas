//! Headless view snapshots and rendering assertions.

mod fixtures;
mod interactive;

use iocraft::prelude::*;

use crate::ui::telemetry::frame::OverviewFrame;

use crate::ui::components::{panel::PanelStyle, tab_bar::tab_bar, title_bar::title_bar};
use crate::ui::layout::{OverviewLayout, PANEL_RAIL_WIDTH};
use crate::ui::navigation::Tab;
use crate::ui::overview_state::{OverviewPanel, OverviewUi};
use crate::ui::panel_state::TabPanels;
use crate::ui::snapshot::{assert_flat_snapshot, assert_snapshot, render_to_text};
use crate::ui::theme::Theme;
use crate::ui::views::{
    cpu::cpu, gpu::gpu, memory::memory, overview::overview, soc::soc, spark_slot, splash::splash,
};

use fixtures::{cpu_fixture, fixture, gpu_fixture, memory_fixture, soc_fixture, thermals_fixture};

fn panel_style(spaced: bool) -> PanelStyle {
    PanelStyle {
        spaced,
        focused: true,
    }
}

#[test]
fn title_bar_snapshot() {
    let theme = Theme::default();
    let el = title_bar(
        "Pumas v0.5.0".to_string(),
        " Apple M5 Max (cores: 12E+6P+40GPU) ".to_string(),
        theme.accent,
        120,
        "",
    );
    assert_flat_snapshot("title_bar", &render_to_text(el, 120));
}

#[test]
fn tab_bar_overview_active_snapshot() {
    let theme = Theme::default();
    let mut el = tab_bar(
        &Tab::ALL,
        Tab::Overview,
        false,
        theme,
        120,
        "",
        Some(&thermals_fixture()),
    );
    let canvas = el.render(Some(120));
    assert_flat_snapshot("tab_bar_overview", &canvas.to_string());
    for col in 0..10 {
        let cell = canvas.cell(col, 0).unwrap();
        let style = cell.text_style().unwrap();
        assert_eq!(style.weight, Weight::Bold);
        assert_eq!(style.color, Some(theme.accent));
        assert_eq!(cell.background_color, Some(theme.history_bg));
        assert!(!style.invert);
    }
    let next = canvas.cell(12, 0).unwrap().text_style().unwrap();
    assert!(!next.invert);
    assert_eq!(next.weight, Weight::Normal);
}

#[test]
fn focused_tab_matches_the_pane_title_style() {
    let theme = Theme {
        accent: Color::AnsiValue(141),
        ..Theme::default()
    };
    let canvas = tab_bar(
        &Tab::ALL,
        Tab::Cpu,
        true,
        theme,
        120,
        "",
        Some(&thermals_fixture()),
    )
    .render(Some(120));
    // The CPU label (including padding) follows " Overview " and a separator.
    for col in 11..16 {
        let cell = canvas.cell(col, 0).unwrap();
        let style = cell.text_style().unwrap();
        assert_eq!(style.weight, Weight::Bold);
        assert_eq!(style.color, Some(theme.accent));
        assert!(style.invert);
        assert!(!style.underline);
        assert_eq!(cell.background_color, None);
    }
    assert!(!canvas.cell(1, 0).unwrap().text_style().unwrap().invert);
}

#[test]
fn narrow_tab_bar_prioritizes_overflow_over_thermal_status() {
    let el = tab_bar(
        &Tab::ALL,
        Tab::Overview,
        false,
        Theme::default(),
        47,
        "↓ more",
        Some(&thermals_fixture()),
    );
    let text = render_to_text(el, 47);
    assert!(text.contains("Overview · CPU · GPU · Memory · SoC"));
    assert!(text.contains("↓ more"));
    assert!(!text.contains("Thermals"));
}

#[test]
fn narrow_tab_bar_keeps_the_active_label_visible() {
    let theme = Theme::default();
    for (active, width, row, focused) in [
        (
            Tab::Overview,
            32,
            " Overview · CPU · GPU · Memory ›",
            "Overview",
        ),
        (Tab::Soc, 32, "‹ CPU · GPU · Memory · SoC", "SoC"),
        (Tab::Gpu, 7, "‹ GPU ›", "GPU"),
        (Tab::Memory, 3, "Me…", "Me…"),
        (Tab::Memory, 1, "M", "M"),
    ] {
        let canvas = tab_bar(
            &Tab::ALL,
            active,
            true,
            theme,
            width,
            "",
            Some(&thermals_fixture()),
        )
        .render(Some(width));
        let output = canvas.to_string();
        assert_eq!(output.lines().next().unwrap().trim_end(), row);
        let highlighted: String = (0..width)
            .filter_map(|x| canvas.cell(x, 0))
            .filter(|cell| cell.text_style().is_some_and(|style| style.invert))
            .filter_map(|cell| cell.text())
            .collect();
        assert_eq!(highlighted.trim(), focused);
    }
}

#[test]
fn splash_snapshot() {
    let el = splash(120, 40);
    assert_snapshot("splash", &render_to_text(el, 120));
}

#[test]
fn overview_snapshot() {
    assert_flat_snapshot(
        "overview",
        &overview_text(&fixture(), 120, 28, OverviewUi::default()),
    );
}

/// At 120 columns the RAM title is clipped at the half boundary; a wider
/// terminal shows it in full and confirms the paired-cluster geometry scales.
#[test]
fn overview_wide_snapshot() {
    assert_flat_snapshot(
        "overview_wide",
        &overview_text(&fixture(), 160, 28, OverviewUi::default()),
    );
}

fn overview_text(f: &OverviewFrame, width: usize, rows: usize, ui: OverviewUi) -> String {
    let lay = OverviewLayout::for_frame(width, rows, f, false, &OverviewPanel::ALL);
    render_to_text(overview(f, &lay, ui, true, Theme::default()), width)
}

#[test]
fn overview_mixed_panel_states_narrow_snapshot() {
    let mut ui = OverviewUi::default();
    ui.focus = OverviewPanel::GpuAne;
    ui.set_folded(true);
    ui.focus = OverviewPanel::MemorySwap;
    ui.toggle_history();
    let text = overview_text(&fixture(), 56, 23, ui);
    assert!(text.contains("…  history off"));
    assert_flat_snapshot("overview_narrow_mixed", &text);
}

#[test]
fn pane_rails_and_title_focus_in_both_layouts() {
    let theme = Theme {
        accent: Color::AnsiValue(141),
        ..Theme::default()
    };
    let f = fixture();
    let mut ui = OverviewUi::default();
    ui.focus = OverviewPanel::GpuAne;
    ui.set_folded(true);
    ui.focus = OverviewPanel::Cpu;
    let left = PANEL_RAIL_WIDTH as usize;
    for spaced in [false, true] {
        let layout = OverviewLayout::for_frame(120, 27, &f, spaced, &OverviewPanel::ALL);
        let canvas = overview(&f, &layout, ui, true, theme).render(Some(layout.width));
        let sections = layout.sections(ui);
        for (panel, title) in [
            (OverviewPanel::Cpu, "CPU Clusters"),
            (OverviewPanel::GpuAne, "GPU & ANE"),
        ] {
            let row = sections[panel.index()].start;
            let focused = panel == ui.focus;
            for (col, glyph) in title.chars().enumerate() {
                let cell = canvas.cell(left + col, row).unwrap();
                let style = cell.text_style().unwrap();
                assert_eq!(cell.text().unwrap(), glyph.to_string());
                assert_eq!(style.weight, Weight::Bold);
                assert!(!style.underline);
                assert_eq!(style.invert, focused);
                assert_eq!(style.color, focused.then_some(theme.accent));
                assert_eq!(cell.background_color, None);
            }
            let summary = canvas
                .cell(left + title.len() + 2, row)
                .unwrap()
                .text_style()
                .unwrap();
            assert!(!summary.invert);
            assert_eq!(summary.color, None);
        }
        for (index, rows) in sections.iter().enumerate() {
            for (offset, row) in rows.clone().enumerate() {
                let cell = canvas.cell(0, row).unwrap();
                let glyph = match (offset, rows.len()) {
                    (0, 1) => "╶",
                    (0, _) => "╷",
                    (i, len) if i + 1 == len => "╵",
                    _ => "│",
                };
                assert_eq!(cell.text(), Some(glyph));
                let style = cell.text_style().unwrap();
                assert!(!style.invert);
                assert_eq!(
                    style.color,
                    (index == ui.focus.index()).then_some(theme.accent)
                );
                assert_eq!(cell.background_color, None);
            }
            if spaced && index + 1 < sections.len() {
                assert!(canvas.cell(0, rows.end).unwrap().text().is_none());
            }
        }
        assert_eq!(sections[OverviewPanel::GpuAne.index()].len(), 1);
    }
}

#[test]
fn compact_rules_fill_only_the_space_after_the_heading() {
    let f = fixture();
    let theme = Theme::default();
    let mut ui = OverviewUi::default();
    ui.toggle_history();
    for spaced in [false, true] {
        let layout = OverviewLayout::for_frame(120, 40, &f, spaced, &OverviewPanel::ALL);
        let output = render_to_text(overview(&f, &layout, ui, true, theme), layout.width);
        let lines: Vec<_> = output.lines().collect();
        let sections = layout.sections(ui);
        let heading = lines[0].trim_end();
        let summary = format!("╷CPU Clusters  {}  history off", f.cpu_summary);
        if spaced {
            assert_eq!(heading, summary);
            assert!(lines[sections[0].end].trim().is_empty());
        } else {
            let rule = heading.strip_prefix(&format!("{summary} ")).unwrap();
            assert!(rule.chars().all(|c| c == '─'));
            assert_eq!(heading.chars().count(), layout.width);
            assert!(lines[sections[0].end].starts_with("╷GPU & ANE"));
        }
        assert!(lines[1].starts_with("│P0-Cluster:"));
    }
}

#[test]
fn overview_reserves_history_rows_without_blank_cluster_gaps() {
    let mut f = fixture();
    // Missing readings must not shrink a chart's reserved space.
    f.package.spark.clear();
    f.swap.spark.clear();
    for (available_rows, expected_rows) in
        [(15, 17), (18, 17), (22, 22), (28, 27), (33, 32), (60, 32)]
    {
        let output = overview_text(&f, 120, available_rows, OverviewUi::default());
        assert_eq!(output.lines().count(), expected_rows);
        assert!(!output.contains("Thermals"));
        let layout = OverviewLayout::for_frame(120, available_rows, &f, false, &OverviewPanel::ALL);
        let s_heading = 1 + 2 + layout.spark_height;
        assert!(
            output
                .lines()
                .nth(s_heading)
                .unwrap()
                .starts_with("│S-Cluster:")
        );
    }
}

#[test]
fn overview_paints_full_history_background_with_empty_or_partial_data() {
    let theme = Theme::default();
    let mut f = fixture();
    f.gpu.spark = vec![1];
    f.gpu.spark_max = 1;
    f.ane.spark.clear();
    f.package.spark.clear();
    let layout = OverviewLayout::for_frame(120, 40, &f, false, &OverviewPanel::ALL);
    let ui = OverviewUi::default();
    let canvas = overview(&f, &layout, ui, true, theme).render(Some(layout.width));
    let sections = layout.sections(ui);
    let gpu_top = sections[OverviewPanel::GpuAne.index()].start + 3;
    let left = PANEL_RAIL_WIDTH as usize;
    let gap = left + layout.left_width;
    let right = gap + layout.gap;
    for y in gpu_top..gpu_top + layout.spark_height {
        for x in (left..gap).chain(right..layout.width) {
            let cell = canvas.cell(x, y).unwrap();
            assert_eq!(
                cell.background_color,
                Some(theme.history_bg),
                "cell ({x}, {y})"
            );
            assert_eq!(
                cell.text().unwrap_or(" "),
                if x == left { "█" } else { " " }
            );
        }
        for x in gap..right {
            assert_eq!(canvas.cell(x, y).unwrap().background_color, None);
        }
    }
    for y in sections[OverviewPanel::Package.index()].clone().skip(1) {
        for x in left..layout.width {
            assert_eq!(
                canvas.cell(x, y).unwrap().background_color,
                Some(theme.history_bg)
            );
        }
    }
}

#[test]
fn inline_history_paints_the_slot_without_its_trailing_gap() {
    let theme = Theme::default();
    for data in [vec![], vec![1]] {
        let has_value = !data.is_empty();
        let canvas = spark_slot(data, 1, 9, theme).render(Some(9));
        for x in 0..8 {
            let cell = canvas.cell(x, 0).unwrap();
            assert_eq!(cell.background_color, Some(theme.history_bg));
            assert_eq!(
                cell.text().unwrap_or(" "),
                if x == 0 && has_value { "█" } else { " " }
            );
        }
        assert_eq!(canvas.cell(8, 0).unwrap().background_color, None);
    }
}

#[test]
fn cpu_snapshot() {
    let theme = Theme::default();
    let f = cpu_fixture();
    let el = cpu(&f, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("cpu", &render_to_text(el, 120));
}

#[test]
fn gpu_snapshot() {
    let theme = Theme::default();
    let f = gpu_fixture();
    let el = gpu(&f, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("gpu", &render_to_text(el, 120));
}

#[test]
fn memory_snapshot() {
    let theme = Theme::default();
    let f = memory_fixture();
    let el = memory(&f, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("memory", &render_to_text(el, 120));
}

#[test]
fn soc_snapshot() {
    let theme = Theme::default();
    let rows = soc_fixture();
    let el = soc(&rows, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("soc", &render_to_text(el, 120));
}
