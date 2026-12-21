//! Command-line argument definitions and solver-name resolution.

use blossom_study::{
    algorithms::{
        MatchingError, MatchingResult, MatchingSolver, SolverDescriptor,
        find_general_cardinality_solver, find_micali_vazirani_solver, find_weighted_solver,
    },
    graph::Graph,
};
use clap::{Parser, Subcommand, ValueEnum};

/// Supported graph generator families.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum GraphType {
    /// Complete graph with random weights.
    Complete,
    /// Random simple graph with the requested edge count.
    Sparse,
    /// Rectangular grid graph whose dimensions approximate the vertex count.
    Grid,
}

/// General-graph cardinality solver selected on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Algorithm {
    /// Fast Blossom (DSU with timestamp LCA)
    FastBlossom,
    /// Experimental Micali–Vazirani track (may reject uncertified results)
    MicaliVazirani,
    /// Gabow-inspired heuristic; completeness and time bound are unproved
    #[value(name = "gabow-heuristic", alias = "gabow")]
    Gabow,
    /// Gabow's 2017 weighted matching approach to cardinality
    GabowWeightedApproach,
    /// Mehlhorn–Nobahari revision of Gabow's phased algorithm
    MehlhornNobahari,
}

impl Algorithm {
    /// Canonical registry name for this CLI choice.
    pub const fn canonical_name(self) -> &'static str {
        match self {
            Self::FastBlossom => "fast-blossom",
            Self::MicaliVazirani => "micali-vazirani",
            Self::Gabow => "gabow-heuristic",
            Self::GabowWeightedApproach => "gabow-weighted-approach",
            Self::MehlhornNobahari => "mehlhorn-nobahari",
        }
    }

    /// Resolve a registry canonical name back to a CLI choice.
    pub fn from_canonical_name(name: &str) -> Option<Self> {
        match name {
            "fast-blossom" => Some(Self::FastBlossom),
            "micali-vazirani" => Some(Self::MicaliVazirani),
            "gabow-heuristic" => Some(Self::Gabow),
            "gabow-weighted-approach" => Some(Self::GabowWeightedApproach),
            "mehlhorn-nobahari" => Some(Self::MehlhornNobahari),
            _ => None,
        }
    }

    /// Look up the descriptor backing this CLI choice.
    pub fn descriptor(self) -> &'static SolverDescriptor {
        let name = self.canonical_name();
        if self == Self::MicaliVazirani {
            find_micali_vazirani_solver(name).expect("Micali–Vazirani descriptor is registered")
        } else {
            find_general_cardinality_solver(name)
                .expect("general-cardinality descriptor is registered")
        }
    }

    /// True when this CLI choice is the experimental track.
    pub const fn is_experimental(self) -> bool {
        matches!(self, Self::MicaliVazirani)
    }

    /// Run the selected cardinality solver on `graph`.
    pub fn max_cardinality(&self, graph: &Graph) -> Result<MatchingResult, MatchingError> {
        MatchingSolver::solve(self.descriptor(), graph)
    }
}

/// General-graph weighted perfect-matching solver selected on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum WeightedAlgorithm {
    /// Existing dense-matrix primal-dual baseline
    PrimalDual,
    /// Independent Galil/Edmonds primal-dual implementation
    BlossomEngine,
    /// Sparse event-driven primal-dual implementation
    SparseBlossom,
    /// Duan–Pettie–Su scaling reference (integer edge weights)
    DuanScaling,
}

impl WeightedAlgorithm {
    /// Canonical registry name for this CLI choice.
    pub const fn canonical_name(self) -> &'static str {
        match self {
            Self::PrimalDual => "primal-dual",
            Self::BlossomEngine => "blossom-engine",
            Self::SparseBlossom => "sparse-blossom",
            Self::DuanScaling => "duan-scaling",
        }
    }

    /// Look up the descriptor backing this CLI choice.
    pub fn descriptor(self) -> &'static SolverDescriptor {
        find_weighted_solver(self.canonical_name()).expect("weighted descriptor is registered")
    }

    /// Run the selected weighted solver on `graph`.
    pub fn min_weight_perfect(&self, graph: &Graph) -> Result<MatchingResult, MatchingError> {
        MatchingSolver::solve(self.descriptor(), graph)
    }
}

fn parse_vertex_count(value: &str) -> Result<usize, String> {
    let parsed = value
        .parse::<usize>()
        .map_err(|_| format!("'{value}' is not a valid non-negative integer"))?;
    if parsed == 0 {
        return Err("number of vertices must be greater than zero".to_string());
    }
    Ok(parsed)
}

fn parse_finite_f64(value: &str) -> Result<f64, String> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| format!("'{value}' is not a valid number"))?;
    if !parsed.is_finite() {
        return Err(format!("'{value}' must be finite"));
    }
    Ok(parsed)
}

#[derive(Debug, Parser)]
#[command(name = "blossom_study")]
#[command(about = "Study and benchmark general-graph matching algorithms")]
#[command(version)]
pub struct Cli {
    /// Cardinality solver (weighted commands select their solver separately)
    #[arg(short, long, value_enum, default_value = "fast-blossom")]
    pub algorithm: Algorithm,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run maximum cardinality matching on a graph
    MaxCardinality {
        /// Input graph file (JSON or DIMACS format)
        #[arg(short, long)]
        input: String,
        /// Output results to file
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Run minimum weight perfect matching on a graph
    MinWeightPerfect {
        /// Input graph file (JSON or DIMACS format)
        #[arg(short, long)]
        input: String,
        /// Output results to file
        #[arg(short, long)]
        output: Option<String>,
        /// Weighted solver implementation
        #[arg(long, value_enum, default_value = "primal-dual")]
        solver: WeightedAlgorithm,
    },
    /// Generate random test graphs
    Generate {
        /// Number of vertices
        #[arg(short, long, value_parser = parse_vertex_count, default_value = "20")]
        n: usize,
        /// Number of edges (for sparse) or density (for dense)
        #[arg(
            short,
            long,
            default_value = "1.0",
            value_parser = parse_finite_f64,
            allow_hyphen_values = true
        )]
        m: f64,
        /// Output file
        #[arg(short, long)]
        output: String,
        /// Graph type: complete, sparse, grid
        #[arg(short = 't', long = "type", value_enum, default_value = "complete")]
        graph_type: GraphType,
        /// Seed for reproducible graph weights and sparse edge selection
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Run benchmarks
    Bench {
        /// Config file
        #[arg(short, long)]
        config: Option<String>,
        /// Output directory for results
        #[arg(short, long, default_value = "bench_results")]
        output: String,
    },
    /// Interactive REPL for matching algorithms
    Repl {
        /// Initial graph file to load (JSON or DIMACS)
        #[arg(short, long)]
        load: Option<String>,
    },
}
