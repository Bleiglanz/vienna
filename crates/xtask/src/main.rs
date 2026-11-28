#![allow(clippy::print_stdout)]
//! `cargo xtask bake [routing|tiles|districts|all]` and `cargo xtask scenario-report`.

mod bake_routing;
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
                bake_routing::run()?;
            }
            Ok(())
        }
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
