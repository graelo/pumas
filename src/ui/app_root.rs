//! Root iocraft component: the one-directional data plane's frontend half.
//!
//! `PumasApp` owns the UI-side state (current [`Frame`], selected tab, exit
//! flag), drains the backend channel in a single `use_future`, and handles the
//! keyboard. While no frame has arrived it shows the splash; once frames flow it
//! renders the title bar, the tab bar, and a scrollable viewport for the
//! selected tab.

use iocraft::prelude::*;
use smol::channel::Receiver;

use crate::{
    backend::frame::{Frame, OverviewFrame, RenderedHeader, SocRows},
    ui::{
        components::{
            shortcut_help::shortcut_help,
            tab_bar::{TAB_BAR_ROWS, tab_bar},
            title_bar::{TITLE_BAR_ROWS, title_bar},
        },
        layout::OverviewLayout,
        overview_state::OverviewUi,
        theme::Theme,
        viewport::{NUM_TABS, ScrollState, TabScroll, reveal_section, scroll_event, viewport},
        views::{cpu::cpu, gpu::gpu, memory::memory, overview::overview, soc::soc, splash::splash},
    },
};

const CHROME_ROWS: u16 = TITLE_BAR_ROWS + TAB_BAR_ROWS;
const OVERVIEW_TAB: usize = 0;

fn overview_key(
    key: &KeyEvent,
    frame: &OverviewFrame,
    mut ui: State<OverviewUi>,
    scroll: ScrollState,
    width: u16,
    rows: u16,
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
    if all_histories && kind == KeyEventKind::Press {
        let mut next = ui.get();
        next.toggle_all_histories();
        ui.set(next);
        return;
    }
    if !modifiers.is_empty() {
        return;
    }
    let forward = match code {
        KeyCode::Down | KeyCode::Char('j') => Some(true),
        KeyCode::Up | KeyCode::Char('k') => Some(false),
        KeyCode::Left | KeyCode::Right | KeyCode::Char('z') if kind == KeyEventKind::Press => None,
        _ => return,
    };
    let mut next = ui.get();
    let previous = next;
    let lay = OverviewLayout::for_frame(usize::from(width), usize::from(rows), frame);
    let sections = lay.sections(next);
    let in_view = scroll.get()[OVERVIEW_TAB].visible_rows(rows);
    let heading_visible = in_view.contains(&sections[next.focus.index()].start);
    if let Some(forward) = forward {
        next.move_focus(&sections, in_view, forward);
        if next.focus != previous.focus || !heading_visible {
            reveal_section(scroll, OVERVIEW_TAB, rows, &sections[next.focus.index()]);
        }
    } else if heading_visible {
        match code {
            KeyCode::Left => next.set_folded(true),
            KeyCode::Right => next.set_folded(false),
            KeyCode::Char('z') => next.toggle_history(),
            _ => {}
        }
    }
    if next != previous {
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
    let overview_ui = hooks.use_state(OverviewUi::default);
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

    // Overview reserves line keys for focus. Paging and wheel stay independent.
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
        scroll_event(
            scroll,
            active,
            CHROME_ROWS,
            height,
            active != OVERVIEW_TAB,
            &event,
        );
        if active == OVERVIEW_TAB
            && let TerminalEvent::Key(key) = &event
            && let Some(frame) = frame_state.read().as_ref()
        {
            overview_key(key, &frame.overview, overview_ui, scroll, width, rows);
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
        let content = match active {
            1 => cpu(&frame.cpu, w, theme),
            2 => gpu(&frame.gpu, w, theme),
            3 => memory(&frame.memory, w, theme),
            4 => soc(&soc_rows.read(), w, theme),
            _ => {
                let ui = overview_ui.get();
                let lay = OverviewLayout::for_frame(w, usize::from(rows), &frame.overview);
                overview(&frame.overview, &lay, ui, theme)
            }
        };
        viewport(content, rows, active, scroll)
    });
    let hint = if rows > 0 { tab_scroll.hint(rows) } else { "" };
    let chrome = vec![
        title_bar(program_name, machine_desc, theme.accent, w),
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
