//! Configuration types for the CLI benchmark runner.

use crate::{
    algorithms::{MatchingError, MatchingResult, ValidationError},
    graph::Graph,
};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;

pub const DEFAULT_BENCHMARK_SEED: u64 = 0x05ee_dcaf_ed15_ca11_u64;

/// Version of the CLI benchmark result record schema.
pub const BENCHMARK_RESULT_SCHEMA_VERSION: u32 = 1;

pub use crate::algorithms::general_cardinality::GENERAL_CARDINALITY_SOLVERS;
pub use crate::algorithms::general_cardinality::GeneralCardinalitySolver;

/// Error returned when a general-cardinality comparison cannot certify agreement.
#[derive(Clone, Debug, PartialEq)]
pub enum BenchmarkError {
    /// A registered solver failed on the comparison graph.
    SolverFailed {
        solver: String,
        source: MatchingError,
    },
    /// A registered solver returned a matching that failed validation.
    InvalidMatching {
        solver: String,
        source: ValidationError,
    },
    /// Two registered solvers disagreed on the matching cardinality.
    CardinalityMismatch {
        solver: String,
        actual: usize,
        expected: usize,
    },
}

impl fmt::Display for BenchmarkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SolverFailed { solver, source } => {
                write!(formatter, "{solver} failed: {source}")
            }
            Self::InvalidMatching { solver, source } => {
                write!(formatter, "{solver} returned an invalid matching: {source}")
            }
            Self::CardinalityMismatch {
                solver,
                actual,
                expected,
            } => write!(
                formatter,
                "{solver} returned cardinality {actual}, but the comparison baseline returned {expected}"
            ),
        }
    }
}

impl Error for BenchmarkError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SolverFailed { source, .. } => Some(source),
            Self::InvalidMatching { source, .. } => Some(source),
            Self::CardinalityMismatch { .. } => None,
        }
    }
}

/// A checked result from one solver in the general-cardinality comparison.
#[derive(Clone, Debug)]
pub struct GeneralCardinalityResult {
    pub solver: GeneralCardinalitySolver,
    pub result: MatchingResult,
}

/// Run every registered solver on the same input and reject invalid or
/// disagreeing cardinalities before results are presented as a comparison.
pub fn compare_general_cardinality(
    graph: &Graph,
) -> Result<Vec<GeneralCardinalityResult>, BenchmarkError> {
    let mut results = Vec::with_capacity(GENERAL_CARDINALITY_SOLVERS.len());
    let mut expected_cardinality = None;

    for &solver in GENERAL_CARDINALITY_SOLVERS {
        let result = (solver.solve)(graph).map_err(|error| BenchmarkError::SolverFailed {
            solver: solver.name.to_string(),
            source: error,
        })?;
        result
            .validate(graph)
            .map_err(|error| BenchmarkError::InvalidMatching {
                solver: solver.name.to_string(),
                source: error,
            })?;

        match expected_cardinality {
            Some(expected) if result.edges.len() != expected => {
                return Err(BenchmarkError::CardinalityMismatch {
                    solver: solver.name.to_string(),
                    actual: result.edges.len(),
                    expected,
                });
            }
            None => expected_cardinality = Some(result.edges.len()),
            _ => {}
        }

        results.push(GeneralCardinalityResult { solver, result });
    }

    Ok(results)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BenchConfig {
    /// Seed for reproducible graph generation.
    #[serde(default = "default_benchmark_seed")]
    pub seed: u64,
    pub graph_sizes: Vec<usize>,
    pub densities: Vec<f64>,
    pub weight_ranges: Vec<(f64, f64)>,
    pub runs_per_config: usize,
    pub algorithms: Vec<String>,
}

fn default_benchmark_seed() -> u64 {
    DEFAULT_BENCHMARK_SEED
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            seed: DEFAULT_BENCHMARK_SEED,
            graph_sizes: vec![10, 20, 30, 40, 50, 60, 80, 100],
            densities: vec![0.1, 0.3, 0.5, 0.8, 1.0],
            weight_ranges: vec![(1.0, 100.0)],
            runs_per_config: 5,
            algorithms: vec!["fast_blossom".to_string()],
        }
    }
}
