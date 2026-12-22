use clap::Parser;
use std::path::PathBuf;
#[derive(Parser)]
/// Rebuild the card tables in a single transaction. Existing source history is retained.
struct Args {
    #[arg(long, default_value = "shadowverse_cards.json")]
    source: PathBuf,
    #[arg(long, default_value = "data/cards.sqlite3")]
    database: PathBuf,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a = Args::parse();
    let count = swb::import::import_cards(&a.source, &a.database)?;
    println!("Imported {count} cards into {}", a.database.display());
    Ok(())
}
