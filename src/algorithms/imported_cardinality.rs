//! Adapters for the two phased Gabow-family cardinality implementations.
//!
//! The implementations keep their own graph and matching types in
//! `implementations/`. This boundary maps their vertex mates back to edge IDs
//! in the study graph, including graphs with parallel edges.

use super::{MatchingMetadata, MatchingResult};
use crate::graph::Graph;
use std::{collections::BTreeMap, time::Instant};

fn adapt(
    graph: &Graph,
    mate: &[usize],
    elapsed_ms: f64,
    phases: usize,
) -> Result<MatchingResult, String> {
    if mate.len() != graph.n {
        return Err(format!(
            "imported solver returned {} mate entries for {} vertices",
            mate.len(),
            graph.n
        ));
    }

    for (u, &partner) in mate.iter().enumerate() {
        if partner == usize::MAX {
            continue;
        }
        if partner >= graph.n {
            return Err(format!(
                "imported solver returned out-of-range mate {partner} for vertex {u} (n = {})",
                graph.n
            ));
        }
        if partner == u {
            return Err(format!(
                "imported solver returned a self-mate at vertex {u}"
            ));
        }
        if mate[partner] != u {
            return Err(format!(
                "imported solver returned non-reciprocal mates: vertex {u} has mate {partner}, but vertex {partner} has mate {}",
                if mate[partner] == usize::MAX {
                    "none".to_string()
                } else {
                    mate[partner].to_string()
                }
            ));
        }
    }

    let mut original = BTreeMap::new();
    for (index, edge) in graph.edges.iter().enumerate() {
        if edge.u != edge.v {
            let pair = (edge.u.min(edge.v), edge.u.max(edge.v));
            original.entry(pair).or_insert(index);
        }
    }

    let mut edges = Vec::with_capacity(graph.n / 2);
    for (u, &partner) in mate.iter().enumerate() {
        if partner == usize::MAX || u >= partner {
            continue;
        }
        let index = *original
            .get(&(u, partner))
            .ok_or_else(|| format!("imported solver returned absent edge ({u}, {partner})"))?;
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

fn edge_pairs(graph: &Graph) -> Vec<(usize, usize)> {
    graph.edges.iter().map(|e| (e.u, e.v)).collect()
}

/// Gabow's weighted-matching approach to maximum cardinality matching.
pub fn gabow_maximum_cardinality_matching(graph: &Graph) -> Result<MatchingResult, String> {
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
pub fn mn_maximum_cardinality_matching(graph: &Graph) -> Result<MatchingResult, String> {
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
