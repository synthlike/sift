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
