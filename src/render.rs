use std::fmt::Write as _;

use thiserror::Error;

use crate::{
    Block, CircuitCell, CircuitDiagram, LatexConfig, NotationPackage, Report, Section, Table,
};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LatexError {
    #[error("a circuit diagram requires the quantikz package")]
    QuantikzDisabled,
    #[error("circuit column {column} has {actual} cells, expected {expected}")]
    InvalidCircuitGrid {
        column: usize,
        actual: usize,
        expected: usize,
    },
    #[error("a circuit diagram must contain at least one wire")]
    EmptyCircuit,
    #[error("table row {row} has {actual} cells, expected {expected}")]
    InvalidTableRow {
        row: usize,
        actual: usize,
        expected: usize,
    },
}

pub fn render(report: &Report, config: LatexConfig) -> Result<String, LatexError> {
    let mut out = String::new();
    out.push_str("\\documentclass[11pt,a4paper]{article}\n");
    out.push_str("\\usepackage[T1]{fontenc}\n");
    out.push_str("\\usepackage[utf8]{inputenc}\n");
    out.push_str("\\usepackage{geometry}\n");
    out.push_str("\\geometry{margin=25mm}\n");
    out.push_str("\\usepackage{amsmath,amssymb}\n");
    out.push_str("\\usepackage{booktabs}\n");
    out.push_str("\\usepackage{hyperref}\n");

    if config.packages.quantikz {
        out.push_str("\\usepackage{quantikz}\n");
    }
    match config.packages.notation {
        NotationPackage::None => {}
        NotationPackage::Braket => out.push_str("\\usepackage{braket}\n"),
        NotationPackage::Physics => out.push_str("\\usepackage{physics}\n"),
    }

    out.push_str("\\title{");
    out.push_str(&escape_text(&report.title));
    out.push_str("}\n");
    if !report.authors.is_empty() {
        out.push_str("\\author{");
        out.push_str(
            &report
                .authors
                .iter()
                .map(|a| escape_text(a))
                .collect::<Vec<_>>()
                .join(" \\and "),
        );
        out.push_str("}\n");
    } else {
        out.push_str("\\author{}\n");
    }
    if let Some(date) = &report.date {
        out.push_str("\\date{");
        out.push_str(&escape_text(date));
        out.push_str("}\n");
    } else {
        out.push_str("\\date{\\today}\n");
    }
    out.push_str("\\begin{document}\n");
    out.push_str("\\maketitle\n");

    if let Some(abstract_text) = &report.abstract_text {
        out.push_str("\\begin{abstract}\n");
        out.push_str(&escape_text(abstract_text));
        out.push('\n');
        out.push_str("\\end{abstract}\n");
    }

    if let Some(provenance) = &report.provenance {
        let mut rows = Vec::new();
        for (component, version) in &provenance.component_versions {
            rows.push(vec![format!("{component} SemVer"), version.clone()]);
        }
        if let Some(value) = &provenance.source_revision {
            rows.push(vec!["Source revision".into(), value.clone()]);
        }
        for (component, revision) in &provenance.component_revisions {
            rows.push(vec![format!("{component} revision"), revision.clone()]);
        }
        if let Some(value) = &provenance.platform {
            rows.push(vec!["Platform".into(), value.clone()]);
        }
        if let Some(value) = &provenance.architecture {
            rows.push(vec!["Architecture".into(), value.clone()]);
        }
        if let Some(value) = &provenance.compiler {
            rows.push(vec!["Compiler".into(), value.clone()]);
        }
        if let Some(value) = &provenance.input_fingerprint {
            rows.push(vec!["Input fingerprint".into(), value.clone()]);
        }
        if let Some(value) = provenance.random_seed {
            rows.push(vec!["Random seed".into(), value.to_string()]);
        }
        for (key, value) in &provenance.execution_configuration {
            rows.push(vec![format!("Configuration: {key}"), value.clone()]);
        }
        if !rows.is_empty() {
            out.push_str("\\section*{Reproducibility and provenance}\n");
            render_table(
                &mut out,
                &Table::new(vec!["Field".into(), "Value".into()], rows),
            )?;
        }
    }

    for section in &report.sections {
        render_section(&mut out, section, config)?;
    }

    out.push_str("\\end{document}\n");
    Ok(out)
}

fn render_section(
    out: &mut String,
    section: &Section,
    config: LatexConfig,
) -> Result<(), LatexError> {
    out.push_str("\\section{");
    out.push_str(&escape_text(&section.title));
    out.push_str("}\n");
    for block in &section.blocks {
        match block {
            Block::Paragraph(text) => {
                out.push_str(&escape_text(text));
                out.push_str("\n\n");
            }
            Block::BulletList(items) => {
                out.push_str("\\begin{itemize}\n");
                for item in items {
                    out.push_str("\\item ");
                    out.push_str(&escape_text(item));
                    out.push('\n');
                }
                out.push_str("\\end{itemize}\n\n");
            }
            Block::Table(table) => render_table(out, table)?,
            Block::DisplayMath(expression) => {
                out.push_str("\\[\n");
                out.push_str(&expression.0);
                out.push('\n');
                out.push_str("\\]\n\n");
            }
            Block::Circuit(diagram) => {
                if !config.packages.quantikz {
                    return Err(LatexError::QuantikzDisabled);
                }
                render_circuit(out, diagram)?;
                out.push('\n');
            }
        }
    }
    Ok(())
}

fn render_table(out: &mut String, table: &Table) -> Result<(), LatexError> {
    let width = table.headers.len();
    if width == 0 {
        return Ok(());
    }
    for (index, row) in table.rows.iter().enumerate() {
        if row.len() != width {
            return Err(LatexError::InvalidTableRow {
                row: index,
                actual: row.len(),
                expected: width,
            });
        }
    }
    out.push_str("\\begin{center}\\begin{tabular}{");
    out.push_str(&"l".repeat(width));
    out.push_str("}\n\\toprule\n");
    out.push_str(
        &table
            .headers
            .iter()
            .map(|v| escape_text(v))
            .collect::<Vec<_>>()
            .join(" & "),
    );
    out.push_str(" \\\\ \\midrule\n");
    for row in &table.rows {
        out.push_str(
            &row.iter()
                .map(|v| escape_text(v))
                .collect::<Vec<_>>()
                .join(" & "),
        );
        out.push_str(r" \\");
        out.push('\n');
    }
    out.push_str("\\bottomrule\\end{tabular}\\end{center}\n\n");
    Ok(())
}

fn render_circuit(out: &mut String, diagram: &CircuitDiagram) -> Result<(), LatexError> {
    if diagram.wires.is_empty() {
        return Err(LatexError::EmptyCircuit);
    }
    for (column, cells) in diagram.columns.iter().enumerate() {
        if cells.len() != diagram.wires.len() {
            return Err(LatexError::InvalidCircuitGrid {
                column,
                actual: cells.len(),
                expected: diagram.wires.len(),
            });
        }
    }

    out.push_str("\\begin{center}\\begin{quantikz}\n");
    for (wire_index, wire) in diagram.wires.iter().enumerate() {
        out.push_str("\\lstick{");
        out.push_str(&escape_text(wire));
        out.push('}');
        for column in &diagram.columns {
            out.push_str(" & ");
            render_cell(out, &column[wire_index]);
        }
        out.push_str(r" \\");
        out.push('\n');
    }
    out.push_str("\\end{quantikz}\\end{center}\n");
    Ok(())
}

fn render_cell(out: &mut String, cell: &CircuitCell) {
    match cell {
        CircuitCell::Wire => out.push_str("\\qw"),
        CircuitCell::Gate(label) => {
            out.push_str("\\gate{");
            out.push_str(&escape_text(label));
            out.push('}');
        }
        CircuitCell::Control { offset } | CircuitCell::ControlZ { offset } => {
            let _ = write!(out, "\\ctrl{{{offset}}}");
        }
        CircuitCell::NegativeControl { offset } => {
            let _ = write!(out, "\\octrl{{{offset}}}");
        }
        CircuitCell::Target => out.push_str("\\targ{}"),
        CircuitCell::ControlZTarget => out.push_str("\\control"),
        CircuitCell::Measure => out.push_str("\\meter{}"),
        CircuitCell::Barrier => out.push_str("\\barrier[0em]{}"),
        CircuitCell::Swap { offset } => {
            let _ = write!(out, "\\swap{{{offset}}}");
        }
        CircuitCell::SwapTarget => out.push_str("\\targX{}"),
    }
}

fn escape_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '$' => out.push_str("\\$"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '%' => out.push_str("\\%"),
            '_' => out.push_str("\\_"),
            '^' => out.push_str("\\textasciicircum{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_math_is_passed_through_as_trusted_latex() {
        let report = Report {
            sections: vec![Section {
                title: "Math".into(),
                blocks: vec![Block::DisplayMath(crate::TrustedLatex(r"\ket{0}".into()))],
            }],
            ..Report::default()
        };
        let tex = render(&report, LatexConfig::default()).unwrap();
        assert!(tex.contains(r"\ket{0}"));
    }

    #[test]
    fn provenance_metadata_is_rendered_as_a_separate_section() {
        let report = Report {
            provenance: Some(crate::ReportProvenance {
                component_versions: vec![("QCI".into(), quosep_qci::QCI_VERSION.into())],
                random_seed: Some(42),
                component_revisions: vec![(
                    "QCI".into(),
                    "e449fa5bc9743557078e98579f15b56059ad557e".into(),
                )],
                ..crate::ReportProvenance::default()
            }),
            ..Report::default()
        };
        let tex = render(&report, LatexConfig::default()).unwrap();
        assert!(tex.contains("Reproducibility and provenance"));
        assert!(tex.contains("Random seed"));
        assert!(tex.contains("42"));
        assert!(tex.contains("QCI SemVer"));
        assert!(tex.contains("QCI revision"));
    }

    #[test]
    fn malformed_table_is_rejected() {
        let report = Report {
            sections: vec![Section::new("Data").with_block(Block::Table(Table::new(
                vec!["A".into(), "B".into()],
                vec![vec!["one".into()]],
            )))],
            ..Report::default()
        };
        assert!(matches!(
            render(&report, LatexConfig::default()),
            Err(LatexError::InvalidTableRow { .. })
        ));
    }
}
