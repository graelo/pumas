//! Shared borderless panel headings and stacks. Bodies keep a two-cell inset.

use iocraft::prelude::*;

use crate::ui::{
    layout::BODY_INSET, overview_state::PanelMode, panel_state::TabPanels, theme::Theme,
};

pub(crate) struct Heading<'a> {
    pub(crate) title: &'a str,
    pub(crate) summary: &'a str,
    pub(crate) mode: PanelMode,
    pub(crate) focused: bool,
}

/// Formatted summaries use single-cell characters. Truncate them without
/// allowing their length to affect the panel's layout.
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

fn heading(h: Heading<'_>, width: usize, theme: Theme) -> AnyElement<'static> {
    let disclosure = if h.mode == PanelMode::Folded {
        "▸ "
    } else {
        "▾ "
    };
    // Two cells for the disclosure prefix and two more before the summary.
    let budget = width.saturating_sub(h.title.len() + 4);
    let status = if h.mode == PanelMode::Live && budget >= 35 {
        "  history off"
    } else {
        ""
    };
    let summary = fit_summary(h.summary, budget - status.len());
    let title = MixedTextContent::new(h.title.to_string()).weight(Weight::Bold);
    let title = if h.focused {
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

/// The supplied total height matches the section's scroll and focus bounds.
pub(crate) fn panel(
    title: Heading<'_>,
    body: Option<AnyElement<'static>>,
    width: usize,
    height: usize,
    theme: Theme,
) -> AnyElement<'static> {
    let header = heading(title, width, theme);
    #[expect(clippy::cast_possible_truncation)]
    let width = width as u32;
    #[expect(clippy::cast_possible_truncation)]
    let height = height as u32;
    element! {
        View(flex_direction: FlexDirection::Column, width, height, flex_shrink: 0.0, overflow: Overflow::Hidden) {
            #(vec![header])
            View(flex_direction: FlexDirection::Column, padding_left: BODY_INSET) { #(body) }
        }
    }
    .into_any()
}

pub(crate) fn stack(panels: Vec<AnyElement<'static>>, spaced: bool) -> AnyElement<'static> {
    element! {
        View(flex_direction: FlexDirection::Column, row_gap: u32::from(spaced)) { #(panels) }
    }
    .into_any()
}

/// Builder for detail panels, whose bodies are either folded or kept intact.
pub(crate) struct DetailStack<'a> {
    state: &'a TabPanels,
    width: usize,
    theme: Theme,
    panels: Vec<AnyElement<'static>>,
}

impl<'a> DetailStack<'a> {
    pub(crate) fn new(state: &'a TabPanels, width: usize, theme: Theme) -> Self {
        Self {
            state,
            width,
            theme,
            panels: Vec::new(),
        }
    }

    pub(crate) fn push(
        &mut self,
        (id, rows): (&str, usize),
        title: &str,
        summary: &str,
        body: impl FnOnce() -> AnyElement<'static>,
    ) {
        let index = self.panels.len();
        let folded = self.state.is_folded(id);
        let heading = Heading {
            title,
            summary,
            mode: if folded {
                PanelMode::Folded
            } else {
                PanelMode::History
            },
            focused: index == self.state.focus,
        };
        let rows = if folded { 1 } else { 1 + rows };
        self.panels.push(panel(
            heading,
            (!folded).then(body),
            self.width,
            rows,
            self.theme,
        ));
    }

    pub(crate) fn finish(self, spaced: bool) -> AnyElement<'static> {
        stack(self.panels, spaced)
    }
}
