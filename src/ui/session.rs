//! Session-static presentation for the title bar and SoC tab.

use pumas_collector::SocInfo;
use si_scale::scale_fn;

scale_fn!(watts,
    base: B1000,
    constraint: UnitAndBelow,
    mantissa_fmt: "{:.0}",
    unit: "W",
    doc: "Return a string with the value and its si-scaled unit of watts.");

/// Presentation built once from the first sample's machine metadata.
#[derive(Default)]
pub(crate) struct Session {
    pub header: RenderedHeader,
    pub soc_rows: SocRows,
}

/// Session-static title-bar strings.
#[derive(Clone, Default)]
pub(crate) struct RenderedHeader {
    pub program_name: String,
    pub machine_desc: String,
}

pub(crate) fn render_header(soc: &SocInfo) -> RenderedHeader {
    RenderedHeader {
        program_name: format!("Pumas v{}", env!("CARGO_PKG_VERSION")),
        machine_desc: format!(
            " {} (cores: {}E+{}P+{}GPU) ",
            soc.cpu_brand_name,
            soc.num_efficiency_cores,
            soc.num_performance_cores,
            soc.num_gpu_cores
        ),
    }
}

/// Session-static SoC table. Each row is a label and its value.
#[derive(Clone, Default)]
pub(crate) struct SocRows {
    pub rows: Vec<(String, String)>,
}

pub(crate) fn render_soc_rows(soc: &SocInfo) -> SocRows {
    SocRows {
        rows: vec![
            ("SoC brand name:".into(), soc.cpu_brand_name.clone()),
            ("CPU cores:".into(), format!("{}", soc.num_cpu_cores)),
            (
                "- Efficiency cores:".into(),
                format!("{}", soc.num_efficiency_cores),
            ),
            (
                "- Performance cores:".into(),
                format!("{}", soc.num_performance_cores),
            ),
            ("GPU cores:".into(), format!("{}", soc.num_gpu_cores)),
            ("Max CPU power:".into(), watts(soc.max_cpu_w)),
            ("Max GPU power:".into(), watts(soc.max_gpu_w)),
            ("Max ANE power:".into(), watts(soc.max_ane_w)),
        ],
    }
}
