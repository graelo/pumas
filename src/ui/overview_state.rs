//! Session-only focus and disclosure state for Overview.

use std::ops::Range;

/// The actionable Overview sections in reading order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OverviewPanel {
    #[default]
    Cpu,
    GpuAne,
    Package,
    MemorySwap,
}

impl OverviewPanel {
    pub(crate) const ALL: [Self; 4] = [Self::Cpu, Self::GpuAne, Self::Package, Self::MemorySwap];

    pub(crate) const fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelMode {
    Folded,
    Live,
    History,
}

impl PanelMode {
    pub(crate) fn history_rows(self, expanded_rows: usize) -> usize {
        if self == Self::History {
            expanded_rows
        } else {
            0
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Disclosure {
    folded: bool,
    hide_history: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverviewUi {
    pub(crate) focus: OverviewPanel,
    panels: [Disclosure; OverviewPanel::ALL.len()],
    hide_all_histories: bool,
}

impl OverviewUi {
    pub(crate) fn mode(self, panel: OverviewPanel) -> PanelMode {
        let disclosure = self.panels[panel.index()];
        if disclosure.folded {
            PanelMode::Folded
        } else if self.hide_all_histories || disclosure.hide_history {
            PanelMode::Live
        } else {
            PanelMode::History
        }
    }

    pub(crate) fn set_folded(&mut self, folded: bool) {
        self.panels[self.focus.index()].folded = folded;
    }

    pub(crate) fn toggle_history(&mut self) {
        let panel = &mut self.panels[self.focus.index()];
        if !self.hide_all_histories && !panel.folded {
            panel.hide_history = !panel.hide_history;
        }
    }

    /// Temporarily suppress histories without overwriting panel choices.
    pub(crate) fn toggle_all_histories(&mut self) {
        self.hide_all_histories = !self.hide_all_histories;
    }

    /// If manual scrolling took focus offscreen, re-enter at a visible
    /// heading. A viewport entirely inside a tall section uses that section.
    pub(crate) fn move_focus(
        &mut self,
        sections: &[Range<usize>; OverviewPanel::ALL.len()],
        visible: Range<usize>,
        forward: bool,
    ) {
        if visible.is_empty() {
            return;
        }
        let current = self.focus.index();
        let next = if visible.contains(&sections[current].start) {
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
                        .position(|s| s.contains(&visible.start))
                        .unwrap_or(current)
                },
                |(i, _)| i,
            )
        };
        self.focus = OverviewPanel::ALL[next];
    }
}
