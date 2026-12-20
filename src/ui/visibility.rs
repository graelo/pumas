//! The tabs and Overview panes made visible by one startup selection.

use crate::config::{MetricGroup, MetricSelection};

use super::{navigation::Tab, overview_state::OverviewPanel};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Visibility {
    pub(super) selection: MetricSelection,
    pub(super) tabs: Vec<Tab>,
    pub(super) overview: Vec<OverviewPanel>,
}

impl From<MetricSelection> for Visibility {
    fn from(selection: MetricSelection) -> Self {
        let overview: Vec<_> = OverviewPanel::ALL
            .into_iter()
            .filter(|panel| {
                selection.contains(match panel {
                    OverviewPanel::Cpu => MetricGroup::Cpu,
                    OverviewPanel::GpuAne => MetricGroup::GpuAne,
                    OverviewPanel::Package => MetricGroup::Package,
                    OverviewPanel::MemorySwap => MetricGroup::Memory,
                })
            })
            .collect();
        let tabs = Tab::ALL
            .into_iter()
            .filter(|tab| {
                selection.contains(match tab {
                    Tab::Overview => {
                        return !overview.is_empty() || selection.contains(MetricGroup::Thermals);
                    }
                    Tab::Cpu => MetricGroup::Cpu,
                    Tab::Gpu => MetricGroup::GpuAne,
                    Tab::Memory => MetricGroup::Memory,
                    Tab::Soc => MetricGroup::Soc,
                })
            })
            .collect();
        Self {
            selection,
            tabs,
            overview,
        }
    }
}

impl Visibility {
    pub(super) fn thermals(&self) -> bool {
        self.selection.contains(MetricGroup::Thermals)
    }
}
