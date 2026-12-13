use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn persistent_cli_index() {
    let dir = std::env::temp_dir().join(format!("sift-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sift"))
            .current_dir(&dir)
            .args(["--db", "test.sqlite3", "--json"])
            .args(args)
            .output()
            .unwrap()
    };
    let json = |args: &[&str]| -> Value {
        let out = run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    assert_eq!(
        json(&["hash", "transfer(address,uint256)"])["selector"],
        "0xa9059cbb"
    );
    assert!(!run(&["stats"]).status.success());
    assert!(!dir.join("test.sqlite3").exists());
    let file = dir.join("Token.sol");
    fs::write(&file, include_str!("fixtures/Visibility.sol")).unwrap();
    let totals = json(&["index", "."]);
    assert_eq!(totals["signatures"], 4);
    assert_eq!(json(&["index", "Token.sol"]), totals);
    let matches = json(&["lookup", "A9059CBB"]);
    assert_eq!(matches[0]["signature"], "transfer(address,uint256)");
    assert_eq!(matches, json(&["search", "TransFer"]));
    assert_eq!(json(&["search", "%"]), serde_json::json!([]));
    assert!(!run(&["lookup", "0x0"]).status.success());
    fs::write(&file, "contract C { uint public ; }").unwrap();
    let skipped = run(&["index", "."]);
    assert!(String::from_utf8_lossy(&skipped.stderr).contains("skipped indexing"));
    assert_eq!(json(&["stats"]), totals);
    fs::write(&file, "contract C { uint public value; }").unwrap();
    assert_eq!(json(&["index", "."])["occurrences"], 1);
    assert_eq!(json(&["lookup", "0xa9059cbb"]), serde_json::json!([]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_index_keeps_counts_until_sources_are_refreshed() {
    use sift::database::{Database, fingerprint};
    let file = std::env::temp_dir().join(format!("sift-migration-{}.sqlite3", std::process::id()));
    let old = rusqlite::Connection::open(&file).unwrap();
    old.execute_batch(
        "
        CREATE TABLE sources(id INTEGER PRIMARY KEY, path TEXT UNIQUE);
        CREATE TABLE signatures(id INTEGER PRIMARY KEY, signature TEXT UNIQUE, selector TEXT);
        CREATE TABLE occurrences(source_id INTEGER, signature_id INTEGER, count INTEGER,
            PRIMARY KEY(source_id,signature_id));
        INSERT INTO sources VALUES (1,'old.sol');
        INSERT INTO signatures VALUES (1,'burn(uint256)','0x42966c68');
        INSERT INTO occurrences VALUES (1,1,2);
    ",
    )
    .unwrap();
    drop(old);
    {
        let db = Database::read(&file).unwrap();
        let mut rows = db.search("burn").unwrap();
        db.include_sources(&mut rows).unwrap();
        assert_eq!(rows[0].sources.as_ref().unwrap()[0].contract, None);
    }
    {
        let mut db = Database::open(&file).unwrap();
        assert_eq!(db.stats().unwrap().occurrences, 2);
        let source = "contract Token { function burn(uint) public {} }";
        let hash = fingerprint(source);
        assert!(!db.unchanged("old.sol", &hash).unwrap());
        db.store("old.sol", &sift::extract_functions(source), Some(&hash))
            .unwrap();
        assert!(db.unchanged("old.sol", &hash).unwrap());
        assert!(!db.unchanged("old.sol", &fingerprint("")).unwrap());
        assert_eq!(db.stats().unwrap().occurrences, 1);
    }
    fs::remove_file(file).unwrap();
}
