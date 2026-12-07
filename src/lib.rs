//! LaTeX report generation for Quosep.
//!
//! QReport builds deterministic TeX documents from structured report data.
//! It does not invoke a TeX engine; callers compile the generated source
//! with latexmk, xelatex, or another explicitly selected toolchain.

mod output;
mod render;

pub use output::{
    OutputError, QDB_FORMAT_JSON, QREPORT_SCHEMA_ID, QREPORT_VERSION, render_csv, render_html,
    render_json, render_qdb_document,
};

pub use render::{LatexError, render};

#[cfg(feature = "platform-adapters")]
mod circuit;
#[cfg(feature = "platform-adapters")]
pub use circuit::{
    CircuitAnalysisError, CircuitMetrics, analyze_circuit, circuit_report,
    optimization_application_report,
};

#[cfg(feature = "platform-adapters")]
mod adapters;
#[cfg(feature = "platform-adapters")]
pub use adapters::{execution_report, optimization_report, proof_report, shrink_report};
#[cfg(feature = "platform-adapters")]
mod experiment;
#[cfg(feature = "platform-adapters")]
pub use experiment::{ExperimentReportError, experiment_report};

/// A report ready for LaTeX rendering.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct Report {
    pub title: String,
    pub authors: Vec<String>,
    pub date: Option<String>,
    pub abstract_text: Option<String>,
    pub provenance: Option<ReportProvenance>,
    pub sections: Vec<Section>,
}

/// Caller-supplied environment and artifact provenance for reproducibility.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct ReportProvenance {
    pub component_versions: Vec<(String, String)>,
    pub source_revision: Option<String>,
    pub component_revisions: Vec<(String, String)>,
    pub platform: Option<String>,
    pub architecture: Option<String>,
    pub compiler: Option<String>,
    pub input_fingerprint: Option<String>,
    pub random_seed: Option<u64>,
    pub execution_configuration: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Section {
    pub title: String,
    pub blocks: Vec<Block>,
}

impl Section {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            blocks: Vec::new(),
        }
    }

    pub fn with_block(mut self, block: Block) -> Self {
        self.blocks.push(block);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", content = "content", rename_all = "snake_case")]
pub enum Block {
    Paragraph(String),
    BulletList(Vec<String>),
    Table(Table),
    DisplayMath(TrustedLatex),
    Circuit(CircuitDiagram),
}

/// Explicit marker for caller-authored LaTeX. Only use trusted source.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TrustedLatex(pub String);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(headers: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        Self { headers, rows }
    }
}

/// A quantikz diagram represented as a rectangular grid.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CircuitDiagram {
    pub wires: Vec<String>,
    pub columns: Vec<Vec<CircuitCell>>,
}

impl CircuitDiagram {
    pub fn new(wires: Vec<String>, columns: Vec<Vec<CircuitCell>>) -> Self {
        Self { wires, columns }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", content = "content", rename_all = "snake_case")]
pub enum CircuitCell {
    Wire,
    Gate(String),
    Control { offset: isize },
    NegativeControl { offset: isize },
    Target,
    ControlZ { offset: isize },
    ControlZTarget,
    Measure,
    Barrier,
    Swap { offset: isize },
    SwapTarget,
}

/// Package selection. Quantikz defaults on; choose at most one notation
/// package because braket and physics define overlapping command names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatexPackages {
    pub quantikz: bool,
    pub notation: NotationPackage,
}

impl Default for LatexPackages {
    fn default() -> Self {
        Self {
            quantikz: true,
            notation: NotationPackage::Physics,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NotationPackage {
    None,
    Braket,
    #[default]
    Physics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LatexConfig {
    pub packages: LatexPackages,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_packages_enable_quantikz_and_physics() {
        let packages = LatexPackages::default();
        assert!(packages.quantikz);
        assert_eq!(packages.notation, NotationPackage::Physics);
    }

    #[test]
    fn author_metadata_is_rendered() {
        let report = Report {
            authors: vec!["Author A".into(), "Author B".into()],
            ..Report::default()
        };
        let tex = render(&report, LatexConfig::default()).unwrap();
        assert!(tex.contains(r"\author{Author A \and Author B}"));
    }

    #[test]
    fn package_selection_is_mutually_exclusive_by_construction() {
        let packages = LatexPackages {
            quantikz: true,
            notation: NotationPackage::Braket,
        };
        let report = Report {
            title: "Test".into(),
            ..Report::default()
        };
        let tex = render(&report, LatexConfig { packages }).unwrap();
        assert!(tex.contains(r"\usepackage{quantikz}"));
        assert!(tex.contains(r"\usepackage{braket}"));
        assert!(!tex.contains(r"\usepackage{physics}"));
    }

    #[test]
    fn ordinary_text_is_escaped() {
        let report = Report {
            title: "A & B_1".into(),
            sections: vec![
                Section::new("Result_1").with_block(Block::Paragraph("50% & 2_3".into())),
            ],
            ..Report::default()
        };
        let tex = render(&report, LatexConfig::default()).unwrap();
        assert!(tex.contains(r"A \& B\_1"));
        assert!(tex.contains(r"50\% \& 2\_3"));
    }

    #[test]
    fn quantikz_diagram_is_rendered() {
        let diagram = CircuitDiagram::new(
            vec!["q_0".into(), "q_1".into()],
            vec![
                vec![CircuitCell::Gate("H".into()), CircuitCell::Wire],
                vec![CircuitCell::Control { offset: 1 }, CircuitCell::Target],
            ],
        );
        let report = Report {
            title: "Circuit".into(),
            sections: vec![Section::new("Circuit").with_block(Block::Circuit(diagram))],
            ..Report::default()
        };
        let tex = render(&report, LatexConfig::default()).unwrap();
        assert!(tex.contains(r"\begin{quantikz}"));
        assert!(tex.contains(r"\gate{H}"));
        assert!(tex.contains(r"\ctrl{1}"));
        assert!(tex.contains(r"\targ{}"));
    }

    #[test]
    fn circuit_requires_quantikz_package() {
        let diagram = CircuitDiagram::new(
            vec!["q_0".into()],
            vec![vec![CircuitCell::Gate("H".into())]],
        );
        let report = Report {
            sections: vec![Section::new("Circuit").with_block(Block::Circuit(diagram))],
            ..Report::default()
        };
        let config = LatexConfig {
            packages: LatexPackages {
                quantikz: false,
                notation: NotationPackage::None,
            },
        };
        assert!(matches!(
            render(&report, config),
            Err(LatexError::QuantikzDisabled)
        ));
    }

    #[test]
    fn malformed_circuit_grid_is_rejected() {
        let diagram = CircuitDiagram::new(
            vec!["q_0".into(), "q_1".into()],
            vec![vec![CircuitCell::Gate("H".into())]],
        );
        let report = Report {
            sections: vec![Section::new("Circuit").with_block(Block::Circuit(diagram))],
            ..Report::default()
        };
        assert!(matches!(
            render(&report, LatexConfig::default()),
            Err(LatexError::InvalidCircuitGrid { .. })
        ));
    }
}
