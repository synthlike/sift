use std::process::Command;

#[test]
#[ignore = "requires solc 0.8.13 or newer in the 0.8 series"]
fn selectors_match_solc() {
    for path in [
        "assets/counter.sol",
        "tests/fixtures/Visibility.sol",
        "tests/fixtures/Arrays.sol",
        "tests/fixtures/Modifiers.sol",
    ] {
        let output = Command::new("solc")
            .args(["--combined-json", "hashes", path])
            .output()
            .expect("failed to run solc");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let contracts = result["contracts"].as_object().unwrap();
        assert_eq!(contracts.len(), 1, "expected one contract in {path}");
        let hashes = contracts.values().next().unwrap()["hashes"]
            .as_object()
            .unwrap();
        let mut expected: Vec<_> = hashes
            .iter()
            .map(|(signature, hash)| (signature.clone(), format!("0x{}", hash.as_str().unwrap())))
            .collect();

        let source = std::fs::read_to_string(path).unwrap();
        let mut actual: Vec<_> = sift::extract_functions(&source)
            .into_iter()
            .map(|f| (f.signature, f.selector))
            .collect();
        expected.sort();
        actual.sort();
        assert_eq!(actual, expected, "{path}");
    }
}
