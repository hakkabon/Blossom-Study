//! Compatibility re-exports for the general-cardinality solver registry.
//!
//! The unified descriptors and weighted/bipartite registries live in
//! [`super::registry`].

pub use super::registry::{
    GENERAL_CARDINALITY_SOLVERS, GeneralCardinalitySolver, solve_general_cardinality,
};
