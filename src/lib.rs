//! Blossom Algorithm Study Library
//!
//! This library provides implementations of Edmonds' Blossom Algorithm
//! for maximum cardinality matching and minimum weight perfect matching.

pub mod algorithms;
pub mod benchmark;
pub mod graph;

pub use algorithms::{
    ArithmeticError, BIPARTITE_SOLVERS, BipartiteSolverDescriptor, BlossomEngine,
    DEFAULT_SEARCH_NODE_BUDGET, DdfsResult, FastBlossomMatching, GENERAL_CARDINALITY_SOLVERS,
    GabowHeuristic, GeneralCardinalitySolver, HopcroftKarpSolver, HungarianSolver,
    MICALI_VAZIRANI_SOLVER, MatchingError, MatchingMetadata, MatchingProblem, MatchingResult,
    MatchingSolver, MicaliVazirani, MicaliVaziraniError, MicaliVaziraniPhase, Petal, SearchBudget,
    SolverDescriptor, SolverGoal, SparseEdgeError, TenacityQueue, ValidationError,
    WEIGHTED_SOLVERS, blossom_engine_minimum_weight_perfect_matching,
    duan_minimum_weight_perfect_matching, find_bipartite_solver, find_general_cardinality_solver,
    find_micali_vazirani_solver, find_weighted_solver, gabow_heuristic_matching,
    gabow_maximum_cardinality_matching, hopcroft_karp_maximum_cardinality_matching,
    hungarian_minimum_weight_perfect_matching, minimum_weight_perfect_matching,
    mn_maximum_cardinality_matching, solve_general_cardinality, solve_weighted,
    sparse_minimum_weight_perfect_matching,
};
pub use graph::{Edge, Graph, GraphError};
