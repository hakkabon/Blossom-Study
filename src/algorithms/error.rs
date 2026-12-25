//! Typed errors shared by matching algorithms and result validation.

use super::micali_vazirani::MicaliVaziraniError;
use crate::graph::GraphError;
use std::error::Error;
use std::fmt;

/// Error returned when a [`super::MatchingResult`] is inconsistent with its graph.
#[derive(Clone, Debug, PartialEq)]
pub enum ValidationError {
    /// The graph itself failed validation.
    Graph(GraphError),
    /// The result refers to an edge index outside the graph's edge list.
    EdgeIndexOutOfRange {
        edge_index: usize,
        edge_count: usize,
    },
    /// The result selected a self-loop edge.
    SelfLoopInMatching { edge_index: usize },
    /// Two selected edges are incident to the same vertex.
    ConflictingVertex { edge_index: usize },
    /// A selected edge has a non-finite weight.
    NonFiniteWeight { edge_index: usize },
    /// The reported or selected-edge total is not finite.
    NonFiniteTotalWeight,
    /// Selected-edge weight magnitudes exceed the finite validation range.
    WeightMagnitudeOverflow,
    /// The reported total weight differs from the sum over selected edges.
    TotalWeightMismatch { reported: f64, expected: f64 },
    /// The reported perfectness differs from the selected edges' coverage.
    PerfectnessMismatch { reported: bool, actual: bool },
}

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Graph(error) => error.fmt(formatter),
            Self::EdgeIndexOutOfRange {
                edge_index,
                edge_count,
            } => write!(
                formatter,
                "matching references edge {edge_index}, but graph has {edge_count} edges"
            ),
            Self::SelfLoopInMatching { edge_index } => {
                write!(formatter, "matching contains self-loop edge {edge_index}")
            }
            Self::ConflictingVertex { edge_index } => write!(
                formatter,
                "matching contains multiple edges incident to a vertex (edge {edge_index})"
            ),
            Self::NonFiniteWeight { edge_index } => {
                write!(
                    formatter,
                    "matching edge {edge_index} has non-finite weight"
                )
            }
            Self::NonFiniteTotalWeight => {
                write!(formatter, "matching or reported total weight is not finite")
            }
            Self::WeightMagnitudeOverflow => write!(
                formatter,
                "selected-edge weight magnitudes exceed the finite validation range"
            ),
            Self::TotalWeightMismatch { reported, expected } => write!(
                formatter,
                "reported total weight {reported} differs from selected-edge total {expected}"
            ),
            Self::PerfectnessMismatch { reported, actual } => write!(
                formatter,
                "reported is_perfect={reported} but matching perfectness is {actual}"
            ),
        }
    }
}

impl Error for ValidationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Graph(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GraphError> for ValidationError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

/// Error returned when exact integer weight scaling overflows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithmeticError {
    /// The exponent difference cannot be represented as a shift.
    ExponentShiftOverflow,
    /// Scaling a weight to a common binary unit overflows `i128`.
    WeightPrecisionOverflow,
    /// A vertex count cannot be represented as `i128`.
    VertexCountExceedsI128,
    /// The cardinality-dominating bonus cannot be represented as `i128`.
    CardinalityBonusOverflow,
    /// Transforming a scaled cost into a maximization weight underflowed.
    WeightTransformUnderflow,
    /// The weight magnitude cannot be negated within `i128`.
    WeightMagnitudeExceedsI128,
    /// The weight magnitude does not fit the Duan solver's `i64` range.
    CostExceedsDuanI64Range,
    /// Doubled dual arithmetic would overflow `i128`.
    InsufficientDualHeadroom,
    /// The bipartite edge cost range cannot be represented in `i128`.
    BipartiteCostRangeOverflow,
    /// Bipartite dual potentials would overflow `i128`.
    BipartiteDualHeadroom,
    /// Normalizing a bipartite edge cost underflowed `i128`.
    BipartiteCostNormalizationUnderflow,
    /// Hungarian reduced-cost arithmetic overflowed `i128`.
    HungarianReducedCostOverflow,
    /// A Hungarian row potential overflowed `i128`.
    HungarianRowPotentialOverflow,
    /// A Hungarian column potential overflowed `i128`.
    HungarianColumnPotentialOverflow,
    /// A Hungarian frontier slack update overflowed `i128`.
    HungarianSlackUpdateOverflow,
    /// A Hungarian slack value was negative, violating dual feasibility.
    HungarianNegativeSlack { slack: i128 },
    /// A Hungarian assignment selected a missing matrix cell.
    HungarianMissingCell { left: usize, right: usize },
    /// A Hungarian assignment did not cover every row.
    HungarianIncompleteAssignment,
    /// The sparse solver's dual arithmetic would overflow `i128`.
    SparseI128Overflow,
}

impl fmt::Display for ArithmeticError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExponentShiftOverflow => {
                write!(formatter, "invalid exponent shift during weight scaling")
            }
            Self::WeightPrecisionOverflow => {
                write!(
                    formatter,
                    "edge-weight precision range exceeds i128 capacity"
                )
            }
            Self::VertexCountExceedsI128 => write!(formatter, "vertex count exceeds i128 limit"),
            Self::CardinalityBonusOverflow => {
                write!(
                    formatter,
                    "edge-weight range is too large to represent in i128"
                )
            }
            Self::WeightTransformUnderflow => {
                write!(formatter, "edge-weight transformation underflowed")
            }
            Self::WeightMagnitudeExceedsI128 => {
                write!(formatter, "weight magnitude exceeds supported i128 range")
            }
            Self::CostExceedsDuanI64Range => {
                write!(
                    formatter,
                    "exact edge costs exceed the Duan solver's i64 range"
                )
            }
            Self::InsufficientDualHeadroom => write!(
                formatter,
                "edge-weight range leaves insufficient i128 headroom for doubled dual arithmetic"
            ),
            Self::BipartiteCostRangeOverflow => {
                write!(formatter, "bipartite cost range overflowed i128")
            }
            Self::BipartiteDualHeadroom => write!(
                formatter,
                "bipartite costs leave insufficient i128 dual headroom"
            ),
            Self::BipartiteCostNormalizationUnderflow => {
                write!(formatter, "bipartite cost normalization underflowed")
            }
            Self::HungarianReducedCostOverflow => {
                write!(formatter, "Hungarian reduced-cost arithmetic overflowed")
            }
            Self::HungarianRowPotentialOverflow => {
                write!(formatter, "Hungarian row potential overflowed")
            }
            Self::HungarianColumnPotentialOverflow => {
                write!(formatter, "Hungarian column potential overflowed")
            }
            Self::HungarianSlackUpdateOverflow => {
                write!(formatter, "Hungarian slack update overflowed")
            }
            Self::HungarianNegativeSlack { slack } => write!(
                formatter,
                "internal error: negative Hungarian slack {slack} violated dual feasibility"
            ),
            Self::HungarianMissingCell { left, right } => write!(
                formatter,
                "internal error: assignment selected missing cell ({left}, {right})"
            ),
            Self::HungarianIncompleteAssignment => {
                write!(
                    formatter,
                    "internal error: Hungarian assignment is incomplete"
                )
            }
            Self::SparseI128Overflow => write!(
                formatter,
                "edge-weight range is too large for the sparse solver's i128 arithmetic"
            ),
        }
    }
}

impl Error for ArithmeticError {}

/// Error returned by [`super::SparseEdge::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SparseEdgeError {
    /// Sparse edge indices are 1-based, so zero is not a valid endpoint.
    ZeroEndpoint,
    /// An endpoint does not fit the solver's `u32` vertex identifiers.
    EndpointExceedsU32 {
        endpoint: &'static str,
        value: usize,
    },
}

impl fmt::Display for SparseEdgeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroEndpoint => {
                write!(formatter, "sparse edge endpoints must use 1-based indices")
            }
            Self::EndpointExceedsU32 { endpoint: _, value } => {
                write!(formatter, "sparse edge endpoint {value} exceeds u32")
            }
        }
    }
}

impl Error for SparseEdgeError {}

/// Error returned by general matching solvers and result validation.
#[derive(Clone, Debug, PartialEq)]
pub enum MatchingError {
    /// The input graph is invalid, including stale derived adjacency lists.
    Graph(GraphError),
    /// A matching result failed validation.
    Validation(ValidationError),
    /// Exact weight arithmetic overflowed.
    Arithmetic(ArithmeticError),
    /// The experimental Micali–Vazirani solver rejected the input or result.
    MicaliVazirani(MicaliVaziraniError),
    /// The error type from the imported Duan–Pettie–Su crate.
    Duan(duan_mwpm::Error),
    /// The error type from sparse edge construction.
    SparseEdge(SparseEdgeError),
    /// A solver registry or CLI lookup used an unknown solver label.
    UnknownSolver { name: String },
    /// A perfect matching requires an even number of vertices.
    OddVertexCount { vertex_count: usize },
    /// A graph has no usable non-loop edges.
    NoUsableEdges {
        vertex_count: usize,
        edge_count: usize,
    },
    /// A vertex has no incident usable edge.
    IsolatedVertex { vertex: usize },
    /// A feasible perfect matching could not be found.
    NoPerfectMatching {
        unmatched: usize,
        vertex_count: usize,
    },
    /// A requested bipartite left partition exceeds the vertex count.
    LeftPartitionTooLarge {
        left_size: usize,
        vertex_count: usize,
    },
    /// An edge does not cross the declared bipartition.
    EdgeDoesNotCrossBipartition {
        edge: usize,
        u: usize,
        v: usize,
        left_size: usize,
        vertex_count: usize,
    },
    /// The declared bipartition size overflowed `usize`.
    BipartitionOverflow { left_size: usize },
    /// Hungarian assignment requires two equal-sized partitions.
    UnbalancedPartitions {
        left_size: usize,
        vertex_count: usize,
    },
    /// A bipartite graph has no crossing edges.
    NoCrossingEdges,
    /// An initial matching has the wrong number of entries.
    InitialMatchingLength { entries: usize, vertex_count: usize },
    /// An initial matching contains an out-of-range or asymmetric mate.
    InvalidInitialMate { vertex: usize, mate: Option<usize> },
    /// An initial matching selects an edge absent from the graph.
    InitialMatchingMissingEdge { u: usize, v: usize },
    /// An imported solver returned an unexpected mate array length.
    ImportedMateLengthMismatch { entries: usize, vertex_count: usize },
    /// An imported solver returned an out-of-range mate.
    ImportedMateOutOfRange {
        vertex: usize,
        mate: usize,
        vertex_count: usize,
    },
    /// An imported solver returned a vertex matched to itself.
    ImportedSelfMate { vertex: usize },
    /// An imported solver returned non-reciprocal mates.
    ImportedNonReciprocalMates {
        vertex: usize,
        mate: usize,
        mate_partner: Option<usize>,
    },
    /// An imported solver selected an edge absent from the graph.
    ImportedAbsentEdge { u: usize, v: usize },
    /// Internal error: a matched pair has no corresponding graph edge.
    InternalMissingMatchedEdge { u: usize, v: usize },
    /// Internal error: an internal mate relation is not reciprocal.
    InternalNonReciprocalMate { vertex: usize, partner: usize },
    /// A solver registry lookup used an unknown label.
    UnknownRegisteredSolver {
        registry: &'static str,
        name: String,
    },
    /// A solver returned a valid matching that is not perfect when perfection was required.
    SolverDidNotReturnPerfect { solver: &'static str },
    /// A solver returned a matched pair for which the graph has no edge.
    SolverReturnedAbsentEdge {
        solver: &'static str,
        u: usize,
        v: usize,
    },
    /// The sparse solver cannot represent a vertex count as `u32`.
    SparseVertexCountExceedsU32 { max_vertices: usize },
    /// A dense-matrix solver's practical vertex limit was exceeded.
    DenseMatrixTooLarge {
        solver: &'static str,
        vertex_count: usize,
        max_vertices: usize,
    },
    /// A bipartite graph has no perfect matching.
    NoBipartitePerfectMatching { blocked_left: Option<usize> },
}

impl fmt::Display for MatchingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Graph(error) => error.fmt(formatter),
            Self::Validation(error) => error.fmt(formatter),
            Self::Arithmetic(error) => error.fmt(formatter),
            Self::MicaliVazirani(error) => error.fmt(formatter),
            Self::Duan(error) => error.fmt(formatter),
            Self::SparseEdge(error) => error.fmt(formatter),
            Self::UnknownSolver { name } => write!(formatter, "unknown solver '{name}'"),
            Self::OddVertexCount { vertex_count } => write!(
                formatter,
                "a perfect matching requires an even number of vertices (graph has n = {vertex_count})"
            ),
            Self::NoUsableEdges {
                vertex_count,
                edge_count,
            } => write!(
                formatter,
                "graph (n = {vertex_count}, m = {edge_count}) has no edges available for matching"
            ),
            Self::IsolatedVertex { vertex } => write!(
                formatter,
                "graph has no perfect matching: vertex {vertex} has degree 0 (isolated)"
            ),
            Self::NoPerfectMatching {
                unmatched,
                vertex_count,
            } => write!(
                formatter,
                "graph does not have a perfect matching: {unmatched} of {vertex_count} vertices could not be matched"
            ),
            Self::LeftPartitionTooLarge {
                left_size,
                vertex_count,
            } => write!(
                formatter,
                "left partition size {left_size} exceeds graph.n={vertex_count}"
            ),
            Self::EdgeDoesNotCrossBipartition {
                edge,
                u,
                v,
                left_size,
                vertex_count,
            } => write!(
                formatter,
                "edge {edge} ({u}, {v}) does not cross bipartition 0..{left_size} | {left_size}..{vertex_count}"
            ),
            Self::BipartitionOverflow { left_size } => {
                write!(formatter, "bipartition size {left_size} overflowed usize")
            }
            Self::UnbalancedPartitions {
                left_size,
                vertex_count,
            } => write!(
                formatter,
                "Hungarian MWPM requires two equal partitions: left_size={left_size}, graph.n={vertex_count}"
            ),
            Self::NoCrossingEdges => write!(formatter, "bipartite graph has no crossing edges"),
            Self::InitialMatchingLength {
                entries,
                vertex_count,
            } => write!(
                formatter,
                "initial matching has {entries} entries for {vertex_count} vertices"
            ),
            Self::InvalidInitialMate { vertex, mate } => match mate {
                Some(partner) => write!(
                    formatter,
                    "initial matching has invalid mate {partner} for vertex {vertex}"
                ),
                None => write!(
                    formatter,
                    "initial matching has invalid mate for vertex {vertex}"
                ),
            },
            Self::InitialMatchingMissingEdge { u, v } => {
                write!(
                    formatter,
                    "initial matching edge ({u}, {v}) is not in the graph"
                )
            }
            Self::ImportedMateLengthMismatch {
                entries,
                vertex_count,
            } => write!(
                formatter,
                "imported solver returned {entries} mate entries for {vertex_count} vertices"
            ),
            Self::ImportedMateOutOfRange {
                vertex,
                mate,
                vertex_count,
            } => write!(
                formatter,
                "imported solver returned out-of-range mate {mate} for vertex {vertex} (n = {vertex_count})"
            ),
            Self::ImportedSelfMate { vertex } => {
                write!(
                    formatter,
                    "imported solver returned a self-mate at vertex {vertex}"
                )
            }
            Self::ImportedNonReciprocalMates {
                vertex,
                mate,
                mate_partner,
            } => write!(
                formatter,
                "imported solver returned non-reciprocal mates: vertex {vertex} has mate {mate}, but vertex {mate} has mate {}",
                mate_partner.map_or_else(|| "none".to_string(), |partner| partner.to_string())
            ),
            Self::ImportedAbsentEdge { u, v } => {
                write!(formatter, "imported solver returned absent edge ({u}, {v})")
            }
            Self::InternalMissingMatchedEdge { u, v } => {
                write!(
                    formatter,
                    "internal error: matched edge ({u}, {v}) not found"
                )
            }
            Self::InternalNonReciprocalMate { vertex, partner } => write!(
                formatter,
                "internal error: non-reciprocal mate relation at vertex {vertex} (partner {partner})"
            ),
            Self::UnknownRegisteredSolver { registry, name } => {
                write!(formatter, "unknown registered {registry} solver '{name}'")
            }
            Self::SolverDidNotReturnPerfect { solver } => {
                write!(
                    formatter,
                    "{solver} solver did not return a perfect matching"
                )
            }
            Self::SolverReturnedAbsentEdge { solver, u, v } => {
                write!(formatter, "{solver} solver returned absent edge ({u}, {v})")
            }
            Self::SparseVertexCountExceedsU32 { max_vertices } => {
                write!(
                    formatter,
                    "sparse solver supports at most {max_vertices} vertices"
                )
            }
            Self::DenseMatrixTooLarge {
                solver,
                vertex_count,
                max_vertices,
            } => write!(
                formatter,
                "{solver} dense matrix supports at most {max_vertices} vertices (graph has n = {vertex_count})"
            ),
            Self::NoBipartitePerfectMatching { blocked_left } => match blocked_left {
                Some(left) => write!(
                    formatter,
                    "bipartite graph has no perfect matching (augmentation for left vertex {left} is blocked)"
                ),
                None => write!(formatter, "bipartite graph has no perfect matching"),
            },
        }
    }
}

impl Error for MatchingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Graph(error) => Some(error),
            Self::Validation(error) => Some(error),
            Self::Arithmetic(error) => Some(error),
            Self::MicaliVazirani(error) => Some(error),
            Self::Duan(error) => Some(error),
            Self::SparseEdge(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GraphError> for MatchingError {
    fn from(error: GraphError) -> Self {
        Self::Graph(error)
    }
}

impl From<ValidationError> for MatchingError {
    fn from(error: ValidationError) -> Self {
        Self::Validation(error)
    }
}

impl From<ArithmeticError> for MatchingError {
    fn from(error: ArithmeticError) -> Self {
        Self::Arithmetic(error)
    }
}

impl From<MicaliVaziraniError> for MatchingError {
    fn from(error: MicaliVaziraniError) -> Self {
        Self::MicaliVazirani(error)
    }
}

impl From<duan_mwpm::Error> for MatchingError {
    fn from(error: duan_mwpm::Error) -> Self {
        Self::Duan(error)
    }
}

impl From<SparseEdgeError> for MatchingError {
    fn from(error: SparseEdgeError) -> Self {
        Self::SparseEdge(error)
    }
}
