//! A clipped scroll viewport with one position per tab.

use std::ops::Range;

use iocraft::prelude::*;

use crate::ui::components::tab_bar::TAB_TITLES;

pub(crate) const NUM_TABS: usize = TAB_TITLES.len();
const WHEEL_ROWS: i32 = 3;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TabScroll {
    content_rows: u16,
    offset: u16,
}

pub(crate) type ScrollState = State<[TabScroll; NUM_TABS]>;

impl TabScroll {
    fn max_offset(self, rows: u16) -> u16 {
        self.content_rows.saturating_sub(rows)
    }

    fn offset(self, rows: u16) -> u16 {
        self.offset.min(self.max_offset(rows))
    }

    pub(crate) fn visible_rows(self, rows: u16) -> Range<usize> {
        let start = usize::from(self.offset(rows));
        start..start + usize::from(rows)
    }

    pub(crate) fn hint(self, rows: u16) -> &'static str {
        match (
            self.offset(rows) > 0,
            self.offset(rows) < self.max_offset(rows),
        ) {
            (true, true) => "↑↓ more",
            (true, false) => "↑ more",
            (false, true) => "↓ more",
            (false, false) => "",
        }
    }
}

/// Reveal a section without scrolling farther than necessary. If it is taller
/// than the viewport, start at its heading so it can be paged through.
pub(crate) fn reveal_section(
    mut state: ScrollState,
    tab: usize,
    rows: u16,
    section: &Range<usize>,
) {
    let mut tabs = state.get();
    let scroll = &mut tabs[tab];
    let start = u16::try_from(section.start).unwrap_or(u16::MAX);
    let end = u16::try_from(section.end).unwrap_or(u16::MAX);
    let offset = if end - start > rows {
        start
    } else {
        scroll.offset(rows).clamp(end.saturating_sub(rows), start)
    }
    .min(scroll.max_offset(rows));
    if scroll.offset != offset {
        scroll.offset = offset;
        state.set(tabs);
    }
}

/// Scroll only when the event acts on the tab body. Page moves keep one row
/// of overlap so the user can retain their place in long tables.
pub(crate) fn scroll_event(
    mut state: ScrollState,
    tab: usize,
    chrome_rows: u16,
    height: u16,
    line_scroll: bool,
    event: &TerminalEvent,
) {
    let rows = height.saturating_sub(chrome_rows);
    if rows == 0 {
        return;
    }
    let page = i32::from(rows.saturating_sub(1).max(1));
    let delta = match event {
        TerminalEvent::Key(KeyEvent { code, kind, .. }) if *kind != KeyEventKind::Release => {
            match code {
                KeyCode::Up | KeyCode::Char('k') if line_scroll => -1,
                KeyCode::Down | KeyCode::Char('j') if line_scroll => 1,
                KeyCode::PageUp => -page,
                KeyCode::PageDown => page,
                _ => return,
            }
        }
        TerminalEvent::FullscreenMouse(mouse) if (chrome_rows..height).contains(&mouse.row) => {
            match mouse.kind {
                MouseEventKind::ScrollUp => -WHEEL_ROWS,
                MouseEventKind::ScrollDown => WHEEL_ROWS,
                _ => return,
            }
        }
        _ => return,
    };
    let mut tabs = state.get();
    let scroll = &mut tabs[tab];
    let max = scroll.max_offset(rows);
    let offset = i32::from(scroll.offset(rows)) + delta;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let offset = offset.clamp(0, i32::from(max)) as u16;
    if scroll.offset != offset {
        scroll.offset = offset;
        state.set(tabs);
    }
}

/// Measure the unconstrained child at draw time rather than repeating the
/// height calculations of each tab. State changes only on a layout change.
#[derive(Clone, Copy, Default)]
struct MeasureContent {
    state: Option<ScrollState>,
    tab: usize,
    viewport_rows: u16,
}

impl Hook for MeasureContent {
    fn pre_component_draw(&mut self, drawer: &mut ComponentDrawer) {
        if let Some(mut state) = self.state {
            let mut tabs = state.get();
            let scroll = &mut tabs[self.tab];
            let content_rows = drawer.size().height;
            let offset = scroll
                .offset
                .min(content_rows.saturating_sub(self.viewport_rows));
            let measured = TabScroll {
                content_rows,
                offset,
            };
            if *scroll != measured {
                *scroll = measured;
                state.set(tabs);
            }
        }
    }
}

#[derive(Default, Props)]
struct MeasuredContentProps {
    measure: MeasureContent,
    children: Vec<AnyElement<'static>>,
}

#[component]
fn MeasuredContent(
    mut hooks: Hooks,
    props: &mut MeasuredContentProps,
) -> impl Into<AnyElement<'static>> {
    let measure = props.measure;
    *hooks.use_hook(move || measure) = measure;
    let children = std::mem::take(&mut props.children);
    element! {
        View(width: 100pct, flex_direction: FlexDirection::Column) { #(children) }
    }
}

/// A fixed-height clip with an absolutely positioned, natural-height body.
/// Unlike a flex child the body cannot shrink to fit the visible rows.
pub(crate) fn viewport(
    body: AnyElement<'static>,
    rows: u16,
    tab: usize,
    state: ScrollState,
) -> AnyElement<'static> {
    let top = Inset::Length(-i32::from(state.get()[tab].offset(rows)));
    let measure = MeasureContent {
        state: Some(state),
        tab,
        viewport_rows: rows,
    };
    element! {
        View(height: u32::from(rows), width: 100pct, flex_shrink: 0.0, overflow: Overflow::Hidden) {
            View(position: Position::Absolute, top, width: 100pct) {
                MeasuredContent(measure) { #(vec![body]) }
            }
        }
    }
    .into_any()
}
