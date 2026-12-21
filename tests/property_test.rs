//! Property-based tests for graph parsing/generation and solver invariants.

use blossom_study::{
    algorithms::{
        MatchingProblem, WEIGHTED_SOLVERS, find_general_cardinality_solver, find_weighted_solver,
    },
    benchmark::compare_general_cardinality,
    graph::{Edge, Graph, generator},
};
use proptest::prelude::*;

fn cardinality_oracle(graph: &Graph) -> usize {
    fn solve(mask: usize, neighbors: &[usize], memo: &mut [Option<u8>]) -> u8 {
        if mask == 0 {
            return 0;
        }
        if let Some(value) = memo[mask] {
            return value;
        }
        let u = mask.trailing_zeros() as usize;
        let rest = mask & !(1 << u);
        let mut best = solve(rest, neighbors, memo);
        let mut candidates = neighbors[u] & rest;
        while candidates != 0 {
            let bit = candidates & candidates.wrapping_neg();
            candidates &= !bit;
            best = best.max(1 + solve(rest & !bit, neighbors, memo));
        }
        memo[mask] = Some(best);
        best
    }

    let mut neighbors = vec![0; graph.n];
    for edge in &graph.edges {
        neighbors[edge.u] |= 1 << edge.v;
        neighbors[edge.v] |= 1 << edge.u;
    }
    solve(
        (1 << graph.n) - 1,
        &neighbors,
        &mut vec![None; 1 << graph.n],
    ) as usize
}

fn weight_oracle(graph: &Graph) -> Option<f64> {
    fn solve(
        mask: usize,
        costs: &[Vec<Option<f64>>],
        memo: &mut [Option<Option<f64>>],
    ) -> Option<f64> {
        if mask == 0 {
            return Some(0.0);
        }
        if let Some(value) = memo[mask] {
            return value;
        }
        let u = mask.trailing_zeros() as usize;
        let rest = mask & !(1 << u);
        let mut best = None;
        let mut candidates = rest;
        while candidates != 0 {
            let bit = candidates & candidates.wrapping_neg();
            candidates &= !bit;
            let v = bit.trailing_zeros() as usize;
            if let (Some(weight), Some(suffix)) = (costs[u][v], solve(rest & !bit, costs, memo)) {
                let candidate = weight + suffix;
                best = Some(best.map_or(candidate, |current: f64| current.min(candidate)));
            }
        }
        memo[mask] = Some(best);
        best
    }

    if !graph.n.is_multiple_of(2) {
        return None;
    }
    let mut costs = vec![vec![None; graph.n]; graph.n];
    for edge in &graph.edges {
        let weight = edge.weight_or_one();
        for (u, v) in [(edge.u, edge.v), (edge.v, edge.u)] {
            costs[u][v] = Some(costs[u][v].map_or(weight, |old: f64| old.min(weight)));
        }
    }
    solve((1 << graph.n) - 1, &costs, &mut vec![None; 1 << graph.n])
}

fn simple_graph_strategy(max_n: usize, weighted: bool) -> impl Strategy<Value = Graph> {
    (0..=max_n).prop_flat_map(move |n| {
        let pairs: Vec<(usize, usize)> = (0..n)
            .flat_map(|u| ((u + 1)..n).map(move |v| (u, v)))
            .collect();
        let edge_flags = prop::collection::vec(any::<bool>(), pairs.len());
        let weights = prop::collection::vec(-64_i16..=64, if weighted { pairs.len() } else { 0 });
        (edge_flags, weights).prop_map(move |(flags, weights)| {
            let mut edges = Vec::new();
            for (index, &(u, v)) in pairs.iter().enumerate() {
                if !flags[index] {
                    continue;
                }
                let weight = weighted.then(|| weights[index] as f64 / 4.0);
                edges.push(Edge::new(u, v, weight));
            }
            Graph::from_edges(n, edges)
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn cardinality_solvers_agree_with_oracle(graph in simple_graph_strategy(8, false)) {
        let expected = cardinality_oracle(&graph);
        let results = compare_general_cardinality(&graph)
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(results.len(), 4);
        for entry in results {
            entry
                .result
                .validate(&graph)
                .map_err(|error| TestCaseError::fail(format!("{}: {error}", entry.solver.name)))?;
            prop_assert_eq!(entry.result.edges.len(), expected);
        }
    }

    #[test]
    fn weighted_solvers_agree_with_oracle(graph in simple_graph_strategy(8, true)) {
        // Even-order graphs keep the perfect-matching oracle interesting.
        let expected = weight_oracle(&graph);
        for solver in WEIGHTED_SOLVERS {
            let outcome = (solver.solve)(&graph);
            match (outcome, expected) {
                (Ok(result), Some(expected_weight)) => {
                    result
                        .validate(&graph)
                        .map_err(|error| TestCaseError::fail(format!("{}: {error}", solver.name)))?;
                    prop_assert!(result.is_perfect, "{} did not return a perfect matching", solver.name);
                    let tolerance = 1e-9
                        * expected_weight
                            .abs()
                            .max(result.total_weight.abs())
                            .max(1.0);
                    prop_assert!(
                        (result.total_weight - expected_weight).abs() <= tolerance,
                        "{} returned {}, expected {expected_weight}",
                        solver.name,
                        result.total_weight
                    );
                }
                (Err(error), None) => prop_assert!(!error.to_string().is_empty()),
                (Ok(result), None) => prop_assert!(
                    false,
                    "{} returned a perfect matching of weight {} for an infeasible graph",
                    solver.name,
                    result.total_weight
                ),
                (Err(error), Some(expected_weight)) => prop_assert!(
                    false,
                    "{} rejected a feasible optimum {expected_weight}: {error}",
                    solver.name
                ),
            }
        }
    }

    #[test]
    fn json_and_dimacs_round_trip_preserve_simple_graphs(graph in simple_graph_strategy(8, true)) {
        let json = serde_json::to_string(&graph).unwrap();
        let decoded: Graph = serde_json::from_str(&json).unwrap();
        decoded
            .validate()
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(decoded.n, graph.n);
        prop_assert_eq!(&decoded.edges, &graph.edges);

        let dimacs = graph.to_dimacs_str();
        let decoded = Graph::from_dimacs_str(&dimacs)
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        decoded
            .validate()
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(decoded.n, graph.n);
        prop_assert_eq!(&decoded.edges, &graph.edges);
    }

    #[test]
    fn seeded_generators_are_reproducible_and_valid(
        n in 0_usize..=10,
        m in 0_usize..=60,
        rows in 0_usize..=4,
        cols in 0_usize..=4,
        density_percent in 0_u32..=100,
        seed in any::<u64>(),
    ) {
        let complete_a = generator::complete_graph_with_seed(n, (1.0, 2.0), seed);
        let complete_b = generator::complete_graph_with_seed(n, (1.0, 2.0), seed);
        prop_assert_eq!(&complete_a.edges, &complete_b.edges);
        complete_a.validate().map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(complete_a.edges.len(), n * n.saturating_sub(1) / 2);

        let sparse_a = generator::random_sparse_with_seed(n, m, (1.0, 2.0), seed);
        let sparse_b = generator::random_sparse_with_seed(n, m, (1.0, 2.0), seed);
        prop_assert_eq!(&sparse_a.edges, &sparse_b.edges);
        sparse_a.validate().map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(
            sparse_a.edges.len(),
            m.min(n * n.saturating_sub(1) / 2)
        );

        let grid_a = generator::grid_graph_with_seed(rows, cols, (1.0, 2.0), seed);
        let grid_b = generator::grid_graph_with_seed(rows, cols, (1.0, 2.0), seed);
        prop_assert_eq!(&grid_a.edges, &grid_b.edges);
        grid_a.validate().map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(grid_a.n, rows * cols);

        let density = f64::from(density_percent) / 100.0;
        let density_a = generator::random_graph_with_density_and_seed(n, density, (1.0, 2.0), seed);
        let density_b = generator::random_graph_with_density_and_seed(n, density, (1.0, 2.0), seed);
        prop_assert_eq!(&density_a.edges, &density_b.edges);
        density_a.validate().map_err(|error| TestCaseError::fail(error.to_string()))?;
        let max_edges = n * n.saturating_sub(1) / 2;
        let expected_edges = if density >= 0.99 {
            max_edges
        } else {
            (max_edges as f64 * density) as usize
        };
        prop_assert_eq!(density_a.edges.len(), expected_edges);
    }

    #[test]
    fn arbitrary_dimacs_text_never_panics(text in ".{0,160}") {
        if let Ok(graph) = Graph::from_dimacs_str(&text) {
            prop_assert!(graph.validate().is_ok());
        }
    }
}

#[test]
fn registry_lookups_cover_aliases_and_reject_unknown_names() {
    for (alias, canonical) in [
        ("fast", "fast-blossom"),
        ("fast_blossom", "fast-blossom"),
        ("gabow", "gabow-heuristic"),
        ("gabow_heuristic", "gabow-heuristic"),
        ("gabow_weighted_approach", "gabow-weighted-approach"),
        ("mn", "mehlhorn-nobahari"),
        ("mehlhorn_nobahari", "mehlhorn-nobahari"),
    ] {
        let solver = find_general_cardinality_solver(alias).expect("alias should resolve");
        assert_eq!(solver.name, canonical);
        assert_eq!(solver.problem, MatchingProblem::MaximumCardinality);
    }
    for (alias, canonical) in [
        ("primal_dual", "primal-dual"),
        ("mwpm", "primal-dual"),
        ("blossom_engine", "blossom-engine"),
        ("sparse", "sparse-blossom"),
        ("duan", "duan-scaling"),
    ] {
        let solver = find_weighted_solver(alias).expect("alias should resolve");
        assert_eq!(solver.name, canonical);
        assert_eq!(solver.problem, MatchingProblem::MinimumWeightPerfect);
    }
    assert!(find_general_cardinality_solver("micali-vazirani").is_none());
    assert!(find_general_cardinality_solver("not-a-solver").is_none());
    assert!(find_weighted_solver("not-a-solver").is_none());
}
