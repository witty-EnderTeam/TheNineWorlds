mod commands;
mod config;
mod manifest;
mod profiles;
mod util;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "mjod",
    about = "Create, build, package, and manage TheNineWorlds mods"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Interactively scaffold a mod project
    New(commands::new::NewArgs),
    /// Build and package the current mod
    Build(commands::build::BuildArgs),
    /// Package an already-built mod DLL
    Pack(commands::pack::PackArgs),
    /// Build/deploy a mod and launch TheNineWorlds
    Run(commands::run::RunArgs),
    /// Manage local TheNineWorlds mod SDK metadata
    Sdk(commands::sdk::SdkArgs),
    /// Read and update mjod configuration
    Config(commands::config::ConfigArgs),
    /// Inspect local mod archives
    Index(commands::index::IndexArgs),
    /// Manage saved mod project profiles
    Profile(commands::profile::ProfileArgs),
    /// Extract a .mjod mod archive to a directory
    Extract(commands::extract::ExtractArgs),
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Commands::New(args) => commands::new::run(args),
        Commands::Build(args) => commands::build::run(args),
        Commands::Pack(args) => commands::pack::run(args),
        Commands::Run(args) => commands::run::run(args),
        Commands::Sdk(args) => commands::sdk::run(args),
        Commands::Config(args) => commands::config::run(args),
        Commands::Index(args) => commands::index::run(args),
        Commands::Profile(args) => commands::profile::run(args),
        Commands::Extract(args) => commands::extract::run(args),
    }
}
