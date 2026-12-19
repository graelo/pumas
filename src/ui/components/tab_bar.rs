//! Tab bar.
//!
//! A `View` bordered on all edges (3 rows) whose single inner row holds the
//! five tab labels. Each tab is
//! `padding_left` +
//! title + `padding_right` (both a single space), tabs separated by the
//! `│` (U+2502) divider. The active title is accent + bold;
//! the surrounding padding/divider stay default. The net inner string is
//! `" Overview │ CPU │ GPU │ Memory │ SoC "`.

use iocraft::prelude::*;

/// The five tab titles, in order.
pub(crate) const TAB_TITLES: [&str; 5] = ["Overview", "CPU", "GPU", "Memory", "SoC"];

/// Render one tab label, accent + bold when it is the active tab.
fn tab_label(title: &'static str, active: bool, accent: Color) -> AnyElement<'static> {
    if active {
        element! {
            Text(content: title, color: accent, weight: Weight::Bold, wrap: TextWrap::NoWrap)
        }
        .into_any()
    } else {
        element! { Text(content: title, wrap: TextWrap::NoWrap) }.into_any()
    }
}

/// Render the selected tab and, if there is room, the body's scroll hint.
pub(crate) fn tab_bar(
    active: usize,
    accent: Color,
    width: usize,
    hint: &str,
) -> AnyElement<'static> {
    #[expect(clippy::cast_possible_truncation)]
    let w = width as u32;

    // Interleave: leading pad, then `title (│ )` per tab, trailing pad.
    let last = TAB_TITLES.len() - 1;
    let mut segments: Vec<AnyElement<'static>> = Vec::new();
    segments.push(element! { Text(content: " ", wrap: TextWrap::NoWrap) }.into_any());
    for (i, title) in TAB_TITLES.iter().enumerate() {
        segments.push(tab_label(title, i == active, accent));
        let sep = if i == last { " " } else { " │ " };
        segments.push(element! { Text(content: sep, wrap: TextWrap::NoWrap) }.into_any());
    }

    let tabs_width = TAB_TITLES.iter().map(|title| title.len()).sum::<usize>() + 3 * last + 2;
    // Leave the tab names alone in narrow terminals. Include both borders,
    // a gap, and one cell of right padding when checking space for the hint.
    let hint = (!hint.is_empty() && width >= tabs_width + hint.chars().count() + 4).then(|| {
        element! {
            View(padding_right: 1) {
                Text(content: hint.to_string(), color: accent, wrap: TextWrap::NoWrap)
            }
        }
    });
    element! {
        View(
            width: w,
            border_style: BorderStyle::Single,
            border_edges: Edges::all(),
        ) {
            View(flex_direction: FlexDirection::Row, justify_content: JustifyContent::SpaceBetween) {
                View(flex_direction: FlexDirection::Row) { #(segments) }
                #(hint)
            }
        }
    }
    .into_any()
}
