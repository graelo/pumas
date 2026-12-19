//! Folding and focus for detail tabs and shared panel navigation geometry.

use std::{collections::BTreeSet, ops::Range};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TabPanels {
    pub(crate) focus: usize,
    pub(super) folded: BTreeSet<String>,
}

impl TabPanels {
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
                .map(|(id, rows)| if self.is_folded(id) { 1 } else { rows + 1 }),
            spaced,
        )
    }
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
pub(crate) fn focus_step(
    sections: &[Range<usize>],
    visible: &Range<usize>,
    current: usize,
    forward: bool,
) -> usize {
    if sections.is_empty() || visible.is_empty() {
        return current;
    }
    let current = current.min(sections.len() - 1);
    if visible.contains(&sections[current].start) {
        if forward {
            (current + 1).min(sections.len() - 1)
        } else {
            current.saturating_sub(1)
        }
    } else {
        let mut headings = sections
            .iter()
            .enumerate()
            .filter(|(_, s)| visible.contains(&s.start));
        let heading = if forward {
            headings.next()
        } else {
            headings.next_back()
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
