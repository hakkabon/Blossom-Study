//! Experimental phased Micali–Vazirani (MV) maximum-cardinality matching.
//!
//! # Algorithmic Foundations
//!
//! The Micali–Vazirani algorithm (Micali & Vazirani, FOCS 1980; Vazirani, 1994, 2012, 2020)
//! finds a maximum-cardinality matching in a general graph in $O(\sqrt{V} E)$ time.
//! Like Hopcroft–Karp in bipartite graphs, it proceeds in discrete **phases** where each phase
//! discovers a maximal collection of vertex-disjoint shortest augmenting paths.
//!
//! In general graphs, shortest alternating paths can meet around an odd cycle, producing
//! blossoms ("petals"). MV processes petals without repeatedly contracting explicit graphs by
//! maintaining:
//!
//! 1. **Dual Parity Levels (MIN/MAX levels)**:
//!    - `even_level[v]`: shortest even alternating walk from an exposed root to $v$.
//!    - `odd_level[v]`: shortest odd alternating walk from an exposed root to $v$.
//!    - `min_level[v] = min(even_level[v], odd_level[v])`.
//!    - `max_level[v] = tenacity(petal) - min_level[v]`: discovered dynamically when $v$
//!      becomes part of an odd cycle (petal).
//!
//! 2. **Directed Predecessors ("Props")**:
//!    Edges $(u, v)$ in the layered alternating graph where $\text{level}(v) = \text{level}(u) + 1$.
//!
//! 3. **Tenacity-Ordered Bridge Radix Queue (`TenacityQueue`)**:
//!    Unmatched edges between two reachable even states have odd tenacity:
//!    $$\text{tenacity}(e) = \text{even\_level}(u) + \text{even\_level}(v) + 1$$
//!    Bridges are processed strictly in non-decreasing tenacity order in $O(1)$ amortized time.
//!
//! 4. **Double Depth-First Search (DDFS)**:
//!    Backward traversal along predecessor edges from bridge endpoints proposes a petal.
//!    Its certificate is checked against actual graph edges before contraction. The current
//!    implementation also enumerates alternating paths/cycles when prop reconstruction is
//!    insufficient. This makes it a correctness-first experiment, **not** an implementation
//!    with MV's proven $O(E)$ per-phase bound.
//!
//! 5. **Interleaved Search & Dynamic Enqueuing**:
//!    As petals form at tenacity $T$, vertices receiving `max_level` are re-enqueued to propagate
//!    further search through the blossom at level $\text{max\_level} + 1$.
//!
//! 6. **Maximal Disjoint Augmentation & Petal Unrolling**:
//!    Augmenting bridges of bottleneck tenacity $L = t_{\min}$ are unrolled into vertex-disjoint
//!    augmenting paths, flipping matched edges in $O(L)$ time.
//!
//! 7. **Termination (Berge's Lemma)**:
//!    The phase's failure to find a bridge is not yet a proof of optimality here: nested-petal
//!    discovery is incomplete. An independent exact alternating-path search checks the claim
//!    and returns an error if the phased search missed a path. Recursive certificate searches
//!    share a configurable work budget and return an error when it is exhausted; no MV complexity
//!    bound is claimed for this correctness-first experiment.

mod augment;
mod certificates;
mod helpers;
mod search;

use helpers::edge_signature;

use crate::algorithms::{MatchingMetadata, MatchingResult};
use crate::graph::Graph;
use blossom_dsu::UnionFind;
use std::collections::VecDeque;
use std::fmt;
use std::time::Instant;

/// Default limit on explored states in the experimental certificate searches.
pub const DEFAULT_SEARCH_NODE_BUDGET: usize = 100_000;

/// Shared work budget for the experimental recursive certificate searches.
///
/// Each top-level solve resets the budget to its configured limit. The limit
/// can be changed with [`MicaliVazirani::with_search_budget`] or
/// [`MicaliVazirani::set_search_budget`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchBudget {
    remaining: usize,
    limit: usize,
}

impl SearchBudget {
    /// Create a fresh budget with `limit` explored-state credits.
    pub const fn new(limit: usize) -> Self {
        Self {
            remaining: limit,
            limit,
        }
    }

    /// Restore the remaining credits to the configured limit.
    pub fn reset(&mut self) {
        self.remaining = self.limit;
    }

    /// Consume one credit, returning false when the budget is exhausted.
    pub fn consume(&mut self) -> bool {
        if self.remaining == 0 {
            return false;
        }
        self.remaining -= 1;
        true
    }

    /// Return true when no credits remain.
    pub const fn is_exhausted(&self) -> bool {
        self.remaining == 0
    }

    /// Configured credit limit.
    pub const fn limit(&self) -> usize {
        self.limit
    }

    /// Remaining credits.
    pub const fn remaining(&self) -> usize {
        self.remaining
    }
}

/// Execution phase of the Micali–Vazirani state machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Ready,
    LevelSearch,
    BridgeProcessing,
    Augmentation,
    Finished,
}

/// Errors produced during Micali–Vazirani execution or validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MicaliVaziraniError {
    GraphChanged,
    InvalidMatching,
    /// A shorter augmenting path disproves the proposed phase bottleneck.
    NonShortestAugmentation {
        proposed: usize,
        actual: usize,
    },
    /// An augmenting path remains although the phased search declared completion.
    UncertifiedOptimality {
        path_length: usize,
    },
    /// A claimed bottleneck yielded no certified path to augment.
    MissingAugmentation {
        tenacity: usize,
    },
    /// A correctness-first recursive search reached its configured work limit.
    SearchBudgetExceeded {
        limit: usize,
    },
}

impl fmt::Display for MicaliVaziraniError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GraphChanged => write!(formatter, "solver called with a different graph"),
            Self::InvalidMatching => {
                write!(formatter, "initial matching is inconsistent with the graph")
            }
            Self::NonShortestAugmentation { proposed, actual } => write!(
                formatter,
                "proposed augmentation length {proposed} is not shortest; found length {actual}"
            ),
            Self::UncertifiedOptimality { path_length } => write!(
                formatter,
                "phased search missed an augmenting path of length {path_length}"
            ),
            Self::MissingAugmentation { tenacity } => write!(
                formatter,
                "no certified augmentation for claimed bottleneck tenacity {tenacity}"
            ),
            Self::SearchBudgetExceeded { limit } => write!(
                formatter,
                "experimental Micali–Vazirani search exceeded its {limit}-state safety budget; no result was certified"
            ),
        }
    }
}

impl std::error::Error for MicaliVaziraniError {}

/// Radix bucket queue ordering candidate bridges by odd tenacity (1, 3, 5, ...).
/// Operations run in O(1) amortized time without log(n) heap overhead.
#[derive(Clone, Debug, Default)]
pub struct TenacityQueue {
    buckets: Vec<Vec<usize>>,
    min_bucket: usize,
    count: usize,
}

impl TenacityQueue {
    pub fn new(max_vertices: usize) -> Self {
        Self {
            buckets: vec![Vec::new(); max_vertices + 1],
            min_bucket: 0,
            count: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, edge_index: usize, tenacity: usize) {
        let bucket_idx = tenacity / 2;
        if bucket_idx < self.buckets.len() {
            self.buckets[bucket_idx].push(edge_index);
            self.count += 1;
            if bucket_idx < self.min_bucket {
                self.min_bucket = bucket_idx;
            }
        }
    }

    #[inline]
    pub fn pop_min(&mut self) -> Option<(usize, usize)> {
        while self.min_bucket < self.buckets.len() {
            if let Some(edge_index) = self.buckets[self.min_bucket].pop() {
                self.count -= 1;
                let tenacity = 2 * self.min_bucket + 1;
                return Some((edge_index, tenacity));
            }
            self.min_bucket += 1;
        }
        None
    }

    #[inline]
    pub fn peek_min(&mut self) -> Option<(usize, usize)> {
        while self.min_bucket < self.buckets.len() {
            if let Some(&edge_index) = self.buckets[self.min_bucket].last() {
                let tenacity = 2 * self.min_bucket + 1;
                return Some((edge_index, tenacity));
            }
            self.min_bucket += 1;
        }
        None
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    #[inline]
    pub fn clear(&mut self) {
        for bucket in &mut self.buckets {
            bucket.clear();
        }
        self.min_bucket = 0;
        self.count = 0;
    }
}

/// Identifies which search frontier visited a vertex during DDFS lockstep traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisitSource {
    None,
    SearchLeft,
    SearchRight,
}

/// Timestamped marker for DDFS traversal avoiding O(V) array clearing.
#[derive(Clone, Copy, Debug)]
pub struct DdfsMarker {
    pub epoch: u32,
    pub source: VisitSource,
}

impl Default for DdfsMarker {
    fn default() -> Self {
        Self {
            epoch: 0,
            source: VisitSource::None,
        }
    }
}

/// Represents an odd cycle (blossom) contracted dynamically in the alternating forest.
#[derive(Clone, Debug)]
pub struct Petal {
    pub id: usize,
    pub base: usize,
    pub bridge_index: usize,
    pub tenacity: usize,
    pub cycle_vertices: Vec<usize>,
    pub path_u: Vec<usize>,
    pub path_v: Vec<usize>,
}

/// Result of a Double Depth-First Search (DDFS) step on a candidate bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DdfsResult {
    /// An odd cycle meeting at a common lowest common ancestor base.
    Petal {
        base: usize,
        cycle_vertices: Vec<usize>,
        path_u: Vec<usize>,
        path_v: Vec<usize>,
    },
    /// An augmenting path connecting two distinct exposed roots.
    AugmentingPath {
        bridge_edge: usize,
        root_left: usize,
        root_right: usize,
        left_path: Vec<usize>,
        right_path: Vec<usize>,
    },
    /// Recursive certificate search exhausted its safety budget.
    SearchBudgetExceeded,
    /// Redundant bridge whose endpoints already share the same petal base.
    Redundant,
}

struct PetalSearchContext<'a> {
    graph: &'a Graph,
    bridge_index: usize,
    base: usize,
    seen: &'a mut [bool],
    path: &'a mut Vec<usize>,
}

/// Complete state for the phased Micali–Vazirani maximum-cardinality matching algorithm.
#[derive(Clone, Debug)]
pub struct MicaliVazirani {
    vertex_count: usize,
    /// Canonical endpoint sequence used to verify graph identity across phases.
    edge_signature: Vec<(usize, usize)>,
    phase: Phase,
    mate: Vec<Option<usize>>,
    /// Edge index for each currently matched vertex pair.
    mate_edge: Vec<Option<usize>>,
    /// Shortest even-length alternating walk from an exposed root.
    even_level: Vec<Option<usize>>,
    /// Shortest odd-length alternating walk from an exposed root.
    odd_level: Vec<Option<usize>>,
    min_level: Vec<Option<usize>>,
    max_level: Vec<Option<usize>>,
    /// Directed predecessor edges entering a vertex in the alternating layered DAG.
    predecessor: Vec<Vec<usize>>,
    /// Disjoint-set union tracking blossom bases (super-vertices).
    petal_base: UnionFind,
    /// Bridges collected during level search.
    bridges: Vec<usize>,
    level_search_scans: usize,
    ddfs_epoch: u32,
    ddfs_markers: Vec<DdfsMarker>,
    /// Candidate augmenting bridges belonging to the bottleneck tenacity of the current phase.
    augmenting_bridges: Vec<usize>,
    bottleneck_tenacity: Option<usize>,

    /// Contracted petals formed in the current phase.
    petals: Vec<Petal>,
    /// Maps each vertex to the petal that assigned its MAX level (if any).
    petal_by_vertex: Vec<Option<usize>>,
    /// Maps each vertex to all petals containing it.
    petals_by_vertex: Vec<Vec<usize>>,
    /// Level queues for interleaved BFS traversal.
    level_queues: Vec<VecDeque<usize>>,
    /// Vertices committed to augmenting paths in the current phase.
    committed_in_aug: Vec<bool>,
    /// Destructive DDFS predecessor edge scan pointer per vertex (preserves prop edges for augmentation).
    ddfs_pred_ptr: Vec<usize>,
    /// Reusable log of predecessor scan-pointer advances in the current DDFS.
    ddfs_advances: Vec<usize>,

    /// Aggregate metrics across all phases.
    iterations: usize,
    total_augmentations: usize,
    total_blossoms_created: usize,
    /// Bounds the experimental recursive certificate and reconstruction searches.
    search_budget: SearchBudget,
}

impl MicaliVazirani {
    /// Construct a new Micali–Vazirani solver initialized with an empty matching.
    pub fn new(graph: &Graph) -> Self {
        let n = graph.n;
        Self {
            vertex_count: n,
            edge_signature: edge_signature(graph),
            phase: Phase::Ready,
            mate: vec![None; n],
            mate_edge: vec![None; n],
            even_level: vec![None; n],
            odd_level: vec![None; n],
            min_level: vec![None; n],
            max_level: vec![None; n],
            predecessor: vec![Vec::new(); n],
            petal_base: UnionFind::new(n),
            bridges: Vec::new(),
            level_search_scans: 0,
            ddfs_epoch: 0,
            ddfs_markers: vec![DdfsMarker::default(); n],
            augmenting_bridges: Vec::new(),
            bottleneck_tenacity: None,
            petals: Vec::new(),
            petal_by_vertex: vec![None; n],
            petals_by_vertex: vec![Vec::new(); n],
            level_queues: vec![VecDeque::new(); 2 * n + 4],
            committed_in_aug: vec![false; n],
            ddfs_pred_ptr: vec![0; n],
            ddfs_advances: Vec::new(),
            iterations: 0,
            total_augmentations: 0,
            total_blossoms_created: 0,
            search_budget: SearchBudget::new(DEFAULT_SEARCH_NODE_BUDGET),
        }
    }

    /// Replace this solver's certificate-search budget limit.
    ///
    /// The new limit takes effect at the next solve or immediately for direct
    /// phase calls. A limit of zero stops every recursive certificate search.
    pub fn with_search_budget(mut self, limit: usize) -> Self {
        self.set_search_budget(limit);
        self
    }

    /// Set the certificate-search budget limit and reset its remaining credits.
    pub fn set_search_budget(&mut self, limit: usize) {
        self.search_budget = SearchBudget::new(limit);
    }

    /// Return the configured certificate-search budget limit.
    pub fn search_budget_limit(&self) -> usize {
        self.search_budget.limit()
    }

    /// Return the remaining certificate-search credits.
    pub fn search_nodes_remaining(&self) -> usize {
        self.search_budget.remaining()
    }

    /// Construct a solver initialized with a pre-existing valid matching.
    pub fn with_matching(
        graph: &Graph,
        mate: Vec<Option<usize>>,
    ) -> Result<Self, MicaliVaziraniError> {
        let n = graph.n;
        if mate.len() != n {
            return Err(MicaliVaziraniError::InvalidMatching);
        }
        for (u, &m) in mate.iter().enumerate() {
            if let Some(v) = m
                && (v >= n || v == u || mate[v] != Some(u))
            {
                return Err(MicaliVaziraniError::InvalidMatching);
            }
        }
        let mut mate_edge = vec![None; n];
        for (u, &m) in mate.iter().enumerate() {
            let Some(v) = m else { continue };
            if u < v {
                let edge_idx = graph
                    .adj_edges(u)
                    .iter()
                    .copied()
                    .find(|&edge_idx| {
                        let edge = &graph.edges[edge_idx];
                        (edge.u == u && edge.v == v) || (edge.u == v && edge.v == u)
                    })
                    .ok_or(MicaliVaziraniError::InvalidMatching)?;
                mate_edge[u] = Some(edge_idx);
                mate_edge[v] = Some(edge_idx);
            }
        }
        let mut solver = Self::new(graph);
        solver.mate = mate;
        solver.mate_edge = mate_edge;
        Ok(solver)
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn mate(&self) -> &[Option<usize>] {
        &self.mate
    }

    pub fn min_level(&self) -> &[Option<usize>] {
        &self.min_level
    }

    pub fn max_level(&self) -> &[Option<usize>] {
        &self.max_level
    }

    pub fn even_level(&self) -> &[Option<usize>] {
        &self.even_level
    }

    pub fn odd_level(&self) -> &[Option<usize>] {
        &self.odd_level
    }

    pub fn predecessor_edges(&self, vertex: usize) -> Option<&[usize]> {
        self.predecessor.get(vertex).map(Vec::as_slice)
    }

    pub fn bridge_candidates(&self) -> &[usize] {
        &self.bridges
    }

    pub fn is_bridge(&self, edge_index: usize) -> bool {
        self.bridges.contains(&edge_index)
    }

    pub fn is_predecessor_edge(&self, vertex: usize, edge_index: usize) -> bool {
        self.predecessor
            .get(vertex)
            .map(|props| props.contains(&edge_index))
            .unwrap_or(false)
    }

    pub fn bridge_tenacity(&self, graph: &Graph, edge_index: usize) -> Option<usize> {
        let edge = graph.edges.get(edge_index)?;
        // A bridge may itself belong to the current matching. The two cases
        // meet different alternating-path parities at their endpoints.
        let (u_level, v_level) = if self.mate[edge.u] == Some(edge.v) {
            (
                *self.odd_level.get(edge.u)?.as_ref()?,
                *self.odd_level.get(edge.v)?.as_ref()?,
            )
        } else {
            (
                *self.even_level.get(edge.u)?.as_ref()?,
                *self.even_level.get(edge.v)?.as_ref()?,
            )
        };
        u_level.checked_add(v_level)?.checked_add(1)
    }

    pub fn level_search_scans(&self) -> usize {
        self.level_search_scans
    }

    pub fn augmenting_bridges(&self) -> &[usize] {
        &self.augmenting_bridges
    }

    pub fn bottleneck_tenacity(&self) -> Option<usize> {
        self.bottleneck_tenacity
    }

    pub fn petal_base_of(&mut self, vertex: usize) -> usize {
        self.find_petal_base(vertex)
    }

    pub fn petals(&self) -> &[Petal] {
        &self.petals
    }

    pub fn iterations(&self) -> usize {
        self.iterations
    }

    pub fn total_augmentations(&self) -> usize {
        self.total_augmentations
    }
    // =========================================================================
    // PRIMARY ENTRY POINT: Solve Maximum Cardinality Matching
    // =========================================================================

    /// Attempts a maximum-cardinality matching using the experimental MV phases.
    ///
    /// An independent, exact path oracle checks shortestness before every flip and
    /// optimality at termination, within the solver's configurable recursive-search
    /// budget. A failed check returns an error rather than a silently nonmaximum
    /// result. This intentionally postpones the time bound.
    pub fn max_cardinality_matching(
        &mut self,
        graph: &Graph,
    ) -> Result<MatchingResult, MicaliVaziraniError> {
        let start_time = Instant::now();
        self.validate_graph(graph)?;
        self.iterations = 0;
        self.total_augmentations = 0;
        self.total_blossoms_created = 0;
        self.search_budget.reset();

        loop {
            self.iterations += 1;
            self.begin_phase();

            // Run the interleaved level search & bridge processing phase
            let bottleneck = self.run_interleaved_search_phase(graph)?;
            self.ensure_search_budget()?;

            // The search can still miss a bridge inside nested petals. Check
            // Berge's condition independently before calling the result maximum.
            let Some(tenacity) = bottleneck else {
                let path = self.shortest_augmenting_path(graph, graph.n.saturating_sub(1));
                self.ensure_search_budget()?;
                if let Some(path) = path {
                    return Err(MicaliVaziraniError::UncertifiedOptimality {
                        path_length: path.len() - 1,
                    });
                }
                break;
            };

            // Augment along a maximal collection of vertex-disjoint paths of length 'tenacity'
            let paths_augmented = self.run_augmentation_phase(graph, tenacity)?;
            if paths_augmented == 0 {
                return Err(MicaliVaziraniError::MissingAugmentation { tenacity });
            }
            self.total_augmentations += paths_augmented;
            self.total_blossoms_created += self.petals.len();
        }

        self.phase = Phase::Finished;
        Ok(self.build_matching_result(graph, start_time))
    }

    /// Convenience wrapper returning the matching pair slice.
    pub fn solve(&mut self, graph: &Graph) -> Result<&[Option<usize>], MicaliVaziraniError> {
        self.max_cardinality_matching(graph)?;
        Ok(&self.mate)
    }
}

#[cfg(test)]
mod certificate_tests {
    use super::*;
    use crate::graph::Edge;

    #[test]
    fn independent_shortest_path_check_rejects_a_longer_candidate() {
        // Two free roots have both a direct edge and a length-five alternating
        // route. The latter is valid, but must not be flipped in a shortest-
        // augmenting-path phase while the direct edge remains available.
        let graph = Graph::from_edges(
            6,
            [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (0, 5)]
                .into_iter()
                .map(|(u, v)| Edge::new(u, v, None))
                .collect(),
        );
        let mut solver = MicaliVazirani::with_matching(
            &graph,
            vec![None, Some(2), Some(1), Some(4), Some(3), None],
        )
        .unwrap();
        assert_eq!(solver.shortest_augmenting_path(&graph, 5), Some(vec![0, 5]));
        assert!(solver.valid_augmenting_path(&graph, 2, 5, &[false; 6], &[0, 1, 2, 3, 4, 5],));
        assert!(!solver.valid_augmenting_path(&graph, 2, 5, &[false; 6], &[0, 1, 2, 1, 4, 5],));
    }

    #[test]
    fn recursive_certificate_search_stops_at_its_work_budget() {
        let graph = Graph::from_edges(4, vec![Edge::new(0, 1, None), Edge::new(1, 2, None)]);
        let mut solver = MicaliVazirani::new(&graph).with_search_budget(1);
        assert_eq!(solver.search_budget_limit(), 1);
        let mut seen = vec![false; graph.n];
        let mut path = vec![0];
        seen[0] = true;

        assert!(!solver.find_exact_augmenting_path(&graph, 0, 3, false, &mut seen, &mut path));
        assert_eq!(solver.search_nodes_remaining(), 0);
        assert_eq!(
            solver.ensure_search_budget(),
            Err(MicaliVaziraniError::SearchBudgetExceeded { limit: 1 })
        );
        assert_eq!(solver.ddfs(&graph, 0, 1), DdfsResult::SearchBudgetExceeded);
    }
}
