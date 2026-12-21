//! Deterministic, seeded fuzz-style tests for parsers, graph builders, and solvers.
//!
//! These run as part of the normal test suite so regressions are caught offline
//! without a separate fuzzing toolchain. Set `BLOSSOM_FUZZ_CASES` to increase
//! the number of generated cases for a longer local run.

use blossom_study::{
    algorithms::{GENERAL_CARDINALITY_SOLVERS, MicaliVazirani, WEIGHTED_SOLVERS},
    graph::{Edge, Graph, generator},
};

struct FuzzRng {
    state: u64,
}

impl FuzzRng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.state
    }

    fn below(&mut self, upper: usize) -> usize {
        (self.next_u64() % upper.max(1) as u64) as usize
    }

    fn coin(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

fn configured_cases(default: usize) -> usize {
    std::env::var("BLOSSOM_FUZZ_CASES")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|&cases| cases > 0)
        .unwrap_or(default)
}

#[test]
fn dimacs_and_json_parsers_survive_seeded_mutations() {
    let corpus = [
        "p edge 3 2\ne 1 2 1.5\ne 2 3 -4\n",
        "p edge 4 0\n",
        "c comment\ne 1 4\n",
        r#"{"n":4,"edges":[{"u":0,"v":1,"weight":2.0}]}"#,
        r#"{"n":2,"edges":[]}"#,
    ];
    let alphabet: Vec<char> = "pen0123456789.-+ \n{}[]\":,abcdefNaN".chars().collect();
    let mut rng = FuzzRng::new(0x0000_f055_2026_u64);
    let cases = configured_cases(1_500);
    for _ in 0..cases {
        let mut input = corpus[rng.below(corpus.len())].to_string();
        let mutations = 1 + rng.below(8);
        for _ in 0..mutations {
            match rng.below(4) {
                0 if !input.is_empty() => {
                    let index = rng.below(input.len());
                    input.remove(index);
                }
                1 => {
                    let index = rng.below(input.len() + 1);
                    input.insert(index, alphabet[rng.below(alphabet.len())]);
                }
                2 if !input.is_empty() => {
                    let index = rng.below(input.len());
                    let replacement = alphabet[rng.below(alphabet.len())];
                    input.replace_range(index..=index, &replacement.to_string());
                }
                _ => {
                    let extra: String = (0..rng.below(16))
                        .map(|_| alphabet[rng.below(alphabet.len())])
                        .collect();
                    input.push_str(&extra);
                }
            }
        }

        if let Ok(graph) = Graph::from_dimacs_str(&input) {
            graph.validate().expect("parsed DIMACS graph must validate");
        }
        if let Ok(graph) = serde_json::from_str::<Graph>(&input) {
            graph.validate().expect("parsed JSON graph must validate");
        }
    }
}

#[test]
fn fallible_graph_construction_rejects_or_returns_valid_graphs() {
    let mut rng = FuzzRng::new(0x1234_5678_9abc_def0);
    for _ in 0..configured_cases(500) {
        let n = rng.below(10);
        let edge_count = rng.below(20);
        let edges: Vec<Edge> = (0..edge_count)
            .map(|_| {
                let u = rng.below(n + 3);
                let v = rng.below(n + 3);
                let weight = rng.coin(50).then(|| (rng.below(200) as f64 - 100.0) / 4.0);
                Edge::new(u, v, weight)
            })
            .collect();
        let result = Graph::try_from_edges(n, edges);
        match result {
            Ok(graph) => graph.validate().expect("constructed graph must validate"),
            Err(error) => assert!(!error.to_string().is_empty()),
        }
    }
}

#[test]
fn cardinality_and_weighted_solvers_survive_seeded_random_graphs() {
    let mut rng = FuzzRng::new(0xfeed_beef_2026_u64);
    for case in 0..configured_cases(80) {
        let n = rng.below(15);
        let density = rng.below(101);
        let weighted = rng.coin(50);
        let mut edges = Vec::new();
        for u in 0..n {
            for v in (u + 1)..n {
                if rng.coin(density) {
                    let weight = weighted.then(|| ((rng.next_u64() % 129) as f64 - 64.0) / 4.0);
                    edges.push(Edge::new(u, v, weight));
                }
            }
        }
        let graph = Graph::from_edges(n, edges);
        graph.validate().expect("generated graph must validate");

        let mut expected_cardinality = None;
        for solver in GENERAL_CARDINALITY_SOLVERS {
            let result = (solver.solve)(&graph)
                .unwrap_or_else(|error| panic!("case {case}, {}: {error}", solver.name));
            result
                .validate(&graph)
                .unwrap_or_else(|error| panic!("case {case}, {}: {error}", solver.name));
            let expected = *expected_cardinality.get_or_insert(result.edges.len());
            assert_eq!(
                result.edges.len(),
                expected,
                "case {case}, solver {}",
                solver.name
            );
        }

        let mut mv = MicaliVazirani::new(&graph);
        match mv.max_cardinality_matching(&graph) {
            Ok(result) => {
                result.validate(&graph).unwrap_or_else(|error| {
                    panic!("case {case}, micali-vazirani returned invalid result: {error}")
                });
                assert_eq!(
                    result.edges.len(),
                    expected_cardinality.unwrap_or(0),
                    "case {case}: MV cardinality differs"
                );
            }
            Err(error) => {
                assert!(!error.to_string().is_empty());
            }
        }

        if graph.n.is_multiple_of(2) {
            let mut expected_weight = None;
            let mut rejected = false;
            for solver in WEIGHTED_SOLVERS {
                match (solver.solve)(&graph) {
                    Ok(result) => {
                        result.validate(&graph).unwrap_or_else(|error| {
                            panic!("case {case}, {}: invalid result: {error}", solver.name)
                        });
                        assert!(result.is_perfect, "case {case}, {}", solver.name);
                        let expected = *expected_weight.get_or_insert(result.total_weight);
                        let tolerance =
                            1e-9 * expected.abs().max(result.total_weight.abs()).max(1.0);
                        assert!(
                            (result.total_weight - expected).abs() <= tolerance,
                            "case {case}, {}: weight {} differs from {expected}",
                            solver.name,
                            result.total_weight
                        );
                    }
                    Err(error) => {
                        rejected = true;
                        assert!(
                            expected_weight.is_none(),
                            "case {case}, {}: rejected a graph another solver solved: {error}",
                            solver.name
                        );
                        assert!(!error.to_string().is_empty());
                    }
                }
            }
            assert!(
                !(rejected && expected_weight.is_some()),
                "case {case}: weighted solvers disagreed on feasibility"
            );
        }
    }
}

#[test]
fn seeded_generators_match_density_contract() {
    let mut rng = FuzzRng::new(0x5eed_2026_u64);
    for _ in 0..configured_cases(120) {
        let n = rng.below(12);
        let density = rng.below(101) as f64 / 100.0;
        let seed = rng.next_u64();
        let graph = generator::random_graph_with_density_and_seed(n, density, (1.0, 2.0), seed);
        graph.validate().expect("generated graph must validate");
        let maximum_edges = n * n.saturating_sub(1) / 2;
        let expected = if density >= 0.99 {
            maximum_edges
        } else {
            (maximum_edges as f64 * density) as usize
        };
        assert_eq!(graph.edges.len(), expected);
    }
}
