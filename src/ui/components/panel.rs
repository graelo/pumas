//! Shared panel headings, left rails, and stacks.

use iocraft::prelude::*;

use crate::ui::{
    layout::{PANEL_RAIL_WIDTH, panel_content_width},
    overview_state::PanelMode,
    panel_state::TabPanels,
    theme::Theme,
};

/// Presentation shared by all panes in a tab.
#[derive(Clone, Copy)]
pub(crate) struct PanelStyle {
    pub(crate) spaced: bool,
    pub(crate) focused: bool,
}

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

fn heading(h: Heading<'_>, width: usize, spaced: bool, theme: Theme) -> AnyElement<'static> {
    const SUMMARY_GAP: &str = "  ";
    let mut remaining = width.saturating_sub(h.title.chars().count());
    let budget = remaining.saturating_sub(SUMMARY_GAP.len());
    let status = if h.mode == PanelMode::Live && budget >= 35 {
        "  history off"
    } else {
        ""
    };
    let summary = fit_summary(h.summary, budget - status.len());
    let title = MixedTextContent::new(h.title).weight(Weight::Bold);
    let mut contents = vec![if h.focused {
        // Reverse the configured foreground against the default terminal background.
        title.color(theme.accent).invert()
    } else {
        title
    }];
    if !summary.is_empty() || !status.is_empty() {
        remaining -= SUMMARY_GAP.len() + summary.chars().count() + status.len();
        contents.push(MixedTextContent::new(format!(
            "{SUMMARY_GAP}{summary}{status}"
        )));
    }
    // Metrics take priority: draw the rule only if both its gap and a stroke fit.
    if !spaced && remaining > 1 {
        contents.push(MixedTextContent::new(format!(
            " {}",
            "─".repeat(remaining - 1)
        )));
    }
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
    spaced: bool,
    theme: Theme,
) -> AnyElement<'static> {
    let content_width = panel_content_width(width);
    let rail_color = title.focused.then_some(theme.accent);
    // Half-height ends leave a break even when compact panes touch. A
    // heading-only pane gets a short tick instead of a dangling rail.
    let rail = match height {
        0 => String::new(),
        1 => "╶".to_string(),
        _ => format!("╷\n{}╵", "│\n".repeat(height - 2)),
    };
    let header = heading(title, content_width, spaced, theme);
    #[expect(clippy::cast_possible_truncation)]
    let (width, height, content_width) = (width as u32, height as u32, content_width as u32);
    element! {
        View(flex_direction: FlexDirection::Row, width, height, flex_shrink: 0.0, overflow: Overflow::Hidden) {
            View(width: PANEL_RAIL_WIDTH, flex_shrink: 0.0) {
                Text(content: rail, color: rail_color, wrap: TextWrap::NoWrap)
            }
            View(flex_direction: FlexDirection::Column, width: content_width, flex_shrink: 0.0, overflow: Overflow::Hidden) {
                #(vec![header])
                #(body)
            }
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
    style: PanelStyle,
    theme: Theme,
    panels: Vec<AnyElement<'static>>,
}

impl<'a> DetailStack<'a> {
    pub(crate) fn new(state: &'a TabPanels, width: usize, style: PanelStyle, theme: Theme) -> Self {
        Self {
            state,
            width,
            style,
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
            focused: self.style.focused && index == self.state.focus,
        };
        let rows = if folded { 1 } else { 1 + rows };
        self.panels.push(panel(
            heading,
            (!folded).then(body),
            self.width,
            rows,
            self.style.spaced,
            self.theme,
        ));
    }

    pub(crate) fn finish(self) -> AnyElement<'static> {
        stack(self.panels, self.style.spaced)
    }
}
