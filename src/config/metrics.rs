//! One display selection, shared by the CLI and saved preferences.

use std::{ffi::OsStr, fmt, str::FromStr};

use clap::{
    Arg, Command, Error,
    builder::{PossibleValue, StringValueParser, TypedValueParser},
    error::ErrorKind,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy)]
pub(crate) enum MetricGroup {
    Cpu,
    GpuAne,
    Package,
    Memory,
    Thermals,
    Soc,
}

impl MetricGroup {
    const CHOICES: [(Self, &'static str); 6] = [
        (Self::Cpu, "cpu"),
        (Self::GpuAne, "gpu-ane"),
        (Self::Package, "package"),
        (Self::Memory, "memory"),
        (Self::Thermals, "thermals"),
        (Self::Soc, "soc"),
    ];

    const fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// A nonempty selection of metric groups to display in the TUI.
///
/// Parse a comma-separated list of `cpu`, `gpu-ane`, `package`, `memory`,
/// `thermals`, and `soc`, or use `all` for the default selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct MetricSelection(u8);

impl MetricSelection {
    const ALL: Self = Self((1 << MetricGroup::CHOICES.len()) - 1);

    pub(crate) const fn contains(self, group: MetricGroup) -> bool {
        self.0 & group.bit() != 0
    }
}

impl Default for MetricSelection {
    fn default() -> Self {
        Self::ALL
    }
}

impl FromStr for MetricSelection {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value == "all" {
            return Ok(Self::ALL);
        }
        let mut bits = 0;
        for name in value.split(',') {
            if name.is_empty() {
                return Err("metric group cannot be empty".into());
            }
            if name == "all" {
                return Err("'all' must be used by itself".into());
            }
            let Some((group, _)) = MetricGroup::CHOICES
                .iter()
                .find(|(_, choice)| *choice == name)
            else {
                return Err(format!("unknown metric group '{name}'"));
            };
            bits |= group.bit();
        }
        Ok(Self(bits))
    }
}

impl fmt::Display for MetricSelection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == Self::ALL {
            return f.write_str("all");
        }
        let mut separator = "";
        for (group, name) in MetricGroup::CHOICES {
            if self.contains(group) {
                f.write_str(separator)?;
                f.write_str(name)?;
                separator = ",";
            }
        }
        Ok(())
    }
}

impl TryFrom<String> for MetricSelection {
    type Error = <Self as FromStr>::Err;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<MetricSelection> for String {
    fn from(selection: MetricSelection) -> Self {
        selection.to_string()
    }
}

#[derive(Clone)]
pub(super) struct MetricSelectionParser;

impl TypedValueParser for MetricSelectionParser {
    type Value = MetricSelection;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Self::Value, Error> {
        let value = StringValueParser::new().parse_ref(cmd, arg, value)?;
        value.parse().map_err(|error| {
            Error::raw(
                ErrorKind::ValueValidation,
                format!("invalid --metrics: {error}"),
            )
            .with_cmd(cmd)
        })
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(std::iter::once(PossibleValue::new("all")).chain(
            MetricGroup::CHOICES.map(|(_, name)| PossibleValue::new(name)),
        )))
    }
}
