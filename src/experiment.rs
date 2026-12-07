use std::collections::BTreeMap;

use quosep_qexperiment::{
    ArmRole, ComparisonKind, Experiment, ExperimentError, QEXPERIMENT_VERSION,
};

use crate::{Block, QREPORT_VERSION, Report, ReportProvenance, Section, Table};

#[derive(Debug, thiserror::Error)]
pub enum ExperimentReportError {
    #[error("invalid QExperiment: {0}")]
    InvalidExperiment(#[from] ExperimentError),
}

/// Builds a structured QReport from a validated QExperiment.
///
/// The adapter only analyzes recorded observations. It does not execute trials,
/// change correctness statuses, or infer missing environment/provenance values.
pub fn experiment_report(experiment: &Experiment) -> Result<Report, ExperimentReportError> {
    experiment.validate()?;

    let mut report = Report {
        title: format!("Experiment: {}", experiment.question),
        abstract_text: experiment.hypothesis.clone(),
        provenance: Some(experiment_provenance(experiment)),
        ..Report::default()
    };

    let mut overview = Section::new("Experiment overview");
    overview.blocks.push(Block::Table(Table::new(
        vec!["Field".into(), "Value".into()],
        vec![
            vec!["Experiment ID".into(), experiment.id.clone()],
            vec![
                "QExperiment SemVer".into(),
                QEXPERIMENT_VERSION.into(),
            ],
            vec!["Arms".into(), experiment.arms.len().to_string()],
            vec!["Workloads".into(), experiment.workloads.len().to_string()],
            vec![
                "Environments".into(),
                experiment.environments.len().to_string(),
            ],
            vec!["Trials".into(), experiment.trials.len().to_string()],
            vec![
                "Observations".into(),
                experiment.observations.len().to_string(),
            ],
            vec![
                "Comparisons".into(),
                experiment.comparisons.len().to_string(),
            ],
            vec![
                "Analysis method".into(),
                experiment.analysis_plan.method.clone(),
            ],
            vec![
                "Configured confidence level".into(),
                format!(
                    "{:.2}%",
                    experiment.analysis_plan.confidence_level_basis_points as f64 / 100.0
                ),
            ],
        ],
    )));
    report.sections.push(overview);

    let mut arms = Section::new("Experimental arms");
    arms.blocks.push(Block::Table(Table::new(
        vec![
            "ID".into(),
            "Name".into(),
            "Role".into(),
            "Configuration".into(),
        ],
        experiment
            .arms
            .iter()
            .map(|arm| {
                vec![
                    arm.id.clone(),
                    arm.name.clone(),
                    format!("{:?}", arm.role),
                    arm.configuration.clone(),
                ]
            })
            .collect(),
    )));
    report.sections.push(arms);

    let mut workload_section = Section::new("Workloads");
    workload_section.blocks.push(Block::Table(Table::new(
        vec![
            "ID".into(),
            "Fingerprint".into(),
            "Generator".into(),
            "Parameters".into(),
        ],
        experiment
            .workloads
            .iter()
            .map(|workload| {
                vec![
                    workload.id.clone(),
                    workload.fingerprint.clone(),
                    workload
                        .generator
                        .clone()
                        .unwrap_or_else(|| "Not recorded".into()),
                    format_map(&workload.parameters),
                ]
            })
            .collect(),
    )));
    report.sections.push(workload_section);

    let mut environment_section = Section::new("Environments");
    environment_section.blocks.push(Block::Table(Table::new(
        vec![
            "ID".into(),
            "Host".into(),
            "OS".into(),
            "Runtime".into(),
            "Compiler".into(),
            "Device".into(),
        ],
        experiment
            .environments
            .iter()
            .map(|env| {
                vec![
                    env.id.clone(),
                    optional(&env.host),
                    optional(&env.operating_system),
                    optional(&env.runtime),
                    optional(&env.compiler),
                    optional(&env.device),
                ]
            })
            .collect(),
    )));
    report.sections.push(environment_section);

    let mut trial_section = Section::new("Trial and correctness status");
    let observations: BTreeMap<&str, _> = experiment
        .observations
        .iter()
        .map(|observation| (observation.trial_id.as_str(), observation))
        .collect();
    trial_section.blocks.push(Block::Table(Table::new(
        vec![
            "Trial".into(),
            "Arm".into(),
            "Workload".into(),
            "Replicate".into(),
            "Kind".into(),
            "Correctness".into(),
            "Execution".into(),
        ],
        experiment
            .trials
            .iter()
            .map(|trial| {
                let observation = observations.get(trial.id.as_str());
                vec![
                    trial.id.clone(),
                    trial.arm_id.clone(),
                    trial.workload_id.clone(),
                    trial.replicate.to_string(),
                    format!("{:?}", trial.kind),
                    observation
                        .map(|o| format!("{:?}", o.correctness))
                        .unwrap_or_else(|| "No observation".into()),
                    observation
                        .map(|o| o.execution_status.clone())
                        .unwrap_or_else(|| "Not recorded".into()),
                ]
            })
            .collect(),
    )));
    report.sections.push(trial_section);

    for comparison in &experiment.comparisons {
        let mut section = Section::new(format!("Comparison: {}", comparison.id));
        section.blocks.push(Block::Paragraph(format!(
            "Comparison kind: {:?}. Declared metrics: {}.",
            comparison.kind,
            comparison.metric_names.join(", ")
        )));
        if comparison.kind == ComparisonKind::Paired {
            let control_id = comparison.arm_ids.iter().find(|id| {
                experiment
                    .arms
                    .iter()
                    .any(|arm| &arm.id == *id && arm.role == ArmRole::Control)
            });
            let treatment_ids: Vec<&String> = comparison
                .arm_ids
                .iter()
                .filter(|id| Some(*id) != control_id)
                .collect();
            for treatment_id in treatment_ids {
                let treatment_name = experiment
                    .arms
                    .iter()
                    .find(|arm| &arm.id == treatment_id)
                    .map(|arm| arm.name.as_str())
                    .unwrap_or(treatment_id);
                for metric_name in &comparison.metric_names {
                    match experiment.paired_summary(&comparison.id, treatment_id, metric_name) {
                        Ok(summary) => {
                            let mut rows = vec![
                                vec!["Matched pairs".into(), summary.matched_pairs.to_string()],
                                vec!["Mean control − treatment".into(), format!("{:.6} {}", summary.control_minus_treatment.mean, summary.unit)],
                                vec!["Median difference".into(), format!("{:.6} {}", summary.control_minus_treatment.median, summary.unit)],
                                vec!["Sample standard deviation".into(), summary.control_minus_treatment.sample_standard_deviation.map(|v| format!("{v:.6} {}", summary.unit)).unwrap_or_else(|| "Not estimable".into())],
                                vec!["Minimum difference".into(), format!("{:.6} {}", summary.control_minus_treatment.min, summary.unit)],
                                vec!["Maximum difference".into(), format!("{:.6} {}", summary.control_minus_treatment.max, summary.unit)],
                            ];
                            if let Some(ci) = summary.mean_difference_ci_95 {
                                rows.push(vec!["Approximate 95% CI".into(), format!("[{:.6}, {:.6}] {}", ci.lower, ci.upper, summary.unit)]);
                            } else {
                                rows.push(vec!["Approximate 95% CI".into(), "Not estimable".into()]);
                            }
                            rows.push(vec!["Paired Cohen's dz".into(), summary.cohens_dz.map(|v| format!("{v:.6}")).unwrap_or_else(|| "Not estimable".into())]);
                            if let Some(percent) = summary.percent_change {
                                rows.push(vec!["Mean reduction vs control".into(), format!("{:.4}%", percent.mean)]);
                            } else {
                                rows.push(vec!["Mean reduction vs control".into(), "Not defined".into()]);
                            }
                            section.blocks.push(Block::Paragraph(format!(
                                "Treatment arm: {treatment_name} ({treatment_id}); metric: {metric_name}. Positive control-minus-treatment differences indicate lower treatment values."
                            )));
                            section.blocks.push(Block::Table(Table::new(vec!["Statistic".into(), "Value".into()], rows)));
                        }
                        Err(error) => section.blocks.push(Block::Paragraph(format!(
                            "No paired summary for treatment {treatment_name} ({treatment_id}), metric {metric_name}: {error}. No result is inferred."
                        ))),
                    }
                }
            }
        } else {
            section.blocks.push(Block::Paragraph(
                "This comparison is recorded, but this adapter currently renders statistical summaries only for paired comparisons.".into(),
            ));
        }
        report.sections.push(section);
    }

    let correctness_counts =
        experiment
            .observations
            .iter()
            .fold(BTreeMap::new(), |mut counts, observation| {
                *counts
                    .entry(format!("{:?}", observation.correctness))
                    .or_insert(0usize) += 1;
                counts
            });
    let mut limitations = Section::new("Interpretation and limitations");
    limitations.blocks.push(Block::Paragraph(
        "This report summarizes recorded observations only. It does not execute workloads, establish causality, independently verify correctness evidence, or infer unrecorded environment details.".into(),
    ));
    limitations.blocks.push(Block::Paragraph(
        "QExperiment currently reports an approximate fixed 95% paired confidence interval. The configured confidence level is displayed as protocol metadata but does not change that interval yet.".into(),
    ));
    limitations.blocks.push(Block::Table(Table::new(
        vec!["Correctness status".into(), "Observation count".into()],
        correctness_counts
            .into_iter()
            .map(|(status, count)| vec![status, count.to_string()])
            .collect(),
    )));
    limitations.blocks.push(Block::Paragraph(format!(
        "Warm-up trials are {} by the analysis plan. Explicitly excluded trial IDs: {}.",
        if experiment.analysis_plan.include_warmups {
            "included"
        } else {
            "excluded"
        },
        experiment
            .analysis_plan
            .excluded_trial_ids
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    )));
    report.sections.push(limitations);
    Ok(report)
}

fn experiment_provenance(experiment: &Experiment) -> ReportProvenance {
    let mut versions = vec![
        ("QExperiment".into(), QEXPERIMENT_VERSION.into()),
        ("QReport".into(), QREPORT_VERSION.into()),
    ];
    let mut revisions = Vec::new();
    let mut configuration = Vec::new();
    for (key, value) in &experiment.provenance {
        if key.ends_with("_version") || key.ends_with(".version") {
            versions.push((key.clone(), value.clone()));
        } else if key.ends_with("_revision") || key.ends_with(".revision") {
            revisions.push((key.clone(), value.clone()));
        } else {
            configuration.push((key.clone(), value.clone()));
        }
    }
    ReportProvenance {
        component_versions: versions,
        component_revisions: revisions,
        execution_configuration: configuration,
        ..ReportProvenance::default()
    }
}

fn optional(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "Not recorded".into())
}

fn format_map(values: &BTreeMap<String, String>) -> String {
    if values.is_empty() {
        "None".into()
    } else {
        values
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quosep_qexperiment::{
        AnalysisPlan, Arm, Comparison, ComparisonKind, CorrectnessStatus, Environment, MetricValue,
        Observation, Trial, TrialKind, Workload,
    };

    fn sample_experiment() -> Experiment {
        let mut provenance = BTreeMap::new();
        provenance.insert("qsim_revision".into(), "abc123".into());
        provenance.insert("seed_policy".into(), "fixed".into());
        Experiment {
            id: "exp-1".into(),
            question: "Does the candidate reduce runtime?".into(),
            hypothesis: Some("The candidate reduces runtime.".into()),
            arms: vec![
                Arm {
                    id: "control".into(),
                    name: "Baseline".into(),
                    role: ArmRole::Control,
                    configuration: "original".into(),
                },
                Arm {
                    id: "candidate".into(),
                    name: "Optimized".into(),
                    role: ArmRole::Treatment,
                    configuration: "optimized".into(),
                },
            ],
            workloads: vec![Workload {
                id: "w1".into(),
                fingerprint: "sha256:workload".into(),
                generator: None,
                parameters: BTreeMap::new(),
            }],
            environments: vec![Environment {
                id: "env1".into(),
                host: Some("test-host".into()),
                operating_system: Some("Linux".into()),
                runtime: Some("Rust".into()),
                compiler: None,
                device: None,
                dependency_revisions: BTreeMap::new(),
                resource_limits: BTreeMap::new(),
            }],
            trials: vec![
                Trial {
                    id: "c1".into(),
                    arm_id: "control".into(),
                    workload_id: "w1".into(),
                    environment_id: "env1".into(),
                    seed: Some(7),
                    run_order: 1,
                    replicate: 1,
                    kind: TrialKind::Measurement,
                },
                Trial {
                    id: "t1".into(),
                    arm_id: "candidate".into(),
                    workload_id: "w1".into(),
                    environment_id: "env1".into(),
                    seed: Some(7),
                    run_order: 2,
                    replicate: 1,
                    kind: TrialKind::Measurement,
                },
            ],
            observations: vec![
                Observation {
                    id: "oc1".into(),
                    trial_id: "c1".into(),
                    metrics: vec![MetricValue {
                        name: "wall_time".into(),
                        value: 10.0,
                        unit: "ms".into(),
                    }],
                    correctness: CorrectnessStatus::Passed,
                    execution_status: "completed".into(),
                    artifact_refs: Vec::new(),
                },
                Observation {
                    id: "ot1".into(),
                    trial_id: "t1".into(),
                    metrics: vec![MetricValue {
                        name: "wall_time".into(),
                        value: 8.0,
                        unit: "ms".into(),
                    }],
                    correctness: CorrectnessStatus::Passed,
                    execution_status: "completed".into(),
                    artifact_refs: Vec::new(),
                },
            ],
            comparisons: vec![Comparison {
                id: "paired".into(),
                kind: ComparisonKind::Paired,
                arm_ids: vec!["control".into(), "candidate".into()],
                metric_names: vec!["wall_time".into()],
            }],
            analysis_plan: AnalysisPlan::default(),
            provenance,
        }
    }

    #[test]
    fn renders_experiment_metadata_and_paired_summary() {
        let report = experiment_report(&sample_experiment()).unwrap();
        let json = crate::render_json(&report).unwrap();
        assert!(json.contains("Experiment overview"));
        assert!(json.contains("Trial and correctness status"));
        assert!(json.contains("Mean control"));
        assert!(json.contains("2.000000 ms"));
        assert!(json.contains("qsim_revision"));
        assert!(json.contains("seed_policy"));
    }

    #[test]
    fn rejects_invalid_experiment_before_rendering() {
        let mut experiment = sample_experiment();
        experiment.id.clear();
        assert!(experiment_report(&experiment).is_err());
    }
}
