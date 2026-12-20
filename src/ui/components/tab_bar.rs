//! Pinned tab row with the current thermal pressure at the right and a single
//! rule separating the controls from the tab body.

use std::{cmp::Reverse, ops::Range};

use crate::ui::telemetry::frame::Thermals;
use iocraft::prelude::*;

use crate::ui::{navigation::Tab, theme::Theme};

/// One row of labels, one bottom rule.
pub(crate) const TAB_BAR_ROWS: u16 = 2;

/// Pick the largest contiguous window containing the active tab. When there
/// is a tie, keep the active tab as centered as possible.
fn tab_window(visible: &[Tab], active: usize, width: usize) -> Option<(Range<usize>, usize)> {
    (0..=active)
        .flat_map(|start| (active + 1..=visible.len()).map(move |end| start..end))
        .filter_map(|tabs| {
            let labels = visible[tabs.clone()]
                .iter()
                .map(|tab| tab.title().len() + 2)
                .sum::<usize>();
            let separators = tabs.len() - 1;
            let markers = usize::from(tabs.start > 0) + usize::from(tabs.end < visible.len());
            let used = labels + separators + markers;
            (used <= width).then_some((tabs, used))
        })
        .max_by_key(|(tabs, _)| {
            let before = active - tabs.start;
            let after = tabs.end - active - 1;
            (
                tabs.len(),
                Reverse(before.abs_diff(after)),
                Reverse(tabs.start),
            )
        })
}

/// In very narrow terminals, prioritize the active label over padding and markers.
fn fit_active_label(title: &str, width: usize) -> String {
    if width >= title.len() + 2 {
        return format!(" {title} ");
    }
    if width >= title.len() {
        return title.to_string();
    }
    if width <= 1 {
        return title.chars().take(width).collect();
    }
    let prefix: String = title.chars().take(width - 1).collect();
    format!("{prefix}…")
}

pub(crate) fn tab_bar(
    visible: &[Tab],
    active: Tab,
    focused: bool,
    theme: Theme,
    width: usize,
    overflow: &str,
    thermals: Option<&Thermals>,
) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let w = width as u32;

    let active_index = active.position_in(visible);
    let (tabs, tabs_width, mut clipped_label) =
        if let Some((tabs, used)) = tab_window(visible, active_index, width) {
            (tabs, used, None)
        } else {
            let label = fit_active_label(active.title(), width);
            (
                active_index..active_index + 1,
                label.chars().count(),
                Some(label),
            )
        };
    let show_markers = clipped_label.is_none();
    let mut segments: Vec<AnyElement<'static>> = Vec::new();
    if show_markers && tabs.start > 0 {
        segments.push(element! { Text(content: "‹", wrap: TextWrap::NoWrap) }.into_any());
    }
    for (i, tab) in visible.iter().enumerate().take(tabs.end).skip(tabs.start) {
        if i != tabs.start {
            segments.push(element! { Text(content: "·", wrap: TextWrap::NoWrap) }.into_any());
        }
        let label = clipped_label
            .take()
            .unwrap_or_else(|| format!(" {} ", tab.title()));
        segments.push(match (i == active_index, focused) {
            (true, true) => element! {
                Text(content: label, color: theme.accent, invert: true, weight: Weight::Bold, wrap: TextWrap::NoWrap)
            }
            .into_any(),
            (true, false) => element! {
                View(background_color: theme.history_bg) {
                    Text(content: label, color: theme.accent, weight: Weight::Bold, wrap: TextWrap::NoWrap)
                }
            }
            .into_any(),
            (false, _) => element! { Text(content: label, wrap: TextWrap::NoWrap) }.into_any(),
        });
    }

    if show_markers && tabs.end < visible.len() {
        segments.push(element! { Text(content: "›", wrap: TextWrap::NoWrap) }.into_any());
    }

    // The tabs take priority; use spare columns for status, if it fits.
    let available = width.saturating_sub(tabs_width + 2); // gap and right pad
    let overflow_len = overflow.chars().count();
    let show_overflow = !overflow.is_empty() && overflow_len <= available;
    let mut status = Vec::new();
    if show_overflow {
        status.push(MixedTextContent::new(overflow.to_string()).color(theme.accent));
    }
    if let Some(thermals) = thermals {
        let label = "Thermals: ";
        let join = "  ·  ";
        let needed = label.len()
            + thermals.pressure.chars().count()
            + if show_overflow {
                overflow_len + join.chars().count()
            } else {
                0
            };
        if needed <= available {
            if show_overflow {
                status.push(MixedTextContent::new(join));
            }
            status.push(MixedTextContent::new(label));
            status.push(
                MixedTextContent::new(thermals.pressure.clone())
                    .color(theme.thermal_color(thermals.is_nominal)),
            );
        }
    }
    let status = (!status.is_empty()).then(|| {
        element! {
            View(padding_right: 1) {
                MixedText(wrap: TextWrap::NoWrap, contents: status)
            }
        }
    });
    element! {
        View(
            width: w,
            height: u32::from(TAB_BAR_ROWS),
            border_style: BorderStyle::Single,
            border_edges: Edges::Bottom,
            overflow: Overflow::Hidden,
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
        ) {
            View(flex_direction: FlexDirection::Row) { #(segments) }
            #(status)
        }
    }
    .into_any()
}
