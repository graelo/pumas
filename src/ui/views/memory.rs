//! Memory tab.
//!
//! Two panels: Activity Monitor-compatible VM statistics and Sysinfo statistics.
//! The lines are pre-formatted; this view maps their color roles and preserves
//! the original table rows.
//!
//! [`MemSpan`]: crate::ui::telemetry::frame::MemSpan

use iocraft::prelude::*;

use crate::ui::telemetry::frame::{ColorRole, MemLine, MemoryFrame};

use crate::ui::{
    components::panel::{DetailStack, PanelStyle},
    panel_state::TabPanels,
    theme::Theme,
};

/// Map a [`ColorRole`] to its concrete theme color.
fn role_color(role: ColorRole, theme: Theme) -> Color {
    match role {
        ColorRole::Accent => theme.accent,
        ColorRole::GaugeFg => theme.gauge_fg,
        ColorRole::HistoryFg => theme.history_fg,
        ColorRole::Default => Color::Reset,
    }
}

/// Render one memory line: a blank line becomes a 1-row spacer; otherwise a
/// `MixedText` of the colored spans.
fn mem_line(line: &MemLine, theme: Theme) -> AnyElement<'static> {
    if line.spans.is_empty() {
        return element! { View(height: 1u32) }.into_any();
    }
    let contents: Vec<MixedTextContent> = line
        .spans
        .iter()
        .map(|s| MixedTextContent::new(s.text.clone()).color(role_color(s.role, theme)))
        .collect();
    element! { MixedText(wrap: TextWrap::NoWrap, contents: contents) }.into_any()
}

fn mem_body(lines: &[MemLine], theme: Theme) -> AnyElement<'static> {
    let rows: Vec<_> = lines.iter().map(|line| mem_line(line, theme)).collect();
    element! {
        View(flex_direction: FlexDirection::Column) { #(rows) }
    }
    .into_any()
}

pub(crate) fn body_rows(f: &MemoryFrame) -> [(&'static str, usize); 2] {
    [("vm", f.vm_lines.len()), ("sysinfo", f.sysinfo_lines.len())]
}

pub(crate) fn memory(
    f: &MemoryFrame,
    width: usize,
    theme: Theme,
    state: &TabPanels,
    style: PanelStyle,
) -> AnyElement<'static> {
    let specs = body_rows(f);
    let mut stack = DetailStack::new(state, specs.len(), width, style, theme);
    let [vm, sysinfo] = specs;
    stack.push(
        vm,
        "VM Statistics (Activity Monitor compatible)",
        "",
        || mem_body(&f.vm_lines, theme),
    );
    stack.push(sysinfo, "Sysinfo Statistics", "", || {
        mem_body(&f.sysinfo_lines, theme)
    });
    stack.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::telemetry::frame::MemSpan;

    /// Color parity: an `Accent`-role span renders with the theme accent
    /// foreground. Plain-text snapshots cannot see color, so we inspect the
    /// `Canvas` cell directly.
    #[test]
    fn mem_span_role_maps_to_theme_color() {
        let theme = Theme::default();
        let line = MemLine {
            spans: vec![MemSpan {
                text: "RAM".to_string(),
                role: ColorRole::Accent,
            }],
        };
        let mut el = mem_line(&line, theme);
        let canvas = el.render(Some(10));
        let cell = canvas.cell(0, 0).expect("mem span cell (0,0)");
        assert_eq!(cell.text(), Some("R"), "first glyph of the accent span");
        assert_eq!(
            cell.text_style().and_then(|s| s.color),
            Some(theme.accent),
            "Accent-role span foreground must be the theme accent color",
        );
    }
}
