//! Typed errors for graph construction, validation, and mutation.

use std::error::Error;
use std::fmt;

/// Error returned when a graph is malformed or its derived state is stale.
#[derive(Clone, Debug, PartialEq)]
pub enum GraphError {
    /// An edge endpoint is outside `0..vertex_count`.
    EdgeEndpointOutOfRange {
        edge: usize,
        u: usize,
        v: usize,
        vertex_count: usize,
    },
    /// Adjacency storage for the requested vertex count could not be allocated.
    AdjacencyAllocation { vertex_count: usize, reason: String },
    /// An edge weight is NaN or infinite.
    NonFiniteEdgeWeight { edge: usize, weight: f64 },
    /// The derived adjacency list length does not match `Graph::n`.
    AdjacencyLengthMismatch { entries: usize, vertex_count: usize },
    /// An adjacency entry refers to an edge index that does not exist.
    MissingAdjacencyEdge { vertex: usize, edge: usize },
    /// An adjacency entry refers to an edge that is not incident to its vertex.
    NonIncidentAdjacencyEdge { vertex: usize, edge: usize },
    /// An edge does not appear exactly twice across all adjacency lists.
    EdgeAdjacencyOccurrence { edge: usize, count: usize },
}

impl fmt::Display for GraphError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EdgeEndpointOutOfRange {
                edge,
                u,
                v,
                vertex_count,
            } => write!(
                formatter,
                "edge {edge} has endpoint outside 0..{vertex_count} (u={u}, v={v})"
            ),
            Self::AdjacencyAllocation {
                vertex_count,
                reason,
            } => write!(
                formatter,
                "cannot allocate adjacency lists for {vertex_count} vertices: {reason}"
            ),
            Self::NonFiniteEdgeWeight { edge, weight } => {
                write!(formatter, "edge {edge} has a non-finite weight ({weight})")
            }
            Self::AdjacencyLengthMismatch {
                entries,
                vertex_count,
            } => write!(
                formatter,
                "adjacency list has {entries} entries for {vertex_count} vertices"
            ),
            Self::MissingAdjacencyEdge { vertex, edge } => write!(
                formatter,
                "adjacency list for vertex {vertex} references missing edge {edge}"
            ),
            Self::NonIncidentAdjacencyEdge { vertex, edge } => write!(
                formatter,
                "adjacency list for vertex {vertex} references edge {edge}, which is not incident to it"
            ),
            Self::EdgeAdjacencyOccurrence { edge, count } => write!(
                formatter,
                "edge {edge} appears {count} times in adjacency lists (expected 2)"
            ),
        }
    }
}

impl Error for GraphError {}
