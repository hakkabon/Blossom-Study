//! Command-line interface and REPL for the matching-algorithm study.

mod args;
mod benchmark;
mod repl;

use anyhow::{Context, Result};
pub(crate) use args::{Cli, Commands, GraphType};
use blossom_study::{algorithms, graph};
use clap::Parser;

/// Parse command-line arguments and run the selected command.
pub fn run() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::MaxCardinality { input, output } => {
            let graph = load_graph(&input)?;
            if cli.algorithm.is_experimental() {
                eprintln!(
                    "Warning: Micali–Vazirani is experimental, its completeness is unestablished, and its recursive searches are bounded; it may return an error."
                );
            }
            let result = cli.algorithm.max_cardinality(&graph)?;
            print_matching_result(&result, output.as_deref(), false)?;
        }
        Commands::MinWeightPerfect {
            input,
            output,
            solver,
        } => {
            let graph = load_graph(&input)?;
            let result = solver.min_weight_perfect(&graph)?;
            print_matching_result(&result, output.as_deref(), false)?;
        }
        Commands::Generate {
            n,
            m,
            output,
            graph_type,
            seed,
        } => {
            let graph = generate_graph(n, m, graph_type, seed)?;
            graph.to_json_file(&output)?;
            println!(
                "Generated graph with {} vertices and {} edges",
                graph.n,
                graph.edges.len()
            );
        }
        Commands::Bench { config, output } => {
            benchmark::run_benchmarks(config, &output)?;
        }
        Commands::Repl { load } => {
            repl::run_repl(load, cli.algorithm)?;
        }
    }
    Ok(())
}

fn generate_graph(
    n: usize,
    m: f64,
    graph_type: GraphType,
    seed: Option<u64>,
) -> Result<graph::Graph> {
    let weight_range = (1.0, 100.0);
    match graph_type {
        GraphType::Complete => Ok(match seed {
            Some(seed) => graph::generator::complete_graph_with_seed(n, weight_range, seed),
            None => graph::generator::complete_graph(n, weight_range),
        }),
        GraphType::Sparse => {
            if !m.is_finite() || m < 0.0 || m.fract() != 0.0 || m >= usize::MAX as f64 {
                anyhow::bail!(
                    "Invalid edge count m={m} for sparse graph: expected a non-negative integer representable as usize"
                );
            }
            let edge_count = m as usize;
            Ok(match seed {
                Some(seed) => {
                    graph::generator::random_sparse_with_seed(n, edge_count, weight_range, seed)
                }
                None => graph::generator::random_sparse(n, edge_count, weight_range),
            })
        }
        GraphType::Grid => {
            let rows = ((n as f64).sqrt() as usize).max(1);
            let cols = n.div_ceil(rows);
            Ok(match seed {
                Some(seed) => {
                    graph::generator::grid_graph_with_seed(rows, cols, weight_range, seed)
                }
                None => graph::generator::grid_graph(rows, cols, weight_range),
            })
        }
    }
}

pub(crate) fn load_graph(path: &str) -> Result<graph::Graph> {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "json" => graph::Graph::from_json_file(path).map_err(anyhow::Error::from),
        "dimacs" | "dat" | "txt" => {
            graph::Graph::from_dimacs_file(path).map_err(anyhow::Error::from)
        }
        _ => graph::Graph::from_json_file(path)
            .or_else(|_| graph::Graph::from_dimacs_file(path))
            .with_context(|| format!("Failed to parse graph from '{}'", path)),
    }
}

pub(crate) fn print_matching_result(
    result: &algorithms::MatchingResult,
    output: Option<&str>,
    compact: bool,
) -> Result<()> {
    if compact {
        println!("=== Matching Result ===");
        println!("  size:         {}", result.edges.len());
        println!("  weight:       {:.6}", result.total_weight);
        println!("  perfect:      {}", result.is_perfect);
        println!("  iterations:   {}", result.metadata.iterations);
        println!(
            "  blossoms:     created={}, expanded={}",
            result.metadata.blossoms_created, result.metadata.blossoms_expanded
        );
        println!("  dual_updates: {}", result.metadata.dual_updates);
        println!("  time:         {:.3} ms", result.metadata.runtime_ms);
        if !result.edges.is_empty() {
            print!("  edges:        ");
            for (i, &e) in result.edges.iter().enumerate() {
                if i > 0 {
                    print!(" ");
                }
                print!("{}", e);
            }
            println!();
        }
        println!();
    } else {
        print!("{result}");
    }

    if let Some(out) = output {
        std::fs::write(out, serde_json::to_string_pretty(result)?)?;
    }
    Ok(())
}
