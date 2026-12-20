//! Keyboard, viewport, and preference regressions in the mock terminal.

use std::time::Duration;

use iocraft::prelude::*;
use smol::{
    channel::Sender,
    stream::{Stream, StreamExt},
};

use crate::ui::app_root::PumasApp;
use crate::ui::layout::OverviewLayout;
use crate::ui::overview_state::{OverviewPanel, OverviewUi};
use crate::ui::panel_state::TabPanels;
use crate::ui::session::{RenderedHeader, Session};
use crate::ui::settings::StartupSettings;
use crate::ui::snapshot::render_to_text;
use crate::ui::telemetry::{
    self, DisplaySample, DisplayStream,
    frame::{Frame, Thermals},
};
use crate::ui::theme::Theme;
use crate::ui::views::{cpu::cpu, gpu::gpu, memory::memory, overview::overview, soc::soc};

use super::{
    fixtures::{
        cpu_core, cpu_fixture, fixture, gpu_fixture, memory_fixture, soc_fixture, thermals_fixture,
    },
    overview_text, panel_style,
};

struct DashboardInput {
    frames: Sender<Frame>,
    events: Sender<TerminalEvent>,
}

impl DashboardInput {
    fn sample(&self, frame: Frame) {
        self.frames.try_send(frame).unwrap();
    }

    fn event(&self, event: TerminalEvent) {
        self.events.try_send(event).unwrap();
    }

    fn resize(&self, width: u16, height: u16) {
        self.event(TerminalEvent::Resize(width, height));
    }

    fn key(&self, code: KeyCode) {
        self.event(TerminalEvent::Key(KeyEvent::new(KeyEventKind::Press, code)));
    }

    fn wheel(&self, kind: MouseEventKind) {
        self.event(TerminalEvent::FullscreenMouse(FullscreenMouseEvent::new(
            kind, 10, 3,
        )));
    }
}

fn dashboard(
    frame: Frame,
    settings: Option<StartupSettings>,
) -> (DashboardInput, AnyElement<'static>, MockTerminalConfig) {
    let (frames, rx) = smol::channel::unbounded();
    frames.try_send(frame).unwrap();
    let mut session = Some(Session {
        header: RenderedHeader {
            program_name: "Pumas fixture".into(),
            ..Default::default()
        },
        soc_rows: soc_fixture(),
    });
    let samples = Box::pin(rx.map(move |frame| {
        Ok(DisplaySample {
            frame,
            session: session.take(),
        })
    }));
    let (events, app, terminal) = mock_dashboard(samples, settings);
    (DashboardInput { frames, events }, app, terminal)
}

fn mock_dashboard(
    samples: DisplayStream,
    settings: Option<StartupSettings>,
) -> (
    Sender<TerminalEvent>,
    AnyElement<'static>,
    MockTerminalConfig,
) {
    let (events, event_rx) = smol::channel::unbounded();
    let app = element! {
        PumasApp(samples: Some(samples), settings, theme: Theme::default())
    }
    .into_any();
    (events, app, MockTerminalConfig::with_events(event_rx))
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
            let (body, empty_tail) = lines[3..].split_at(expected.len());
            let matches_body =
                body == expected && empty_tail.iter().all(|row| row.trim().is_empty());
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

fn dashboard_fixture() -> Frame {
    Frame {
        thermals: thermals_fixture(),
        overview: fixture(),
        cpu: cpu_fixture(),
        gpu: gpu_fixture(),
        memory: memory_fixture(),
    }
}

#[test]
fn selection_hides_tabs_and_panes_before_fitting_and_navigation() {
    smol::block_on(async {
        let tmp = tempfile::tempdir().unwrap();
        let settings = StartupSettings::at_path_with_metrics(
            tmp.path().join("config.toml"),
            Some("soc,memory,package".parse().unwrap()),
        );
        let (input, mut app, terminal) = dashboard(dashboard_fixture(), Some(settings));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 23);
        let overview = wait_for_text(&mut frames, "Memory & SWAP").await;
        let tabs = overview.lines().nth(1).unwrap();
        assert_eq!(tabs.trim(), "Overview · Memory · SoC");
        assert!(overview.contains("Package"));
        for hidden in ["CPU Clusters", "GPU & ANE", "Thermals", "Nominal"] {
            assert!(!overview.contains(hidden), "unexpected {hidden:?}");
        }

        input.resize(16, 8);
        focus_matches(&mut frames, "Overview").await;
        for (code, expected) in [
            (KeyCode::Down, "Package"),
            (KeyCode::Down, "Memory & SWAP"),
            (KeyCode::Up, "Package"),
            (KeyCode::Up, "Overview"),
            (KeyCode::Right, "Memory"),
            (KeyCode::Right, "SoC"),
            (KeyCode::Left, "Memory"),
        ] {
            input.key(code);
            focus_matches(&mut frames, expected).await;
        }
    });
}

#[test]
fn single_group_soc_and_thermals_have_readable_startup_views() {
    smol::block_on(async {
        let tmp = tempfile::tempdir().unwrap();
        let settings = |group: &str| {
            StartupSettings::at_path_with_metrics(
                tmp.path().join("config.toml"),
                Some(group.parse().unwrap()),
            )
        };
        let frame = dashboard_fixture();
        let (input, mut app, terminal) = dashboard(frame.clone(), Some(settings("soc")));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(80, 20);
        let soc = wait_for_text(&mut frames, "SoC Information").await;
        assert_eq!(soc.lines().nth(1).unwrap().trim(), "SoC");
        input.key(KeyCode::Down);
        focus_matches(&mut frames, "SoC Information").await;
        drop(frames);

        let (input, mut app, terminal) = dashboard(frame.clone(), Some(settings("thermals")));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(22, 8);
        let view = wait_for_text(&mut frames, "Thermals: Nominal").await;
        assert_eq!(view.lines().nth(1).unwrap().trim(), "Overview");
        assert_eq!(view.lines().nth(3).unwrap().trim(), "Thermals: Nominal");
        input.resize(8, 8);
        input.key(KeyCode::Down); // The readout is not an actionable pane.
        input.sample(Frame {
            thermals: Thermals {
                pressure: "Heavy".into(),
                is_nominal: false,
            },
            ..frame
        });
        let hot = wait_for_text(&mut frames, "Heavy").await;
        assert_eq!(hot.lines().nth(3).unwrap().trim(), "Heavy");
    });
}

#[test]
fn saving_a_metric_override_preserves_hidden_panel_preferences() {
    smol::block_on(async {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let legacy = concat!(
            "version = 1\n[preferences]\n",
            "overview_folded = ['gpu-ane']\n",
            "overview_history_off = ['cpu']\n",
            "cpu_folded = ['P1-Cluster']\n",
        );
        std::fs::write(&path, legacy).unwrap();
        let frame = dashboard_fixture();
        let settings =
            StartupSettings::at_path_with_metrics(path.clone(), Some("memory".parse().unwrap()));
        let (input, mut app, terminal) = dashboard(frame.clone(), Some(settings));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 23);
        wait_for_text(&mut frames, "Memory & SWAP").await;
        assert_eq!(std::fs::read_to_string(&path).unwrap(), legacy);
        let mut save_key = KeyEvent::new(KeyEventKind::Press, KeyCode::Char('s'));
        save_key.modifiers = KeyModifiers::CONTROL;
        input.event(TerminalEvent::Key(save_key));
        wait_for_text(&mut frames, "Settings saved").await;
        drop(frames);

        let settings = StartupSettings::at_path(path);
        assert_eq!(settings.preferences.metrics.to_string(), "memory");
        assert_eq!(
            settings.preferences.overview_folded,
            [OverviewPanel::GpuAne].into()
        );
        assert_eq!(
            settings.preferences.overview_history_off,
            [OverviewPanel::Cpu].into()
        );
        assert_eq!(
            settings.preferences.cpu_folded,
            ["P1-Cluster".into()].into()
        );
        let (input, mut app, terminal) = dashboard(frame, Some(settings));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 23);
        let restored = wait_for_text(&mut frames, "Memory & SWAP").await;
        assert_eq!(restored.lines().nth(1).unwrap().trim(), "Overview · Memory");
        assert!(!restored.contains("GPU & ANE"));
    });
}

#[test]
fn full_jsonl_drives_the_live_dashboard() {
    smol::block_on(async {
        let (tx, rx) = smol::channel::unbounded();
        let sample = pumas_collector::Sample::from_jsonl(include_str!(
            "../../../../schema/sample-output-full.json"
        ))
        .unwrap();
        tx.try_send(sample.to_jsonl()).unwrap();

        let (events, mut app, terminal) = mock_dashboard(telemetry::from_jsonl(rx, 128), None);
        let mut frames = app.mock_terminal_render_loop(terminal);
        events.try_send(TerminalEvent::Resize(120, 43)).unwrap();
        let overview = wait_for_text(&mut frames, "3.75 W (peak: 3.75 W)").await;
        assert!(overview.lines().next().unwrap().contains("Apple M1"));

        for _ in 0..3 {
            events
                .try_send(TerminalEvent::Key(KeyEvent::new(
                    KeyEventKind::Press,
                    KeyCode::Right,
                )))
                .unwrap();
        }
        let memory = wait_for_text(&mut frames, "Physical Memory Total:").await;
        assert!(memory.contains("5.50 GB"));
        drop(tx);
    });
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
        let spaced_layout =
            OverviewLayout::for_frame(120, 27, &overview_frame, true, &OverviewPanel::ALL);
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

        let frame = Frame {
            thermals: thermals_fixture(),
            overview: overview_frame,
            cpu: cpu_frame,
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let (input, mut app, terminal) = dashboard(frame, None);
        let mut frames = app.mock_terminal_render_loop(terminal);

        // At #134's reproduction size the whole dashboard now fits.
        input.resize(120, 30);
        body_matches(&mut frames, &at_reported_size, 27, 0, "").await;
        input.key(KeyCode::Char('c'));
        body_matches(&mut frames, &spaced_at_reported_size, 27, 0, "").await;
        input.key(KeyCode::Char('c'));
        body_matches(&mut frames, &at_reported_size, 27, 0, "").await;

        // A shorter window still scrolls to the last chart.
        input.resize(120, 18);
        body_matches(&mut frames, &compact, 15, 0, "↓ more").await;
        input.wheel(MouseEventKind::ScrollDown);
        body_matches(&mut frames, &compact, 15, 2, "↑ more").await;
        input.wheel(MouseEventKind::ScrollUp);
        body_matches(&mut frames, &compact, 15, 0, "↓ more").await;
        input.key(KeyCode::PageDown);
        body_matches(&mut frames, &compact, 15, 2, "↑ more").await;

        // Growing the viewport clears the old offset without another sample.
        input.resize(120, 36);
        body_matches(&mut frames, &tall, 33, 0, "").await;
        input.resize(120, 13);
        body_matches(&mut frames, &compact, 10, 0, "↓ more").await;
        input.key(KeyCode::PageDown);
        body_matches(&mut frames, &compact, 10, 7, "↑ more").await;

        // Tabs keep separate offsets. Paging goes through a tall CPU panel,
        // not just between panels, and can reach the last line of the table.
        input.key(KeyCode::Right);
        body_matches(&mut frames, &cpu_body, 10, 0, "↓ more").await;
        input.key(KeyCode::PageDown);
        body_matches(&mut frames, &cpu_body, 10, 9, "↑↓ more").await;
        input.key(KeyCode::Left);
        body_matches(&mut frames, &compact, 10, 7, "↑ more").await;
        input.key(KeyCode::Right);
        body_matches(&mut frames, &cpu_body, 10, 9, "↑↓ more").await;
        for offset in [18, 27, 28] {
            input.key(KeyCode::PageDown);
            let hint = if offset == 28 {
                "↑ more"
            } else {
                "↑↓ more"
            };
            body_matches(&mut frames, &cpu_body, 10, offset, hint).await;
        }
        input.key(KeyCode::Down);
        body_matches(&mut frames, &cpu_body, 10, 0, "↓ more").await;
    });
}

#[test]
fn overview_panel_controls_and_offscreen_focus() {
    smol::block_on(async {
        let overview_frame = fixture();
        let frame = Frame {
            thermals: thermals_fixture(),
            overview: overview_frame.clone(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let (input, mut app, terminal) = dashboard(frame, None);
        let mut frames = app.mock_terminal_render_loop(terminal);

        let rendered = |rows, ui| overview_text(&overview_frame, 120, rows, ui);
        let mut ui = OverviewUi::default();

        input.resize(120, 31);
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;
        input.key(KeyCode::Down);
        input.key(KeyCode::Char('j'));
        ui.focus = OverviewPanel::GpuAne;
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;
        input.key(KeyCode::Char('z'));
        ui.toggle_history();
        let live = rendered(28, ui);
        assert!(live.contains("history off"));
        assert!(live.contains("GPU: 5.8 % @ 338 MHz"));
        body_matches(&mut frames, &live, 28, 0, "").await;

        input.key(KeyCode::Char('Z')); // Uppercase alone is common in terminal input.
        ui.toggle_all_histories();
        let no_history = rendered(28, ui);
        assert_eq!(no_history.matches("history off").count(), 4);
        body_matches(&mut frames, &no_history, 28, 0, "").await;
        input.key(KeyCode::Char('z')); // Don't change a panel's history while masked.
        let mut shifted = KeyEvent::new(KeyEventKind::Press, KeyCode::Char('z'));
        shifted.modifiers = KeyModifiers::SHIFT;
        input.event(TerminalEvent::Key(shifted));
        ui.toggle_all_histories();
        body_matches(&mut frames, &live, 28, 0, "").await;

        input.key(KeyCode::Left);
        ui.set_folded(true);
        let folded = rendered(28, ui);
        assert!(
            folded
                .lines()
                .any(|line| line.starts_with("╶GPU & ANE  GPU 5.8%"))
        );
        assert!(!folded.contains("GPU: 5.8 % @ 338 MHz"));
        body_matches(&mut frames, &folded, 28, 0, "").await;
        input.key(KeyCode::Char(' ')); // Space no longer expands the panel.
        input.key(KeyCode::Char('z')); // Don't change a hidden history preference.
        input.key(KeyCode::Left); // Folding a folded panel is a no-op.
        input.key(KeyCode::Right);
        body_matches(&mut frames, &live, 28, 0, "").await;
        input.key(KeyCode::Right); // Expanding an expanded panel is a no-op.
        input.key(KeyCode::Left);
        body_matches(&mut frames, &folded, 28, 0, "").await;
        input.key(KeyCode::Right);
        body_matches(&mut frames, &live, 28, 0, "").await;
        ui.set_folded(false);
        input.key(KeyCode::Char('z'));
        ui.toggle_history();
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;
        input.key(KeyCode::Up);
        ui.focus = OverviewPanel::Cpu;
        body_matches(&mut frames, &rendered(28, ui), 28, 0, "").await;

        input.resize(120, 11);
        body_matches(&mut frames, &rendered(8, ui), 8, 0, "↓ more").await;
        // Paging moves the viewport without silently changing panel focus.
        input.key(KeyCode::PageDown);
        body_matches(&mut frames, &rendered(8, ui), 8, 7, "↑↓ more").await;
        input.key(KeyCode::Left); // CPU's heading is offscreen.
        input.key(KeyCode::Char('j'));
        ui.focus = OverviewPanel::GpuAne;
        body_matches(&mut frames, &rendered(8, ui), 8, 7, "↑↓ more").await;
        input.key(KeyCode::Down);
        ui.focus = OverviewPanel::Package;
        body_matches(&mut frames, &rendered(8, ui), 8, 7, "↑↓ more").await;
        input.key(KeyCode::Down);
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
        let frame = Frame {
            thermals: thermals_fixture(),
            overview: overview_frame.clone(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let (input, mut app, terminal) = dashboard(frame, None);
        let mut frames = app.mock_terminal_render_loop(terminal);

        let rows = 28;
        input.resize(120, 31);
        focus_matches(&mut frames, "Overview").await;

        // Arrow navigation starts on the tab bar rather than the first panel.
        for (code, expected) in [
            (KeyCode::Right, "CPU"),
            (KeyCode::Left, "Overview"),
            (KeyCode::Down, "CPU Clusters"),
        ] {
            input.key(code);
            focus_matches(&mut frames, expected).await;
        }

        let mut ui = OverviewUi::default();
        // Tab and BackTab are no longer shortcuts. The next arrow still acts
        // on the Overview pane in both cases.
        input.key(KeyCode::Tab);
        input.key(KeyCode::Left);
        ui.set_folded(true);
        let folded = overview_text(&overview_frame, 120, rows, ui);
        body_matches(&mut frames, &folded, rows, 0, "").await;
        input.key(KeyCode::BackTab);
        input.key(KeyCode::Right);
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
            input.key(code);
            focus_matches(&mut frames, expected).await;
        }

        // Moving right reveals tabs that cannot all fit at this width.
        input.resize(20, 31);
        for (code, expected) in [
            (KeyCode::Up, "Overview"),
            (KeyCode::Right, "CPU"),
            (KeyCode::Right, "GPU"),
            (KeyCode::Right, "Memory"),
            (KeyCode::Right, "SoC"),
            (KeyCode::Left, "Memory"),
        ] {
            input.key(code);
            focus_matches(&mut frames, expected).await;
        }
    });
}

#[test]
fn detail_focus_and_fold_action_follow_the_remaining_panes() {
    smol::block_on(async {
        let mut frame = Frame {
            thermals: thermals_fixture(),
            overview: fixture(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let (input, mut app, terminal) = dashboard(frame.clone(), None);
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 43);
        focus_matches(&mut frames, "Overview").await;
        for code in [KeyCode::Right, KeyCode::Down, KeyCode::Down, KeyCode::Down] {
            input.key(code);
        }
        focus_matches(&mut frames, "S-Cluster").await;

        frame.cpu.clusters.truncate(1);
        input.sample(frame.clone());
        focus_matches(&mut frames, "Frequencies").await;
        input.key(KeyCode::Left);
        let mut state = TabPanels::default();
        state.set_folded("frequencies", true);
        let folded = render_to_text(
            cpu(
                &frame.cpu,
                120,
                Theme::default(),
                &state,
                panel_style(false),
            ),
            120,
        );
        body_matches(&mut frames, &folded, 40, 0, "").await;
    });
}

#[test]
fn shortcuts_overlay_consumes_the_dismissal_key_and_thermal_status_stays_live() {
    smol::block_on(async {
        let mut frame = Frame {
            thermals: thermals_fixture(),
            overview: fixture(),
            cpu: cpu_fixture(),
            gpu: gpu_fixture(),
            memory: memory_fixture(),
        };
        let normal = overview_text(&frame.overview, 120, 28, OverviewUi::default());
        let (input, mut app, terminal) = dashboard(frame.clone(), None);
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 31);
        body_matches(&mut frames, &normal, 28, 0, "").await;
        input.key(KeyCode::Down);
        focus_matches(&mut frames, "CPU Clusters").await;

        input.key(KeyCode::Char('?'));
        let help = wait_for_text(&mut frames, "Shortcuts · press any key to close").await;
        assert!(help.contains("Fold / expand the focused panel"));
        assert!(help.contains("Toggle compact / spaced layout"));
        assert!(help.contains("Shift+Z             Hide / restore all Overview histories"));
        assert!(help.contains("Ctrl+S              Save display preferences"));
        assert!(!help.contains("Toggle panel folding"));
        // Up closes the overlay without moving focus to the tab bar.
        input.key(KeyCode::Up);
        focus_matches(&mut frames, "CPU Clusters").await;
        input.key(KeyCode::Up);
        focus_matches(&mut frames, "Overview").await;
        input.key(KeyCode::Right);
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
        input.sample(frame);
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
        let (input, mut app, terminal) = dashboard(frame.clone(), None);
        let mut frames = app.mock_terminal_render_loop(terminal);
        let rows = 40;
        input.resize(120, 43);
        let overview_at = |spaced| {
            let layout =
                OverviewLayout::for_frame(120, rows, &frame.overview, spaced, &OverviewPanel::ALL);
            render_to_text(
                overview(&frame.overview, &layout, OverviewUi::default(), true, theme),
                120,
            )
        };
        let compact = overview_at(false);
        let spaced = overview_at(true);
        assert_eq!(spaced.lines().count(), compact.lines().count() + 3);
        body_matches(&mut frames, &compact, rows, 0, "").await;
        input.key(KeyCode::Char('c'));
        body_matches(&mut frames, &spaced, rows, 0, "").await;

        let mut cpu_state = TabPanels::default();
        let cpu_at = |state: &TabPanels, spaced| {
            render_to_text(cpu(&frame.cpu, 120, theme, state, panel_style(spaced)), 120)
        };
        for code in [KeyCode::Right, KeyCode::Down] {
            input.key(code);
        }
        body_matches(&mut frames, &cpu_at(&cpu_state, true), rows, 0, "").await;
        input.key(KeyCode::Char('j'));
        input.key(KeyCode::Left);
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
        input.key(KeyCode::Char('z')); // In detail tabs history is always visible when expanded.
        input.key(KeyCode::Char('c'));
        body_matches(&mut frames, &cpu_at(&cpu_state, false), rows, 0, "").await;

        let mut other = TabPanels::default();
        for code in [KeyCode::Up, KeyCode::Up, KeyCode::Right] {
            input.key(code);
        }
        body_matches(
            &mut frames,
            &render_to_text(gpu(&frame.gpu, 120, theme, &other, panel_style(false)), 120),
            rows,
            0,
            "",
        )
        .await;
        input.key(KeyCode::Right);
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
        input.key(KeyCode::Right);
        body_matches(
            &mut frames,
            &render_to_text(soc(&soc_rows, 120, theme, &other, panel_style(false)), 120),
            rows,
            0,
            "",
        )
        .await;
        input.key(KeyCode::Down);
        input.key(KeyCode::Left);
        other.set_folded("soc", true);
        body_matches(
            &mut frames,
            &render_to_text(soc(&soc_rows, 120, theme, &other, panel_style(false)), 120),
            rows,
            0,
            "",
        )
        .await;
        input.key(KeyCode::Up);
        for _ in 0..4 {
            input.key(KeyCode::Left);
        }
        body_matches(&mut frames, &compact, rows, 0, "").await;
        input.key(KeyCode::Right);
        body_matches(&mut frames, &cpu_at(&cpu_state, false), rows, 0, "").await;
        input.key(KeyCode::Down); // Start at P0 on re-entry.
        input.key(KeyCode::Down); // P1 is still folded.
        input.key(KeyCode::Right);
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
        let rows = 40;
        let mut save_key = KeyEvent::new(KeyEventKind::Press, KeyCode::Char('s'));
        save_key.modifiers = KeyModifiers::CONTROL;
        let save = TerminalEvent::Key(save_key);
        let (input, mut app, terminal) =
            dashboard(frame.clone(), Some(StartupSettings::at_path(path.clone())));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 43);
        focus_matches(&mut frames, "Overview").await;
        input.key(KeyCode::Down);
        input.key(KeyCode::Char('z'));
        input.key(KeyCode::Left);
        input.key(KeyCode::Char('Z'));
        input.key(KeyCode::Char('c'));
        for code in [
            KeyCode::Up,
            KeyCode::Right,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Left,
        ] {
            input.key(code);
        }
        let mut detail = TabPanels::default();
        detail.set_folded("P1-Cluster", true);
        let folded = render_to_text(cpu(&frame.cpu, 120, theme, &detail, panel_style(true)), 120);
        body_matches(&mut frames, &folded, rows, 0, "").await;
        assert!(!path.exists(), "settings save only on explicit request");
        input.event(save.clone());
        wait_for_text(&mut frames, "Settings saved").await;
        let prefs = StartupSettings::at_path(path.clone()).preferences;
        assert!(prefs.spaced);
        assert_eq!(prefs.overview_folded, [OverviewPanel::Cpu].into());
        assert_eq!(prefs.overview_history_off, [OverviewPanel::Cpu].into());
        assert_eq!(prefs.cpu_folded, ["P1-Cluster".into()].into());
        let original = std::fs::read_to_string(&path).unwrap();
        assert!(original.starts_with("version = 2\n"));
        assert!(!original.contains("focus") && !original.contains("hide_all"));

        // A failed save does not cancel the user's changes or erase their file.
        std::fs::write(&path, "version = 3\n").unwrap();
        input.key(KeyCode::Char('c'));
        input.event(save);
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
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "version = 3\n");
        drop(frames);
        std::fs::write(&path, original).unwrap();

        let (input, mut app, terminal) =
            dashboard(frame.clone(), Some(StartupSettings::at_path(path.clone())));
        let mut frames = app.mock_terminal_render_loop(terminal);
        input.resize(120, 43);
        let mut overview_ui = OverviewUi::default();
        overview_ui.toggle_history();
        overview_ui.set_folded(true);
        let layout =
            OverviewLayout::for_frame(120, rows, &frame.overview, true, &OverviewPanel::ALL);
        let restored = render_to_text(
            overview(&frame.overview, &layout, overview_ui, true, theme),
            120,
        );
        body_matches(&mut frames, &restored, rows, 0, "").await;
        input.key(KeyCode::Right);
        let restored = render_to_text(cpu(&frame.cpu, 120, theme, &detail, panel_style(true)), 120);
        body_matches(&mut frames, &restored, rows, 0, "").await;
        // Entering the body focuses P0. Folding it leaves both panels folded.
        for code in [KeyCode::Down, KeyCode::Left] {
            input.key(code);
        }
        detail.set_folded("P0-Cluster", true);
        let restored = render_to_text(cpu(&frame.cpu, 120, theme, &detail, panel_style(true)), 120);
        body_matches(&mut frames, &restored, rows, 0, "").await;
    });
}
