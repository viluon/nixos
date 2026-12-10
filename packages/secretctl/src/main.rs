mod secrets;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Onboard {
        device: String,
        public_key: PathBuf,
        scopes: Vec<String>,
    },
    Offboard,
    Edit {
        scope: String,
        name: String,
    },
    Add {
        scope: String,
        name: String,
    },
    Remove,
    Check,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Onboard {
            device,
            public_key,
            scopes,
        } => secrets::onboard(&device, &public_key, &scopes),
        Command::Offboard => secrets::offboard(),
        Command::Edit { scope, name } => secrets::edit(&scope, &name),
        Command::Add { scope, name } => secrets::add(&scope, &name),
        Command::Remove => secrets::remove(),
        Command::Check => secrets::check(),
    }
}
