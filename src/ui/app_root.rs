//! Root iocraft component: the one-directional data plane's frontend half.
//!
//! `PumasApp` owns the UI-side state (current [`Frame`], selected tab, exit
//! flag), drains the backend channel in a single `use_future`, and handles the
//! keyboard. While no frame has arrived it shows the splash; once frames flow it
//! renders the title bar, the tab bar, and a scrollable viewport for the
//! selected tab.

use std::ops::Range;

use iocraft::prelude::*;
use smol::channel::Receiver;

use crate::{
    backend::frame::{Frame, RenderedHeader, SocRows},
    ui::{
        components::{
            shortcut_help::shortcut_help,
            tab_bar::{TAB_BAR_ROWS, tab_bar},
            title_bar::{TITLE_BAR_ROWS, title_bar},
        },
        layout::OverviewLayout,
        overview_state::{OverviewPanel, OverviewUi},
        panel_state::{TabPanels, focus_step},
        settings::{Preferences, StartupSettings},
        theme::Theme,
        viewport::{NUM_TABS, ScrollState, TabScroll, reveal_section, scroll_event, viewport},
        views::{
            cpu::{self, cpu},
            gpu::{self, gpu},
            memory::{self, memory},
            overview::overview,
            soc::{self, soc},
            splash::splash,
        },
    },
};

const CHROME_ROWS: u16 = TITLE_BAR_ROWS + TAB_BAR_ROWS;
const OVERVIEW_TAB: usize = 0;

#[derive(Clone, Default, PartialEq, Eq)]
struct PanelUi {
    overview: OverviewUi,
    details: [TabPanels; NUM_TABS - 1],
    spaced: bool,
}

impl PanelUi {
    fn from_preferences(prefs: Preferences) -> Self {
        let mut overview = OverviewUi::default();
        for panel in OverviewPanel::ALL {
            overview.restore_panel(
                panel,
                prefs.overview_folded.contains(&panel),
                prefs.overview_history_off.contains(&panel),
            );
        }
        let details = [
            prefs.cpu_folded,
            prefs.gpu_folded,
            prefs.memory_folded,
            prefs.soc_folded,
        ]
        .map(|folded| TabPanels { folded, focus: 0 });
        Self {
            overview,
            details,
            spaced: prefs.spaced,
        }
    }

    fn preferences(&self) -> Preferences {
        let [cpu, gpu, memory, soc] = &self.details;
        let mut prefs = Preferences {
            spaced: self.spaced,
            cpu_folded: cpu.folded.clone(),
            gpu_folded: gpu.folded.clone(),
            memory_folded: memory.folded.clone(),
            soc_folded: soc.folded.clone(),
            ..Preferences::default()
        };
        for panel in OverviewPanel::ALL {
            let (folded, hide_history) = self.overview.panel_choices(panel);
            if folded {
                prefs.overview_folded.insert(panel);
            }
            if hide_history {
                prefs.overview_history_off.insert(panel);
            }
        }
        prefs
    }

    fn sections(
        &self,
        tab: usize,
        frame: &Frame,
        details: &[(&str, usize)],
        width: u16,
        rows: u16,
    ) -> Vec<Range<usize>> {
        if tab == OVERVIEW_TAB {
            let layout =
                OverviewLayout::for_frame(usize::from(width), usize::from(rows), &frame.overview);
            return layout.sections(self.overview, self.spaced);
        }
        self.details[tab - 1].sections(details, self.spaced)
    }

    fn focus(&self, tab: usize) -> usize {
        if tab == OVERVIEW_TAB {
            self.overview.focus.index()
        } else {
            self.details[tab - 1].focus
        }
    }

    fn set_focus(&mut self, tab: usize, panel: usize) {
        if tab == OVERVIEW_TAB {
            self.overview.focus = OverviewPanel::ALL[panel];
        } else {
            self.details[tab - 1].focus = panel;
        }
    }

    fn set_folded(&mut self, tab: usize, details: &[(&str, usize)], folded: bool) {
        if tab == OVERVIEW_TAB {
            self.overview.set_folded(folded);
        } else {
            let state = &mut self.details[tab - 1];
            state.set_folded(details[state.focus].0, folded);
        }
    }
}

fn detail_panels<'a>(tab: usize, frame: &'a Frame, soc: &SocRows) -> Vec<(&'a str, usize)> {
    match tab {
        OVERVIEW_TAB => Vec::new(),
        1 => cpu::body_rows(&frame.cpu).collect(),
        2 => Vec::from(gpu::body_rows(&frame.gpu)),
        3 => Vec::from(memory::body_rows(&frame.memory)),
        _ => Vec::from(soc::body_rows(soc)),
    }
}

fn panel_key(
    key: &KeyEvent,
    tab: usize,
    frame: &Frame,
    soc: &SocRows,
    mut ui: State<PanelUi>,
    scroll: ScrollState,
    (width, rows): (u16, u16),
) {
    let KeyEvent {
        code,
        kind,
        modifiers,
        ..
    } = *key;
    if rows == 0 || kind == KeyEventKind::Release {
        return;
    }
    // Some terminals send an uppercase character without a Shift modifier.
    let all_histories = match code {
        KeyCode::Char('Z') => modifiers.is_empty() || modifiers == KeyModifiers::SHIFT,
        KeyCode::Char('z') => modifiers == KeyModifiers::SHIFT,
        _ => false,
    };
    if tab == OVERVIEW_TAB && all_histories && kind == KeyEventKind::Press {
        let mut next = ui.read().clone();
        next.overview.toggle_all_histories();
        ui.set(next);
        return;
    }
    if !modifiers.is_empty() {
        return;
    }
    if code == KeyCode::Char('c') && kind == KeyEventKind::Press {
        let mut next = ui.read().clone();
        next.spaced = !next.spaced;
        ui.set(next);
        return;
    }
    let forward = match code {
        KeyCode::Down | KeyCode::Char('j') => Some(true),
        KeyCode::Up | KeyCode::Char('k') => Some(false),
        KeyCode::Left | KeyCode::Right if kind == KeyEventKind::Press => None,
        KeyCode::Char('z') if tab == OVERVIEW_TAB && kind == KeyEventKind::Press => None,
        _ => return,
    };
    let mut next = ui.read().clone();
    let details = detail_panels(tab, frame, soc);
    let sections = next.sections(tab, frame, &details, width, rows);
    let current = next.focus(tab).min(sections.len() - 1);
    let in_view = scroll.get()[tab].visible_rows(rows);
    let heading_visible = in_view.contains(&sections[current].start);
    if let Some(forward) = forward {
        let focus = focus_step(&sections, &in_view, current, forward);
        next.set_focus(tab, focus);
        if focus != current || !heading_visible {
            reveal_section(scroll, tab, rows, &sections[focus]);
        }
    } else if heading_visible {
        next.set_focus(tab, current);
        match code {
            KeyCode::Left => next.set_folded(tab, &details, true),
            KeyCode::Right => next.set_folded(tab, &details, false),
            KeyCode::Char('z') => next.overview.toggle_history(),
            _ => {}
        }
    }
    let changed = next != *ui.read();
    if changed {
        ui.set(next);
    }
}

#[derive(Default, Props)]
pub(crate) struct PumasAppProps {
    /// Backend frame stream. Taken once into the draining `use_future`.
    pub rx: Option<Receiver<Frame>>,
    /// Session-static title-bar strings.
    pub header: Option<RenderedHeader>,
    /// Session-static SoC-tab rows (built once, taken into state on first render).
    pub soc_rows: Option<SocRows>,
    /// Loaded settings and their storage, for interactive sessions.
    pub settings: Option<StartupSettings>,
    /// Resolved theme colors.
    pub theme: Theme,
}

#[component]
pub(crate) fn PumasApp(
    mut hooks: Hooks,
    props: &mut PumasAppProps,
) -> impl Into<AnyElement<'static>> {
    let (width, height) = hooks.use_terminal_size();
    let rows = height.saturating_sub(CHROME_ROWS);
    let theme = props.theme;

    let mut frame_state = hooks.use_state(|| Option::<Frame>::None);
    let mut tab = hooks.use_state(|| OVERVIEW_TAB);
    let scroll = hooks.use_state(|| [TabScroll::default(); NUM_TABS]);
    let startup = props.settings.take();
    let panel_ui = hooks.use_state(|| {
        startup.as_ref().map_or_else(PanelUi::default, |settings| {
            PanelUi::from_preferences(settings.preferences.clone())
        })
    });
    let mut notice = hooks.use_state(|| {
        startup
            .as_ref()
            .map_or_else(String::new, |settings| settings.notice.clone())
    });
    let mut saving = hooks.use_state(|| false);
    let save_queue = hooks.use_state(|| {
        let (tx, rx) = smol::channel::bounded::<Preferences>(1);
        (tx, Box::new(rx))
    });
    let (save_tx, save_rx) = save_queue.read().clone();
    hooks.use_future(async move {
        let file = startup.map_or_else(
            || Err("settings unavailable".into()),
            |settings| settings.file,
        );
        while let Ok(prefs) = save_rx.recv().await {
            let result = match &file {
                Ok(file) => {
                    let file = file.clone();
                    smol::unblock(move || file.save(prefs))
                        .await
                        .map_err(|error| error.to_string())
                }
                Err(error) => Err(error.clone()),
            };
            notice.set(match result {
                Ok(()) => "Settings saved".into(),
                Err(error) => format!("Save failed: {error}"),
            });
            saving.set(false);
        }
    });
    let mut help_open = hooks.use_state(|| false);
    let mut should_exit = hooks.use_state(|| false);
    let system = hooks.use_context_mut::<SystemContext>();

    // Header is session-static: take it once into state on first render.
    let header = props.header.take();
    let header = hooks.use_state(move || header.unwrap_or_default());

    // SoC rows are session-static too: take once into state.
    let soc_rows = props.soc_rows.take();
    let soc_rows = hooks.use_state(move || soc_rows.unwrap_or_default());

    // Drain the backend channel. `use_future` spawns exactly once, so taking
    // the receiver out of props here is safe (it is `Some` only on first
    // render). When the collector drops its sender (error or shutdown),
    // `recv()` errors, we fall through and request exit.
    let rx = props.rx.take();
    hooks.use_future(async move {
        if let Some(rx) = rx {
            while let Ok(frame) = rx.recv().await {
                frame_state.set(Some(frame));
            }
        }
        should_exit.set(true);
    });

    // Arrow keys and j/k move panel focus; paging and the wheel stay independent.
    hooks.use_terminal_events(move |event| {
        if help_open.get() {
            if matches!(
                event,
                TerminalEvent::Key(KeyEvent {
                    kind: KeyEventKind::Press,
                    ..
                })
            ) {
                help_open.set(false);
            }
            return;
        }
        if let TerminalEvent::Key(KeyEvent {
            code,
            kind: KeyEventKind::Press,
            modifiers,
            ..
        }) = &event
        {
            if *code == KeyCode::Char('s') && *modifiers == KeyModifiers::CONTROL {
                if !saving.get() && save_tx.try_send(panel_ui.read().preferences()).is_ok() {
                    saving.set(true);
                    notice.set("Saving settings…".into());
                }
                return;
            }
            if !saving.get() && !notice.read().is_empty() {
                notice.set(String::new());
            }
        }
        if matches!(
            event,
            TerminalEvent::Key(KeyEvent {
                code: KeyCode::Char('?'),
                kind: KeyEventKind::Press,
                ..
            })
        ) && frame_state.read().is_some()
        {
            help_open.set(true);
            return;
        }
        let active = tab.get();
        scroll_event(scroll, active, CHROME_ROWS, height, &event);
        if let TerminalEvent::Key(key) = &event
            && let Some(frame) = frame_state.read().as_ref()
        {
            panel_key(
                key,
                active,
                frame,
                &soc_rows.read(),
                panel_ui,
                scroll,
                (width, rows),
            );
        }
        if let TerminalEvent::Key(KeyEvent {
            code,
            kind,
            modifiers,
            ..
        }) = event
        {
            if kind == KeyEventKind::Release {
                return;
            }
            match code {
                KeyCode::Char('q') | KeyCode::Char('x') | KeyCode::Esc => should_exit.set(true),
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    should_exit.set(true);
                }
                KeyCode::BackTab => {
                    let i = tab.get();
                    tab.set(if i == 0 { NUM_TABS - 1 } else { i - 1 });
                }
                KeyCode::Tab => {
                    let step = if modifiers.contains(KeyModifiers::SHIFT) {
                        NUM_TABS - 1
                    } else {
                        1
                    };
                    tab.set((tab.get() + step) % NUM_TABS);
                }
                _ => {}
            }
        }
    });

    // Exit at render time, never inside the event closure.
    if should_exit.get() {
        system.exit();
    }

    let header = header.read();
    let program_name = header.program_name.clone();
    let machine_desc = header.machine_desc.clone();
    let w = usize::from(width);

    // Splash full-screen until the first frame arrives (mirrors the original
    // startup screen, which replaces the whole UI — no title/tab bar).
    let Some(frame) = frame_state.read().clone() else {
        return element! {
            View(width: u32::from(width), height: u32::from(height)) {
                #(vec![splash(w, usize::from(height))])
            }
        }
        .into_any();
    };

    let active = tab.get();
    let tab_scroll = scroll.get()[active];
    let body = (rows > 0).then(|| {
        let ui = panel_ui.read();
        let content = if active == OVERVIEW_TAB {
            let lay = OverviewLayout::for_frame(w, usize::from(rows), &frame.overview);
            overview(&frame.overview, &lay, ui.overview, ui.spaced, theme)
        } else {
            let state = &ui.details[active - 1];
            match active {
                1 => cpu(&frame.cpu, w, theme, state, ui.spaced),
                2 => gpu(&frame.gpu, w, theme, state, ui.spaced),
                3 => memory(&frame.memory, w, theme, state, ui.spaced),
                _ => soc(&soc_rows.read(), w, theme, state, ui.spaced),
            }
        };
        viewport(content, rows, active, scroll)
    });
    let hint = if rows > 0 { tab_scroll.hint(rows) } else { "" };
    let chrome = vec![
        title_bar(program_name, machine_desc, theme.accent, w, &notice.read()),
        tab_bar(active, theme, w, hint, &frame.thermals),
    ];

    let help = help_open
        .get()
        .then(|| shortcut_help(width, height, theme.accent));
    element! {
        View(
            flex_direction: FlexDirection::Column,
            width: u32::from(width),
            height: u32::from(height),
        ) {
            #(chrome)
            #(body)
            #(help)
        }
    }
    .into_any()
}
