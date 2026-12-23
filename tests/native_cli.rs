//! Run from SWB-RL with cargo test --manifest-path rust/Cargo.toml --test native_cli.
use rusqlite::Connection;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn command(exe: &str) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap());
    cmd
}

#[test]
fn incomplete_replay_rejected_before_launch() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("seeds.json"), b"[]").unwrap();
    let out = command(env!("CARGO_BIN_EXE_replay_check"))
        .arg("--fixtures")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("expected 468 cases"));
}

#[test]
fn batch_recycles_partial_worker_groups() {
    let out = command(env!("CARGO_BIN_EXE_batch_check"))
        .args([
            "--worker",
            env!("CARGO_BIN_EXE_v1_batch"),
            "--games",
            "17",
            "--rounds",
            "3",
            "--workers",
            "1",
            "4",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let rows: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["games"], 51);
    assert_eq!(rows[0]["sha256"], rows[1]["sha256"]);
    assert_eq!(rows[0]["steps"], rows[1]["steps"]);
    assert!(rows[0]["steps"].as_u64().unwrap() > 51);
}

#[test]
fn import_integrity_rollback_and_history() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("cards.db");
    let source = tmp.path().join("fixture.json");
    let mut cmd = command(env!("CARGO_BIN_EXE_import_cards"));
    cmd.arg("--database").arg(&db);
    assert!(cmd.status().unwrap().success());
    let cards: Vec<Value> =
        serde_json::from_slice(&fs::read("../shadowverse_cards.json").unwrap()).unwrap();
    let conn = Connection::open(&db).unwrap();
    let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, usize>(0)).unwrap();
    let text = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(text("pragma integrity_check"), "ok");
    assert_eq!(count("select count(*) from pragma_foreign_key_check"), 0);
    for table in ["card_names", "card_localizations"] {
        assert_eq!(
            count(&format!("select count(*) from {table}")),
            cards.len() * 5
        );
    }
    assert_eq!(count("select count(*) from cards"), cards.len());
    assert_eq!(
        count("select count(*) from cards where type_id=1 and attack is null"),
        0
    );
    assert_eq!(count("select count(*) from abilities"), 34);
    assert!(count("select count(*) from card_abilities") > 0);
    assert_eq!(
        count(
            "select count(*) from card_abilities where ability_keyword in ('妖精','骑士','铁甲骑士')"
        ),
        0
    );
    conn.execute("insert into source_imports(source_url,fetched_at,sha256,card_count) values ('fixture','today','hash',1)",[]).unwrap();
    let mut card = cards[0].clone();
    card["flavor_jpn"] = "テスト用の説明文".into();
    cmd.arg("--source").arg(&source);
    fs::write(&source, serde_json::to_vec(&[&card, &card]).unwrap()).unwrap();
    assert!(!cmd.output().unwrap().status.success());
    assert_eq!(count("select count(*) from cards"), cards.len());
    fs::write(&source, serde_json::to_vec(&[card]).unwrap()).unwrap();
    assert!(cmd.status().unwrap().success());
    assert_eq!(count("select count(*) from cards"), 1);
    assert_eq!(
        text("select text_jpn from flavor_texts"),
        "テスト用の説明文"
    );
    assert_eq!(text("select sha256 from source_imports"), "hash");
}

#[test]
fn qr_preview_trainability_and_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str], code: i32| {
        let out = command(env!("CARGO_BIN_EXE_import_deck_qr"))
            .args([
                "tests/fixtures/official_deck_qr_international_forest.png",
                "--name",
                "fixture",
                "--deck-directory",
            ])
            .arg(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(data["ok"], code == 0);
        data
    };
    let preview = run(&["--dry-run"], 0);
    assert!(preview["saved_to"].is_null());
    assert_eq!(preview["manifest"]["validation"]["trainable"], false);
    assert!(
        run(&["--require-trainable"], 2)["error"]
            .as_str()
            .unwrap()
            .contains("not trainable")
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let saved = run(&[], 0);
    assert_eq!(preview["manifest"], saved["manifest"]);
    let path = Path::new(saved["saved_to"].as_str().unwrap());
    let original = fs::read(path).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&original).unwrap(),
        saved["manifest"]
    );
    run(&["--display-name", "New"], 2);
    assert_eq!(fs::read(path).unwrap(), original);
    let replaced = run(&["--display-name", "New", "--overwrite"], 0);
    assert_eq!(replaced["manifest"]["display_name"], "New");
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
        replaced["manifest"]
    );
}
