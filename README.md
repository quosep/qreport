# Quosep QReport

QReport generates reproducible LaTeX reports from structured Quosep result and diagnostic data.

## Status

Rust report library with LaTeX, SemVer-governed JSON, standalone HTML, and normalized CSV output. Optional typed adapters cover QCI circuit structure, QSim execution summaries, QPlanner decisions, QOpt proposals and selected rewrites, QProof proof audits, and QShrink traces. QReport assembles supplied results; it does not execute, optimize, or independently verify circuits.

CI: [run 47605815915](https://github.com/quosep/qreport/actions/runs/47779373549) — formatting, Clippy with warnings denied, and all tests pass.

## Default LaTeX packages

The default configuration enables:

- quantikz for circuit diagrams;
- physics for Dirac notation and common mathematical notation.

braket is available as an alternative to physics. They are mutually exclusive in the configuration because both define overlapping commands (including the braket command). Select one explicitly:

~~~rust
use quosep_qreport::{LatexConfig, LatexPackages, NotationPackage};

let config = LatexConfig {
    packages: LatexPackages {
        quantikz: true,
        notation: NotationPackage::Braket,
    },
};
~~~

Disable circuit support with quantikz: false, or disable notation packages with NotationPackage::None. A report containing a circuit diagram while quantikz is disabled returns an error rather than emitting an invalid document.

## Optional platform adapters

The default QReport build remains a small standalone renderer. Enable `platform-adapters` to compile typed adapters for QCI circuits, QSim execution outputs, QPlanner plans, QOpt/QProof proposals, and QShrink results:

~~~toml
quosep-qreport = { git = "https://github.com/quosep/qreport", rev = "c07288ce808a1d916a87f85d97fdeb9ee994ed46", features = ["platform-adapters"] }
~~~

The feature exposes `execution_report`, `optimization_report`, and `shrink_report`. It preserves backend/plan metadata, proof rule and theorem references, shrink completion status and oracle trace. QCI negative controls render as open quantikz controls. These are in-process Rust adapters, not yet a SemVer-governed serialized artifact contract. QExperiment reports are also available through `experiment_report`, including paired summaries from recorded observations. QCUDA, Benchmarks, and QOrchestrator adapters remain future work.

### QExperiment reports

With `platform-adapters`, QReport can turn a validated QExperiment protocol
and its recorded observations into a structured report:

~~~rust
use quosep_qreport::{experiment_report, render, LatexConfig};
use quosep_qexperiment::Experiment;

let experiment = Experiment::from_json(&std::fs::read_to_string("experiment.json")?)?;
let report = experiment_report(&experiment)?;
let tex = render(&report, LatexConfig::default())?;
std::fs::write("experiment-report.tex", tex)?;
~~~

The adapter includes arm/workload/environment metadata, per-trial correctness
and execution status, paired summaries where available, and recorded provenance.
It does not execute trials or invent missing data. Unsupported comparison kinds
are identified rather than silently treated as paired analyses.

### Persisting QReport output in QDB

QReport exposes the JSON document and schema metadata expected by QDB's
report-record API. No QDB crate dependency is required:

~~~rust
use quosep_qreport::{
    render_qdb_document, QDB_FORMAT_JSON, QREPORT_SCHEMA_ID, QREPORT_VERSION,
};

let document = render_qdb_document(&report)?;
db.store_report(
    &run.id,
    QREPORT_SCHEMA_ID,
    QREPORT_VERSION,
    QDB_FORMAT_JSON,
    &document,
).await?;
~~~

QDB owns the report record ID and creation timestamp. QReport owns the
document schema and rendering; the stored document is the structured report
model, while the QReport JSON export remains available as a QReport-SemVer-governed envelope.

### Circuit structure and selected optimization reports

With `platform-adapters`, QReport also exposes read-only structural analysis and a report for explicitly applied QOpt candidates:

~~~rust
use quosep_qreport::{analyze_circuit, circuit_report, optimization_application_report};

// Structural metrics include gate distribution, ASAP circuit depth,
// per-qubit operation counts, and one deterministic critical path.
let metrics = analyze_circuit(&circuit)?;
let report = circuit_report(&circuit)?;

// After QOpt::apply_selected_candidates:
let report = optimization_application_report(&original, &selected_result)?;
~~~

The circuit-depth metric schedules each operation after the previous operations on all of its quantum operands and controls. Barriers synchronize the selected wires without adding a gate layer. The selected-optimization report records the applied fingerprints, source indices, before/after structural deltas, and output-operation provenance. It does not re-run optimization or proof checking.

The `proof_report` adapter creates a separate QProof audit view from QOpt's existing candidate result, including theorem references, catalog revision, local/context proof states, and rejected candidates. It does not launch Lean or independently verify the proof.

## Example

~~~rust
use quosep_qreport::{
    render, Block, CircuitCell, CircuitDiagram, LatexConfig, Report, Section,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let circuit = CircuitDiagram::new(
        vec!["q_0".into(), "q_1".into()],
        vec![
            vec![CircuitCell::Gate("H".into()), CircuitCell::Wire],
            vec![CircuitCell::Control { offset: 1 }, CircuitCell::Target],
        ],
    );

    let report = Report {
        title: "Bell-state experiment".into(),
        authors: vec!["Quosep".into()],
        abstract_text: Some("A sample circuit report.".into()),
        sections: vec![
            Section::new("Circuit").with_block(Block::Circuit(circuit)),
            Section::new("Conclusion").with_block(Block::Paragraph(
                "The report is emitted as portable LaTeX source.".into(),
            )),
        ],
        ..Report::default()
    };

    let tex = render(&report, LatexConfig::default())?;
    std::fs::write("report.tex", tex)?;
    Ok(())
}
~~~

### End-to-end QDB → QExperiment → QReport flow

The two adapters compose without making either library depend on QDB:

~~~rust
use quosep_qexperiment::{Experiment, QDB_RESULT_NAME};
use quosep_qreport::{
    experiment_report, render_qdb_document, QDB_FORMAT_JSON, QREPORT_SCHEMA_ID,
    QREPORT_VERSION,
};

let record = db
    .results_named(&run.id, QDB_RESULT_NAME)
    .await?
    .into_iter()
    .next()
    .ok_or("QExperiment document not found")?;
let experiment = Experiment::from_qdb_payload(&record.payload)?;
let report = experiment_report(&experiment)?;
let document = render_qdb_document(&report)?;
db.store_report(
    &run.id,
    QREPORT_SCHEMA_ID,
    QREPORT_VERSION,
    QDB_FORMAT_JSON,
    &document,
)
.await?;
~~~

The experiment document remains an immutable input record; the generated
report is appended as a separate QDB report record. Re-running analysis can
therefore produce a new report without overwriting the original observations
or previous reports.

## Compile the generated report

Install a TeX distribution with the selected packages (for example, TeX Live with quantikz, physics, or braket) and compile explicitly:

~~~sh
latexmk -pdf -interaction=nonstopmode -halt-on-error report.tex
~~~

QReport does not enable shell escape or execute external commands. The caller controls the TeX engine, package installation, and compilation environment.

## Output formats and provenance

The report records component SemVer values separately from exact source commit revisions. No Quosep-wide umbrella version is maintained.

The structured report can be emitted in four forms:

- `render`: LaTeX source for research-oriented documents and quantikz diagrams.
- `render_json`: pretty JSON with the explicit `quosep.qreport` schema identifier and QReport SemVer.
- `render_html`: standalone HTML with escaped text, no scripts or remote assets. Trusted LaTeX is shown as source.
- `render_csv`: normalized long-form CSV records for tables, paragraphs, lists, and circuit cells.

`ReportProvenance` carries optional Quosep/source revisions, component revisions, platform/compiler details, input fingerprints, random seeds, and execution configuration. Platform adapters populate the exact dependency revisions and seeds they know; host environment details and input fingerprints remain caller-supplied rather than guessed.

## Trust and escaping

Ordinary report text is escaped for LaTeX. TrustedLatex is an explicit escape hatch for equations or other authored LaTeX fragments; treat it as trusted source because TeX documents can contain executable commands depending on the engine and configuration.

## Validation

~~~sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
~~~

See the platform specification: https://github.com/quosep/docs/blob/main/specifications/qreport.md


For circuits with structured classical-control blocks, the report adapter displays an explanatory note instead of flattening mutually exclusive branches into a misleading linear diagram. The current linear critical-path metric explicitly rejects those circuits.
