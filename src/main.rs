use clap::Parser;
use dexplicativ::cli::{self, Cli};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    if let Err(e) = cli::dispatch(cli).await {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
