//! Folding and focus for detail tabs and shared panel navigation geometry.

use std::{collections::BTreeSet, ops::Range};

use super::navigation::Direction;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TabPanels {
    pub(crate) focus: usize,
    pub(super) folded: BTreeSet<String>,
}

impl TabPanels {
    /// Detail panes come from the current frame and can disappear between samples.
    pub(crate) fn focused_index(&self, panel_count: usize) -> Option<usize> {
        panel_count.checked_sub(1).map(|last| self.focus.min(last))
    }

    pub(crate) fn is_folded(&self, id: &str) -> bool {
        self.folded.contains(id)
    }

    pub(crate) fn set_folded(&mut self, id: &str, folded: bool) {
        if folded {
            self.folded.insert(id.to_owned());
        } else {
            self.folded.remove(id);
        }
    }

    pub(crate) fn sections(&self, panels: &[(&str, usize)], spaced: bool) -> Vec<Range<usize>> {
        section_ranges(
            panels
                .iter()
                .map(|(id, rows)| detail_panel_height(*rows, self.is_folded(id))),
            spaced,
        )
    }
}

/// A detail pane always has a heading, even when its body is folded.
pub(crate) fn detail_panel_height(body_rows: usize, folded: bool) -> usize {
    if folded { 1 } else { 1 + body_rows }
}

/// Ranges include the heading but not the optional gap after a section.
pub(crate) fn section_ranges(
    heights: impl IntoIterator<Item = usize>,
    spaced: bool,
) -> Vec<Range<usize>> {
    let mut start = 0;
    heights
        .into_iter()
        .map(|height| {
            let end = start + height;
            let range = start..end;
            start = end + usize::from(spaced);
            range
        })
        .collect()
}

/// If manual scrolling took focus offscreen, re-enter at a visible heading.
/// If no heading is visible, re-enter at the section above the viewport top.
pub(super) fn focus_step(
    sections: &[Range<usize>],
    visible: &Range<usize>,
    current: usize,
    direction: Direction,
) -> usize {
    if sections.is_empty() || visible.is_empty() {
        return current;
    }
    let current = current.min(sections.len() - 1);
    if visible.contains(&sections[current].start) {
        direction.step(current, sections.len() - 1)
    } else {
        let mut headings = sections
            .iter()
            .enumerate()
            .filter(|(_, s)| visible.contains(&s.start));
        let heading = match direction {
            Direction::Previous => headings.next_back(),
            Direction::Next => headings.next(),
        };
        heading.map_or_else(
            || {
                sections
                    .iter()
                    .rposition(|s| s.start <= visible.start)
                    .unwrap_or(current)
            },
            |(i, _)| i,
        )
    }
}
