use serde_json::json;
use swb::{Repository, hash::parse_official_deck_payload, validate_deck};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path=args.next().ok_or(
        "usage: swb DATABASE ppo|pfsp|inventory|reply|tactics|plans|reserve|three-predict|three-opening|three-samples|rules|catalog [SEED]|battle|opening|registry [DIR]|dump|card ID|deck URL|manifest URL|qr IMAGE|save URL DIR|save-qr IMAGE DIR|pool [CLASS]|ability KEY",
    )?;
    let repo = Repository::open(&path)?;
    let output = match args.next().as_deref() {
        Some("registry") => json!(
            swb::registry::load(std::path::Path::new(
                &args.next().unwrap_or_else(|| "data/decks".into())
            ))?
            .iter()
            .map(|d| d.manifest())
            .collect::<Vec<_>>()
        ),
        Some("catalog") => {
            let mut rng =
                swb::rng::Random::new(args.next().map(|x| x.parse()).transpose()?.unwrap_or(0));
            let catalog = swb::catalog::Catalog::new(
                &repo,
                &std::fs::read("data/reports/rule_coverage.json")?,
                Some(&std::fs::read(
                    "data/audits/training_catalog_exclusions.json",
                )?),
            )?;
            let samples = (1..=7)
                .map(|i| catalog.sample(i, &mut rng, 40, 3))
                .collect::<Result<Vec<_>, _>>()?;
            json!({"catalog":catalog,"samples":samples})
        }
        Some("rules") => {
            swb::rulebook::RuleBook::load(std::path::Path::new("data/rules"))?.report(&repo)
        }
        Some("three-predict") => swb::three::predict(&serde_json::from_reader(std::io::stdin())?)?,
        Some("three-opening") => {
            swb::three_opening::evaluate(&repo, &serde_json::from_reader(std::io::stdin())?)?
        }
        Some("three-samples") => {
            swb::sample::sample(&repo, &serde_json::from_reader(std::io::stdin())?)?
        }
        Some("plans") => swb::plans::evaluate(
            std::path::Path::new(&path),
            &serde_json::from_reader(std::io::stdin())?,
        )?,
        Some("reserve") => swb::reserve::evaluate(
            std::path::Path::new(&path),
            &serde_json::from_reader(std::io::stdin())?,
        )?,
        Some("tactics") => {
            swb::tactics::evaluate_request(&serde_json::from_reader(std::io::stdin())?)?
        }
        Some("inventory") => {
            let dir = std::path::Path::new("data/rules");
            let enabled = swb::rulebook::RuleBook::load(dir)?.eligible(&repo);
            swb::inventory::audit(dir, &enabled)?
        }
        Some("reply") => swb::reply::evaluate(
            std::path::Path::new(&path),
            &serde_json::from_reader(std::io::stdin())?,
        )?,
        Some("ppo") => swb::ppo::run(&repo, &serde_json::from_reader(std::io::stdin())?)?,
        Some("pfsp") => swb::pfsp::evaluate(&serde_json::from_reader(std::io::stdin())?)?,
        Some("battle-swb2") => {
            use std::io::Write;
            let mut rows = Vec::new();
            let frames = swb::opening::battle::replay_rows(
                &repo,
                serde_json::from_reader(std::io::stdin())?,
                Some(&mut rows),
            )?;
            let mut out = std::io::stdout().lock();
            writeln!(out, "{frames}")?;
            out.write_all(&rows)?;
            return Ok(());
        }
        Some("battle") => {
            swb::opening::battle::replay(&repo, serde_json::from_reader(std::io::stdin())?)?
        }
        Some("opening") => {
            let input: serde_json::Value = serde_json::from_reader(std::io::stdin())?;
            swb::opening::trace(
                &repo,
                input["seed"].as_u64().ok_or("missing seed")?,
                serde_json::from_value(input["classes"].clone())?,
                serde_json::from_value(input["decks"].clone())?,
            )?
        }
        Some("dump") => {
            json!({"cards":repo.all_cards().collect::<Vec<_>>(),"snapshot":repo.snapshot,"pool":repo.training_pool(None,None).iter().map(|c|c.card_id).collect::<Vec<_>>()})
        }
        Some("card") => json!(
            repo.get(args.next().ok_or("missing id")?.parse()?)
                .ok_or("unknown card")?
        ),
        Some("pool") => {
            json!(repo.training_pool(args.next().map(|x| x.parse()).transpose()?, None))
        }
        Some("ability") => {
            json!(repo.cards_with_ability(&args.next().ok_or("missing ability")?, false))
        }

        Some(cmd @ ("manifest" | "qr" | "save" | "save-qr")) => {
            let input = args.next().ok_or("missing URL or image")?;
            let payload = if cmd.ends_with("qr") {
                swb::qr::deck_payload(&std::fs::read(input)?)?
            } else {
                input
            };
            let dir = if cmd.starts_with("save") {
                Some(args.next().ok_or("missing destination directory")?)
            } else {
                None
            };
            let report = args
                .next()
                .unwrap_or_else(|| "data/reports/rule_coverage.json".into());
            let m = swb::audit::manifest(&repo, &payload, &std::fs::read(report)?)?;
            if let Some(dir) = dir {
                json!(swb::save::save(
                    m,
                    std::path::Path::new(&dir),
                    None,
                    None,
                    false
                )?)
            } else {
                m
            }
        }
        Some("deck") => {
            let d = parse_official_deck_payload(&args.next().ok_or("missing payload")?)?;
            let cards = d
                .card_ids
                .iter()
                .map(|id| repo.get(*id).ok_or_else(|| format!("unknown card {id}")))
                .collect::<Result<Vec<_>, _>>()?;
            let issue = validate_deck(&cards, d.class_id, 0).err();
            json!({"deck":d,"content_sha256":d.content_sha256(),"validation_error":issue})
        }
        _ => {
            return Err(
                "expected a command such as rules, battle, catalog, three-predict, three-opening, three-samples, tactics, plans, reserve, opening, registry, dump, card, pool, ability, deck, manifest, qr, save or save-qr"
                    .into(),
            );
        }
    };
    println!("{output}");
    Ok(())
}
