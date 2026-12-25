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

use super::error::{ArithmeticError, MatchingError};
use crate::algorithms::{MatchingMetadata, MatchingResult};
use crate::graph::{Graph, GraphError};
use std::time::Instant;

/// Scales floating-point weights into exact 128-bit integers without precision loss.
#[derive(Debug, Clone)]
pub struct WeightScaler {
    common_exponent: i32,
}

impl WeightScaler {
    /// Extracts exact IEEE-754 binary floating-point representation with trailing
    /// binary zeros stripped: `value = mantissa * 2^exponent`.
    #[inline]
    pub fn exact_parts(value: f64) -> (i128, i32) {
        if value == 0.0 {
            return (0, 0);
        }
        let bits = value.to_bits();
        let sign = if bits >> 63 == 0 { 1_i128 } else { -1_i128 };
        let biased_exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1_u64 << 52) - 1);
        let (raw_mantissa, raw_exponent) = if biased_exponent == 0 {
            // Subnormal number
            (fraction, -1074)
        } else {
            // Normal number
            (fraction | (1_u64 << 52), biased_exponent - 1023 - 52)
        };
        let trailing_zeros = raw_mantissa.trailing_zeros();
        (
            sign * i128::from(raw_mantissa >> trailing_zeros),
            raw_exponent + trailing_zeros as i32,
        )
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
    pub fn to_integer(&self, value: f64) -> Result<i128, ArithmeticError> {
        let (mantissa, exponent) = Self::exact_parts(value);
        if mantissa == 0 {
            return Ok(0);
        }

        let shift = u32::try_from(exponent - self.common_exponent)
            .map_err(|_| ArithmeticError::ExponentShiftOverflow)?;
        if shift >= 127 {
            return Err(ArithmeticError::WeightPrecisionOverflow);
        }

        1_i128
            .checked_shl(shift)
            .and_then(|factor| mantissa.checked_mul(factor))
            .ok_or(ArithmeticError::WeightPrecisionOverflow)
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
pub fn filter_edges(graph: &Graph) -> Result<Vec<FilteredEdge>, MatchingError> {
    let mut candidates = Vec::with_capacity(graph.edges.len());

    for (index, edge) in graph.edges.iter().enumerate() {
        if edge.u >= graph.n || edge.v >= graph.n {
            return Err(GraphError::EdgeEndpointOutOfRange {
                edge: index,
                u: edge.u,
                v: edge.v,
                vertex_count: graph.n,
            }
            .into());
        }

        let cost = edge.weight_or_one();
        if !cost.is_finite() {
            return Err(GraphError::NonFiniteEdgeWeight {
                edge: index,
                weight: cost,
            }
            .into());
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
pub(crate) fn ensure_even_vertex_count(n: usize) -> Result<(), MatchingError> {
    if n.is_multiple_of(2) {
        Ok(())
    } else {
        Err(MatchingError::OddVertexCount { vertex_count: n })
    }
}

/// Rejects a filtered edge list that has no usable non-loop edges.
pub(crate) fn ensure_nonempty_filtered_edges(
    graph: &Graph,
    filtered_edges: &[FilteredEdge],
) -> Result<(), MatchingError> {
    if filtered_edges.is_empty() {
        return Err(MatchingError::NoUsableEdges {
            vertex_count: graph.n,
            edge_count: graph.edges.len(),
        });
    }
    Ok(())
}

/// Rejects graphs where some vertex has no incident usable edge.
pub(crate) fn ensure_no_isolated_vertices(
    graph: &Graph,
    filtered_edges: &[FilteredEdge],
) -> Result<(), MatchingError> {
    let mut degree = vec![0usize; graph.n];
    for edge in filtered_edges {
        degree[edge.u] += 1;
        degree[edge.v] += 1;
    }
    if let Some((vertex, _)) = degree.iter().enumerate().find(|&(_, &d)| d == 0) {
        return Err(MatchingError::IsolatedVertex { vertex });
    }
    Ok(())
}

/// Practical vertex limit for `primal-dual` (`integer-blossom`) dense matrix
/// allocation (~256 MB for the transformed `i128` matrix at 4,096 vertices).
pub const DENSE_PRIMAL_DUAL_MAX_VERTICES: usize = 4_096;

/// Rejects inputs exceeding a dense-matrix solver's practical vertex limit.
pub(crate) fn ensure_dense_vertex_limit(
    solver: &'static str,
    vertex_count: usize,
    max_vertices: usize,
) -> Result<(), MatchingError> {
    if vertex_count > max_vertices {
        return Err(MatchingError::DenseMatrixTooLarge {
            solver,
            vertex_count,
            max_vertices,
        });
    }
    Ok(())
}

/// Filters a graph's edges and checks that a perfect matching is not already
/// ruled out by missing or isolated edges.
pub(crate) fn validated_mwpm_edges(graph: &Graph) -> Result<Vec<FilteredEdge>, MatchingError> {
    let filtered_edges = filter_edges(graph)?;
    ensure_nonempty_filtered_edges(graph, &filtered_edges)?;
    ensure_no_isolated_vertices(graph, &filtered_edges)?;
    Ok(filtered_edges)
}

/// Scales all filtered edge weights to exact common-unit `i128` integers.
pub(crate) fn scale_edge_weights(
    filtered_edges: &[FilteredEdge],
) -> Result<Vec<i128>, MatchingError> {
    let weights: Vec<f64> = filtered_edges.iter().map(|edge| edge.weight).collect();
    let scaler = WeightScaler::new(&weights);
    weights
        .into_iter()
        .map(|weight| scaler.to_integer(weight).map_err(MatchingError::from))
        .collect()
}

/// Returns the minimum and maximum scaled edge cost.
pub(crate) fn scaled_cost_bounds(scaled_costs: &[i128]) -> (i128, i128) {
    scaled_costs
        .iter()
        .copied()
        .fold((i128::MAX, i128::MIN), |(minimum, maximum), cost| {
            (minimum.min(cost), maximum.max(cost))
        })
}

/// Computes the cardinality-dominating bonus for transformed edge weights.
pub(crate) fn cardinality_bonus(
    vertex_count: usize,
    minimum_cost: i128,
    maximum_cost: i128,
) -> Result<i128, MatchingError> {
    let pairs =
        i128::try_from(vertex_count / 2).map_err(|_| ArithmeticError::VertexCountExceedsI128)?;
    maximum_cost
        .checked_sub(minimum_cost)
        .and_then(|range| range.checked_mul(pairs))
        .and_then(|value| value.checked_add(1))
        .ok_or(ArithmeticError::CardinalityBonusOverflow.into())
}

/// Converts a scaled edge cost into a cardinality-dominating maximization weight.
pub(crate) fn transformed_edge_weight(
    bonus: i128,
    minimum_cost: i128,
    cost: i128,
) -> Result<i128, MatchingError> {
    cost.checked_sub(minimum_cost)
        .and_then(|shifted| bonus.checked_sub(shifted))
        .ok_or(ArithmeticError::WeightTransformUnderflow.into())
}

/// Rejects mate arrays that leave at least one vertex unmatched.
pub(crate) fn ensure_perfect_mates(n: usize, mates: &[Option<usize>]) -> Result<(), MatchingError> {
    let unmatched_count = mates.iter().filter(|mate| mate.is_none()).count();
    if unmatched_count != 0 {
        return Err(MatchingError::NoPerfectMatching {
            unmatched: unmatched_count,
            vertex_count: n,
        });
    }
    Ok(())
}

/// Maps matched vertex pairs back to sorted original edge indices.
pub(crate) fn reconstruct_matched_edges(
    filtered_edges: &[FilteredEdge],
    pairs: impl IntoIterator<Item = (usize, usize)>,
    absent_edge_error: impl Fn(usize, usize) -> MatchingError,
) -> Result<Vec<usize>, MatchingError> {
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
pub(crate) fn matching_total_weight(graph: &Graph, matched_edges: &[usize]) -> f64 {
    matched_edges
        .iter()
        .map(|&index| graph.edges[index].weight_or_one())
        .sum()
}

pub(crate) struct BonusWeightedProblem {
    pub filtered_edges: Vec<FilteredEdge>,
    pub scaled_costs: Vec<i128>,
    pub min_cost: i128,
    pub cardinality_bonus: i128,
}

/// Validates, filters, scales, and computes the cardinality-dominating bonus
/// for general-graph MWPM solvers.
pub(crate) fn prepare_bonus_weighted_problem(
    graph: &Graph,
    headroom_error: ArithmeticError,
) -> Result<BonusWeightedProblem, MatchingError> {
    let filtered_edges = validated_mwpm_edges(graph)?;
    let scaled_costs = scale_edge_weights(&filtered_edges)?;
    let (min_cost, max_cost) = scaled_cost_bounds(&scaled_costs);
    let cardinality_bonus = cardinality_bonus(graph.n, min_cost, max_cost)?;
    if cardinality_bonus > i128::MAX / 4 {
        return Err(headroom_error.into());
    }
    Ok(BonusWeightedProblem {
        filtered_edges,
        scaled_costs,
        min_cost,
        cardinality_bonus,
    })
}

/// Result for the empty graph, whose perfect matching is trivially empty.
pub(crate) fn empty_matching_result() -> MatchingResult {
    MatchingResult {
        edges: Vec::new(),
        total_weight: 0.0,
        is_perfect: true,
        metadata: MatchingMetadata::default(),
    }
}

/// Solves Minimum-Weight Perfect Matching on `graph`.
pub fn minimum_weight_perfect_matching(graph: &Graph) -> Result<MatchingResult, MatchingError> {
    ensure_even_vertex_count(graph.n)?;

    if graph.n == 0 {
        return Ok(empty_matching_result());
    }

    ensure_dense_vertex_limit("primal-dual", graph.n, DENSE_PRIMAL_DUAL_MAX_VERTICES)?;

    let start = Instant::now();

    // 1. Validate, filter, scale, and compute cardinality-dominating bonus
    let prepared =
        prepare_bonus_weighted_problem(graph, ArithmeticError::InsufficientDualHeadroom)?;

    // 2. Build transformed weight matrix for integer blossom solver
    let mut transformed = vec![0_i128; graph.n * graph.n];

    for (edge, &cost) in prepared.filtered_edges.iter().zip(&prepared.scaled_costs) {
        let weight = transformed_edge_weight(prepared.cardinality_bonus, prepared.min_cost, cost)?;
        transformed[edge.u * graph.n + edge.v] = weight;
        transformed[edge.v * graph.n + edge.u] = weight;
    }

    // 3. Solve maximum weight matching via integer_blossom
    let mate = integer_blossom::max_weight_matching(&transformed, graph.n);

    // Verify perfect matching
    ensure_perfect_mates(graph.n, &mate)?;

    // 4. Reconstruct matched edges
    let matched_edges = reconstruct_matched_edges(
        &prepared.filtered_edges,
        mate.iter()
            .enumerate()
            .filter_map(|(u, &partner)| partner.map(|v| (u, v))),
        |u, v| MatchingError::InternalMissingMatchedEdge { u, v },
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
