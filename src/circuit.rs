use std::collections::BTreeMap;

use quosep_qci::{Circuit, Operation, QCI_VERSION};
use quosep_qopt::{
    QOPT_VERSION, QPROOF_SOURCE_REVISION, QPROOF_VERSION, SelectedOptimizationResult,
};
use thiserror::Error;

use crate::{Block, QREPORT_VERSION, Report, ReportProvenance, Section, Table};

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CircuitAnalysisError {
    #[error("invalid QCI circuit: {0}")]
    InvalidCircuit(String),
    #[error(
        "linear circuit metrics do not yet model mutually exclusive classical-control branches"
    )]
    UnsupportedDynamicControl,
}

/// Read-only structural metrics computed from a validated QCI circuit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CircuitMetrics {
    pub num_qubits: u32,
    pub num_clbits: u32,
    pub operation_count: usize,
    pub gate_count: usize,
    pub two_qubit_gate_count: usize,
    pub measurement_count: usize,
    pub reset_count: usize,
    pub barrier_count: usize,
    /// ASAP dependency depth over quantum operands and controls.
    pub circuit_depth: usize,
    /// Operation indices on one longest dependency path.
    pub critical_path_operation_indices: Vec<usize>,
    /// Number of operations touching each qubit, including control operands.
    pub per_qubit_operation_counts: Vec<usize>,
    /// Gate histogram sorted by gate name.
    pub gate_counts: Vec<(String, usize)>,
}

/// Computes structural metrics without mutating the circuit.
pub fn analyze_circuit(circuit: &Circuit) -> Result<CircuitMetrics, CircuitAnalysisError> {
    circuit
        .validate()
        .map_err(|e| CircuitAnalysisError::InvalidCircuit(e.to_string()))?;
    if !circuit.blocks.is_empty() {
        return Err(CircuitAnalysisError::UnsupportedDynamicControl);
    }
    let n = circuit.num_qubits as usize;
    let mut per_qubit_operation_counts = vec![0; n];
    let mut depths = vec![0usize; n];
    let mut last_ops = vec![None::<usize>; n];
    let mut predecessor = vec![None::<usize>; circuit.operations.len()];
    let mut gate_counts = BTreeMap::<String, usize>::new();
    let (mut gates, mut two_qubit, mut measurements, mut resets, mut barriers) = (0, 0, 0, 0, 0);

    for (index, operation) in circuit.operations.iter().enumerate() {
        let mut touched = Vec::<u32>::new();
        let barrier = match operation {
            Operation::Gate(gate) => {
                gates += 1;
                if gate.targets.len() == 2 {
                    two_qubit += 1;
                }
                *gate_counts.entry(format!("{:?}", gate.gate)).or_default() += 1;
                touched.extend(gate.targets.iter().copied());
                touched.extend(gate.controls.iter().map(|c| c.qubit));
                false
            }
            Operation::Measure { qubit, .. } => {
                measurements += 1;
                touched.push(*qubit);
                false
            }
            Operation::Reset { qubit, .. } => {
                resets += 1;
                touched.push(*qubit);
                false
            }
            Operation::IfElse { .. } => {
                return Err(CircuitAnalysisError::UnsupportedDynamicControl);
            }
            Operation::Barrier { qubits, .. } => {
                barriers += 1;
                if qubits.is_empty() {
                    touched.extend(0..circuit.num_qubits);
                } else {
                    touched.extend(qubits.iter().copied());
                }
                true
            }
        };
        touched.sort_unstable();
        touched.dedup();
        for q in &touched {
            per_qubit_operation_counts[*q as usize] += 1;
        }
        if touched.is_empty() {
            continue;
        }

        let max_depth = touched
            .iter()
            .map(|q| depths[*q as usize])
            .max()
            .unwrap_or(0);
        let dependency = touched
            .iter()
            .filter(|q| depths[**q as usize] == max_depth)
            .filter_map(|q| last_ops[*q as usize])
            .max();

        if barrier {
            // A barrier aligns its operands to the current maximum depth but
            // does not itself consume a quantum-operation layer.
            for q in touched {
                depths[q as usize] = max_depth;
                if dependency.is_some() {
                    last_ops[q as usize] = dependency;
                }
            }
        } else {
            predecessor[index] = dependency;
            for q in touched {
                depths[q as usize] = max_depth + 1;
                last_ops[q as usize] = Some(index);
            }
        }
    }

    let circuit_depth = depths.iter().copied().max().unwrap_or(0);
    let end = depths
        .iter()
        .enumerate()
        .filter(|(_, depth)| **depth == circuit_depth && circuit_depth > 0)
        .filter_map(|(q, _)| last_ops[q])
        .max();
    let mut critical_path_operation_indices = Vec::new();
    let mut cursor = end;
    while let Some(index) = cursor {
        critical_path_operation_indices.push(index);
        cursor = predecessor[index];
    }
    critical_path_operation_indices.reverse();

    Ok(CircuitMetrics {
        num_qubits: circuit.num_qubits,
        num_clbits: circuit.num_clbits,
        operation_count: circuit.operations.len(),
        gate_count: gates,
        two_qubit_gate_count: two_qubit,
        measurement_count: measurements,
        reset_count: resets,
        barrier_count: barriers,
        circuit_depth,
        critical_path_operation_indices,
        per_qubit_operation_counts,
        gate_counts: gate_counts.into_iter().collect(),
    })
}

/// Creates a structural-analysis report from canonical QCI data.
pub fn circuit_report(circuit: &Circuit) -> Result<Report, CircuitAnalysisError> {
    let m = analyze_circuit(circuit)?;
    let summary = Table::new(
        vec!["Metric".into(), "Value".into()],
        vec![
            vec!["Qubits".into(), m.num_qubits.to_string()],
            vec!["Classical bits".into(), m.num_clbits.to_string()],
            vec!["Operations".into(), m.operation_count.to_string()],
            vec!["Gates".into(), m.gate_count.to_string()],
            vec!["Two-qubit gates".into(), m.two_qubit_gate_count.to_string()],
            vec!["Measurements".into(), m.measurement_count.to_string()],
            vec!["Resets".into(), m.reset_count.to_string()],
            vec!["Barriers".into(), m.barrier_count.to_string()],
            vec!["Circuit depth".into(), m.circuit_depth.to_string()],
            vec![
                "Critical-path operation indices".into(),
                format!("{:?}", m.critical_path_operation_indices),
            ],
        ],
    );
    let gates = Table::new(
        vec!["Gate".into(), "Count".into()],
        m.gate_counts
            .iter()
            .map(|(name, count)| vec![name.clone(), count.to_string()])
            .collect(),
    );
    let qubits = Table::new(
        vec!["Qubit".into(), "Operations".into()],
        m.per_qubit_operation_counts
            .iter()
            .enumerate()
            .map(|(q, count)| vec![format!("q_{q}"), count.to_string()])
            .collect(),
    );
    Ok(Report {
        title: "Quosep circuit structure report".into(),
        authors: vec!["Quosep".into()],
        abstract_text: Some("Structural metrics are computed from the validated canonical QCI circuit. Circuit depth uses an ASAP dependency schedule over quantum operands and controls; barriers synchronize their operands without adding a gate layer.".into()),
        provenance: Some(ReportProvenance {
            component_versions: vec![
                ("QCI".into(), QCI_VERSION.into()),
                ("QReport".into(), QREPORT_VERSION.into()),
            ],
            component_revisions: vec![(
                "QCI".into(),
                "e449fa5bc9743557078e98579f15b56059ad557e".into(),
            )],
            ..ReportProvenance::default()
        }),
        sections: vec![
            Section::new("Circuit summary").with_block(Block::Table(summary)),
            Section::new("Gate distribution").with_block(Block::Table(gates)),
            Section::new("Per-qubit operation distribution").with_block(Block::Table(qubits)),
        ],
        ..Report::default()
    })
}

/// Reports explicitly selected QOpt rewrites, structural deltas, and
/// per-operation provenance. The original circuit is never mutated.
pub fn optimization_application_report(
    original: &Circuit,
    result: &SelectedOptimizationResult,
) -> Result<Report, CircuitAnalysisError> {
    let before = analyze_circuit(original)?;
    let after = analyze_circuit(&result.circuit)?;
    let rewrites = Table::new(
        vec![
            "Rule".into(),
            "Fingerprint".into(),
            "Source indices".into(),
            "Replacement operations".into(),
        ],
        result
            .applied_rewrites
            .iter()
            .map(|r| {
                vec![
                    r.rule_id.clone(),
                    r.fingerprint.iter().map(|b| format!("{b:02x}")).collect(),
                    format!("{:?}", r.source_operation_indices),
                    r.replacement_operation_count.to_string(),
                ]
            })
            .collect(),
    );
    let delta = Table::new(
        vec![
            "Metric".into(),
            "Before".into(),
            "After".into(),
            "Delta".into(),
        ],
        vec![
            delta_row("Operations", before.operation_count, after.operation_count),
            delta_row("Gates", before.gate_count, after.gate_count),
            delta_row(
                "Two-qubit gates",
                before.two_qubit_gate_count,
                after.two_qubit_gate_count,
            ),
            delta_row("Circuit depth", before.circuit_depth, after.circuit_depth),
        ],
    );
    let provenance = Table::new(
        vec![
            "Output index".into(),
            "Source indices".into(),
            "Rule".into(),
            "Fingerprint".into(),
        ],
        result
            .operation_provenance
            .iter()
            .map(|p| {
                vec![
                    p.output_index.to_string(),
                    format!("{:?}", p.source_operation_indices),
                    p.rule_id.clone().unwrap_or_else(|| "unchanged".into()),
                    p.candidate_fingerprint
                        .map(|fp| fp.iter().map(|b| format!("{b:02x}")).collect())
                        .unwrap_or_else(|| "—".into()),
                ]
            })
            .collect(),
    );
    Ok(Report {
        title: "Quosep selected optimization report".into(),
        authors: vec!["Quosep".into()],
        abstract_text: Some(format!(
            "Applied {} explicitly selected, proof-gated rewrite candidate(s). The original QCI circuit was not mutated.",
            result.applied_rewrites.len()
        )),
        provenance: Some(ReportProvenance {
            component_versions: vec![
                ("QCI".into(), QCI_VERSION.into()),
                ("QOpt".into(), QOPT_VERSION.into()),
                ("QProof".into(), QPROOF_VERSION.into()),
                ("QReport".into(), QREPORT_VERSION.into()),
            ],
            component_revisions: vec![
                (
                    "QCI".into(),
                    "e449fa5bc9743557078e98579f15b56059ad557e".into(),
                ),
                (
                    "QOpt".into(),
                    "b181e44ba22e5e62d3d9a1007e62d5e11cae27c6".into(),
                ),
                ("QProof".into(), QPROOF_SOURCE_REVISION.into()),
            ],
            execution_configuration: vec![(
                "applied candidate count".into(),
                result.applied_rewrites.len().to_string(),
            )],
            ..crate::ReportProvenance::default()
        }),
        sections: vec![
            Section::new("Applied candidates").with_block(Block::Table(rewrites)),
            Section::new("Structural comparison").with_block(Block::Table(delta)),
            Section::new("Output operation provenance").with_block(Block::Table(provenance)),
        ],
        ..Report::default()
    })
}

fn delta_row(label: &str, before: usize, after: usize) -> Vec<String> {
    vec![
        label.into(),
        before.to_string(),
        after.to_string(),
        format!("{:+}", after as i128 - before as i128),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use quosep_qci::{Gate, GateOperation};

    #[test]
    fn computes_gate_distribution_depth_and_qubit_usage() {
        let mut c = Circuit::new(3);
        c.num_clbits = 1;
        c.operations = vec![
            Operation::Gate(GateOperation::new(Gate::H, vec![0])),
            Operation::Gate(GateOperation::new(Gate::X, vec![1])),
            Operation::Gate(GateOperation::new(Gate::Cz, vec![0, 2])),
            Operation::Measure {
                qubit: 2,
                target: 0,
                op_id: None,
            },
            Operation::Reset {
                qubit: 1,
                op_id: None,
            },
            Operation::Barrier {
                qubits: vec![],
                op_id: None,
            },
        ];
        let m = analyze_circuit(&c).unwrap();
        assert_eq!(m.operation_count, 6);
        assert_eq!(m.gate_count, 3);
        assert_eq!(m.two_qubit_gate_count, 1);
        assert_eq!(m.measurement_count, 1);
        assert_eq!(m.reset_count, 1);
        assert_eq!(m.barrier_count, 1);
        assert_eq!(m.circuit_depth, 3);
        assert_eq!(m.per_qubit_operation_counts, vec![3, 3, 3]);
    }

    #[test]
    fn barrier_synchronizes_without_adding_a_layer() {
        let mut c = Circuit::new(2);
        c.operations = vec![
            Operation::Gate(GateOperation::new(Gate::H, vec![0])),
            Operation::Barrier {
                qubits: vec![],
                op_id: None,
            },
            Operation::Gate(GateOperation::new(Gate::X, vec![1])),
        ];
        assert_eq!(analyze_circuit(&c).unwrap().circuit_depth, 2);
    }

    #[test]
    fn invalid_circuit_is_rejected() {
        let mut c = Circuit::new(1);
        c.operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![1])));
        assert!(analyze_circuit(&c).is_err());
    }

    #[test]
    fn selected_optimization_report_records_fingerprints_and_provenance() {
        let mut circuit = Circuit::new(1);
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        circuit
            .operations
            .push(Operation::Gate(GateOperation::new(Gate::X, vec![0])));
        let proposals =
            quosep_qopt::generate_candidates(&circuit, &quosep_qopt::ProofCatalog::qproof())
                .unwrap();
        let fingerprint = proposals.candidates[0].fingerprint;
        let selected = quosep_qopt::apply_selected_candidates(&circuit, &[fingerprint]).unwrap();
        let report = optimization_application_report(&circuit, &selected).unwrap();
        let tex = crate::render(&report, crate::LatexConfig::default()).unwrap();
        assert!(tex.contains("pauli.x.involution"));
        assert!(tex.contains("Output operation provenance"));
        assert!(tex.contains("Structural comparison"));
    }

    #[test]
    fn report_renders_structural_sections() {
        let mut c = Circuit::new(1);
        c.operations
            .push(Operation::Gate(GateOperation::new(Gate::H, vec![0])));
        let tex =
            crate::render(&circuit_report(&c).unwrap(), crate::LatexConfig::default()).unwrap();
        assert!(tex.contains("Circuit summary"));
        assert!(tex.contains("Gate distribution"));
        assert!(tex.contains("Per-qubit operation distribution"));
    }
}
