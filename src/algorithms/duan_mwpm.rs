//! Adapter for the Duan–Pettie–Su scaling implementation in `implementations/`.
//!
//! The implementation accepts signed `i64` costs. We preserve exact ordering
//! only when every input `f64` can be represented as an integer multiple of a
//! common binary unit within that range. Inputs outside it return an error.

use super::{
    ArithmeticError, MatchingError, MatchingMetadata, MatchingResult,
    mwpm::{
        empty_matching_result, ensure_even_vertex_count, matching_total_weight,
        reconstruct_matched_edges, scale_edge_weights, validated_mwpm_edges,
    },
};
use crate::graph::Graph;
use std::time::Instant;

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Minimum-weight perfect matching via integer scaling and the DPS solver.
pub fn duan_minimum_weight_perfect_matching(
    graph: &Graph,
) -> Result<MatchingResult, MatchingError> {
    ensure_even_vertex_count(graph.n)?;
    if graph.n == 0 {
        return Ok(empty_matching_result());
    }
    let start = Instant::now();
    let filtered = validated_mwpm_edges(graph)?;
    let scaled = scale_edge_weights(&filtered)?;
    let unit = scaled
        .iter()
        .try_fold(0_i128, |unit, &cost| {
            cost.checked_abs()
                .map(|cost| gcd(unit, cost))
                .ok_or(ArithmeticError::WeightMagnitudeExceedsI128)
        })?
        .max(1);
    let edges = filtered
        .iter()
        .zip(&scaled)
        .map(|(edge, &cost)| {
            let max_weight = (cost / unit)
                .checked_neg()
                .and_then(|value| i64::try_from(value).ok())
                .ok_or(ArithmeticError::CostExceedsDuanI64Range)?;
            Ok(duan_mwpm::Edge::new(edge.u, edge.v, max_weight))
        })
        .collect::<Result<Vec<_>, MatchingError>>()?;
    let solved = duan_mwpm::maximum_weight_perfect_matching_with_options(
        graph.n,
        &edges,
        &duan_mwpm::Options {
            tau: None,
            check_invariants: false,
        },
    )?;
    let selected = reconstruct_matched_edges(&filtered, solved.pairs(), |u, v| {
        MatchingError::SolverReturnedAbsentEdge {
            solver: "Duan",
            u,
            v,
        }
    })?;
    let total_weight = matching_total_weight(graph, &selected);
    let result = MatchingResult {
        is_perfect: selected.len() * 2 == graph.n,
        edges: selected,
        total_weight,
        metadata: MatchingMetadata {
            iterations: solved.stats.scales,
            augmentations: solved.stats.augmentations,
            blossoms_created: solved.stats.contractions,
            blossoms_expanded: solved.stats.dissolutions,
            dual_updates: solved.stats.dual_events,
            runtime_ms: start.elapsed().as_secs_f64() * 1000.0,
        },
    };
    result.validate(graph)?;
    if !result.is_perfect {
        return Err(MatchingError::SolverDidNotReturnPerfect { solver: "Duan" });
    }
    Ok(result)
}
