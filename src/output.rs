use std::fmt::Write as _;

use thiserror::Error;

use crate::{Block, Report, Table};

/// QDB report schema identifier for serialized QReport documents.
pub const QREPORT_SCHEMA_ID: &str = "quosep.qreport";
/// QReport component SemVer; governs the report document contract.
pub const QREPORT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// QDB format label for the JSON report document.
pub const QDB_FORMAT_JSON: &str = "json";

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("failed to serialize QReport JSON: {0}")]
    Json(#[from] serde_json::Error),
}

/// Serializes the structured report model as SemVer-governed, machine-readable JSON.
///
/// The schema version is explicit. TrustedLatex values are serialized as source
/// text and must not be treated as safe input when rendered or compiled elsewhere.
pub fn render_json(report: &Report) -> Result<String, OutputError> {
    let document = serde_json::json!({
        "schema": QREPORT_SCHEMA_ID,
        "qreport_version": QREPORT_VERSION,
        "report": report,
    });
    Ok(serde_json::to_string_pretty(&document)?)
}

/// Converts the structured report model into a JSON value for QDB's report API.
///
/// Store this value with Database::store_report using QREPORT_SCHEMA_ID,
/// QREPORT_VERSION, and QDB_FORMAT_JSON. QDB owns record IDs and timestamps;
/// this function only serializes the report document.
pub fn render_qdb_document(report: &Report) -> Result<serde_json::Value, OutputError> {
    Ok(serde_json::to_value(report)?)
}

/// Renders a standalone HTML report without scripts, remote assets, or raw HTML
/// insertion. Trusted LaTeX is displayed as escaped source, not executed.
pub fn render_html(report: &Report) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n");
    out.push_str("<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str("<title>");
    out.push_str(&escape_html(&report.title));
    out.push_str("</title>\n<style>body{font:16px/1.55 system-ui,sans-serif;max-width:1100px;margin:2rem auto;padding:0 1rem;color:#20242a}table{border-collapse:collapse;width:100%;margin:1rem 0 2rem}th,td{border:1px solid #c8cdd3;padding:.45rem .65rem;text-align:left;vertical-align:top}th{background:#f1f3f5}pre{white-space:pre-wrap;overflow-wrap:anywhere;background:#f6f7f8;padding:1rem}code{overflow-wrap:anywhere}</style>\n</head>\n<body>\n");
    out.push_str("<header><h1>");
    out.push_str(&escape_html(&report.title));
    out.push_str("</h1>");
    if !report.authors.is_empty() {
        out.push_str("<p>");
        out.push_str(
            &report
                .authors
                .iter()
                .map(|a| escape_html(a))
                .collect::<Vec<_>>()
                .join(", "),
        );
        out.push_str("</p>");
    }
    if let Some(date) = &report.date {
        out.push_str("<p><time>");
        out.push_str(&escape_html(date));
        out.push_str("</time></p>");
    }
    out.push_str("</header>\n");
    if let Some(abstract_text) = &report.abstract_text {
        out.push_str("<section><h2>Abstract</h2><p>");
        out.push_str(&escape_html(abstract_text));
        out.push_str("</p></section>\n");
    }
    if let Some(provenance) = &report.provenance {
        out.push_str("<section><h2>Reproducibility and provenance</h2><table><tbody>");
        let mut rows = Vec::new();
        for (name, value) in &provenance.component_versions {
            rows.push((format!("{name} SemVer"), value.clone()));
        }
        if let Some(value) = &provenance.source_revision {
            rows.push(("Source revision".to_owned(), value.clone()));
        }
        for (name, value) in &provenance.component_revisions {
            rows.push((format!("{name} revision"), value.clone()));
        }
        if let Some(value) = &provenance.platform {
            rows.push(("Platform".into(), value.clone()));
        }
        if let Some(value) = &provenance.architecture {
            rows.push(("Architecture".into(), value.clone()));
        }
        if let Some(value) = &provenance.compiler {
            rows.push(("Compiler".into(), value.clone()));
        }
        if let Some(value) = &provenance.input_fingerprint {
            rows.push(("Input fingerprint".into(), value.clone()));
        }
        if let Some(value) = provenance.random_seed {
            rows.push(("Random seed".into(), value.to_string()));
        }
        for (key, value) in &provenance.execution_configuration {
            rows.push((format!("Configuration: {key}"), value.clone()));
        }
        for (key, value) in rows {
            out.push_str("<tr><th>");
            out.push_str(&escape_html(&key));
            out.push_str("</th><td>");
            out.push_str(&escape_html(&value));
            out.push_str("</td></tr>");
        }
        out.push_str("</tbody></table></section>\n");
    }

    for section in &report.sections {
        out.push_str("<section><h2>");
        out.push_str(&escape_html(&section.title));
        out.push_str("</h2>");
        for block in &section.blocks {
            match block {
                Block::Paragraph(text) => {
                    out.push_str("<p>");
                    out.push_str(&escape_html(text));
                    out.push_str("</p>");
                }
                Block::BulletList(items) => {
                    out.push_str("<ul>");
                    for item in items {
                        out.push_str("<li>");
                        out.push_str(&escape_html(item));
                        out.push_str("</li>");
                    }
                    out.push_str("</ul>");
                }
                Block::Table(table) => render_html_table(&mut out, table),
                Block::DisplayMath(latex) => {
                    out.push_str("<pre class=\"latex-source\"><code>");
                    out.push_str(&escape_html(&latex.0));
                    out.push_str("</code></pre>");
                }
                Block::Circuit(diagram) => {
                    out.push_str("<table class=\"circuit\"><tbody>");
                    for (wire_index, wire) in diagram.wires.iter().enumerate() {
                        out.push_str("<tr><th>");
                        out.push_str(&escape_html(wire));
                        out.push_str("</th>");
                        for column in &diagram.columns {
                            out.push_str("<td>");
                            let cell = column
                                .get(wire_index)
                                .map(|cell| format!("{cell:?}"))
                                .unwrap_or_else(|| "missing cell".into());
                            out.push_str(&escape_html(&cell));
                            out.push_str("</td>");
                        }
                        out.push_str("</tr>");
                    }
                    out.push_str("</tbody></table>");
                }
            }
        }
        out.push_str("</section>\n");
    }
    out.push_str("</body>\n</html>\n");
    out
}

/// Exports report content as normalized CSV records. Each cell is one record,
/// so reports with tables of different widths remain a single rectangular CSV.
pub fn render_csv(report: &Report) -> String {
    let mut out = String::from("section,block_index,record_type,column_index,value\n");
    for section in &report.sections {
        for (block_index, block) in section.blocks.iter().enumerate() {
            match block {
                Block::Paragraph(text) => {
                    csv_record(&mut out, &section.title, block_index, "paragraph", "", text)
                }
                Block::BulletList(items) => {
                    for item in items {
                        csv_record(&mut out, &section.title, block_index, "bullet", "", item);
                    }
                }
                Block::Table(table) => {
                    for (column, value) in table.headers.iter().enumerate() {
                        csv_record(
                            &mut out,
                            &section.title,
                            block_index,
                            "header",
                            &column.to_string(),
                            value,
                        );
                    }
                    for (row, values) in table.rows.iter().enumerate() {
                        for (column, value) in values.iter().enumerate() {
                            csv_record(
                                &mut out,
                                &section.title,
                                block_index,
                                &format!("row_{row}"),
                                &column.to_string(),
                                value,
                            );
                        }
                    }
                }
                Block::DisplayMath(latex) => csv_record(
                    &mut out,
                    &section.title,
                    block_index,
                    "latex_source",
                    "",
                    &latex.0,
                ),
                Block::Circuit(diagram) => {
                    for (wire_index, wire) in diagram.wires.iter().enumerate() {
                        csv_record(
                            &mut out,
                            &section.title,
                            block_index,
                            "wire",
                            &wire_index.to_string(),
                            wire,
                        );
                        for (column_index, column) in diagram.columns.iter().enumerate() {
                            csv_record(
                                &mut out,
                                &section.title,
                                block_index,
                                "circuit_cell",
                                &format!("{wire_index}:{column_index}"),
                                &column
                                    .get(wire_index)
                                    .map(|cell| format!("{cell:?}"))
                                    .unwrap_or_else(|| "missing cell".into()),
                            );
                        }
                    }
                }
            }
        }
    }
    out
}

fn render_html_table(out: &mut String, table: &Table) {
    out.push_str("<table><thead><tr>");
    for header in &table.headers {
        out.push_str("<th>");
        out.push_str(&escape_html(header));
        out.push_str("</th>");
    }
    out.push_str("</tr></thead><tbody>");
    for row in &table.rows {
        out.push_str("<tr>");
        for cell in row {
            out.push_str("<td>");
            out.push_str(&escape_html(cell));
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
}

fn csv_record(
    out: &mut String,
    section: &str,
    block_index: usize,
    record_type: &str,
    column_index: &str,
    value: &str,
) {
    let _ = writeln!(
        out,
        "{},{},{},{},{}",
        csv_field(section),
        block_index,
        csv_field(record_type),
        csv_field(column_index),
        csv_field(value)
    );
}

fn csv_field(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ReportProvenance, Section};

    fn sample_report() -> Report {
        Report {
            title: "A < B".into(),
            abstract_text: Some("safe & escaped".into()),
            provenance: Some(ReportProvenance {
                random_seed: Some(17),
                ..ReportProvenance::default()
            }),
            sections: vec![Section {
                title: "Data".into(),
                blocks: vec![
                    Block::Paragraph("comma, quote \" and newline\n".into()),
                    Block::Table(Table::new(
                        vec!["Name".into(), "Value".into()],
                        vec![vec!["x".into(), "1".into()]],
                    )),
                ],
            }],
            ..Report::default()
        }
    }

    #[test]
    fn json_records_component_semver() {
        let json = render_json(&sample_report()).unwrap();
        assert!(json.contains("\"schema\": \"quosep.qreport\""));
        assert!(json.contains(&format!("\"qreport_version\": \"{}\"", QREPORT_VERSION)));
    }

    #[test]
    fn qdb_document_uses_the_report_schema_contract() {
        let report = sample_report();
        let document = render_qdb_document(&report).unwrap();
        assert_eq!(document["title"], "A < B");
        assert_eq!(QREPORT_SCHEMA_ID, "quosep.qreport");
        assert_eq!(QREPORT_VERSION, env!("CARGO_PKG_VERSION"));
        assert_eq!(QDB_FORMAT_JSON, "json");
    }

    #[test]
    fn json_serializes_tagged_circuit_cells() {
        let report = Report {
            sections: vec![Section {
                title: "Circuit".into(),
                blocks: vec![Block::Circuit(crate::CircuitDiagram::new(
                    vec!["q_0".into()],
                    vec![vec![crate::CircuitCell::Gate("H".into())]],
                ))],
            }],
            ..Report::default()
        };
        let json = render_json(&report).unwrap();
        assert!(json.contains("\"type\": \"gate\""));
        assert!(json.contains("\"content\": \"H\""));
    }

    #[test]
    fn html_escapes_user_text_and_trusted_latex_source() {
        let html = render_html(&sample_report());
        assert!(html.contains("A &lt; B"));
        assert!(html.contains("safe &amp; escaped"));
        assert!(!html.contains("A < B"));
    }

    #[test]
    fn csv_quotes_commas_quotes_and_newlines() {
        let csv = render_csv(&sample_report());
        assert!(csv.starts_with("section,block_index,record_type,column_index,value"));
        assert!(csv.contains("\"comma, quote \"\" and newline\n\""));
        assert!(csv.contains("\"x\""));
    }
}
