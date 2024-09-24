use clap::Parser;
use sea_orm_cli::MigrateSubcommands;

#[derive(Parser)]
#[command(version)]
pub struct Cli {
    #[arg(short = 'v', long, global = true, help = "Show debug messages")]
    pub verbose: bool,

    #[arg(
        global = true,
        short = 'u',
        long,
        env = "DATABASE_URL",
        help = "Database URL"
    )]
    pub database_url: Option<String>,

    #[command(subcommand)]
    pub command: Option<MigrateSubcommands>,
}
