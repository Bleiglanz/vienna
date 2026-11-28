#![allow(clippy::print_stdout)]
//! `cargo xtask bake [routing|tiles|districts|all]` and `cargo xtask scenario-report`.

mod bake_districts;
mod bake_routing;
mod bake_tiles;
mod report;
mod util;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Build the offline assets under `baked/`.
    Bake {
        #[arg(value_enum, default_value_t = What::All)]
        what: What,
    },
    /// Probe the download hosts.
    Probe,
    /// Baseline vs. engines for all scenarios.
    ScenarioReport {
        #[arg(long, default_value_t = 10)]
        seconds: u64,
        #[arg(long, default_value_t = 1)]
        runs: usize,
        #[arg(long)]
        scenario: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
enum What {
    Routing,
    Tiles,
    Districts,
    All,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Bake { what } => {
            if matches!(what, What::Routing | What::All) {
                println!("== bake routing");
                bake_routing::run()?;
            }
            if matches!(what, What::Tiles | What::All) {
                println!("== bake tiles");
                if let Err(e) = bake_tiles::run_tiles() {
                    println!("  tiles bake failed: {e:#} (fallback S3b: plain background)");
                }
            }
            if matches!(what, What::Districts | What::All) {
                println!("== bake districts");
                if let Err(e) = bake_districts::run_districts() {
                    println!("  districts bake failed: {e:#} (fallback S3: district_of returns 0)");
                }
            }
            Ok(())
        }
        Cmd::ScenarioReport {
            seconds,
            runs,
            scenario,
        } => report::run(seconds, runs, scenario.as_deref()),
        Cmd::Probe => {
            for u in [
                "https://crates.io",
                "https://registry.npmjs.org",
                "https://download.geofabrik.de",
                "https://build.protomaps.com",
                "https://github.com",
                "https://data.wien.gv.at",
            ] {
                println!("{u}: {:?}", util::probe(u));
            }
            Ok(())
        }
    }
}

/// Engines besides `local-search` (vrp-core from S9).
fn extra_engines() -> Vec<Box<dyn vrp_domain::VrpSolver>> {
    vec![Box::new(vrp_engine_core::VrpCoreSolver {
        threads: 2,
        mid_shift: true,
    })]
}
