# sift

sift is a simple CLI tool for extracting function selectors from Solidity source code.  
It can be used to maintain a local database of function selectors parsed from Solidity code.

SQLite is bundled. Vyper support is planned.

**Note:** This is a personal learning project. While functional, it may not cover every edge case in the Solidity grammar.

## Installation

Ensure you have [Rust and Cargo installed](https://rustup.rs/).

```bash
git clone https://github.com/synthlike/sift.git
cd sift
cargo build --release
```

The binary will be located at `./target/release/sift`.

## Usage

You can run `sift` against a single file or a directory.

```bash
$ ./sift assets/erc20.sol

selector    signature
0xa9059cbb  transfer(address,uint256)
0x095ea7b3  approve(address,uint256)
0x23b872dd  transferFrom(address,address,uint256)
0x40c10f19  mint(address,uint256)
0x9dc29fac  burn(address,uint256)
```

Use the `--json` flag to get a structured array, useful for piping into tools like `jq`.

```bash
$ ./sift --json assets/erc20.sol
```

```json
[
  {
    "selector": "0xa9059cbb",
    "signature": "transfer(address,uint256)"
  },
  {
    "selector": "0x095ea7b3",
    "signature": "approve(address,uint256)"
  },
  {
    "selector": "0x23b872dd",
    "signature": "transferFrom(address,address,uint256)"
  },
  {
    "selector": "0x40c10f19",
    "signature": "mint(address,uint256)"
  },
  {
    "selector": "0x9dc29fac",
    "signature": "burn(address,uint256)"
  }
]
```

Sift can also be run against a directory of Solidity files, and duplicates can be removed using jq.

```bash
$ ./sift --json assets | jq 'unique_by(.signature)'
```

Deduplicate by signature to preserve distinct signatures with the same four-byte selector.

## Local SQLite index

```bash
sift index ./assets
sift lookup 0xa9059cbb --sources
sift search transfer --sources --json
sift hash "transfer(address,uint256)"
sift stats --json
```

The default database is `sift.sqlite3` in the current directory. Use the same
`--db PATH` for indexing and querying from different directories. All commands
accept `--json`. Direct extraction and `hash` work without a database.

- `index PATH` scans a file or a directory of Solidity files and prints database
  totals. Each scan reads the files and compares a Keccak digest with the last
  successful import. Unchanged files skip parsing and database updates.
  Each changed file replaces its previous declarations in one transaction.
  Progress counts go to stderr, keeping JSON output compatible with `stats`.
- After a successful directory scan, sift removes entries for missing files
  under that canonical directory, including old paths after a rename. A
  single-file import never prunes other paths. Read errors or parser warnings
  preserve previous entries for affected files and defer pruning for the scan.
- `lookup SELECTOR` accepts eight hexadecimal digits with an optional `0x`
  prefix and returns every matching signature.
- `search TEXT` matches a literal substring of the full signature, ignoring ASCII
  case. Each result includes the number of declarations across indexed files.
- `hash SIGNATURE` hashes the exact input. Use canonical ABI types such as
  `uint256` and omit spaces and parameter names.
- `stats` counts indexed files, distinct signatures, distinct selectors and
  total declaration occurrences.

### Tracing declarations

Add `--sources` to `lookup` or `search` to see the absolute source path,
declaring contract, interface or library, and occurrence count for each match.
Text output has one row per origin. JSON retains the total for each signature
and adds a `sources` array. The parser reports declarations directly present in
the file and does not expand inherited members.

The first `index` command upgrades older databases automatically. Existing
counts remain available. Contract names are unknown (`null` in JSON, `-` in
text) until the corresponding files are indexed again.

## Testing

Run `cargo test` for unit and integration tests. With Solidity 0.8.13 or a later
0.8.x compiler on your PATH, run `cargo test --test solc -- --ignored` to compare
signatures and selectors against the compiler for four standalone contracts.

## Diagnostics

When a function or state variable fails to parse, sift writes a warning with
the file, line and column to stderr and continues scanning. Output may be
partial even when the command succeeds. Library callers can use
`extract_with_diagnostics` to inspect these warnings. The parser skips
unsupported declarations and does not validate the entire Solidity source.
