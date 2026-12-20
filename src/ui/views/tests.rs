//! View snapshots and interactive resize/scroll regression tests.
//!
//! The fixture mirrors the M5 Max in `~/Downloads/screenshots/2.tab-overview.png`
//! (two P-clusters paired + a single S-cluster, no separate E-clusters). All
//! snapshots capture **glyph/layout only, not color**; color
//! parity is guarded by `snapshot::tests::gauge_and_sparkline_colors` and the
//! live smoke check.

use std::time::Duration;

use iocraft::prelude::*;
use smol::stream::{Stream, StreamExt};

use crate::backend::frame::{
    ColorRole, CpuCluster, CpuFrame, CpuRow, Frame, FreqTable, GpuFrame, MemLine, MemSpan,
    MemoryFrame, Meter, OverviewFrame, RenderedHeader, SocRows, SparkText, Thermals,
};
use crate::ui::app_root::PumasApp;
use crate::ui::components::panel::PanelStyle;
use crate::ui::components::tab_bar::tab_bar;
use crate::ui::components::title_bar::title_bar;
use crate::ui::layout::{OverviewLayout, PANEL_RAIL_WIDTH};
use crate::ui::overview_state::{OverviewPanel, OverviewUi};
use crate::ui::panel_state::TabPanels;
use crate::ui::settings::StartupSettings;
use crate::ui::snapshot::{assert_flat_snapshot, assert_snapshot, render_to_text};
use crate::ui::theme::Theme;
use crate::ui::views::cpu::cpu;
use crate::ui::views::gpu::gpu;
use crate::ui::views::memory::memory;
use crate::ui::views::overview::overview;
use crate::ui::views::soc::soc;
use crate::ui::views::spark_slot;
use crate::ui::views::splash::splash;

/// Deterministic ascending sparkline data (length `n`, ceiling `max`).
fn ramp(n: usize, max: u64) -> Vec<u64> {
    if n <= 1 {
        return vec![max; n];
    }
    (0..n).map(|i| (i as u64 * max) / (n as u64 - 1)).collect()
}

fn meter(title: &str, ratio: f64) -> Meter {
    Meter {
        title: title.to_string(),
        ratio,
        spark: ramp(120, 100),
        spark_max: 105,
    }
}

/// Build the M5 Max Overview fixture matching the reference screenshot.
fn fixture() -> OverviewFrame {
    OverviewFrame {
        cpu_summary: "178.98 mW (peak: 2.94 W)".to_string(),
        e_meters: vec![],
        p_meters: vec![
            meter("P0-Cluster: 0.0 % @ 0 MHz (peak: 0.0 %)", 0.0),
            meter("P1-Cluster: 6.6 % @ 1437 MHz (peak: 9.8 %)", 0.066),
        ],
        s_meters: vec![meter("S-Cluster: 0.6 % @ 1991 MHz (peak: 10.8 %)", 0.006)],
        gpu_summary: "GPU 5.8% · ANE 0.0% · 72.95 mW".to_string(),
        gpu: meter(
            "GPU: 5.8 % @ 338 MHz | 72.95 mW (peak: 10.2 % | 121.64 mW)",
            0.058,
        ),
        ane: meter("ANE: 0.0 % | 0.00 W (peak: 0.0 % | 0.00 W)", 0.0),
        package: SparkText {
            summary: "251.93 mW (peak: 2.97 W)".to_string(),
            spark: ramp(120, 300),
            spark_max: 300,
        },
        memory_summary: "RAM 41.4% · SWAP 0.0% · 53.0 GiB RAM used".to_string(),
        ram: meter(
            "Memory Used: 41.4 % = 53.0 GiB / 128.0 GiB (peak: 41.5 % = 53.1 GiB)",
            0.414,
        ),
        swap: meter("SWAP: 0.0 % = 0.0 B / 0.0 B (peak: 0.0 B)", 0.0),
    }
}

fn panel_style(spaced: bool) -> PanelStyle {
    PanelStyle {
        spaced,
        focused: true,
    }
}

fn thermals_fixture() -> Thermals {
    Thermals {
        pressure: "Nominal".into(),
        is_nominal: true,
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
    let mut el = tab_bar(0, false, theme, 120, "", &thermals_fixture());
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
    let canvas = tab_bar(1, true, theme, 120, "", &thermals_fixture()).render(Some(120));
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
        0,
        false,
        Theme::default(),
        47,
        "↓ more",
        &thermals_fixture(),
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
        (0, 32, " Overview · CPU · GPU · Memory ›", "Overview"),
        (4, 32, "‹ CPU · GPU · Memory · SoC", "SoC"),
        (2, 7, "‹ GPU ›", "GPU"),
        (3, 3, "Me…", "Me…"),
        (3, 1, "M", "M"),
    ] {
        let canvas =
            tab_bar(active, true, theme, width, "", &thermals_fixture()).render(Some(width));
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
    let lay = OverviewLayout::for_frame(width, rows, f, false);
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
        let layout = OverviewLayout::for_frame(120, 27, &f, spaced);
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
        let layout = OverviewLayout::for_frame(120, 40, &f, spaced);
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
        let layout = OverviewLayout::for_frame(120, available_rows, &f, false);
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
    let layout = OverviewLayout::for_frame(120, 40, &f, false);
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

/// The mock terminal can emit an intermediate canvas before its layout is
/// measured. Wait for the settled canvas, with a timeout on regressions.
async fn body_matches(
    frames: &mut (impl Stream<Item = Canvas> + Unpin),
    natural: &str,
    viewport: usize,
    offset: usize,
    hint: &str,
) {
    let expected: Vec<_> = natural.lines().skip(offset).take(viewport).collect();
    let wait = async {
        while let Some(canvas) = frames.next().await {
            let rendered = canvas.to_string();
            let lines: Vec<_> = rendered.lines().collect();
            if lines.len() != viewport + 3 {
                continue;
            }
            let matches_body = lines[3..]
                .iter()
                .take(expected.len())
                .copied()
                .eq(expected.iter().copied());
            let status = lines[1]
                .split_once("SoC")
                .map_or("", |(_, right)| right.trim());
            let matches_hint = status.starts_with(if hint.is_empty() { "Thermals:" } else { hint });
            if matches_body && matches_hint {
                assert!(lines[0].starts_with("Pumas fixture  help: ?"));
                assert!(lines[1].contains("Overview · CPU · GPU · Memory · SoC"));
                assert!(lines[1].trim_end().ends_with("Thermals: Nominal"));
                assert!(lines[2].starts_with('─') && lines[2].chars().all(|c| c == '─'));
                return;
            }
        }
        panic!("the mock UI exited before displaying offset {offset}, hint {hint:?}");
    };
    smol::future::race(wait, async {
        smol::Timer::after(Duration::from_secs(3)).await;
        panic!("expected a {viewport}-row viewport at offset {offset} with hint {hint:?}");
    })
    .await;
}

#[test]
fn resize_and_scroll_tab_bodies() {
    smol::block_on(async {
        let theme = Theme::default();
        let overview_frame = fixture();
        let mut cpu_frame = cpu_fixture();
        // Make one cluster panel taller than the viewport used below.
        cpu_frame.clusters[0]
            .cpus
            .extend((20..32).map(|id| cpu_core(id, 0.0, "0 MHz", 0.0)));
        let ui = OverviewUi::default();
        let compact = overview_text(&overview_frame, 120, 15, ui);
        let at_reported_size = overview_text(&overview_frame, 120, 27, ui);
        assert!(
            at_reported_size
                .lines()
                .last()
                .is_some_and(|line| line.contains('█'))
        );
        let spaced_layout = OverviewLayout::for_frame(120, 27, &overview_frame, true);
        let spaced_at_reported_size = render_to_text(
            overview(&overview_frame, &spaced_layout, ui, true, theme),
            120,
        );
        assert_eq!(spaced_at_reported_size.lines().count(), 25);
        let tall = overview_text(&overview_frame, 120, 33, ui);
        let cpu_body = render_to_text(
            cpu(
                &cpu_frame,
                120,
                theme,
                &TabPanels::default(),
                panel_style(false),
            ),
            120,
        );

        let (tx, rx) = smol::channel::unbounded();
        tx.try_send(Frame {
            thermals: thermals_fixture(),
            overview: overview_frame,
            cpu: cpu_frame,
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        })
        .unwrap();
        let (events, event_rx) = smol::channel::unbounded();
        let header = RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        };
        let mut app = element!(PumasApp(rx: Some(rx), header: Some(header), theme));
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        let resize = |height| events.try_send(TerminalEvent::Resize(120, height)).unwrap();
        let key = |code| {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap()
        };
        let wheel = |kind| {
            events
                .try_send(TerminalEvent::FullscreenMouse(FullscreenMouseEvent::new(
                    kind, 10, 3,
                )))
                .unwrap()
        };

        // At #134's reproduction size the whole dashboard now fits.
        resize(30);
        body_matches(&mut frames, &at_reported_size, 27, 0, "").await;
        key(KeyCode::Char('c'));
        body_matches(&mut frames, &spaced_at_reported_size, 27, 0, "").await;
        key(KeyCode::Char('c'));
        body_matches(&mut frames, &at_reported_size, 27, 0, "").await;

        // A shorter window still scrolls to the last chart.
        resize(18);
        body_matches(&mut frames, &compact, 15, 0, "↓ more").await;
        wheel(MouseEventKind::ScrollDown);
        body_matches(&mut frames, &compact, 15, 2, "↑ more").await;
        wheel(MouseEventKind::ScrollUp);
        body_matches(&mut frames, &compact, 15, 0, "↓ more").await;
        key(KeyCode::PageDown);
        body_matches(&mut frames, &compact, 15, 2, "↑ more").await;

        // Growing the viewport clears the old offset without another sample.
        resize(36);
        body_matches(&mut frames, &tall, 33, 0, "").await;
        resize(13);
        body_matches(&mut frames, &compact, 10, 0, "↓ more").await;
        key(KeyCode::PageDown);
        body_matches(&mut frames, &compact, 10, 7, "↑ more").await;

        // Tabs keep separate offsets. Paging goes through a tall CPU panel,
        // not just between panels, and can reach the last line of the table.
        key(KeyCode::Up);
        key(KeyCode::Right);
        body_matches(&mut frames, &cpu_body, 10, 0, "↓ more").await;
        key(KeyCode::PageDown);
        body_matches(&mut frames, &cpu_body, 10, 9, "↑↓ more").await;
        key(KeyCode::Left);
        body_matches(&mut frames, &compact, 10, 7, "↑ more").await;
        key(KeyCode::Right);
        body_matches(&mut frames, &cpu_body, 10, 9, "↑↓ more").await;
        for offset in [18, 27, 28] {
            key(KeyCode::PageDown);
            let hint = if offset == 28 {
                "↑ more"
            } else {
                "↑↓ more"
            };
            body_matches(&mut frames, &cpu_body, 10, offset, hint).await;
        }
        key(KeyCode::Down);
        body_matches(&mut frames, &cpu_body, 10, 0, "↓ more").await;
    });
}

#[test]
fn overview_panel_controls_and_offscreen_focus() {
    smol::block_on(async {
        let overview_frame = fixture();
        let (tx, rx) = smol::channel::unbounded();
        tx.try_send(Frame {
            thermals: thermals_fixture(),
            overview: overview_frame.clone(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        })
        .unwrap();
        let (events, event_rx) = smol::channel::unbounded();
        let header = RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        };
        let mut app =
            element!(PumasApp(rx: Some(rx), header: Some(header), theme: Theme::default()));
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        let resize = |height| events.try_send(TerminalEvent::Resize(120, height)).unwrap();
        let key = |code| {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap()
        };
        let rendered = |rows, ui| overview_text(&overview_frame, 120, rows, ui);
        let mut ui = OverviewUi::default();

        resize(31);
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;
        key(KeyCode::Char('j'));
        ui.focus = OverviewPanel::GpuAne;
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;
        key(KeyCode::Char('z'));
        ui.toggle_history();
        let live = rendered(28, ui);
        assert!(live.contains("history off"));
        assert!(live.contains("GPU: 5.8 % @ 338 MHz"));
        body_matches(&mut frames, &live, 28, 0, "").await;

        key(KeyCode::Char('Z')); // Uppercase alone is common in terminal input.
        ui.toggle_all_histories();
        let no_history = rendered(28, ui);
        assert_eq!(no_history.matches("history off").count(), 4);
        body_matches(&mut frames, &no_history, 28, 0, "").await;
        key(KeyCode::Char('z')); // Don't change a panel's history while masked.
        let mut shifted = KeyEvent::new(KeyEventKind::Press, KeyCode::Char('z'));
        shifted.modifiers = KeyModifiers::SHIFT;
        events.try_send(TerminalEvent::Key(shifted)).unwrap();
        ui.toggle_all_histories();
        body_matches(&mut frames, &live, 28, 0, "").await;

        key(KeyCode::Left);
        ui.set_folded(true);
        let folded = rendered(28, ui);
        assert!(
            folded
                .lines()
                .any(|line| line.starts_with("╶GPU & ANE  GPU 5.8%"))
        );
        assert!(!folded.contains("GPU: 5.8 % @ 338 MHz"));
        body_matches(&mut frames, &folded, 28, 0, "").await;
        key(KeyCode::Char(' ')); // Space no longer expands the panel.
        key(KeyCode::Char('z')); // Don't change a hidden history preference.
        key(KeyCode::Left); // Folding a folded panel is a no-op.
        key(KeyCode::Right);
        body_matches(&mut frames, &live, 28, 0, "").await;
        key(KeyCode::Right); // Expanding an expanded panel is a no-op.
        key(KeyCode::Left);
        body_matches(&mut frames, &folded, 28, 0, "").await;
        key(KeyCode::Right);
        body_matches(&mut frames, &live, 28, 0, "").await;
        ui.set_folded(false);
        key(KeyCode::Char('z'));
        ui.toggle_history();
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;
        key(KeyCode::Up);
        ui.focus = OverviewPanel::Cpu;
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;

        resize(11);
        body_matches(&mut frames, &rendered(8, ui), 8, 0, "↓ more").await;
        // Paging moves the viewport without silently changing panel focus.
        key(KeyCode::PageDown);
        body_matches(&mut frames, &rendered(8, ui), 8, 7, "↑↓ more").await;
        key(KeyCode::Left); // CPU's heading is offscreen.
        key(KeyCode::Char('j'));
        ui.focus = OverviewPanel::GpuAne;
        body_matches(&mut frames, &rendered(8, ui), 8, 7, "↑↓ more").await;
        key(KeyCode::Down);
        ui.focus = OverviewPanel::Package;
        body_matches(&mut frames, &rendered(8, ui), 8, 7, "↑↓ more").await;
        key(KeyCode::Down);
        ui.focus = OverviewPanel::MemorySwap;
        body_matches(&mut frames, &rendered(8, ui), 8, 9, "↑ more").await;
    });
}

async fn wait_for_text(frames: &mut (impl Stream<Item = Canvas> + Unpin), needle: &str) -> String {
    smol::future::race(
        async {
            while let Some(canvas) = frames.next().await {
                let rendered = canvas.to_string();
                if rendered.contains(needle) {
                    return rendered;
                }
            }
            panic!("the mock UI exited before displaying {needle:?}");
        },
        async {
            smol::Timer::after(Duration::from_secs(3)).await;
            panic!("expected {needle:?}");
        },
    )
    .await
}

// Read the actual cursor styling: comparing plain text would miss duplicate
// highlights or a focus move that did not change layout.
async fn focus_matches(frames: &mut (impl Stream<Item = Canvas> + Unpin), expected: &str) {
    smol::future::race(
        async {
            while let Some(canvas) = frames.next().await {
                if canvas
                    .to_string()
                    .contains("Shortcuts · press any key to close")
                {
                    continue;
                }
                let mut highlighted = String::new();
                for y in 0..canvas.height() {
                    for x in 0..canvas.width() {
                        if let Some(cell) = canvas.cell(x, y)
                            && cell.text_style().is_some_and(|style| style.invert)
                            && let Some(glyph) = cell.text()
                        {
                            highlighted.push_str(glyph);
                        }
                    }
                }
                if highlighted.trim() == expected {
                    return;
                }
            }
            panic!("the mock UI exited before focusing {expected:?}");
        },
        async {
            smol::Timer::after(Duration::from_secs(3)).await;
            panic!("expected only {expected:?} to be focused");
        },
    )
    .await;
}

#[test]
fn arrow_navigation_moves_one_cursor_between_the_tab_bar_and_panes() {
    smol::block_on(async {
        let overview_frame = fixture();
        let (tx, rx) = smol::channel::unbounded();
        tx.try_send(Frame {
            thermals: thermals_fixture(),
            overview: overview_frame.clone(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        })
        .unwrap();
        let (events, event_rx) = smol::channel::unbounded();
        let header = RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        };
        let mut app =
            element!(PumasApp(rx: Some(rx), header: Some(header), theme: Theme::default()));
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        let key = |code| {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap()
        };
        let rows = 28;
        events.try_send(TerminalEvent::Resize(120, 31)).unwrap();
        focus_matches(&mut frames, "CPU Clusters").await;

        let mut ui = OverviewUi::default();
        // Tab and BackTab are no longer shortcuts. The next arrow still acts
        // on the Overview pane in both cases.
        key(KeyCode::Tab);
        key(KeyCode::Left);
        ui.set_folded(true);
        let folded = overview_text(&overview_frame, 120, rows, ui);
        body_matches(&mut frames, &folded, rows, 0, "").await;
        key(KeyCode::BackTab);
        key(KeyCode::Right);
        ui.set_folded(false);
        let expanded = overview_text(&overview_frame, 120, rows, ui);
        body_matches(&mut frames, &expanded, rows, 0, "").await;

        for (code, expected) in [
            (KeyCode::Up, "Overview"),
            (KeyCode::Right, "CPU"),
            (KeyCode::Down, "P0-Cluster"),
            (KeyCode::Down, "P1-Cluster"),
            (KeyCode::Up, "P0-Cluster"),
            (KeyCode::Up, "CPU"),
            (KeyCode::Left, "Overview"),
            (KeyCode::Down, "CPU Clusters"),
        ] {
            key(code);
            focus_matches(&mut frames, expected).await;
        }

        // Moving right reveals tabs that cannot all fit at this width.
        events.try_send(TerminalEvent::Resize(20, 31)).unwrap();
        for (code, expected) in [
            (KeyCode::Up, "Overview"),
            (KeyCode::Right, "CPU"),
            (KeyCode::Right, "GPU"),
            (KeyCode::Right, "Memory"),
            (KeyCode::Right, "SoC"),
            (KeyCode::Left, "Memory"),
        ] {
            key(code);
            focus_matches(&mut frames, expected).await;
        }
    });
}

#[test]
fn shortcuts_overlay_consumes_the_dismissal_key_and_thermal_status_stays_live() {
    smol::block_on(async {
        let (tx, rx) = smol::channel::unbounded();
        let mut frame = Frame {
            thermals: thermals_fixture(),
            overview: fixture(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let normal = overview_text(&frame.overview, 120, 28, OverviewUi::default());
        tx.try_send(frame.clone()).unwrap();
        let (events, event_rx) = smol::channel::unbounded();
        let header = RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        };
        let mut app =
            element!(PumasApp(rx: Some(rx), header: Some(header), theme: Theme::default()));
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        let key = |code| {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap()
        };
        events.try_send(TerminalEvent::Resize(120, 31)).unwrap();
        body_matches(&mut frames, &normal, 28, 0, "").await;

        key(KeyCode::Char('?'));
        let help = wait_for_text(&mut frames, "Shortcuts · press any key to close").await;
        assert!(help.contains("Fold / expand the focused panel"));
        assert!(help.contains("Toggle compact / spaced layout"));
        assert!(help.contains("Shift+Z             Hide / restore all Overview histories"));
        assert!(help.contains("Ctrl+S              Save panel and spacing preferences"));
        assert!(!help.contains("Toggle panel folding"));
        // Up closes the overlay without moving focus to the tab bar.
        key(KeyCode::Up);
        focus_matches(&mut frames, "CPU Clusters").await;
        key(KeyCode::Up);
        focus_matches(&mut frames, "Overview").await;
        key(KeyCode::Right);
        body_matches(
            &mut frames,
            &render_to_text(
                cpu(
                    &frame.cpu,
                    120,
                    Theme::default(),
                    &TabPanels::default(),
                    panel_style(false),
                ),
                120,
            ),
            28,
            0,
            "",
        )
        .await;

        frame.thermals = Thermals {
            pressure: "Heavy".into(),
            is_nominal: false,
        };
        tx.try_send(frame).unwrap();
        let hot = wait_for_text(&mut frames, "Thermals: Heavy").await;
        assert!(
            hot.lines()
                .nth(1)
                .unwrap()
                .trim_end()
                .ends_with("Thermals: Heavy")
        );
        assert!(!hot.lines().skip(3).any(|line| line.contains("Thermals")));
    });
}

#[test]
fn detail_tabs_share_folding_and_global_spacing() {
    smol::block_on(async {
        let theme = Theme::default();
        let frame = Frame {
            thermals: thermals_fixture(),
            overview: fixture(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let soc_rows = soc_fixture();
        let (tx, rx) = smol::channel::unbounded();
        tx.try_send(frame.clone()).unwrap();
        let (events, event_rx) = smol::channel::unbounded();
        let header = RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        };
        let mut app = element!(PumasApp(rx: Some(rx), header: Some(header), soc_rows: Some(soc_rows.clone()), theme));
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        let key = |code| {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap()
        };
        let rows = 40;
        events.try_send(TerminalEvent::Resize(120, 43)).unwrap();
        let overview_at = |spaced| {
            let layout = OverviewLayout::for_frame(120, rows, &frame.overview, spaced);
            render_to_text(
                overview(&frame.overview, &layout, OverviewUi::default(), true, theme),
                120,
            )
        };
        let compact = overview_at(false);
        let spaced = overview_at(true);
        assert_eq!(spaced.lines().count(), compact.lines().count() + 3);
        body_matches(&mut frames, &compact, rows, 0, "").await;
        key(KeyCode::Char('c'));
        body_matches(&mut frames, &spaced, rows, 0, "").await;

        let mut cpu_state = TabPanels::default();
        let cpu_at = |state: &TabPanels, spaced| {
            render_to_text(cpu(&frame.cpu, 120, theme, state, panel_style(spaced)), 120)
        };
        for code in [KeyCode::Up, KeyCode::Right, KeyCode::Down] {
            key(code);
        }
        body_matches(&mut frames, &cpu_at(&cpu_state, true), rows, 0, "").await;
        key(KeyCode::Char('j'));
        key(KeyCode::Left);
        cpu_state.focus = 1;
        cpu_state.set_folded("P1-Cluster", true);
        let folded = cpu_at(&cpu_state, true);
        assert!(
            folded
                .lines()
                .any(|line| line.starts_with("╶P1-Cluster  6 cores"))
        );
        assert!(!folded.contains("1447 MHz"));
        assert!(
            folded.contains('━'),
            "other clusters keep their inline readings"
        );
        body_matches(&mut frames, &folded, rows, 0, "").await;
        key(KeyCode::Char('z')); // In detail tabs history is always visible when expanded.
        key(KeyCode::Char('c'));
        body_matches(&mut frames, &cpu_at(&cpu_state, false), rows, 0, "").await;

        let mut other = TabPanels::default();
        for code in [KeyCode::Up, KeyCode::Up, KeyCode::Right] {
            key(code);
        }
        body_matches(
            &mut frames,
            &render_to_text(gpu(&frame.gpu, 120, theme, &other, panel_style(false)), 120),
            rows,
            0,
            "",
        )
        .await;
        key(KeyCode::Right);
        body_matches(
            &mut frames,
            &render_to_text(
                memory(&frame.memory, 120, theme, &other, panel_style(false)),
                120,
            ),
            rows,
            0,
            "",
        )
        .await;
        key(KeyCode::Right);
        body_matches(
            &mut frames,
            &render_to_text(soc(&soc_rows, 120, theme, &other, panel_style(false)), 120),
            rows,
            0,
            "",
        )
        .await;
        key(KeyCode::Down);
        key(KeyCode::Left);
        other.set_folded("soc", true);
        body_matches(
            &mut frames,
            &render_to_text(soc(&soc_rows, 120, theme, &other, panel_style(false)), 120),
            rows,
            0,
            "",
        )
        .await;
        key(KeyCode::Up);
        for _ in 0..4 {
            key(KeyCode::Left);
        }
        body_matches(&mut frames, &compact, rows, 0, "").await;
        key(KeyCode::Right);
        body_matches(&mut frames, &cpu_at(&cpu_state, false), rows, 0, "").await;
        key(KeyCode::Down); // Start at P0 on re-entry.
        key(KeyCode::Down); // P1 is still folded.
        key(KeyCode::Right);
        cpu_state.set_folded("P1-Cluster", false);
        body_matches(&mut frames, &cpu_at(&cpu_state, false), rows, 0, "").await;
    });
}

#[test]
fn ctrl_s_saves_only_preferences_and_a_new_app_restores_them() {
    smol::block_on(async {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("pumas/config.toml");
        let frame = Frame {
            thermals: thermals_fixture(),
            overview: fixture(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let theme = Theme::default();
        let header = RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        };
        let rows = 40;
        let make_app = |rx| element!(PumasApp(rx: Some(rx), header: Some(header.clone()), settings: Some(StartupSettings::at_path(path.clone())), theme));
        let mut save_key = KeyEvent::new(KeyEventKind::Press, KeyCode::Char('s'));
        save_key.modifiers = KeyModifiers::CONTROL;
        let save = TerminalEvent::Key(save_key);
        let (tx, rx) = smol::channel::unbounded();
        tx.try_send(frame.clone()).unwrap();
        let mut app = make_app(rx);
        let (events, event_rx) = smol::channel::unbounded();
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        let key = |code| {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap()
        };
        events.try_send(TerminalEvent::Resize(120, 43)).unwrap();
        wait_for_text(&mut frames, "CPU Clusters  ").await;
        key(KeyCode::Char('z'));
        key(KeyCode::Left);
        key(KeyCode::Char('Z'));
        key(KeyCode::Char('c'));
        for code in [
            KeyCode::Up,
            KeyCode::Right,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Left,
        ] {
            key(code);
        }
        let mut detail = TabPanels::default();
        detail.set_folded("P1-Cluster", true);
        let folded = render_to_text(cpu(&frame.cpu, 120, theme, &detail, panel_style(true)), 120);
        body_matches(&mut frames, &folded, rows, 0, "").await;
        assert!(!path.exists(), "settings save only on explicit request");
        events.try_send(save.clone()).unwrap();
        wait_for_text(&mut frames, "Settings saved").await;
        let prefs = StartupSettings::at_path(path.clone()).preferences;
        assert!(prefs.spaced);
        assert_eq!(prefs.overview_folded, [OverviewPanel::Cpu].into());
        assert_eq!(prefs.overview_history_off, [OverviewPanel::Cpu].into());
        assert_eq!(prefs.cpu_folded, ["P1-Cluster".into()].into());
        let original = std::fs::read_to_string(&path).unwrap();
        assert!(original.starts_with("version = 1\n"));
        assert!(!original.contains("focus") && !original.contains("hide_all"));

        // A failed save does not cancel the user's changes or erase their file.
        std::fs::write(&path, "version = 2\n").unwrap();
        key(KeyCode::Char('c'));
        events.try_send(save).unwrap();
        let failure = wait_for_text(&mut frames, "Save failed: unsupported settings version").await;
        let lines: Vec<_> = failure.lines().collect();
        let end = lines
            .iter()
            .position(|line| line.starts_with("╶P1-Cluster  6 cores"))
            .unwrap();
        assert!(lines[end].ends_with('─'));
        assert!(lines[end + 1].starts_with("╷S-Cluster"));
        assert!(
            !lines[end - 1].trim().is_empty(),
            "compact mode still applies"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "version = 2\n");
        drop(frames);
        std::fs::write(&path, original).unwrap();

        let (tx, rx) = smol::channel::unbounded();
        tx.try_send(frame.clone()).unwrap();
        let mut app = make_app(rx);
        let (events, event_rx) = smol::channel::unbounded();
        let mut frames = app.mock_terminal_render_loop(MockTerminalConfig::with_events(event_rx));
        events.try_send(TerminalEvent::Resize(120, 43)).unwrap();
        let mut overview_ui = OverviewUi::default();
        overview_ui.toggle_history();
        overview_ui.set_folded(true);
        let layout = OverviewLayout::for_frame(120, rows, &frame.overview, true);
        let restored = render_to_text(
            overview(&frame.overview, &layout, overview_ui, true, theme),
            120,
        );
        body_matches(&mut frames, &restored, rows, 0, "").await;
        for code in [KeyCode::Up, KeyCode::Right] {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap();
        }
        let restored = render_to_text(cpu(&frame.cpu, 120, theme, &detail, panel_style(true)), 120);
        body_matches(&mut frames, &restored, rows, 0, "").await;
        // Entering the body focuses P0. Folding it leaves both panels folded.
        for code in [KeyCode::Down, KeyCode::Left] {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)))
                .unwrap();
        }
        detail.set_folded("P0-Cluster", true);
        let restored = render_to_text(cpu(&frame.cpu, 120, theme, &detail, panel_style(true)), 120);
        body_matches(&mut frames, &restored, rows, 0, "").await;
    });
}

// ─── CPU fixture (mirrors screenshots/3.tab-cpu.png) ─────────────────────────

/// Build one CPU core row. Sparklines are flat (`level` repeated 8×) for a
/// deterministic golden; geometry/alignment is what the snapshot guards.
fn cpu_core(id: u16, act: f64, freq_mhz: &str, freq_pct: f64) -> CpuRow {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let act_level = act.round() as u64;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let freq_level = freq_pct.round() as u64;
    CpuRow {
        id_label: format!("{id:2} -"),
        act_ratio: act / 100.0,
        act_label: format!("{act:.1}%"),
        act_spark: vec![act_level; 8],
        act_spark_max: 105,
        freq_value: freq_mhz.to_string(),
        freq_ratio: freq_pct / 100.0,
        freq_label: format!("{freq_pct:3.0}%"),
        freq_spark: vec![freq_level; 8],
        freq_spark_max: 105,
    }
}

fn cpu_fixture() -> CpuFrame {
    let p0 = CpuCluster {
        name: "P0-Cluster".to_string(),
        cpus: (0..6).map(|id| cpu_core(id, 0.0, "0 MHz", 0.0)).collect(),
    };
    let p1 = CpuCluster {
        name: "P1-Cluster".to_string(),
        cpus: vec![
            cpu_core(6, 15.4, "1447 MHz", 3.0),
            cpu_core(7, 7.8, "1404 MHz", 2.0),
            cpu_core(8, 7.8, "1426 MHz", 3.0),
            cpu_core(9, 2.9, "1486 MHz", 5.0),
            cpu_core(10, 1.9, "1514 MHz", 6.0),
            cpu_core(11, 0.0, "1500 MHz", 5.0),
        ],
    };
    let s = CpuCluster {
        name: "S-Cluster".to_string(),
        cpus: vec![
            cpu_core(12, 1.9, "2138 MHz", 25.0),
            cpu_core(13, 1.9, "2271 MHz", 29.0),
            cpu_core(14, 0.0, "2165 MHz", 26.0),
            cpu_core(15, 0.0, "0 MHz", 0.0),
            cpu_core(16, 0.0, "0 MHz", 0.0),
            cpu_core(17, 0.0, "0 MHz", 0.0),
        ],
    };
    CpuFrame {
        clusters: vec![p0, p1, s],
        freq_table: FreqTable {
            rows: vec![
                (
                    "P-Cluster:".to_string(),
                    "1344 1644 1992 2304 2652 2964 3240 3504 3696 3876 4044 4176 4284 4308 4380"
                        .to_string(),
                ),
                (
                    "S-Cluster:".to_string(),
                    "1308 1620 1980 2292 2580 2880 3180 3432 3648 3828 3984 4104 4188 4236 4284 4308 4332 4428 4512 4608"
                        .to_string(),
                ),
                (String::new(), String::new()),
                (
                    "Note:".to_string(),
                    "Hardware-wise, CPUs quickly shift between the above frequencies.".to_string(),
                ),
            ],
        },
    }
}

#[test]
fn cpu_snapshot() {
    let theme = Theme::default();
    let f = cpu_fixture();
    let el = cpu(&f, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("cpu", &render_to_text(el, 120));
}

// ─── GPU fixture (mirrors screenshots/4.tab-gpu.png) ─────────────────────────

fn gpu_fixture() -> GpuFrame {
    GpuFrame {
        act_ratio: 0.011,
        act_label: "1.1%".to_string(),
        act_spark: vec![1; 8],
        act_spark_max: 105,
        freq_value: "338 MHz".to_string(),
        freq_ratio: 0.0,
        freq_label: format!("{:3.0}%", 0.0),
        freq_spark: vec![0; 8],
        freq_spark_max: 105,
        power_value: "9.73 mW".to_string(),
        power_spark: vec![1; 8],
        power_spark_max: 105,
        peak_text: "Peak: 10.9 % | 121.64 mW".to_string(),
        freq_table: FreqTable {
            rows: vec![
                (
                    "GPU:".to_string(),
                    " 338  486  636  796  888  988 1084 1182 1278 1374 1470 1578 1620".to_string(),
                ),
                (String::new(), String::new()),
                (
                    "Note:".to_string(),
                    "Hardware-wise, GPUs quickly shift between the above frequencies.".to_string(),
                ),
            ],
        },
    }
}

#[test]
fn gpu_snapshot() {
    let theme = Theme::default();
    let f = gpu_fixture();
    let el = gpu(&f, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("gpu", &render_to_text(el, 120));
}

// ─── Memory fixture (mirrors screenshots/5.tab-memory.png) ───────────────────

fn ml(spans: Vec<(&str, ColorRole)>) -> MemLine {
    MemLine {
        spans: spans
            .into_iter()
            .map(|(t, role)| MemSpan {
                text: t.to_string(),
                role,
            })
            .collect(),
    }
}

fn blank_line() -> MemLine {
    MemLine { spans: Vec::new() }
}

fn memory_fixture() -> MemoryFrame {
    use ColorRole::{Accent, Default as Def, GaugeFg, HistoryFg};
    MemoryFrame {
        vm_lines: vec![
            ml(vec![
                ("Physical Memory Total: ", Accent),
                ("121.84 GB", Def),
            ]),
            blank_line(),
            ml(vec![("═══ ACTIVITY MONITOR CALCULATION ═══", Accent)]),
            ml(vec![
                ("App Memory (Anonymous): ", GaugeFg),
                ("46.88 GB", Def),
            ]),
            ml(vec![
                ("Wired Memory:         + ", GaugeFg),
                ("4.32 GB", Def),
            ]),
            ml(vec![
                ("Compressed:           + ", GaugeFg),
                ("1.62 GB", Def),
            ]),
            ml(vec![("                      ─────────", HistoryFg)]),
            ml(vec![
                ("Memory Used Total:      ", Accent),
                ("52.82 GB", Def),
            ]),
            blank_line(),
            ml(vec![("═══ OTHER MEMORY CATEGORIES ═══", HistoryFg)]),
            ml(vec![("Cached Files:         ", GaugeFg), ("20.92 GB", Def)]),
            ml(vec![("Free:                 ", GaugeFg), ("53.21 GB", Def)]),
            ml(vec![("Active:               ", GaugeFg), ("33.15 GB", Def)]),
            ml(vec![("Inactive:             ", GaugeFg), ("31.16 GB", Def)]),
        ],
        sysinfo_lines: vec![
            ml(vec![
                ("RAM Used: ", Accent),
                ("41.3 % = 52.8 GiB / 128.0 GiB (41.3%)", Def),
            ]),
            ml(vec![
                ("Swap Used: ", Accent),
                ("0.0 % = 0.0 B / 0.0 B", Def),
            ]),
            blank_line(),
            ml(vec![
                ("Note: ", HistoryFg),
                (
                    "RAM Used now uses vm_stat for Activity Monitor compatibility",
                    Def,
                ),
            ]),
        ],
    }
}

#[test]
fn memory_snapshot() {
    let theme = Theme::default();
    let f = memory_fixture();
    let el = memory(&f, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("memory", &render_to_text(el, 120));
}

// ─── SoC fixture (mirrors screenshots/6.tab-soc.png) ─────────────────────────

fn soc_fixture() -> SocRows {
    SocRows {
        rows: vec![
            ("SoC brand name:".to_string(), "Apple M5 Max".to_string()),
            ("CPU cores:".to_string(), "18".to_string()),
            ("- Efficiency cores:".to_string(), "12".to_string()),
            ("- Performance cores:".to_string(), "6".to_string()),
            ("GPU cores:".to_string(), "40".to_string()),
            ("Max CPU power:".to_string(), "78 W".to_string()),
            ("Max GPU power:".to_string(), "75 W".to_string()),
            ("Max ANE power:".to_string(), "12 W".to_string()),
        ],
    }
}

#[test]
fn soc_snapshot() {
    let theme = Theme::default();
    let rows = soc_fixture();
    let el = soc(&rows, 120, theme, &TabPanels::default(), panel_style(false));
    assert_flat_snapshot("soc", &render_to_text(el, 120));
}
