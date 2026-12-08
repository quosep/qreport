use std::collections::BTreeMap;

use quosep_qci::{Circuit, Gate, Operation, QCI_VERSION};
use quosep_qopt::{
    OptimizationResult, ProofStatus, QOPT_VERSION, QPROOF_SOURCE_REVISION, QPROOF_VERSION,
};
use quosep_qplanner::{ExecutionPlan, QPLANNER_VERSION};
use quosep_qshrink::{QSHRINK_VERSION, ShrinkResult};
use quosep_qsim::{ExecutionOutput, QSIM_VERSION};

use crate::{
    Block, CircuitCell, CircuitDiagram, QREPORT_VERSION, Report, ReportProvenance, Section, Table,
};
const QCI_REVISION: &str = "e449fa5bc9743557078e98579f15b56059ad557e";
const QSIM_REVISION: &str = "17474db6a2a86c05ed8bc28805b9360a18b8dfd5";
const QPLANNER_REVISION: &str = "06c0c02f803b1f581e87c7fd957333acc54f234c";
const QOPT_REVISION: &str = "b181e44ba22e5e62d3d9a1007e62d5e11cae27c6";
const QSHRINK_REVISION: &str = "a094c3266b85a4edf240d824b304c2141799b35e";

/// Builds a LaTeX-ready execution report from the canonical QCI circuit,
/// QPlanner plan, and QSim result. No component state is mutated.
pub fn execution_report(
    example: &str,
    seed: u64,
    circuit: &Circuit,
    plan: &ExecutionPlan,
    output: &ExecutionOutput,
) -> Report {
    let metadata = Table::new(
        vec!["Field".into(), "Value".into()],
        vec![
            vec!["Example".into(), example.into()],
            vec!["QCI version".into(), circuit.qci_version.clone()],
            vec!["Backend".into(), plan.backend.as_str().into()],
            vec!["Selection".into(), format!("{:?}", plan.reason)],
            vec!["Execution mode".into(), format!("{:?}", plan.request.mode)],
            vec!["Seed".into(), seed.to_string()],
            vec!["Operations".into(), circuit.operations.len().to_string()],
        ],
    );
    Report {
        title: format!("Quosep execution report: {example}"),
        authors: vec!["Quosep".into()],
        abstract_text: Some(
            "Generated from a validated QCI circuit, an explainable QPlanner execution plan, and a QSim result.".into(),
        ),
        sections: vec![
            Section::new("Execution metadata").with_block(Block::Table(metadata)),
            Section::new("Circuit").with_block(circuit_block(circuit)),
            Section::new("Execution result").with_block(Block::Table(execution_output_table(output))),
        ],
        provenance: Some(ReportProvenance {
            component_versions: vec![
                ("QCI".into(), QCI_VERSION.into()),
                ("QSim".into(), QSIM_VERSION.into()),
                ("QPlanner".into(), QPLANNER_VERSION.into()),
                ("QReport".into(), QREPORT_VERSION.into()),
            ],
            component_revisions: vec![
                ("QCI".into(), QCI_REVISION.into()),
                ("QSim".into(), QSIM_REVISION.into()),
                ("QPlanner".into(), QPLANNER_REVISION.into()),
            ],
            random_seed: Some(seed),
            execution_configuration: vec![
                ("backend".into(), plan.backend.as_str().into()),
                ("selection".into(), format!("{:?}", plan.selection)),
                ("selection reason".into(), format!("{:?}", plan.reason)),
                ("execution mode".into(), format!("{:?}", plan.request.mode)),
            ],
            ..ReportProvenance::default()
        }),
        ..Report::default()
    }
}

fn execution_output_table(output: &ExecutionOutput) -> Table {
    let mut rows = match output {
        ExecutionOutput::StateVector(state) => {
            let norm_squared = state
                .iter()
                .map(|amplitude| amplitude.norm_sqr())
                .sum::<f64>();
            vec![
                vec!["Representation".into(), "StateVector".into()],
                vec!["Amplitude count".into(), state.len().to_string()],
                vec![
                    "Non-zero amplitudes".into(),
                    state
                        .iter()
                        .filter(|amplitude| amplitude.norm_sqr() > 0.0)
                        .count()
                        .to_string(),
                ],
                vec!["State norm squared".into(), format!("{norm_squared:.12}")],
            ]
        }
        ExecutionOutput::Trajectory(result) => {
            let norm_squared = result
                .state
                .iter()
                .map(|amplitude| amplitude.norm_sqr())
                .sum::<f64>();
            vec![
                vec!["Representation".into(), "Trajectory".into()],
                vec!["State dimension".into(), result.state.len().to_string()],
                vec![
                    "Classical register (c[0] first)".into(),
                    format_bits(&result.classical_bits),
                ],
                vec!["Measurements".into(), result.measurements.len().to_string()],
                vec!["State norm squared".into(), format!("{norm_squared:.12}")],
            ]
        }
        ExecutionOutput::Stabilizer(result) => vec![
            vec!["Representation".into(), "Stabilizer".into()],
            vec![
                "Classical register (c[0] first)".into(),
                format_bits(&result.classical_bits),
            ],
            vec!["Measurements".into(), result.measurements.len().to_string()],
            vec![
                "Diagnostic stabilizer generators".into(),
                result.stabilizer_generators.len().to_string(),
            ],
        ],
        ExecutionOutput::ShotResults(results) => {
            let mut counts = BTreeMap::<Vec<bool>, usize>::new();
            for result in results {
                *counts.entry(result.classical_bits.clone()).or_default() += 1;
            }
            let mut rows = vec![
                vec!["Representation".into(), "ShotResults (detailed)".into()],
                vec!["Shots".into(), results.len().to_string()],
                vec![
                    "Distinct observed outcomes".into(),
                    counts.len().to_string(),
                ],
            ];
            for (bits, count) in counts {
                rows.push(vec![
                    format!("Outcome c[0] first = {}", format_bits(&bits)),
                    format!(
                        "{count} ({:.6})",
                        count as f64 / results.len().max(1) as f64
                    ),
                ]);
            }
            rows
        }
        ExecutionOutput::ShotCounts(counts) => {
            let mut rows = vec![
                vec!["Representation".into(), "ShotCounts (aggregated)".into()],
                vec!["Shots".into(), counts.shots.to_string()],
                vec![
                    "Distinct observed outcomes".into(),
                    counts.counts.len().to_string(),
                ],
            ];
            for (bits, count) in &counts.counts {
                rows.push(vec![
                    format!("Outcome c[0] first = {}", format_bits(bits)),
                    format!(
                        "{count} ({:.6})",
                        *count as f64 / counts.shots.max(1) as f64
                    ),
                ]);
            }
            rows
        }
    };
    rows.shrink_to_fit();
    Table::new(vec!["Field".into(), "Value".into()], rows)
}

fn format_bits(bits: &[bool]) -> String {
    if bits.is_empty() {
        return "(empty register)".into();
    }
    bits.iter()
        .map(|bit| if *bit { '1' } else { '0' })
        .collect()
}

/// Builds a report of QOpt's proof-aware rewrite proposals and their pinned
/// QProof theorem metadata. Proposal generation never applies a rewrite.
pub fn optimization_report(circuit: &Circuit, result: &OptimizationResult) -> Report {
    let rows = result
        .candidates
        .iter()
        .map(|candidate| {
            let fingerprint = candidate
                .fingerprint
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            vec![
                candidate.rule_id.stable_name().into(),
                format!("{:?}", candidate.local_proof_status),
                format!("{:?}", candidate.circuit_context_proof_status),
                format!("{:?}", candidate.source_indices),
                candidate.theorem_ref.into(),
                fingerprint,
            ]
        })
        .collect();
    let candidates = Table::new(
        vec![
            "Rule".into(),
            "Local proof".into(),
            "Circuit proof".into(),
            "Source indices".into(),
            "Theorem".into(),
            "Fingerprint".into(),
        ],
        rows,
    );
    Report {
        title: "Quosep optimization proposals".into(),
        authors: vec!["Quosep".into()],
        abstract_text: Some(
            "QOpt generated proof-aware rewrite proposals using the QProof SemVer release. This is a proposal-only report; proposals are not applied to the input circuit.".into(),
        ),
        sections: vec![
            Section::new("Proof catalog").with_block(Block::Paragraph(format!(
                "QProof version: {}. Source revision: {}.",
                result.qproof_version,
                result.qproof_source_revision.unwrap_or("unavailable")
            ))),
            Section::new("Input circuit").with_block(circuit_block(circuit)),
            Section::new("Rewrite proposals").with_block(Block::Table(candidates)),
            Section::new("Application status").with_block(Block::Paragraph(
                "This report describes proposals only. No candidate was applied and the input QCI circuit remains unchanged. Use optimization_application_report for an explicitly selected application result.".into(),
            )),
        ],
        provenance: Some(ReportProvenance {
            component_versions: vec![
                ("QCI".into(), QCI_VERSION.into()),
                ("QOpt".into(), QOPT_VERSION.into()),
                ("QProof".into(), QPROOF_VERSION.into()),
                ("QReport".into(), QREPORT_VERSION.into()),
            ],
            component_revisions: vec![
                ("QCI".into(), QCI_REVISION.into()),
                ("QOpt".into(), QOPT_REVISION.into()),
                ("QProof".into(), QPROOF_SOURCE_REVISION.into()),
            ],
            ..ReportProvenance::default()
        }),
        ..Report::default()
    }
}

/// Builds a proof-audit report from QOpt's proof-aware candidate results.
///
/// This reports the proof statuses and theorem references already present in
/// the result. It does not execute Lean or independently verify a theorem.
pub fn proof_report(result: &OptimizationResult) -> Report {
    let count_status = |status| {
        result
            .candidates
            .iter()
            .filter(|candidate| {
                candidate.local_proof_status == status
                    && candidate.circuit_context_proof_status == ProofStatus::Verified
            })
            .count()
    };
    let summary = Table::new(
        vec!["Proof status".into(), "Candidate count".into()],
        vec![
            vec![
                "Locally verified and context verified".into(),
                count_status(ProofStatus::Verified).to_string(),
            ],
            vec![
                "Locally unverified".into(),
                result
                    .candidates
                    .iter()
                    .filter(|candidate| candidate.local_proof_status == ProofStatus::Unverified)
                    .count()
                    .to_string(),
            ],
            vec![
                "Context unavailable".into(),
                result
                    .candidates
                    .iter()
                    .filter(|candidate| {
                        candidate.circuit_context_proof_status == ProofStatus::Unavailable
                    })
                    .count()
                    .to_string(),
            ],
            vec![
                "Rejected proposals".into(),
                result.rejected.len().to_string(),
            ],
        ],
    );
    let evidence = Table::new(
        vec![
            "Rule".into(),
            "Fingerprint".into(),
            "Local proof".into(),
            "Circuit-context proof".into(),
            "Theorem reference".into(),
            "Source indices".into(),
        ],
        result
            .candidates
            .iter()
            .map(|candidate| {
                vec![
                    candidate.rule_id.stable_name().into(),
                    candidate
                        .fingerprint
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect(),
                    format!("{:?}", candidate.local_proof_status),
                    format!("{:?}", candidate.circuit_context_proof_status),
                    candidate.theorem_ref.into(),
                    format!("{:?}", candidate.source_indices),
                ]
            })
            .collect(),
    );
    let rejected = Table::new(
        vec![
            "Rule".into(),
            "Source indices".into(),
            "Rejection reason".into(),
        ],
        result
            .rejected
            .iter()
            .map(|candidate| {
                vec![
                    candidate.rule_id.stable_name().into(),
                    format!("{:?}", candidate.source_indices),
                    format!("{:?}", candidate.reason),
                ]
            })
            .collect(),
    );
    Report {
        title: "Quosep formal proof audit report".into(),
        authors: vec!["Quosep".into()],
        abstract_text: Some(
            "This report presents proof status metadata carried by QOpt candidates and the pinned QProof catalog. Unavailable, unverified, and rejected are distinct states; this report does not independently run the Lean kernel.".into(),
        ),
        sections: vec![
            Section::new("Proof catalog")
                .with_block(Block::Paragraph(format!(
                    "QProof version: {}. Source revision: {}",
                    result.qproof_version,
                    result.qproof_source_revision.unwrap_or("unavailable")
                )))
                .with_block(Block::Table(summary)),
            Section::new("Candidate proof evidence").with_block(Block::Table(evidence)),
            Section::new("Rejected candidates").with_block(Block::Table(rejected)),
        ],
        provenance: Some(ReportProvenance {
            component_versions: vec![
                ("QOpt".into(), QOPT_VERSION.into()),
                ("QProof".into(), result.qproof_version.into()),
                ("QReport".into(), QREPORT_VERSION.into()),
            ],
            component_revisions: vec![
                ("QOpt".into(), QOPT_REVISION.into()),
                ("QProof".into(), QPROOF_SOURCE_REVISION.into()),
            ],
            ..ReportProvenance::default()
        }),
        ..Report::default()
    }
}

/// Builds a report from a QShrink result, preserving its actual completion
/// guarantee, caller-owned oracle trace, and original/reduced circuits.
pub fn shrink_report(
    original: &Circuit,
    result: &ShrinkResult,
    seed: u64,
    oracle_description: &str,
) -> Report {
    let trace_rows = result
        .trace
        .iter()
        .map(|entry| {
            vec![
                format!("{:?}", entry.reduction),
                format!("{:?}", entry.outcome),
                entry.accepted.to_string(),
            ]
        })
        .collect();
    let trace = Table::new(
        vec![
            "Reduction".into(),
            "Oracle outcome".into(),
            "Accepted".into(),
        ],
        trace_rows,
    );
    let summary = Table::new(
        vec!["Metric".into(), "Value".into()],
        vec![
            vec!["Status".into(), format!("{:?}", result.status)],
            vec![
                "Termination".into(),
                format!("{:?}", result.termination_reason),
            ],
            vec![
                "Operations".into(),
                format!(
                    "{} -> {}",
                    result.original_operation_count, result.final_operation_count
                ),
            ],
            vec![
                "Qubits".into(),
                format!(
                    "{} -> {}",
                    result.original_num_qubits, result.final_num_qubits
                ),
            ],
            vec!["Oracle calls".into(), result.oracle_calls.to_string()],
            vec![
                "Accepted candidates".into(),
                result.accepted_candidates.to_string(),
            ],
        ],
    );
    Report {
        title: "Quosep circuit shrink report".into(),
        authors: vec!["Quosep".into()],
        abstract_text: Some(
            "QShrink reduced a circuit while preserving a caller-defined failure predicate.".into(),
        ),
        sections: vec![
            Section::new("Oracle metadata").with_block(Block::Paragraph(format!(
                "Predicate: {oracle_description}. Oracle metadata: {:?}. QSim trajectory seed: {seed}. The oracle's FAIL/PASS/INCONCLUSIVE outcomes are recorded in the reduction trace.",
                result.config.oracle_metadata
            ))),
            Section::new("Original circuit").with_block(circuit_block(original)),
            Section::new("Reduced circuit").with_block(circuit_block(&result.circuit)),
            Section::new("Reduction summary").with_block(Block::Table(summary)),
            Section::new("Reduction trace").with_block(Block::Table(trace)),
        ],
        provenance: Some(ReportProvenance {
            component_versions: vec![
                ("QCI".into(), QCI_VERSION.into()),
                ("QSim".into(), QSIM_VERSION.into()),
                ("QShrink".into(), QSHRINK_VERSION.into()),
                ("QReport".into(), QREPORT_VERSION.into()),
            ],
            component_revisions: vec![
                ("QCI".into(), QCI_REVISION.into()),
                ("QSim".into(), QSIM_REVISION.into()),
                ("QShrink".into(), QSHRINK_REVISION.into()),
            ],
            random_seed: Some(seed),
            execution_configuration: vec![
                ("oracle".into(), oracle_description.into()),
                ("termination".into(), format!("{:?}", result.termination_reason)),
            ],
            ..ReportProvenance::default()
        }),
        ..Report::default()
    }
}

fn circuit_block(circuit: &Circuit) -> Block {
    if !circuit.blocks.is_empty() {
        Block::Paragraph(
            "This circuit contains structured classical-control branches. A linear gate diagram is omitted to avoid flattening mutually exclusive paths.".into(),
        )
    } else if circuit.num_qubits == 0 {
        Block::Paragraph("This circuit contains no quantum wires.".into())
    } else {
        Block::Circuit(circuit_diagram(circuit))
    }
}

fn circuit_diagram(circuit: &Circuit) -> CircuitDiagram {
    let mut columns = Vec::with_capacity(circuit.operations.len());

    for operation in &circuit.operations {
        let mut column = vec![CircuitCell::Wire; circuit.num_qubits as usize];
        match operation {
            Operation::Gate(gate) if gate.targets.len() == 2 => {
                let first = gate.targets[0] as usize;
                let second = gate.targets[1] as usize;
                match gate.gate {
                    Gate::Cz => {
                        column[first] = CircuitCell::ControlZ {
                            offset: second as isize - first as isize,
                        };
                        column[second] = CircuitCell::ControlZTarget;
                    }
                    Gate::Swap => {
                        column[first] = CircuitCell::Swap {
                            offset: second as isize - first as isize,
                        };
                        column[second] = CircuitCell::SwapTarget;
                    }
                    _ => {
                        column[first] = CircuitCell::Gate(format!("{:?}", gate.gate));
                        column[second] = CircuitCell::Gate(format!("{:?}", gate.gate));
                    }
                }
                add_external_controls(&mut column, gate, &gate.targets);
            }
            Operation::Gate(gate) if !gate.targets.is_empty() => {
                let target = gate.targets[0] as usize;
                add_external_controls(&mut column, gate, &gate.targets);
                column[target] = if !gate.controls.is_empty() && gate.gate == Gate::X {
                    CircuitCell::Target
                } else {
                    CircuitCell::Gate(format!("{:?}", gate.gate))
                };
            }
            Operation::Measure { qubit, .. } => {
                column[*qubit as usize] = CircuitCell::Measure;
            }
            Operation::Reset { qubit, .. } => {
                column[*qubit as usize] = CircuitCell::Gate("Reset".into());
            }
            Operation::Barrier { qubits, .. } => {
                if qubits.is_empty() {
                    column.fill(CircuitCell::Barrier);
                } else {
                    for qubit in qubits {
                        column[*qubit as usize] = CircuitCell::Barrier;
                    }
                }
            }
            Operation::Gate(_) | Operation::IfElse { .. } => {}
        }
        columns.push(column);
    }

    CircuitDiagram::new(
        (0..circuit.num_qubits)
            .map(|index| format!("q_{index}"))
            .collect(),
        columns,
    )
}

fn add_external_controls(
    column: &mut [CircuitCell],
    gate: &quosep_qci::GateOperation,
    targets: &[u32],
) {
    for control in &gate.controls {
        let control_index = control.qubit as usize;
        if targets.contains(&control.qubit) {
            continue;
        }
        let target_index = targets[0] as usize;
        let offset = target_index as isize - control_index as isize;
        column[control_index] = if control.value {
            CircuitCell::Control { offset }
        } else {
            CircuitCell::NegativeControl { offset }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quosep_qci::{Control, GateOperation};
    use quosep_qopt::{ProofCatalog, generate_candidates};
    use quosep_qplanner::{BackendSelection, Planner};
    use quosep_qshrink::{OracleOutcome, ShrinkConfig, ShrinkRequest, shrink};
    use quosep_qsim::{
        BackendRegistry, ExecutionMode, ExecutionRequest, ShotOutput, run_trajectory,
    };

    #[test]
    fn qci_adapter_renders_negative_control_as_open_quantikz_control() {
        let mut circuit = Circuit::new(2);
        let mut gate = GateOperation::new(Gate::X, vec![1]);
        gate.controls.push(Control {
            qubit: 0,
            value: false,
        });
        circuit.operations.push(Operation::Gate(gate));
        let report = Report {
            sections: vec![Section::new("Circuit").with_block(circuit_block(&circuit))],
            ..Report::default()
        };
        let tex = crate::render(&report, crate::LatexConfig::default()).unwrap();
        assert!(tex.contains(r"\octrl{1}"));
    }

    #[test]
    fn execution_adapter_preserves_planner_and_qsim_metadata() {
        let mut circuit = Circuit::new(1);
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::H, vec![0])));
        let request = ExecutionRequest::new(
            ExecutionMode::Shots {
                shots: 16,
                output: ShotOutput::AggregatedCounts,
            },
            42,
        );
        let registry = BackendRegistry::new();
        let plan = Planner::new()
            .plan_with_registry(&circuit, request, BackendSelection::Auto, &registry)
            .unwrap();
        let output = registry
            .execute_by_id(&plan.backend, &circuit, plan.request)
            .unwrap();
        let report = execution_report("adapter-test", 42, &circuit, &plan, &output);
        let tex = crate::render(&report, crate::LatexConfig::default()).unwrap();
        assert!(tex.contains("cpu.stabilizer"));
        assert!(tex.contains("AggregatedCounts"));
    }

    #[test]
    fn optimization_adapter_preserves_qproof_rule_metadata() {
        let mut circuit = Circuit::new(1);
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        let result = generate_candidates(&circuit, &ProofCatalog::qproof()).unwrap();
        let report = optimization_report(&circuit, &result);
        let tex = crate::render(&report, crate::LatexConfig::default()).unwrap();
        assert!(tex.contains("pauli.x.involution"));
        assert!(tex.contains(r"pauliXRule\_sound"));
    }

    #[test]
    fn proof_adapter_preserves_verified_and_unavailable_states() {
        let mut circuit = Circuit::new(1);
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        let result = generate_candidates(&circuit, &ProofCatalog::qproof()).unwrap();
        let report = proof_report(&result);
        let tex = crate::render(&report, crate::LatexConfig::default()).unwrap();
        assert!(tex.contains("QProof version"));
        assert!(tex.contains("pauli.x.involution"));
        assert!(tex.contains("Verified"));
        assert!(tex.contains("Theorem reference"));
    }

    #[test]
    fn shrink_adapter_preserves_trace_and_minimization_status() {
        let mut circuit = Circuit::new(1);
        circuit.num_clbits = 1;
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        circuit.operations.push(Operation::Measure {
            qubit: 0,
            target: 0,
            op_id: None,
        });
        let mut oracle = |candidate: &Circuit| match run_trajectory(candidate, 42) {
            Ok(result) if result.classical_bits.first().copied() == Some(true) => {
                OracleOutcome::Fail
            }
            Ok(_) => OracleOutcome::Pass,
            Err(error) => OracleOutcome::Inconclusive {
                reason: error.to_string(),
            },
        };
        let result = shrink(ShrinkRequest {
            circuit: &circuit,
            oracle: &mut oracle,
            config: ShrinkConfig::default(),
            cancellation: None,
        })
        .unwrap();
        let report = shrink_report(
            &circuit,
            &result,
            42,
            "the first classical measurement bit is true",
        );
        let tex = crate::render(&report, crate::LatexConfig::default()).unwrap();
        assert!(tex.contains("OneMinimal"));
        assert!(tex.contains("Baseline"));
    }
}
