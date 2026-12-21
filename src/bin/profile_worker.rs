//! One solver invocation per process for peak-RSS profiling.
//!
//! The Python driver creates the graph and measures the child process. This
//! worker keeps dispatch, result validation, and JSON output identical across
//! solvers, including the bipartite and experimental tracks.

use anyhow::{Context, Result, bail};
use blossom_study::{
    algorithms::{
        MatchingSolver, find_bipartite_solver, find_general_cardinality_solver,
        find_micali_vazirani_solver, find_weighted_solver,
    },
    graph::Graph,
};
use clap::Parser;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    solver: String,
    #[arg(long)]
    input: String,
    #[arg(long)]
    output: String,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let graph = Graph::from_json_file(&args.input)
        .with_context(|| format!("could not read graph {}", args.input))?;
    let result: blossom_study::MatchingResult =
        if let Some(solver) = find_general_cardinality_solver(&args.solver) {
            MatchingSolver::solve(solver, &graph)?
        } else if let Some(solver) = find_micali_vazirani_solver(&args.solver) {
            MatchingSolver::solve(solver, &graph)?
        } else if let Some(solver) = find_weighted_solver(&args.solver) {
            MatchingSolver::solve(solver, &graph)?
        } else if let Some(solver) = find_bipartite_solver(&args.solver) {
            solver.solve(&graph, graph.n / 2)?
        } else {
            bail!("unknown profiler solver {}", args.solver);
        };
    result.validate(&graph)?;
    std::fs::write(&args.output, serde_json::to_vec(&result)?)
        .with_context(|| format!("could not write result {}", args.output))?;
    Ok(())
}
