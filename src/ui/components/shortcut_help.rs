//! Modal keyboard reference. The root handles opening and dismissing it.

use iocraft::prelude::*;

const SHORTCUTS: &[&str] = &[
    "↑/↓ or k/j          Move between the tab bar and panels",
    "←/→ on tab bar      Switch tabs",
    "←/→ on a panel      Fold / expand the focused panel",
    "Page Up/Down / wheel Scroll the tab",
    "c                   Toggle compact / spaced layout",
    "z                   Toggle focused Overview history",
    "Shift+Z             Hide / restore all Overview histories",
    "Ctrl+S              Save panel and spacing preferences",
    "Esc / q / x / Ctrl-C Quit",
];

pub(crate) fn shortcut_help(width: u16, height: u16, accent: Color) -> AnyElement<'static> {
    let bordered = width >= 4 && height >= 3;
    let border = if bordered {
        BorderStyle::Single
    } else {
        BorderStyle::None
    };
    let padding = u32::from(bordered);
    let dialog_width = u32::from(width.min(62));
    let full_width = u32::from(width);
    let full_height = u32::from(height);
    let chrome = if bordered { 3 } else { 1 }; // frame and heading
    let rows = SHORTCUTS
        .iter()
        .take(usize::from(height.saturating_sub(chrome)))
        .map(|&line| element! { Text(content: line, wrap: TextWrap::NoWrap) }.into_any())
        .collect::<Vec<_>>();
    element! {
        View(
            position: Position::Absolute, top: 0, left: 0, width: full_width, height: full_height,
            justify_content: JustifyContent::Center, align_items: AlignItems::Center,
        ) {
            View(
                width: dialog_width, border_style: border, padding_left: padding, padding_right: padding,
                flex_direction: FlexDirection::Column, background_color: Color::Reset, overflow: Overflow::Hidden,
            ) {
                Text(content: "Shortcuts · press any key to close", color: accent, weight: Weight::Bold, wrap: TextWrap::NoWrap)
                #(rows)
            }
        }
    }
    .into_any()
}
