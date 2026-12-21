//! Graph representations for matching algorithms

mod error;

pub use error::GraphError;

use serde::{Deserialize, Deserializer, Serialize};
use std::io;
use std::path::Path;

fn dimacs_error(line_number: usize, message: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("line {line_number}: {message}"),
    )
}

/// Edge with optional weight
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub u: usize,
    pub v: usize,
    pub weight: Option<f64>,
}

impl Edge {
    pub fn new(u: usize, v: usize, weight: Option<f64>) -> Self {
        Self { u, v, weight }
    }

    #[inline]
    pub fn weight_or_one(&self) -> f64 {
        self.weight.unwrap_or(1.0)
    }
}

/// Graph representation supporting both dense and sparse formats
#[derive(Clone, Debug, Serialize)]
pub struct Graph {
    pub n: usize,
    pub edges: Vec<Edge>,
    // Adjacency lists for sparse iteration, derived from `n` and `edges`.
    #[serde(skip)]
    adj_list: Vec<Vec<usize>>,
}

impl<'de> Deserialize<'de> for Graph {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct StoredGraph {
            n: usize,
            edges: Vec<Edge>,
        }

        let stored = StoredGraph::deserialize(deserializer)?;
        Graph::try_from_edges(stored.n, stored.edges).map_err(serde::de::Error::custom)
    }
}

impl Graph {
    /// Create from an edge list using sparse derived structures.
    ///
    /// # Panics
    ///
    /// Panics if an edge endpoint is outside `0..n`; use [`Self::try_from_edges`]
    /// when graph dimensions or edges come from untrusted input.
    pub fn from_edges(n: usize, edges: Vec<Edge>) -> Self {
        Self::try_from_edges(n, edges).expect("graph edges must reference existing vertices")
    }

    /// Create from edge list without dense matrix (for large graphs).
    ///
    /// # Panics
    ///
    /// Panics if an edge endpoint is outside `0..n`; use
    /// [`Self::try_from_edges_sparse`] for fallible construction.
    pub fn from_edges_sparse(n: usize, edges: Vec<Edge>) -> Self {
        Self::try_from_edges_sparse(n, edges).expect("graph edges must reference existing vertices")
    }

    /// Create a graph after verifying that every edge endpoint is in `0..n`.
    pub fn try_from_edges(n: usize, edges: Vec<Edge>) -> Result<Self, GraphError> {
        Self::try_from_edges_sparse(n, edges)
    }

    /// Create a sparse graph after verifying that every edge endpoint is in `0..n`.
    pub fn try_from_edges_sparse(n: usize, edges: Vec<Edge>) -> Result<Self, GraphError> {
        let mut graph = Self {
            n,
            edges,
            adj_list: Vec::new(),
        };
        graph.rebuild_adjacency()?;
        Ok(graph)
    }

    /// Rebuild the derived adjacency lists from `self.n` and `self.edges`.
    ///
    /// Call this after mutating `n` or `edges` directly. Returns an error if
    /// an endpoint is outside `0..n` or adjacency storage cannot be allocated.
    pub fn rebuild_adjacency(&mut self) -> Result<(), GraphError> {
        self.validate_endpoints()?;
        let mut adj_list = Vec::new();
        adj_list
            .try_reserve_exact(self.n)
            .map_err(|error| GraphError::AdjacencyAllocation {
                vertex_count: self.n,
                reason: error.to_string(),
            })?;
        adj_list.resize_with(self.n, Vec::new);
        for (idx, edge) in self.edges.iter().enumerate() {
            adj_list[edge.u].push(idx);
            adj_list[edge.v].push(idx);
        }
        self.adj_list = adj_list;
        Ok(())
    }

    fn validate_endpoints(&self) -> Result<(), GraphError> {
        for (idx, edge) in self.edges.iter().enumerate() {
            if edge.u >= self.n || edge.v >= self.n {
                return Err(GraphError::EdgeEndpointOutOfRange {
                    edge: idx,
                    u: edge.u,
                    v: edge.v,
                    vertex_count: self.n,
                });
            }
        }
        Ok(())
    }

    /// Validate endpoints, finite weights, and derived adjacency consistency.
    ///
    /// Graph fields `n` and `edges` remain public for compatibility. After
    /// mutating them directly, call [`Self::rebuild_adjacency`] so lookups and
    /// solvers see the updated adjacency lists.
    pub fn validate(&self) -> Result<(), GraphError> {
        self.validate_endpoints()?;
        self.validate_adjacency()?;
        for (idx, edge) in self.edges.iter().enumerate() {
            if let Some(weight) = edge.weight
                && !weight.is_finite()
            {
                return Err(GraphError::NonFiniteEdgeWeight { edge: idx, weight });
            }
        }
        Ok(())
    }

    /// Check that the derived adjacency lists match `n` and `edges`.
    pub fn validate_adjacency(&self) -> Result<(), GraphError> {
        if self.adj_list.len() != self.n {
            return Err(GraphError::AdjacencyLengthMismatch {
                entries: self.adj_list.len(),
                vertex_count: self.n,
            });
        }

        let mut occurrences = vec![0_usize; self.edges.len()];
        for (vertex, incident_edges) in self.adj_list.iter().enumerate() {
            for &edge_index in incident_edges {
                let Some(edge) = self.edges.get(edge_index) else {
                    return Err(GraphError::MissingAdjacencyEdge {
                        vertex,
                        edge: edge_index,
                    });
                };
                if edge.u != vertex && edge.v != vertex {
                    return Err(GraphError::NonIncidentAdjacencyEdge {
                        vertex,
                        edge: edge_index,
                    });
                }
                occurrences[edge_index] += 1;
            }
        }

        for (edge_index, count) in occurrences.into_iter().enumerate() {
            if count != 2 {
                return Err(GraphError::EdgeAdjacencyOccurrence {
                    edge: edge_index,
                    count,
                });
            }
        }
        Ok(())
    }

    pub fn edge(&self, idx: usize) -> &Edge {
        &self.edges[idx]
    }

    pub fn edge_index(&self, u: usize, v: usize) -> Option<usize> {
        if u >= self.n || v >= self.n {
            return None;
        }
        self.adj_list.get(u)?.iter().copied().find(|&index| {
            self.edges
                .get(index)
                .is_some_and(|edge| (edge.u == u && edge.v == v) || (edge.u == v && edge.v == u))
        })
    }

    pub fn is_adjacent(&self, u: usize, v: usize) -> bool {
        self.edge_index(u, v).is_some()
    }

    pub fn adj_edges(&self, u: usize) -> &[usize] {
        self.adj_list.get(u).map_or(&[], Vec::as_slice)
    }

    /// Load graph from JSON file
    pub fn from_json_file(path: impl AsRef<Path>) -> Result<Self, io::Error> {
        let content = std::fs::read_to_string(path)?;
        let graph: Self = serde_json::from_str(&content)?;
        Ok(graph)
    }

    /// Save graph to JSON file
    pub fn to_json_file(&self, path: impl AsRef<Path>) -> Result<(), io::Error> {
        let content = serde_json::to_string_pretty(self)?;
        std::fs::write(path, content)
    }

    /// Load graph from DIMACS format file
    pub fn from_dimacs_file(path: impl AsRef<Path>) -> Result<Self, io::Error> {
        let content = std::fs::read_to_string(path)?;
        Self::from_dimacs_str(&content)
    }

    /// Parse a DIMACS edge-format string with unweighted (`e u v`) or weighted
    /// (`e u v w`) edge records. If present, the single problem record must be
    /// `p edge n m`; its declared edge count and vertex range are checked.
    /// Headerless edge lists remain supported and infer their vertex count.
    /// Malformed records return `InvalidData` errors with their line numbers.
    pub fn from_dimacs_str(s: &str) -> Result<Self, io::Error> {
        let mut problem = None;
        let mut edges = Vec::new();
        let mut edge_lines = Vec::new();

        for (line_index, raw_line) in s.lines().enumerate() {
            let line_number = line_index + 1;
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts[0] == "c" {
                continue;
            }

            match parts[0] {
                "p" => {
                    if parts.len() != 4 {
                        return Err(dimacs_error(
                            line_number,
                            "problem record must have form `p edge <vertices> <edges>`",
                        ));
                    }
                    if parts[1] != "edge" {
                        return Err(dimacs_error(
                            line_number,
                            format!("unsupported problem type `{}`", parts[1]),
                        ));
                    }
                    if problem.is_some() {
                        return Err(dimacs_error(line_number, "duplicate problem record"));
                    }
                    let vertex_count = parts[2].parse::<usize>().map_err(|_| {
                        dimacs_error(line_number, "invalid vertex count in problem record")
                    })?;
                    let edge_count = parts[3].parse::<usize>().map_err(|_| {
                        dimacs_error(line_number, "invalid edge count in problem record")
                    })?;
                    problem = Some((vertex_count, edge_count, line_number));
                }
                "e" => {
                    if parts.len() != 3 && parts.len() != 4 {
                        return Err(dimacs_error(
                            line_number,
                            "edge record must have form `e <u> <v> [weight]`",
                        ));
                    }
                    let u = parts[1]
                        .parse::<usize>()
                        .map_err(|_| dimacs_error(line_number, "invalid vertex u"))?;
                    let v = parts[2]
                        .parse::<usize>()
                        .map_err(|_| dimacs_error(line_number, "invalid vertex v"))?;
                    if u == 0 || v == 0 {
                        return Err(dimacs_error(
                            line_number,
                            "DIMACS edge vertices are 1-based and must be positive",
                        ));
                    }
                    // DIMACS uses 1-based indexing, convert to 0-based
                    let u = u - 1;
                    let v = v - 1;
                    let weight = if parts.len() == 4 {
                        let weight = parts[3]
                            .parse::<f64>()
                            .map_err(|_| dimacs_error(line_number, "invalid edge weight"))?;
                        if !weight.is_finite() {
                            return Err(dimacs_error(line_number, "edge weight must be finite"));
                        }
                        Some(weight)
                    } else {
                        None
                    };
                    edges.push(Edge::new(u, v, weight));
                    edge_lines.push(line_number);
                }
                record => {
                    return Err(dimacs_error(
                        line_number,
                        format!("unsupported record type `{record}`"),
                    ));
                }
            }
        }

        let n = if let Some((vertex_count, declared_edges, problem_line)) = problem {
            if declared_edges != edges.len() {
                return Err(dimacs_error(
                    problem_line,
                    format!(
                        "problem record declares {declared_edges} edges, but found {}",
                        edges.len()
                    ),
                ));
            }
            for (edge_index, edge) in edges.iter().enumerate() {
                if edge.u >= vertex_count || edge.v >= vertex_count {
                    return Err(dimacs_error(
                        edge_lines[edge_index],
                        format!(
                            "edge endpoint ({}, {}) is outside 1..={vertex_count}",
                            edge.u + 1,
                            edge.v + 1
                        ),
                    ));
                }
            }
            vertex_count
        } else {
            edges
                .iter()
                .map(|edge| edge.u.max(edge.v))
                .max()
                .map(|max_vertex| {
                    max_vertex.checked_add(1).ok_or_else(|| {
                        dimacs_error(edge_lines[0], "vertex index exceeds the supported range")
                    })
                })
                .transpose()?
                .unwrap_or(0)
        };

        Graph::try_from_edges(n, edges).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid DIMACS graph: {error}"),
            )
        })
    }

    /// Save graph to DIMACS format file
    pub fn to_dimacs_file(&self, path: impl AsRef<Path>) -> Result<(), io::Error> {
        let content = self.to_dimacs_str();
        std::fs::write(path, content)
    }

    /// Export graph to DIMACS format string
    pub fn to_dimacs_str(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("p edge {} {}\n", self.n, self.edges.len()));
        for e in &self.edges {
            if let Some(w) = e.weight {
                out.push_str(&format!("e {} {} {}\n", e.u + 1, e.v + 1, w));
            } else {
                out.push_str(&format!("e {} {}\n", e.u + 1, e.v + 1));
            }
        }
        out
    }
}

impl TryFrom<(usize, Vec<Edge>)> for Graph {
    type Error = GraphError;

    fn try_from((n, edges): (usize, Vec<Edge>)) -> Result<Self, Self::Error> {
        Self::try_from_edges(n, edges)
    }
}

/// Generator for random test graphs.
pub mod generator {
    use super::*;
    use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

    fn assert_valid_weight_range(weight_range: (f64, f64)) {
        assert!(
            weight_range.0.is_finite()
                && weight_range.1.is_finite()
                && weight_range.0 < weight_range.1,
            "weight range must be finite with minimum < maximum, got {weight_range:?}"
        );
    }

    fn random_weight(rng: &mut impl Rng, weight_range: (f64, f64)) -> f64 {
        rng.gen_range(weight_range.0..weight_range.1)
    }

    /// Build the complete graph on `n` vertices using a seeded generator.
    ///
    /// # Panics
    ///
    /// Panics if `weight_range` is non-finite or empty (`minimum >= maximum`),
    /// or if edge storage cannot be allocated.
    pub fn complete_graph_with_seed(n: usize, weight_range: (f64, f64), seed: u64) -> Graph {
        assert_valid_weight_range(weight_range);
        let max_edges = n.saturating_mul(n.saturating_sub(1)) / 2;
        let mut edges = Vec::with_capacity(max_edges);
        let mut rng = StdRng::seed_from_u64(seed);
        for u in 0..n {
            for v in (u + 1)..n {
                let w = random_weight(&mut rng, weight_range);
                edges.push(Edge::new(u, v, Some(w)));
            }
        }
        Graph::from_edges(n, edges)
    }

    /// Build the complete graph on `n` vertices.
    ///
    /// # Panics
    ///
    /// Panics if `weight_range` is non-finite or empty (`minimum >= maximum`),
    /// or if edge storage cannot be allocated.
    pub fn complete_graph(n: usize, weight_range: (f64, f64)) -> Graph {
        let seed = rand::random::<u64>();
        complete_graph_with_seed(n, weight_range, seed)
    }

    /// Build a seeded random simple graph with at most `m` distinct edges.
    ///
    /// `m` is capped at the maximum number of distinct pairs in `n` vertices.
    ///
    /// # Panics
    ///
    /// Panics if `weight_range` is non-finite or empty (`minimum >= maximum`),
    /// or if edge storage cannot be allocated.
    pub fn random_sparse_with_seed(
        n: usize,
        m: usize,
        weight_range: (f64, f64),
        seed: u64,
    ) -> Graph {
        assert_valid_weight_range(weight_range);
        let max_edges = n.saturating_mul(n.saturating_sub(1)) / 2;
        let target = m.min(max_edges);
        if target == 0 {
            return Graph::from_edges(n, Vec::new());
        }
        let mut rng = StdRng::seed_from_u64(seed);
        let mut edges = Vec::with_capacity(target);
        if target > max_edges / 2 {
            let mut pairs = Vec::with_capacity(max_edges);
            for u in 0..n {
                for v in (u + 1)..n {
                    pairs.push((u, v));
                }
            }
            pairs.shuffle(&mut rng);
            for (u, v) in pairs.into_iter().take(target) {
                let w = random_weight(&mut rng, weight_range);
                edges.push(Edge::new(u, v, Some(w)));
            }
        } else {
            let mut edge_set = std::collections::HashSet::with_capacity(target);
            while edges.len() < target {
                let u = rng.gen_range(0..n);
                let v = rng.gen_range(0..n);
                if u == v {
                    continue;
                }
                let key = (u.min(v), u.max(v));
                if edge_set.insert(key) {
                    let w = random_weight(&mut rng, weight_range);
                    edges.push(Edge::new(u, v, Some(w)));
                }
            }
        }
        Graph::from_edges(n, edges)
    }

    /// Build a random simple graph with at most `m` distinct edges.
    ///
    /// `m` is capped at the maximum number of distinct pairs in `n` vertices.
    ///
    /// # Panics
    ///
    /// Panics if `weight_range` is non-finite or empty (`minimum >= maximum`),
    /// or if edge storage cannot be allocated.
    pub fn random_sparse(n: usize, m: usize, weight_range: (f64, f64)) -> Graph {
        let seed = rand::random::<u64>();
        random_sparse_with_seed(n, m, weight_range, seed)
    }

    /// Build a seeded rectangular grid graph with `rows` by `cols` vertices.
    ///
    /// # Panics
    ///
    /// Panics if `rows * cols` overflows `usize`, if `weight_range` is
    /// non-finite or empty (`minimum >= maximum`), or if edge storage cannot
    /// be allocated.
    pub fn grid_graph_with_seed(
        rows: usize,
        cols: usize,
        weight_range: (f64, f64),
        seed: u64,
    ) -> Graph {
        assert_valid_weight_range(weight_range);
        let n = rows
            .checked_mul(cols)
            .expect("grid dimensions overflow usize");
        let mut edges = Vec::new();
        let mut rng = StdRng::seed_from_u64(seed);
        for r in 0..rows {
            for c in 0..cols {
                let u = r * cols + c;
                if r + 1 < rows {
                    let v = (r + 1) * cols + c;
                    let w = random_weight(&mut rng, weight_range);
                    edges.push(Edge::new(u, v, Some(w)));
                }
                if c + 1 < cols {
                    let v = r * cols + (c + 1);
                    let w = random_weight(&mut rng, weight_range);
                    edges.push(Edge::new(u, v, Some(w)));
                }
            }
        }
        Graph::from_edges(n, edges)
    }

    /// Build a rectangular grid graph with `rows` by `cols` vertices.
    ///
    /// # Panics
    ///
    /// Panics if `rows * cols` overflows `usize`, if `weight_range` is
    /// non-finite or empty (`minimum >= maximum`), or if edge storage cannot
    /// be allocated.
    pub fn grid_graph(rows: usize, cols: usize, weight_range: (f64, f64)) -> Graph {
        let seed = rand::random::<u64>();
        grid_graph_with_seed(rows, cols, weight_range, seed)
    }

    /// Build a random graph with the requested density using a caller-owned RNG.
    ///
    /// `density >= 0.99` selects the complete graph; lower densities select
    /// approximately `density * n * (n - 1) / 2` edges. This helper is shared
    /// by seeded benchmark and CLI generation.
    ///
    /// # Panics
    ///
    /// Panics if `density` is not finite or is outside `[0, 1]`, or if
    /// `weight_range` is non-finite or empty.
    pub fn random_graph_with_density(
        n: usize,
        density: f64,
        weight_range: (f64, f64),
        rng: &mut impl Rng,
    ) -> Graph {
        assert_valid_weight_range(weight_range);
        assert!(
            density.is_finite() && (0.0..=1.0).contains(&density),
            "density must be finite and in [0, 1], got {density}"
        );
        let maximum_edges = n.saturating_mul(n.saturating_sub(1)) / 2;
        let edge_count = if density >= 0.99 {
            maximum_edges
        } else {
            (maximum_edges as f64 * density) as usize
        };
        let mut pairs = Vec::with_capacity(maximum_edges);
        for u in 0..n {
            for v in (u + 1)..n {
                pairs.push((u, v));
            }
        }
        if edge_count < maximum_edges {
            pairs.shuffle(rng);
            pairs.truncate(edge_count);
        }
        let edges = pairs
            .into_iter()
            .map(|(u, v)| Edge::new(u, v, Some(random_weight(rng, weight_range))))
            .collect();
        Graph::from_edges(n, edges)
    }

    /// Build a seeded random graph with the requested density.
    ///
    /// # Panics
    ///
    /// Panics if `density` is not finite or is outside `[0, 1]`, or if
    /// `weight_range` is non-finite or empty.
    pub fn random_graph_with_density_and_seed(
        n: usize,
        density: f64,
        weight_range: (f64, f64),
        seed: u64,
    ) -> Graph {
        let mut rng = StdRng::seed_from_u64(seed);
        random_graph_with_density(n, density, weight_range, &mut rng)
    }
}
