//! Interactive REPL for loading graphs and running matching solvers.

use anyhow::Result;
use blossom_study::{
    algorithms::{
        MatchingSolver, find_general_cardinality_solver, find_micali_vazirani_solver,
        find_weighted_solver,
    },
    graph,
};
use rustyline::DefaultEditor;

use super::args::{Algorithm, WeightedAlgorithm};
use super::{load_graph, print_matching_result};

pub(crate) fn run_repl(initial_load: Option<String>, initial_algorithm: Algorithm) -> Result<()> {
    let mut rl = DefaultEditor::new()?;
    let mut graph: Option<graph::Graph> = None;
    let mut last_result: Option<blossom_study::algorithms::MatchingResult> = None;
    let mut current_algorithm = initial_algorithm;

    if let Some(path) = initial_load {
        match load_graph(&path) {
            Ok(g) => {
                println!("Loaded graph: {} vertices, {} edges", g.n, g.edges.len());
                graph = Some(g);
            }
            Err(e) => println!("Failed to load graph: {}", e),
        }
    }

    println!("Blossom Algorithm REPL");
    println!(
        "Commands: load <file>, max, min, graph, edges, result, save <file>, algo <name>, quit"
    );
    println!(
        "Cardinality algorithms: fast_blossom, gabow-heuristic (alias: gabow), gabow_weighted_approach, mehlhorn_nobahari, micali_vazirani (experimental)"
    );
    println!("File formats: JSON (.json), DIMACS (.dimacs, .dat, .txt)");
    println!();

    loop {
        let readline = rl.readline("blossom> ");
        match readline {
            Ok(line) => {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                rl.add_history_entry(line)?;

                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.is_empty() {
                    continue;
                }

                match parts[0] {
                    "algo" | "algorithm" => {
                        if parts.len() < 2 {
                            println!(
                                "Usage: algo <fast_blossom|gabow-heuristic|gabow_weighted_approach|mehlhorn_nobahari|micali_vazirani>"
                            );
                            println!("Current: {:?}", current_algorithm);
                            continue;
                        }
                        let candidate =
                            if let Some(descriptor) = find_general_cardinality_solver(parts[1]) {
                                Algorithm::from_canonical_name(descriptor.name)
                            } else if find_micali_vazirani_solver(parts[1]).is_some() {
                                Some(Algorithm::MicaliVazirani)
                            } else {
                                None
                            };
                        let Some(algorithm) = candidate else {
                            println!(
                                "Unknown algorithm: {}. Use 'fast_blossom', 'gabow-heuristic', 'gabow_weighted_approach', 'mehlhorn_nobahari', or 'micali_vazirani'",
                                parts[1]
                            );
                            continue;
                        };
                        current_algorithm = algorithm;
                        println!("Algorithm set to: {:?}", current_algorithm);
                        if current_algorithm.is_experimental() {
                            println!(
                                "Warning: this experimental solver may return an error and is excluded from generic benchmarks."
                            );
                        }
                    }
                    "load" => {
                        if parts.len() < 2 {
                            println!("Usage: load <file>");
                            continue;
                        }
                        match load_graph(parts[1]) {
                            Ok(g) => {
                                println!("Loaded: {} vertices, {} edges", g.n, g.edges.len());
                                graph = Some(g);
                            }
                            Err(e) => println!("Error: {}", e),
                        }
                    }
                    "max" => {
                        if let Some(ref g) = graph {
                            match current_algorithm.max_cardinality(g) {
                                Ok(result) => {
                                    print_matching_result(&result, None, true)?;
                                    last_result = Some(result);
                                }
                                Err(error) => println!("Error: {error}"),
                            }
                        } else {
                            println!("No graph loaded. Use 'load <file>' first.");
                        }
                    }
                    "min" => {
                        if let Some(ref g) = graph {
                            let solver = match parts.get(1) {
                                None => WeightedAlgorithm::PrimalDual.descriptor(),
                                Some(name) => match find_weighted_solver(name) {
                                    Some(descriptor) => descriptor,
                                    None => {
                                        println!(
                                            "Unknown weighted solver: {name}. Use 'primal-dual', 'blossom-engine', 'sparse-blossom', or 'duan-scaling'"
                                        );
                                        continue;
                                    }
                                },
                            };
                            match MatchingSolver::solve(solver, g) {
                                Ok(result) => {
                                    print_matching_result(&result, None, true)?;
                                    last_result = Some(result);
                                }
                                Err(e) => println!("Error: {}", e),
                            }
                        } else {
                            println!("No graph loaded. Use 'load <file>' first.");
                        }
                    }
                    "graph" => {
                        if let Some(ref g) = graph {
                            println!("Graph: {} vertices, {} edges", g.n, g.edges.len());
                            if g.n <= 20 {
                                for e in &g.edges {
                                    if let Some(w) = e.weight {
                                        println!("  {} - {} (weight: {})", e.u, e.v, w);
                                    } else {
                                        println!("  {} - {}", e.u, e.v);
                                    }
                                }
                            }
                        } else {
                            println!("No graph loaded.");
                        }
                    }
                    "edges" => {
                        if let Some(ref g) = graph {
                            println!("{} edges:", g.edges.len());
                            for (i, e) in g.edges.iter().enumerate() {
                                if let Some(w) = e.weight {
                                    println!("  [{}] {} - {} (w={})", i, e.u, e.v, w);
                                } else {
                                    println!("  [{}] {} - {}", i, e.u, e.v);
                                }
                            }
                        } else {
                            println!("No graph loaded.");
                        }
                    }
                    "result" => {
                        if let Some(ref r) = last_result {
                            print_matching_result(r, None, true)?;
                        } else {
                            println!("No result available. Run 'max' or 'min' first.");
                        }
                    }
                    "save" => {
                        if parts.len() < 2 {
                            println!("Usage: save <file>");
                            continue;
                        }
                        if let Some(ref g) = graph {
                            let ext = std::path::Path::new(parts[1])
                                .extension()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_lowercase();
                            match ext.as_str() {
                                "json" => g.to_json_file(parts[1])?,
                                "dimacs" | "dat" | "txt" => g.to_dimacs_file(parts[1])?,
                                _ => g.to_json_file(parts[1])?,
                            }
                            println!("Saved to {}", parts[1]);
                        } else if let Some(ref r) = last_result {
                            std::fs::write(parts[1], serde_json::to_string_pretty(r)?)?;
                            println!("Saved result to {}", parts[1]);
                        } else {
                            println!("Nothing to save.");
                        }
                    }
                    "quit" | "exit" => {
                        println!("Goodbye!");
                        break;
                    }
                    "help" => {
                        println!("Commands:");
                        println!("  load <file>     - Load graph from JSON or DIMACS file");
                        println!("  max             - Run maximum cardinality matching");
                        println!(
                            "  min [solver]    - Run a weighted solver (see README for names and status)"
                        );
                        println!("  graph           - Show loaded graph info");
                        println!("  edges           - List all edges");
                        println!("  result          - Show last matching result");
                        println!(
                            "  save <file>     - Save graph (.json/.dimacs) or result (.json)"
                        );
                        println!("  quit / exit     - Exit REPL");
                        println!("  help            - Show this help");
                    }
                    _ => {
                        println!("Unknown command: {}. Type 'help' for commands.", parts[0]);
                    }
                }
            }
            Err(rustyline::error::ReadlineError::Interrupted) => {
                println!("Interrupted. Use 'quit' to exit.");
            }
            Err(rustyline::error::ReadlineError::Eof) => {
                println!("Goodbye!");
                break;
            }
            Err(e) => {
                println!("Error: {:?}", e);
                break;
            }
        }
    }
    Ok(())
}
