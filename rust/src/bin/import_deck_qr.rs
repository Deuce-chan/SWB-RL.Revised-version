use clap::Parser;
use serde_json::{Value, json};
use std::{path::PathBuf, process::ExitCode};
use swb::{
    Repository,
    audit::manifest,
    qr::deck_payload,
    save::{save, validate_name},
};

/// Decode an official deck QR image and check eligibility against local rules.
#[derive(Parser)]
struct Args {
    image: PathBuf,
    #[arg(long, default_value = "data/cards.sqlite3")]
    database: PathBuf,
    #[arg(long, default_value = "data/reports/rule_coverage.json")]
    coverage_report: PathBuf,
    #[arg(long, default_value = "data/decks")]
    deck_directory: PathBuf,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    display_name: Option<String>,
    #[arg(long)]
    overwrite: bool,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    require_trainable: bool,
}
fn run(a: Args) -> Result<Value, Box<dyn std::error::Error>> {
    let repo = Repository::open(a.database)?;
    let payload = deck_payload(&std::fs::read(a.image)?)?;
    let mut m = manifest(&repo, &payload, &std::fs::read(a.coverage_report)?)?;
    if let Some(n) = a.name {
        validate_name(&n)?;
        m["name"] = n.into()
    }
    if let Some(d) = a.display_name {
        m["display_name"] = d.into()
    }
    if a.require_trainable && m["validation"]["trainable"] != true {
        let issues = m["validation"]["issues"]
            .as_array()
            .ok_or("missing issues")?;
        return Err(format!(
            "deck is not trainable: {}",
            issues
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        )
        .into());
    }
    let dest = if a.dry_run {
        None
    } else {
        Some(save(m.clone(), &a.deck_directory, None, None, a.overwrite)?)
    };
    Ok(json!({"ok":true,"saved_to":dest,"manifest":m}))
}
fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(v) => {
            println!("{v:#}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            let v = json!({"ok":false,"error":e.to_string()});
            println!("{v:#}");
            ExitCode::from(2)
        }
    }
}
