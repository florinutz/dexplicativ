pub mod lookup;
pub mod reset;
pub mod sync;
pub mod update;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "dex",
    version,
    about = "Offline Romanian dictionary",
    long_about = "Offline Romanian dictionary powered by dexonline.ro data.\n\nLook up any Romanian word with instant results, diacritics-transparent search,\nand colored terminal output. Run `dex update` to download the dictionary first."
)]
pub struct Cli {
    /// Word to look up
    #[arg(value_name = "WORD")]
    pub word: Option<String>,

    /// Output as JSON
    #[arg(long)]
    pub json: bool,

    /// Show synonyms
    #[arg(long)]
    pub synonyms: bool,

    /// Show antonyms
    #[arg(long)]
    pub antonyms: bool,

    /// Show word family
    #[arg(long)]
    pub family: bool,

    /// Filter by dictionary source (e.g., DEX, NODEX)
    #[arg(long)]
    pub source: Option<String>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Download and import dictionary data
    Update {
        /// Path to a local MySQL dump file instead of downloading
        #[arg(long)]
        file: Option<String>,
    },
    /// Remove local database (re-run `dex update` to rebuild)
    Reset {
        /// Skip confirmation prompt
        #[arg(long)]
        force: bool,
    },
    /// Incremental update via XML v5 feed
    Sync {
        /// Force full sync (ignore last sync date)
        #[arg(long)]
        full: bool,
    },
    /// Generate shell completions
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

pub async fn dispatch(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match &cli.command {
        Some(Commands::Update { file }) => {
            update::run(file.as_deref()).await?;
        }
        Some(Commands::Sync { full }) => {
            sync::run(*full).await?;
        }
        Some(Commands::Reset { force }) => {
            reset::run(*force)?;
        }
        Some(Commands::Completions { shell }) => {
            let mut cmd = <Cli as clap::CommandFactory>::command();
            clap_complete::generate(*shell, &mut cmd, "dex", &mut std::io::stdout());
        }
        None => {
            if let Some(word) = &cli.word {
                lookup::run(word, &cli).await?;
            } else {
                <Cli as clap::CommandFactory>::command().print_help()?;
                println!();
            }
        }
    }
    Ok(())
}
