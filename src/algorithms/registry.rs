//! Unified solver traits and named solver registries.
//!
//! CLI dispatch, benchmark configuration, and profiling workers all resolve
//! solver names through these descriptors so canonical labels, aliases, and
//! error handling cannot drift between entry points.

use super::{
    BlossomEngine, MatchingError, MatchingResult, MicaliVazirani,
    blossom_engine_minimum_weight_perfect_matching, duan_minimum_weight_perfect_matching,
    gabow_maximum_cardinality_matching, hopcroft_karp_maximum_cardinality_matching,
    hungarian_minimum_weight_perfect_matching, minimum_weight_perfect_matching,
    mn_maximum_cardinality_matching, sparse_minimum_weight_perfect_matching,
};
use crate::graph::Graph;

/// Matching problem solved by a registered solver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchingProblem {
    /// Maximize cardinality without requiring a perfect matching.
    MaximumCardinality,
    /// Minimize total weight among perfect matchings.
    MinimumWeightPerfect,
}

impl MatchingProblem {
    /// Stable label used by benchmark output and result records.
    pub const fn label(self) -> &'static str {
        match self {
            Self::MaximumCardinality => "maximum-cardinality",
            Self::MinimumWeightPerfect => "minimum-weight-perfect",
        }
    }
}

/// Goal of a registered solver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolverGoal {
    /// Production or comparison solver.
    Standard,
    /// Experimental solver excluded from generic end-to-end comparisons.
    Experimental,
}

/// Unified interface for one-shot graph matching solvers.
pub trait MatchingSolver {
    /// Stable canonical solver label.
    fn name(&self) -> &'static str;

    /// Run the solver on `graph`.
    fn solve(&self, graph: &Graph) -> Result<MatchingResult, MatchingError>;
}

/// Named solver descriptor with stable identity, aliases, and problem family.
#[derive(Clone, Copy, Debug)]
pub struct SolverDescriptor {
    /// Stable label used in CLI benchmark output and result files.
    pub name: &'static str,
    /// Honest role/guarantee label, not a claim that the solver is production-ready.
    pub role: &'static str,
    /// Problem solved by this implementation.
    pub problem: MatchingProblem,
    /// Support or comparison status.
    pub goal: SolverGoal,
    /// Alternative names accepted by CLI and configuration lookups.
    pub aliases: &'static [&'static str],
    /// Run this solver on a graph.
    pub solve: fn(&Graph) -> Result<MatchingResult, MatchingError>,
}

impl MatchingSolver for SolverDescriptor {
    fn name(&self) -> &'static str {
        self.name
    }

    fn solve(&self, graph: &Graph) -> Result<MatchingResult, MatchingError> {
        (self.solve)(graph)
    }
}

impl SolverDescriptor {
    /// Return true when `candidate` matches this solver's canonical name or alias.
    ///
    /// Matching is case-insensitive and treats hyphens and underscores alike.
    pub fn matches_name(&self, candidate: &str) -> bool {
        let normalized = normalize_name(candidate);
        normalized == normalize_name(self.name)
            || self
                .aliases
                .iter()
                .any(|alias| normalize_name(alias) == normalized)
    }
}

/// Compatibility name for the general-cardinality registry descriptor.
pub type GeneralCardinalitySolver = SolverDescriptor;

fn normalize_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('_', "-")
}

fn fast_blossom(graph: &Graph) -> Result<MatchingResult, MatchingError> {
    Ok(super::FastBlossomMatching::max_cardinality_matching(graph))
}

fn gabow_heuristic(graph: &Graph) -> Result<MatchingResult, MatchingError> {
    Ok(super::gabow_heuristic_matching(graph))
}

fn micali_vazirani(graph: &Graph) -> Result<MatchingResult, MatchingError> {
    MicaliVazirani::new(graph)
        .max_cardinality_matching(graph)
        .map_err(MatchingError::from)
}

/// Solvers admitted to end-to-end general-cardinality comparisons.
///
/// Experimental Micali–Vazirani is excluded because it can return an
/// uncertified-result error. Inclusion of the Gabow-inspired heuristic means
/// it participates in checked comparisons, not that its completeness is
/// proved. Bipartite Hopcroft–Karp has its own category.
pub const GENERAL_CARDINALITY_SOLVERS: &[GeneralCardinalitySolver] = &[
    SolverDescriptor {
        name: "fast-blossom",
        role: "Edmonds baseline",
        problem: MatchingProblem::MaximumCardinality,
        goal: SolverGoal::Standard,
        aliases: &["fast"],
        solve: fast_blossom,
    },
    SolverDescriptor {
        name: "gabow-heuristic",
        role: "Gabow-inspired heuristic; completeness and time bound unproved",
        problem: MatchingProblem::MaximumCardinality,
        goal: SolverGoal::Standard,
        aliases: &["gabow"],
        solve: gabow_heuristic,
    },
    SolverDescriptor {
        name: "gabow-weighted-approach",
        role: "Gabow 2017 phased cardinality implementation",
        problem: MatchingProblem::MaximumCardinality,
        goal: SolverGoal::Standard,
        aliases: &[],
        solve: gabow_maximum_cardinality_matching,
    },
    SolverDescriptor {
        name: "mehlhorn-nobahari",
        role: "Revised Gabow shortest-path phase implementation",
        problem: MatchingProblem::MaximumCardinality,
        goal: SolverGoal::Standard,
        aliases: &["mn"],
        solve: mn_maximum_cardinality_matching,
    },
];

/// Experimental general-graph cardinality solver kept outside checked comparisons.
pub const MICALI_VAZIRANI_SOLVER: GeneralCardinalitySolver = SolverDescriptor {
    name: "micali-vazirani",
    role: "Experimental Micali–Vazirani track; may reject uncertified results",
    problem: MatchingProblem::MaximumCardinality,
    goal: SolverGoal::Experimental,
    aliases: &["mv"],
    solve: micali_vazirani,
};

/// General-graph minimum-weight perfect matching solvers.
pub const WEIGHTED_SOLVERS: &[SolverDescriptor] = &[
    SolverDescriptor {
        name: "primal-dual",
        role: "Dense primal-dual baseline around integer-blossom",
        problem: MatchingProblem::MinimumWeightPerfect,
        goal: SolverGoal::Standard,
        aliases: &["primal_dual", "mwpm"],
        solve: minimum_weight_perfect_matching,
    },
    SolverDescriptor {
        name: "blossom-engine",
        role: "Independent Galil/Edmonds primal-dual implementation",
        problem: MatchingProblem::MinimumWeightPerfect,
        goal: SolverGoal::Standard,
        aliases: &["blossom_engine"],
        solve: blossom_engine_minimum_weight_perfect_matching,
    },
    SolverDescriptor {
        name: "sparse-blossom",
        role: "Sparse event-driven primal-dual experiment",
        problem: MatchingProblem::MinimumWeightPerfect,
        goal: SolverGoal::Standard,
        aliases: &["sparse_blossom", "sparse"],
        solve: sparse_minimum_weight_perfect_matching,
    },
    SolverDescriptor {
        name: "duan-scaling",
        role: "Duan–Pettie–Su integer scaling reference",
        problem: MatchingProblem::MinimumWeightPerfect,
        goal: SolverGoal::Standard,
        aliases: &["duan_scaling", "duan"],
        solve: duan_minimum_weight_perfect_matching,
    },
];

/// Named bipartite solvers that require an explicit left-partition size.
#[derive(Clone, Copy, Debug)]
pub struct BipartiteSolverDescriptor {
    pub name: &'static str,
    pub role: &'static str,
    pub aliases: &'static [&'static str],
    pub solve: fn(&Graph, usize) -> Result<MatchingResult, MatchingError>,
}

impl BipartiteSolverDescriptor {
    pub fn matches_name(&self, candidate: &str) -> bool {
        let normalized = normalize_name(candidate);
        normalized == normalize_name(self.name)
            || self
                .aliases
                .iter()
                .any(|alias| normalize_name(alias) == normalized)
    }

    pub fn solve(&self, graph: &Graph, left_size: usize) -> Result<MatchingResult, MatchingError> {
        (self.solve)(graph, left_size)
    }
}

/// Bipartite cardinality and assignment solvers.
pub const BIPARTITE_SOLVERS: &[BipartiteSolverDescriptor] = &[
    BipartiteSolverDescriptor {
        name: "hopcroft-karp",
        role: "Layered bipartite maximum-cardinality solver",
        aliases: &[],
        solve: hopcroft_karp_maximum_cardinality_matching,
    },
    BipartiteSolverDescriptor {
        name: "hungarian",
        role: "Primal-dual bipartite assignment solver",
        aliases: &[],
        solve: hungarian_minimum_weight_perfect_matching,
    },
];

/// Look up a general-cardinality solver by canonical name or alias.
pub fn find_general_cardinality_solver(name: &str) -> Option<&'static SolverDescriptor> {
    GENERAL_CARDINALITY_SOLVERS
        .iter()
        .find(|solver| solver.matches_name(name))
}

/// Look up the experimental Micali–Vazirani descriptor by name or alias.
pub fn find_micali_vazirani_solver(name: &str) -> Option<&'static SolverDescriptor> {
    MICALI_VAZIRANI_SOLVER
        .matches_name(name)
        .then_some(&MICALI_VAZIRANI_SOLVER)
}

/// Look up a weighted general-graph solver by canonical name or alias.
pub fn find_weighted_solver(name: &str) -> Option<&'static SolverDescriptor> {
    WEIGHTED_SOLVERS
        .iter()
        .find(|solver| solver.matches_name(name))
}

/// Look up a bipartite solver by canonical name or alias.
pub fn find_bipartite_solver(name: &str) -> Option<&'static BipartiteSolverDescriptor> {
    BIPARTITE_SOLVERS
        .iter()
        .find(|solver| solver.matches_name(name))
}

/// Run a registered general-cardinality solver by its stable label or alias.
pub fn solve_general_cardinality(
    name: &str,
    graph: &Graph,
) -> Result<MatchingResult, MatchingError> {
    let solver = find_general_cardinality_solver(name).ok_or_else(|| {
        MatchingError::UnknownRegisteredSolver {
            registry: "general-cardinality",
            name: name.to_string(),
        }
    })?;
    solver.solve(graph)
}

/// Run a registered weighted solver by its stable label or alias.
pub fn solve_weighted(name: &str, graph: &Graph) -> Result<MatchingResult, MatchingError> {
    let solver =
        find_weighted_solver(name).ok_or_else(|| MatchingError::UnknownRegisteredSolver {
            registry: "weighted",
            name: name.to_string(),
        })?;
    solver.solve(graph)
}

/// Implement `MatchingSolver` for the unit `BlossomEngine` wrapper so the
/// trait can be used through both descriptors and stateful solver objects.
impl MatchingSolver for BlossomEngine {
    fn name(&self) -> &'static str {
        "blossom-engine"
    }

    fn solve(&self, graph: &Graph) -> Result<MatchingResult, MatchingError> {
        BlossomEngine::solve(self, graph)
    }
}

impl MatchingSolver for super::HopcroftKarpSolver {
    fn name(&self) -> &'static str {
        "hopcroft-karp"
    }

    fn solve(&self, graph: &Graph) -> Result<MatchingResult, MatchingError> {
        super::HopcroftKarpSolver::solve(self, graph)
    }
}

impl MatchingSolver for super::HungarianSolver {
    fn name(&self) -> &'static str {
        "hungarian"
    }

    fn solve(&self, graph: &Graph) -> Result<MatchingResult, MatchingError> {
        super::HungarianSolver::solve(self, graph)
    }
}
