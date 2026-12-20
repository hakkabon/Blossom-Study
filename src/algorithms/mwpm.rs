//! Minimum-Weight Perfect Matching (MWPM) via Primal-Dual Blossom
//!
//! This module solves minimum-weight perfect matching on general undirected graphs
//! in polynomial time using a reduction to maximum-weight matching via a
//! cardinality-dominating transformation.
//!
//! # Mathematical Background
//!
//! Given an undirected graph $G = (V, E)$ with $|V| = 2k$ and edge weights $c_e$,
//! we wish to find a perfect matching $M$ minimizing:
//!
//! $$\sum_{e \in M} c_e$$
//!
//! The underlying solver (`integer-blossom`) computes a **maximum-weight matching**
//! with non-negative edge weights. To adapt it to minimum-weight perfect matching:
//!
//! 1. **Exact Scaling**: Floating-point weights are converted into exact integers
//!    by determining the common binary exponent and shifting mantissas without precision loss.
//! 2. **Cardinality Dominance**:
//!    Let $[c_{\min}, c_{\max}]$ be the range of edge costs. Any perfect matching has
//!    exactly $k = |V| / 2$ edges. We define transformed weights:
//!
//!    $$w_e = C_{\text{bonus}} - (c_e - c_{\min})$$
//!
//!    where $C_{\text{bonus}} > k \cdot (c_{\max} - c_{\min})$.
//!    Under this transformation:
//!    - Any matching with $k$ edges has total weight at least
//!      $k \cdot C_{\text{bonus}} - k \cdot (c_{\max} - c_{\min}) > (k - 1) \cdot C_{\text{bonus}}$.
//!    - Thus, any perfect matching strictly outweighs any non-perfect matching.
//!    - Among all perfect matchings (each having exactly $k$ edges), maximizing
//!      $\sum_{e \in M} w_e = k \cdot C_{\text{bonus}} + k \cdot c_{\min} - \sum_{e \in M} c_e$
//!      is strictly equivalent to minimizing $\sum_{e \in M} c_e$.

use crate::algorithms::{MatchingMetadata, MatchingResult};
use crate::graph::Graph;
use std::time::Instant;

/// Scales floating-point weights into exact 128-bit integers without precision loss.
#[derive(Debug, Clone)]
pub struct WeightScaler {
    common_exponent: i32,
}

impl WeightScaler {
    /// Extracts exact IEEE-754 binary floating point representation: `value = mantissa * 2^exponent`.
    #[inline]
    pub fn exact_parts(value: f64) -> (i128, i32) {
        if value == 0.0 {
            return (0, 0);
        }
        let bits = value.to_bits();
        let sign = if bits >> 63 == 0 { 1_i128 } else { -1_i128 };
        let biased_exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1_u64 << 52) - 1);
        if biased_exponent == 0 {
            // Subnormal number
            (sign * i128::from(fraction), -1074)
        } else {
            // Normal number
            (
                sign * i128::from(fraction | (1_u64 << 52)),
                biased_exponent - 1023 - 52,
            )
        }
    }

    /// Creates a new `WeightScaler` from a slice of candidate edge weights.
    pub fn new(weights: &[f64]) -> Self {
        let common_exponent = weights
            .iter()
            .map(|&w| Self::exact_parts(w))
            .filter(|&(mantissa, _)| mantissa != 0)
            .map(|(_, exponent)| exponent)
            .min()
            .unwrap_or(0);

        Self { common_exponent }
    }

    /// Converts a floating point weight to scaled `i128`.
    pub fn to_integer(&self, value: f64) -> Result<i128, String> {
        let (mantissa, exponent) = Self::exact_parts(value);
        if mantissa == 0 {
            return Ok(0);
        }

        let shift = u32::try_from(exponent - self.common_exponent)
            .map_err(|_| "invalid exponent shift during weight scaling".to_string())?;

        1_i128
            .checked_shl(shift)
            .and_then(|factor| mantissa.checked_mul(factor))
            .ok_or_else(|| "edge-weight precision range exceeds i128 capacity".to_string())
    }
}

/// A validated candidate edge for MWPM.
#[derive(Debug, Clone, Copy)]
pub struct FilteredEdge {
    pub u: usize,
    pub v: usize,
    pub original_index: usize,
    pub weight: f64,
}

/// Pre-filters edges: verifies finiteness, eliminates self-loops, and keeps minimum-weight parallel edges.
pub fn filter_edges(graph: &Graph) -> Result<Vec<FilteredEdge>, String> {
    let mut candidates = Vec::with_capacity(graph.edges.len());

    for (index, edge) in graph.edges.iter().enumerate() {
        if edge.u >= graph.n || edge.v >= graph.n {
            return Err(format!(
                "edge {index} references out-of-bounds vertex (u={}, v={}, n={})",
                edge.u, edge.v, graph.n
            ));
        }

        let cost = edge.weight_or_one();
        if !cost.is_finite() {
            return Err(format!("edge {index} has a non-finite weight ({cost})"));
        }

        // Self-loops cannot participate in any simple matching
        if edge.u == edge.v {
            continue;
        }

        let (u, v) = (edge.u.min(edge.v), edge.u.max(edge.v));
        candidates.push(FilteredEdge {
            u,
            v,
            original_index: index,
            weight: cost,
        });
    }

    candidates.sort_by(|a, b| {
        (a.u, a.v)
            .cmp(&(b.u, b.v))
            .then_with(|| a.weight.total_cmp(&b.weight))
            .then_with(|| a.original_index.cmp(&b.original_index))
    });
    candidates.dedup_by(|next, current| (next.u, next.v) == (current.u, current.v));
    Ok(candidates)
}

/// Rejects graphs with an odd number of vertices.
pub fn ensure_even_vertex_count(n: usize) -> Result<(), String> {
    if n.is_multiple_of(2) {
        Ok(())
    } else {
        Err(format!(
            "a perfect matching requires an even number of vertices (graph has n = {n})"
        ))
    }
}

/// Rejects a filtered edge list that has no usable non-loop edges.
pub fn ensure_nonempty_filtered_edges(
    graph: &Graph,
    filtered_edges: &[FilteredEdge],
) -> Result<(), String> {
    if filtered_edges.is_empty() {
        return Err(format!(
            "graph (n = {}, m = {}) has no edges available for matching",
            graph.n,
            graph.edges.len()
        ));
    }
    Ok(())
}

/// Rejects graphs where some vertex has no incident usable edge.
pub fn ensure_no_isolated_vertices(
    graph: &Graph,
    filtered_edges: &[FilteredEdge],
) -> Result<(), String> {
    let mut degree = vec![0usize; graph.n];
    for edge in filtered_edges {
        degree[edge.u] += 1;
        degree[edge.v] += 1;
    }
    if let Some((vertex, _)) = degree.iter().enumerate().find(|&(_, &d)| d == 0) {
        return Err(format!(
            "graph has no perfect matching: vertex {vertex} has degree 0 (isolated)"
        ));
    }
    Ok(())
}

/// Filters a graph's edges and checks that a perfect matching is not already
/// ruled out by missing or isolated edges.
pub fn validated_mwpm_edges(graph: &Graph) -> Result<Vec<FilteredEdge>, String> {
    let filtered_edges = filter_edges(graph)?;
    ensure_nonempty_filtered_edges(graph, &filtered_edges)?;
    ensure_no_isolated_vertices(graph, &filtered_edges)?;
    Ok(filtered_edges)
}

/// Scales all filtered edge weights to exact common-unit `i128` integers.
pub fn scale_edge_weights(filtered_edges: &[FilteredEdge]) -> Result<Vec<i128>, String> {
    let weights: Vec<f64> = filtered_edges.iter().map(|edge| edge.weight).collect();
    let scaler = WeightScaler::new(&weights);
    weights
        .into_iter()
        .map(|weight| scaler.to_integer(weight))
        .collect()
}

/// Returns the minimum and maximum scaled edge cost.
pub fn scaled_cost_bounds(scaled_costs: &[i128]) -> (i128, i128) {
    scaled_costs
        .iter()
        .copied()
        .fold((i128::MAX, i128::MIN), |(minimum, maximum), cost| {
            (minimum.min(cost), maximum.max(cost))
        })
}

/// Computes the cardinality-dominating bonus for transformed edge weights.
pub fn cardinality_bonus(
    vertex_count: usize,
    minimum_cost: i128,
    maximum_cost: i128,
) -> Result<i128, String> {
    let pairs = i128::try_from(vertex_count / 2)
        .map_err(|_| "vertex count exceeds i128 limit".to_string())?;
    maximum_cost
        .checked_sub(minimum_cost)
        .and_then(|range| range.checked_mul(pairs))
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| "edge-weight range is too large to represent in i128".to_string())
}

/// Converts a scaled edge cost into a cardinality-dominating maximization weight.
pub fn transformed_edge_weight(
    bonus: i128,
    minimum_cost: i128,
    cost: i128,
) -> Result<i128, String> {
    cost.checked_sub(minimum_cost)
        .and_then(|shifted| bonus.checked_sub(shifted))
        .ok_or_else(|| "edge-weight transformation underflowed".to_string())
}

/// Rejects mate arrays that leave at least one vertex unmatched.
pub fn ensure_perfect_mates(n: usize, mates: &[Option<usize>]) -> Result<(), String> {
    let unmatched_count = mates.iter().filter(|mate| mate.is_none()).count();
    if unmatched_count != 0 {
        return Err(format!(
            "graph does not have a perfect matching: {unmatched_count} of {n} vertices could not be matched"
        ));
    }
    Ok(())
}

/// Maps matched vertex pairs back to sorted original edge indices.
pub fn reconstruct_matched_edges(
    filtered_edges: &[FilteredEdge],
    pairs: impl IntoIterator<Item = (usize, usize)>,
    absent_edge_error: impl Fn(usize, usize) -> String,
) -> Result<Vec<usize>, String> {
    let mut matched_edges = Vec::new();
    for (u, v) in pairs {
        if u >= v {
            continue;
        }
        let position = filtered_edges
            .binary_search_by_key(&(u, v), |edge| (edge.u, edge.v))
            .map_err(|_| absent_edge_error(u, v))?;
        matched_edges.push(filtered_edges[position].original_index);
    }
    matched_edges.sort_unstable();
    Ok(matched_edges)
}

/// Sums the original floating-point weights of selected edges.
pub fn matching_total_weight(graph: &Graph, matched_edges: &[usize]) -> f64 {
    matched_edges
        .iter()
        .map(|&index| graph.edges[index].weight_or_one())
        .sum()
}

/// Result for the empty graph, whose perfect matching is trivially empty.
pub fn empty_matching_result() -> MatchingResult {
    MatchingResult {
        edges: Vec::new(),
        total_weight: 0.0,
        is_perfect: true,
        metadata: MatchingMetadata::default(),
    }
}

/// Solves Minimum-Weight Perfect Matching on `graph`.
pub fn minimum_weight_perfect_matching(graph: &Graph) -> Result<MatchingResult, String> {
    ensure_even_vertex_count(graph.n)?;

    if graph.n == 0 {
        return Ok(empty_matching_result());
    }

    let start = Instant::now();

    // 1. Validate, filter, and structurally screen edges
    let filtered_edges = validated_mwpm_edges(graph)?;

    // 2. Exact scaling to integers
    let scaled_costs = scale_edge_weights(&filtered_edges)?;
    let (min_cost, max_cost) = scaled_cost_bounds(&scaled_costs);

    // Cardinality bonus ensures any perfect matching strictly dominates any non-perfect matching
    let cardinality_bonus = cardinality_bonus(graph.n, min_cost, max_cost)?;

    // 3. Build transformed weight matrix for integer blossom solver
    let mut transformed = vec![0_i128; graph.n * graph.n];

    for (edge, &cost) in filtered_edges.iter().zip(&scaled_costs) {
        let weight = transformed_edge_weight(cardinality_bonus, min_cost, cost)?;
        transformed[edge.u * graph.n + edge.v] = weight;
        transformed[edge.v * graph.n + edge.u] = weight;
    }

    // 4. Solve maximum weight matching via integer_blossom
    let mate = integer_blossom::max_weight_matching(&transformed, graph.n);

    // Verify perfect matching
    ensure_perfect_mates(graph.n, &mate)?;

    // 5. Reconstruct matched edges
    let matched_edges = reconstruct_matched_edges(
        &filtered_edges,
        mate.iter()
            .enumerate()
            .filter_map(|(u, &partner)| partner.map(|v| (u, v))),
        |u, v| format!("internal error: matched edge ({u}, {v}) not found"),
    )?;

    let total_weight = matching_total_weight(graph, &matched_edges);

    Ok(MatchingResult {
        edges: matched_edges,
        total_weight,
        is_perfect: true,
        metadata: MatchingMetadata {
            iterations: 0,
            augmentations: graph.n / 2,
            blossoms_created: 0,
            blossoms_expanded: 0,
            dual_updates: 0,
            runtime_ms: start.elapsed().as_secs_f64() * 1000.0,
        },
    })
}
