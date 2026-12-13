use sift::extract_functions;

#[test]
fn visible_functions_and_getters() {
    let functions = extract_functions(include_str!("fixtures/Visibility.sol"));
    assert_eq!(functions[0].selector, "0xa9059cbb");
    assert_eq!(
        functions
            .iter()
            .map(|f| f.signature.as_str())
            .collect::<Vec<_>>(),
        [
            "transfer(address,uint256)",
            "reset()",
            "count()",
            "balances(address)"
        ]
    );
}

#[test]
fn cli_json_matches_library() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_sift"))
        .args(["--json", "assets/counter.sol"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        json,
        serde_json::to_value(extract_functions(include_str!("../assets/counter.sol"))).unwrap()
    );
}
