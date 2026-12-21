//! Adapters for the two phased Gabow-family cardinality implementations.
//!
//! The implementations keep their own graph and matching types in
//! `implementations/`. This boundary maps their vertex mates back to edge IDs
//! in the study graph, including graphs with parallel edges.

use super::{MatchingError, MatchingMetadata, MatchingResult};
use crate::graph::Graph;
use std::time::Instant;

fn adapt(
    graph: &Graph,
    mate: &[usize],
    elapsed_ms: f64,
    phases: usize,
) -> Result<MatchingResult, MatchingError> {
    if mate.len() != graph.n {
        return Err(MatchingError::ImportedMateLengthMismatch {
            entries: mate.len(),
            vertex_count: graph.n,
        });
    }

    for (u, &partner) in mate.iter().enumerate() {
        if partner == usize::MAX {
            continue;
        }
        if partner >= graph.n {
            return Err(MatchingError::ImportedMateOutOfRange {
                vertex: u,
                mate: partner,
                vertex_count: graph.n,
            });
        }
        if partner == u {
            return Err(MatchingError::ImportedSelfMate { vertex: u });
        }
        if mate[partner] != u {
            return Err(MatchingError::ImportedNonReciprocalMates {
                vertex: u,
                mate: partner,
                mate_partner: (mate[partner] != usize::MAX).then_some(mate[partner]),
            });
        }
    }

    let mut edges = Vec::with_capacity(graph.n / 2);
    for (u, &partner) in mate.iter().enumerate() {
        if partner == usize::MAX || u >= partner {
            continue;
        }
        let index = find_edge_index(graph, u, partner)
            .ok_or(MatchingError::ImportedAbsentEdge { u, v: partner })?;
        edges.push(index);
    }
    let cardinality = edges.len();
    let total_weight = edges.iter().map(|&i| graph.edges[i].weight_or_one()).sum();
    let result = MatchingResult {
        is_perfect: 2 * cardinality == graph.n,
        edges,
        total_weight,
        metadata: MatchingMetadata {
            iterations: phases,
            augmentations: cardinality,
            runtime_ms: elapsed_ms,
            ..Default::default()
        },
    };
    result.validate(graph)?;
    Ok(result)
}

fn find_edge_index(graph: &Graph, u: usize, v: usize) -> Option<usize> {
    graph.adj_edges(u).iter().copied().find(|&edge_index| {
        let edge = &graph.edges[edge_index];
        (edge.u == u && edge.v == v) || (edge.u == v && edge.v == u)
    })
}

fn edge_pairs(graph: &Graph) -> Vec<(usize, usize)> {
    graph.edges.iter().map(|e| (e.u, e.v)).collect()
}

/// Gabow's weighted-matching approach to maximum cardinality matching.
pub fn gabow_maximum_cardinality_matching(graph: &Graph) -> Result<MatchingResult, MatchingError> {
    graph.validate()?;
    let start = Instant::now();
    let g = gabow_matching::Graph::new(graph.n, &edge_pairs(graph));
    let (m, phases) = gabow_matching::maximum_matching(&g);
    adapt(
        graph,
        &m.mate,
        start.elapsed().as_secs_f64() * 1000.0,
        phases.len(),
    )
}

/// Mehlhorn–Nobahari's revised shortest-path phase for Gabow matching.
pub fn mn_maximum_cardinality_matching(graph: &Graph) -> Result<MatchingResult, MatchingError> {
    graph.validate()?;
    let start = Instant::now();
    let g = mn_matching::Graph::new(graph.n, &edge_pairs(graph));
    let (m, phases) = mn_matching::maximum_matching(&g);
    adapt(
        graph,
        &m.mate,
        start.elapsed().as_secs_f64() * 1000.0,
        phases.len(),
    )
}
