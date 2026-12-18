use crate::config::{MjodConfig, config_file};
use anyhow::Result;
use clap::{Args, Subcommand};

#[derive(Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    command: ConfigCommand,
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Print one configuration value
    Get { key: String },
    /// Set a configuration value
    Set { key: String, value: String },
    /// Print all configuration values
    List,
    /// Restore the default configuration
    Reset,
}

pub fn run(args: ConfigArgs) -> Result<()> {
    match args.command {
        ConfigCommand::Get { key } => {
            let config = MjodConfig::load()?;
            println!("{}", config.value(&key)?);
        }
        ConfigCommand::Set { key, value } => {
            let mut config = MjodConfig::load()?;
            config.set_value(&key, &value)?;
            config.save()?;
            println!("Updated {key}");
        }
        ConfigCommand::List => {
            let config = MjodConfig::load()?;
            for key in [
                "mods_dir",
                "game_exe",
                "default_bevy_version",
                "auto_deploy",
            ] {
                println!("{key}={}", config.value(key)?);
            }
            println!("config_file={}", config_file()?.display());
        }
        ConfigCommand::Reset => {
            MjodConfig::default().save()?;
            println!("Configuration reset.");
        }
    }
    Ok(())
}
