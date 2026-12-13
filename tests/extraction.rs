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

#[test]
fn nested_array_dimensions_and_getter_indices() {
    let functions = extract_functions(include_str!("fixtures/Arrays.sol"));
    assert_eq!(
        functions
            .iter()
            .map(|f| f.signature.as_str())
            .collect::<Vec<_>>(),
        [
            "write(uint256[][2])",
            "rows(address,uint256,uint256)",
            "matrix(uint256,uint256)"
        ]
    );
}

#[test]
fn modifiers_preserve_visibility_and_signatures() {
    let functions = extract_functions(include_str!("fixtures/Modifiers.sol"));
    assert_eq!(
        functions
            .iter()
            .map(|f| f.signature.as_str())
            .collect::<Vec<_>>(),
        ["send(address,uint256)", "limit()", "owner()"]
    );
}

#[test]
fn only_contract_members_are_extracted() {
    let source = r#"
        function helper() pure returns (uint) { return 1; }
        interface I { function read() external view returns (uint); }
        abstract contract Base is I {
            struct Record { uint id; }
            event Changed(uint value);
            constructor() { string memory s = "} function ghost() external {"; }
            uint public override read;
            function update() virtual external;
        }
        library Utils { function double(uint x) internal pure returns (uint) { return x+x; } }
        contract Derived is Base {
            function update() public override(Base) { read++; }
        }
    "#;
    let functions = extract_functions(source);
    assert_eq!(
        functions
            .iter()
            .map(|f| f.signature.as_str())
            .collect::<Vec<_>>(),
        ["read()", "update()", "update()", "read()"]
    );
}

#[test]
fn errors_go_to_stderr_and_later_functions_survive() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_sift"))
        .args(["--json", "tests/fixtures/Invalid.sol"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["signature"], "valid()");
    let warnings = String::from_utf8(output.stderr).unwrap();
    assert!(
        warnings.contains("Invalid.sol:3:17: warning:"),
        "{warnings}"
    );
    assert!(
        warnings.contains("Invalid.sol:4:26: warning:"),
        "{warnings}"
    );
}

#[test]
fn declarations_keep_their_own_container_after_getter_reordering() {
    let functions = extract_functions(
        "interface I { function value() external view returns(uint); }
        contract A is I { uint public override value; }
        library B { function value() external pure returns(uint) { return 1; } }",
    );
    assert_eq!(
        functions
            .iter()
            .map(|f| f.contract.as_deref())
            .collect::<Vec<_>>(),
        [Some("I"), Some("B"), Some("A")]
    );
    assert!(
        serde_json::to_value(&functions).unwrap()[0]
            .get("contract")
            .is_none()
    );
}
