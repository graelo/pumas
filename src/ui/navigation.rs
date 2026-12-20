//! Tab order, cursor position, and key bindings for the dashboard body.

use iocraft::prelude::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Overview,
    Cpu,
    Gpu,
    Memory,
    Soc,
}

impl Tab {
    pub(crate) const ALL: [Self; 5] = [
        Self::Overview,
        Self::Cpu,
        Self::Gpu,
        Self::Memory,
        Self::Soc,
    ];
    pub(crate) const COUNT: usize = Self::ALL.len();

    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    pub(super) fn position_in(self, visible: &[Self]) -> usize {
        visible
            .iter()
            .position(|&tab| tab == self)
            .expect("active tab is visible")
    }

    pub(super) const fn detail_index(self) -> Option<usize> {
        self.index().checked_sub(1)
    }

    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Memory => "Memory",
            Self::Soc => "SoC",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Direction {
    Previous,
    Next,
}

impl Direction {
    pub(super) fn step(self, index: usize, last: usize) -> usize {
        match self {
            Self::Previous => index.saturating_sub(1),
            Self::Next => (index + 1).min(last),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaneCommand {
    Enter,
    Move(Direction),
    SetFolded(bool),
    ToggleHistory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    MoveTab(Direction),
    Pane(PaneCommand),
    ToggleSpacing,
    ToggleAllHistories,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Navigation {
    pub(super) tab: Tab,
    pub(super) on_tab_bar: bool,
}

impl Navigation {
    pub(super) fn at_tab(tab: Tab) -> Self {
        Self {
            tab,
            on_tab_bar: true,
        }
    }

    pub(super) fn tabs_focused(self, rows: u16) -> bool {
        self.on_tab_bar || rows == 0
    }

    pub(super) fn move_tab(self, direction: Direction, visible: &[Tab]) -> Self {
        Self::at_tab(visible[direction.step(self.tab.position_in(visible), visible.len() - 1)])
    }

    pub(super) fn command(self, key: &KeyEvent, rows: u16) -> Option<Command> {
        let KeyEvent {
            code,
            kind,
            modifiers,
            ..
        } = *key;
        if kind == KeyEventKind::Release {
            return None;
        }
        let press = kind == KeyEventKind::Press;
        // Some terminals send an uppercase character without a Shift modifier.
        let toggle_all = match code {
            KeyCode::Char('Z') => modifiers.is_empty() || modifiers == KeyModifiers::SHIFT,
            KeyCode::Char('z') => modifiers == KeyModifiers::SHIFT,
            _ => false,
        };
        if press && self.tab == Tab::Overview && toggle_all {
            return Some(Command::ToggleAllHistories);
        }
        if !modifiers.is_empty() {
            return None;
        }
        if press && code == KeyCode::Char('c') {
            return Some(Command::ToggleSpacing);
        }
        if self.tabs_focused(rows) {
            return match code {
                KeyCode::Left => Some(Command::MoveTab(Direction::Previous)),
                KeyCode::Right => Some(Command::MoveTab(Direction::Next)),
                KeyCode::Down | KeyCode::Char('j') if rows > 0 => {
                    Some(Command::Pane(PaneCommand::Enter))
                }
                _ => None,
            };
        }
        let pane = match code {
            KeyCode::Up | KeyCode::Char('k') => PaneCommand::Move(Direction::Previous),
            KeyCode::Down | KeyCode::Char('j') => PaneCommand::Move(Direction::Next),
            KeyCode::Left if press => PaneCommand::SetFolded(true),
            KeyCode::Right if press => PaneCommand::SetFolded(false),
            KeyCode::Char('z') if press && self.tab == Tab::Overview => PaneCommand::ToggleHistory,
            _ => return None,
        };
        Some(Command::Pane(pane))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_repeats_navigate_without_repeating_fold_actions() {
        let bar = Navigation::at_tab(Tab::Overview);
        let pane = Navigation {
            on_tab_bar: false,
            ..bar
        };
        let right = |kind| KeyEvent::new(kind, KeyCode::Right);
        assert_eq!(pane.command(&right(KeyEventKind::Repeat), 20), None);
        assert_eq!(
            pane.command(&right(KeyEventKind::Press), 20),
            Some(Command::Pane(PaneCommand::SetFolded(false)))
        );
        assert_eq!(
            bar.command(&right(KeyEventKind::Repeat), 20),
            Some(Command::MoveTab(Direction::Next))
        );
        assert_eq!(
            pane.command(&right(KeyEventKind::Press), 0),
            Some(Command::MoveTab(Direction::Next))
        );
    }
}
