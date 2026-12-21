//! Configurable CLI benchmark runner built on the shared solver registry.

use anyhow::{Context, Result};
use blossom_study::{
    algorithms::{
        MatchingProblem, MatchingSolver, SolverDescriptor, find_general_cardinality_solver,
        find_micali_vazirani_solver, find_weighted_solver,
    },
    benchmark::{BENCHMARK_RESULT_SCHEMA_VERSION, BenchConfig},
    graph::{self, generator},
};
use rand::{SeedableRng, rngs::StdRng};

pub(crate) fn run_benchmarks(config_path: Option<String>, output_dir: &str) -> Result<()> {
    let config = if let Some(ref path) = config_path {
        let content = std::fs::read_to_string(path)
            .with_context(|| format!("Could not read config file '{}'", path))?;
        serde_json::from_str(&content)
            .with_context(|| format!("Could not parse config file '{}'", path))?
    } else {
        BenchConfig::default()
    };

    validate_benchmark_config(&config)?;

    println!("Running Blossom Benchmark Suite");
    println!("Output directory: {}", output_dir);
    println!("Graph sizes: {:?}", config.graph_sizes);
    println!("Densities: {:?}", config.densities);
    println!("Weight ranges: {:?}", config.weight_ranges);
    println!("Runs per configuration: {}", config.runs_per_config);
    println!("Graph seed: {}", config.seed);
    println!("Algorithms: {:?}", config.algorithms);
    println!();

    std::fs::create_dir_all(output_dir)?;

    println!(
        "{:<24} | {:<18} | {:>5} | {:>12} | {:>6} | {:>8} | {:>10} | {:>8} | {:>10} | {:>8}",
        "Problem",
        "Algorithm",
        "Run",
        "Weight range",
        "V",
        "E",
        "Weight",
        "Size",
        "Time (ms)",
        "Perfect"
    );
    println!(
        "{:-<24}-|-{:-<18}-|-{:-<5}-|-{:-<12}-|-{:-<6}-|-{:-<8}-|-{:-<10}-|-{:-<8}-|-{:-<10}-|-{:-<8}",
        "", "", "", "", "", "", "", "", "", ""
    );

    let mut records = Vec::new();
    let mut rng = StdRng::seed_from_u64(config.seed);

    for &n in &config.graph_sizes {
        for &density in &config.densities {
            for &(weight_min, weight_max) in &config.weight_ranges {
                for run in 0..config.runs_per_config {
                    let graph = generator::random_graph_with_density(
                        n,
                        density,
                        (weight_min, weight_max),
                        &mut rng,
                    );
                    let observed_weight_min = graph
                        .edges
                        .iter()
                        .map(graph::Edge::weight_or_one)
                        .reduce(f64::min);
                    let observed_weight_max = graph
                        .edges
                        .iter()
                        .map(graph::Edge::weight_or_one)
                        .reduce(f64::max);
                    let graph_signature = benchmark_graph_signature(&graph);
                    let mut expected_cardinality: Option<usize> = None;
                    let mut expected_weight: Option<f64> = None;
                    for algo_name in &config.algorithms {
                        let Some((solver, problem)) = resolve_benchmark_solver(algo_name)? else {
                            eprintln!(
                                "Skipping {algo_name}: Micali–Vazirani is experimental and excluded from the generic end-to-end benchmark."
                            );
                            continue;
                        };
                        let problem_label = problem.label();
                        let canonical_name = solver.name;
                        let result = MatchingSolver::solve(solver, &graph);

                        let res = match result {
                            Ok(result) => result,
                            Err(error) => {
                                eprintln!(
                                    "Skipping {algo_name} for n={n}, density={density}: {error}"
                                );
                                println!(
                                    "{:<24} | {:<18} | {:>5} | {:>5.1}..{:>5.1} | {:>6} | {:>8} | {:>10} | {:>8} | {:>10} | {:>8}",
                                    problem_label,
                                    canonical_name,
                                    run + 1,
                                    weight_min,
                                    weight_max,
                                    graph.n,
                                    graph.edges.len(),
                                    "-",
                                    "-",
                                    "-",
                                    "ERROR"
                                );
                                records.push(serde_json::json!({
                                    "schema_version": BENCHMARK_RESULT_SCHEMA_VERSION,
                                    "status": "error",
                                    "problem": problem_label,
                                    "algorithm": canonical_name,
                                    "n": graph.n,
                                    "m": graph.edges.len(),
                                    "density": density,
                                    "weight_range": [weight_min, weight_max],
                                    "observed_weight_min": observed_weight_min,
                                    "observed_weight_max": observed_weight_max,
                                    "graph_signature": graph_signature,
                                    "seed": config.seed,
                                    "run": run + 1,
                                    "error": error.to_string(),
                                }));
                                continue;
                            }
                        };
                        res.validate(&graph).map_err(|error| {
                            anyhow::anyhow!("{canonical_name} returned an invalid result: {error}")
                        })?;

                        match problem {
                            MatchingProblem::MaximumCardinality => match expected_cardinality {
                                Some(expected) if res.edges.len() != expected => anyhow::bail!(
                                    "{canonical_name} returned cardinality {}, but another selected cardinality solver returned {expected} for n={n}, density={density}",
                                    res.edges.len()
                                ),
                                None => expected_cardinality = Some(res.edges.len()),
                                _ => {}
                            },
                            MatchingProblem::MinimumWeightPerfect => match expected_weight {
                                Some(expected)
                                    if (res.total_weight - expected).abs()
                                        > 1e-9
                                            * expected
                                                .abs()
                                                .max(res.total_weight.abs())
                                                .max(1.0) =>
                                {
                                    anyhow::bail!(
                                        "{canonical_name} returned weight {}, but another selected weighted solver returned {expected} for n={n}, density={density}",
                                        res.total_weight
                                    )
                                }
                                None => expected_weight = Some(res.total_weight),
                                _ => {}
                            },
                        }

                        println!(
                            "{:<24} | {:<18} | {:>5} | {:>5.1}..{:>5.1} | {:>6} | {:>8} | {:>10.2} | {:>8} | {:>10.3} | {:>8}",
                            problem_label,
                            canonical_name,
                            run + 1,
                            weight_min,
                            weight_max,
                            graph.n,
                            graph.edges.len(),
                            res.total_weight,
                            res.edges.len(),
                            res.metadata.runtime_ms,
                            res.is_perfect
                        );

                        records.push(serde_json::json!({
                            "schema_version": BENCHMARK_RESULT_SCHEMA_VERSION,
                            "status": "ok",
                            "problem": problem_label,
                            "algorithm": canonical_name,
                            "n": graph.n,
                            "m": graph.edges.len(),
                            "density": density,
                            "weight_range": [weight_min, weight_max],
                            "observed_weight_min": observed_weight_min,
                            "observed_weight_max": observed_weight_max,
                            "graph_signature": graph_signature,
                            "seed": config.seed,
                            "run": run + 1,
                            "result": res,
                        }));
                    }
                }
            }
        }
    }

    let out_path = format!("{}/bench_results.json", output_dir);
    std::fs::write(&out_path, serde_json::to_string_pretty(&records)?)?;
    println!("\nWrote detailed benchmark data to {}", out_path);
    Ok(())
}

fn resolve_benchmark_solver(
    algo_name: &str,
) -> Result<Option<(&'static SolverDescriptor, MatchingProblem)>> {
    if find_micali_vazirani_solver(algo_name).is_some() {
        return Ok(None);
    }
    if let Some(solver) = find_general_cardinality_solver(algo_name) {
        return Ok(Some((solver, MatchingProblem::MaximumCardinality)));
    }
    if let Some(solver) = find_weighted_solver(algo_name) {
        return Ok(Some((solver, MatchingProblem::MinimumWeightPerfect)));
    }
    anyhow::bail!("Unknown benchmark algorithm '{algo_name}'")
}

fn validate_benchmark_config(config: &BenchConfig) -> Result<()> {
    if config.graph_sizes.is_empty() {
        anyhow::bail!("benchmark config must include at least one graph size");
    }
    if config.densities.is_empty() {
        anyhow::bail!("benchmark config must include at least one density");
    }
    if config.weight_ranges.is_empty() {
        anyhow::bail!("benchmark config must include at least one weight range");
    }
    if config.algorithms.is_empty() {
        anyhow::bail!("benchmark config must include at least one algorithm");
    }
    if config.runs_per_config == 0 {
        anyhow::bail!("runs_per_config must be greater than zero");
    }
    for &density in &config.densities {
        if !density.is_finite() || !(0.0..=1.0).contains(&density) {
            anyhow::bail!("benchmark density must be finite and in [0, 1], got {density}");
        }
    }
    for &(minimum, maximum) in &config.weight_ranges {
        if !minimum.is_finite() || !maximum.is_finite() || minimum >= maximum {
            anyhow::bail!(
                "benchmark weight ranges must have finite bounds with minimum < maximum, got [{minimum}, {maximum})"
            );
        }
    }
    Ok(())
}

fn benchmark_graph_signature(graph: &graph::Graph) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut mix = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(graph.n as u64);
    for edge in &graph.edges {
        mix(edge.u as u64);
        mix(edge.v as u64);
        mix(edge.weight_or_one().to_bits());
    }
    format!("{hash:016x}")
}
