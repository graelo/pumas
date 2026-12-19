//! Top title bar.
//!
//! A single row: the program name (`Pumas v{version}`) on the left in the
//! default color followed by the help hint, and the machine description (`{brand} (cores: …)`) on the
//! right in the accent color. The original overlays a left-aligned and a
//! right-aligned paragraph on the same row; iocraft expresses this as one
//! `Row` with `justify_content: SpaceBetween`.

use iocraft::prelude::*;

pub(crate) const TITLE_BAR_ROWS: u16 = 1;

/// Render the title bar at an explicit `width`.
pub(crate) fn title_bar(
    program_name: String,
    machine_desc: String,
    accent: Color,
    width: usize,
    notice: &str,
) -> AnyElement<'static> {
    let title = if notice.is_empty() {
        format!("{program_name}  help: ?")
    } else {
        format!("{program_name}  {notice}  help: ?")
    };
    #[expect(clippy::cast_possible_truncation)]
    let w = width as u32;
    element! {
        View(
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            width: w,
            height: u32::from(TITLE_BAR_ROWS),
            overflow: Overflow::Hidden,
            flex_shrink: 0.0,
        ) {
            View(flex_shrink: 0.0) {
                Text(content: title, wrap: TextWrap::NoWrap)
            }
            Text(content: machine_desc, color: accent, wrap: TextWrap::NoWrap)
        }
    }
    .into_any()
}
