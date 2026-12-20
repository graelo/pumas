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
            panel::PanelStyle,
            shortcut_help::shortcut_help,
            tab_bar::{TAB_BAR_ROWS, tab_bar},
            title_bar::{TITLE_BAR_ROWS, title_bar},
        },
        layout::OverviewLayout,
        navigation::{Command, Direction, Navigation, PaneCommand, Tab},
        overview_state::{OverviewPanel, OverviewUi},
        panel_state::{TabPanels, focus_step},
        settings::{Preferences, StartupSettings},
        theme::Theme,
        viewport::{ScrollState, TabScroll, reveal_section, scroll_event, viewport},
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
#[derive(Clone, Default, PartialEq, Eq)]
struct PanelUi {
    overview: OverviewUi,
    details: [TabPanels; Tab::COUNT - 1],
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
        tab: Tab,
        frame: &Frame,
        details: &[(&str, usize)],
        width: u16,
        rows: u16,
    ) -> Vec<Range<usize>> {
        if tab == Tab::Overview {
            let layout = OverviewLayout::for_frame(
                usize::from(width),
                usize::from(rows),
                &frame.overview,
                self.spaced,
            );
            return layout.sections(self.overview);
        }
        self.detail(tab).sections(details, self.spaced)
    }

    fn detail(&self, tab: Tab) -> &TabPanels {
        &self.details[tab.detail_index().expect("expected a detail tab")]
    }

    fn focused_index(&self, tab: Tab, panel_count: usize) -> Option<usize> {
        match tab.detail_index() {
            Some(index) => self.details[index].focused_index(panel_count),
            None => Some(self.overview.focus.index()),
        }
    }

    fn set_focus(&mut self, tab: Tab, panel: usize) {
        match tab.detail_index() {
            Some(index) => self.details[index].focus = panel,
            None => self.overview.focus = OverviewPanel::ALL[panel],
        }
    }

    fn set_folded(&mut self, tab: Tab, details: &[(&str, usize)], folded: bool) {
        match tab.detail_index() {
            Some(index) => {
                let state = &mut self.details[index];
                state.set_folded(details[state.focus].0, folded);
            }
            None => self.overview.set_folded(folded),
        }
    }
}

fn detail_panels<'a>(tab: Tab, frame: &'a Frame, soc: &SocRows) -> Vec<(&'a str, usize)> {
    match tab {
        Tab::Overview => Vec::new(),
        Tab::Cpu => cpu::body_rows(&frame.cpu),
        Tab::Gpu => Vec::from(gpu::body_rows(&frame.gpu)),
        Tab::Memory => Vec::from(memory::body_rows(&frame.memory)),
        Tab::Soc => Vec::from(soc::body_rows(soc)),
    }
}

fn navigation_key(
    key: &KeyEvent,
    mut navigation: State<Navigation>,
    frame: &Frame,
    soc: &SocRows,
    mut ui: State<PanelUi>,
    scroll: ScrollState,
    (width, rows): (u16, u16),
) {
    match navigation.get().command(key, rows) {
        Some(Command::MoveTab(direction)) => navigation.set(navigation.get().move_tab(direction)),
        Some(Command::ToggleSpacing) => {
            let mut next = ui.read().clone();
            next.spaced = !next.spaced;
            ui.set(next);
        }
        Some(Command::ToggleAllHistories) => {
            let mut next = ui.read().clone();
            next.overview.toggle_all_histories();
            ui.set(next);
        }
        Some(Command::Pane(command)) => {
            apply_pane_command(command, navigation, frame, soc, ui, scroll, (width, rows));
        }
        None => {}
    }
}

fn apply_pane_command(
    command: PaneCommand,
    mut navigation: State<Navigation>,
    frame: &Frame,
    soc: &SocRows,
    mut ui: State<PanelUi>,
    scroll: ScrollState,
    (width, rows): (u16, u16),
) {
    let tab = navigation.get().tab;
    let details = detail_panels(tab, frame, soc);
    let mut next = ui.read().clone();
    let sections = next.sections(tab, frame, &details, width, rows);
    let Some(current) = next.focused_index(tab, sections.len()) else {
        return;
    };
    let in_view = scroll.get()[tab.index()].visible_rows(rows);
    let heading_visible = in_view.contains(&sections[current].start);

    match command {
        PaneCommand::Enter => {
            next.set_focus(tab, 0);
            reveal_section(scroll, tab, rows, &sections[0]);
            navigation.set(Navigation {
                tab,
                on_tab_bar: false,
            });
        }
        PaneCommand::Move(Direction::Previous) if current == 0 => {
            // Even if paging hid the first heading, Up can reach the tab bar
            // without resetting this tab's scroll position.
            navigation.set(Navigation {
                tab,
                on_tab_bar: true,
            });
        }
        PaneCommand::Move(direction) => {
            let focus = focus_step(&sections, &in_view, current, direction);
            next.set_focus(tab, focus);
            if focus != current || !heading_visible {
                reveal_section(scroll, tab, rows, &sections[focus]);
            }
        }
        PaneCommand::SetFolded(folded) if heading_visible => {
            next.set_focus(tab, current);
            next.set_folded(tab, &details, folded);
        }
        PaneCommand::ToggleHistory if heading_visible => next.overview.toggle_history(),
        PaneCommand::SetFolded(_) | PaneCommand::ToggleHistory => {}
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
    let navigation = hooks.use_state(Navigation::default);
    let scroll = hooks.use_state(|| [TabScroll::default(); Tab::COUNT]);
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

    // Movement and focus are independent from paging and the wheel.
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
        scroll_event(scroll, navigation.get().tab, CHROME_ROWS, height, &event);
        if let TerminalEvent::Key(key) = &event
            && let Some(frame) = frame_state.read().as_ref()
        {
            navigation_key(
                key,
                navigation,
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

    let nav = navigation.get();
    let active = nav.tab;
    let tabs_focused = nav.tabs_focused(rows);
    let tab_scroll = scroll.get()[active.index()];
    let body = (rows > 0).then(|| {
        let ui = panel_ui.read();
        let style = PanelStyle {
            spaced: ui.spaced,
            focused: !tabs_focused,
        };
        let content = match active {
            Tab::Overview => {
                let lay =
                    OverviewLayout::for_frame(w, usize::from(rows), &frame.overview, ui.spaced);
                overview(&frame.overview, &lay, ui.overview, style.focused, theme)
            }
            Tab::Cpu => cpu(&frame.cpu, w, theme, ui.detail(active), style),
            Tab::Gpu => gpu(&frame.gpu, w, theme, ui.detail(active), style),
            Tab::Memory => memory(&frame.memory, w, theme, ui.detail(active), style),
            Tab::Soc => soc(&soc_rows.read(), w, theme, ui.detail(active), style),
        };
        viewport(content, rows, active, scroll)
    });
    let hint = if rows > 0 { tab_scroll.hint(rows) } else { "" };
    let chrome = vec![
        title_bar(program_name, machine_desc, theme.accent, w, &notice.read()),
        tab_bar(active, tabs_focused, theme, w, hint, &frame.thermals),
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
