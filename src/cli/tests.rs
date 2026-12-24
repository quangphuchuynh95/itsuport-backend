use clap::CommandFactory;

use super::*;

#[test]
fn definition_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn config_flag_works_after_the_subcommand() -> anyhow::Result<()> {
    let cli = Cli::try_parse_from(["app", "config", "check", "--config", "x.toml"])?;
    assert_eq!(cli.config, Some(PathBuf::from("x.toml")));
    assert!(matches!(
        cli.command,
        Command::Config {
            action: ConfigAction::Check
        }
    ));
    Ok(())
}
