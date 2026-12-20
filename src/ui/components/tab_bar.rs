//! Pinned tab row with the current thermal pressure at the right and a single
//! rule separating the controls from the tab body.

use iocraft::prelude::*;

use crate::{backend::frame::Thermals, ui::theme::Theme};

/// One row of labels, one bottom rule.
pub(crate) const TAB_BAR_ROWS: u16 = 2;
pub(crate) const TAB_TITLES: [&str; 5] = ["Overview", "CPU", "GPU", "Memory", "SoC"];

pub(crate) fn tab_bar(
    active: usize,
    focused: bool,
    theme: Theme,
    width: usize,
    overflow: &str,
    thermals: &Thermals,
) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let w = width as u32;

    let mut segments: Vec<AnyElement<'static>> = Vec::new();
    for (i, title) in TAB_TITLES.iter().enumerate() {
        if i != 0 {
            segments.push(element! { Text(content: "·", wrap: TextWrap::NoWrap) }.into_any());
        }
        let label = format!(" {title} ");
        segments.push(match (i == active, focused) {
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

    // Keep navigation and the overflow indicator legible at narrow widths.
    let tabs_width = TAB_TITLES
        .iter()
        .map(|title| title.len() + 2)
        .sum::<usize>()
        + TAB_TITLES.len()
        - 1;
    let available = width.saturating_sub(tabs_width + 2); // gap and right pad
    let overflow_len = overflow.chars().count();
    let show_overflow = !overflow.is_empty() && overflow_len <= available;
    let mut status = Vec::new();
    if show_overflow {
        status.push(MixedTextContent::new(overflow.to_string()).color(theme.accent));
    }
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
        let color = if thermals.is_nominal {
            theme.accent
        } else {
            Color::AnsiValue(3)
        };
        if show_overflow {
            status.push(MixedTextContent::new(join));
        }
        status.push(MixedTextContent::new(label));
        status.push(MixedTextContent::new(thermals.pressure.clone()).color(color));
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
