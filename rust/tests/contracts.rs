use swb::{Origin, Repository, validate_deck};
fn repo() -> Repository {
    Repository::open("../data/cards.sqlite3").unwrap()
}
#[test]
fn validation_order() {
    let repo = repo();
    let c = repo
        .all_cards()
        .find(|c| c.initial_eligible() && c.class_id == 1)
        .unwrap();
    let valid = [c; 40];
    assert!(validate_deck(&valid, 1, 0).is_ok());
    assert!(
        validate_deck(&valid[..39], 1, 0)
            .unwrap_err()
            .contains("exactly 40")
    );
    assert!(
        validate_deck(&valid, 2, 0)
            .unwrap_err()
            .contains("off-class")
    );
    assert!(validate_deck(&[], 0, 0).unwrap_err().contains("class_id"));
    let mut token = c.clone();
    token.card_set_id = 90000;
    assert!(
        validate_deck(&[&token], 1, 0)
            .unwrap_err()
            .contains("non-collectible")
    );
    assert_eq!(token.added_origin(), Origin::Token);
    assert!(Origin::Transformed.derived());
    assert!(!Origin::Transformed.generated());
    assert!(!Origin::Returned.derived());
}
#[test]
fn report_guard() {
    let repo = repo();
    let tokens = (1..=40)
        .map(|id| swb::hash::encode_card_id(id).unwrap())
        .collect::<Vec<_>>()
        .join(".");
    let payload = format!("1.1.{tokens}");
    assert!(
        swb::audit::manifest(
            &repo,
            &payload,
            br#"{"classifications":{},"generated_from":{"source_snapshot":{"card_count":-1}}}"#
        )
        .unwrap_err()
        .contains("mismatch")
    );
    let m = swb::audit::manifest(&repo, &payload, br#"{"classifications":{}}"#).unwrap();
    assert_eq!(m["validation"]["trainable"], false);
    assert_eq!(m["validation"]["issues"][0], "missing_card:1");
}
