//! Focus and disclosure state for Overview.

use serde::{Deserialize, Serialize};

/// The actionable Overview sections in reading order. Their serialized names
/// are settings IDs, independent of display labels and section positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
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

    pub(super) fn restore_panel(&mut self, panel: OverviewPanel, folded: bool, hide_history: bool) {
        self.panels[panel.index()] = Disclosure {
            folded,
            hide_history,
        };
    }

    pub(super) fn panel_choices(self, panel: OverviewPanel) -> (bool, bool) {
        let disclosure = self.panels[panel.index()];
        (disclosure.folded, disclosure.hide_history)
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
}
