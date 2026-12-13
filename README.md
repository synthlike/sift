# sift

Find out which Solidity functions match a four-byte EVM selector and where
they are declared. sift extracts signatures from source files and can save
them in a local SQLite index for offline searches.

```console
$ sift hash 'transfer(address,uint256)'
0xa9059cbb
$ sift index assets/erc20.sol
updated 1, unchanged 0, removed 0, failed 0
files        1
signatures   11
selectors    11
occurrences  11
$ sift lookup 0xa9059cbb
selector    signature                  occurrences
0xa9059cbb  transfer(address,uint256)  1
```

This example starts with an empty index. Run it from the repository root
after installing sift.

## Install

Install [Rust and Cargo](https://rustup.rs/) and a C compiler for the bundled
SQLite build. The CLI works without a Solidity compiler.

```sh
git clone https://github.com/synthlike/sift.git
cd sift
cargo install --locked --path .
sift --version
```

For a local build, run `cargo build --release --locked` and use
`./target/release/sift` in place of `sift`.

## Extract selectors without a database

Pass a single file or a directory. sift scans directories recursively for
`.sol` files and includes public and external functions plus compiler-generated
getters for public state variables.

```console
$ sift assets/counter.sol
selector        signature
0x3fb5c1cb      setNumber(uint256)
0xd09de08a      increment()
0x8381f58a      number()
```

All commands accept `--json` (or `-j`). To keep one row per signature across
multiple files, pipe the output to [jq](https://jqlang.org/).

```sh
sift --json assets | jq 'unique_by(.signature)'
```

**Different signatures can share a selector.** For example, `burn(uint256)`
and `collate_propagate_storage(bytes16)` both hash to `0x42966c68`.
Deduplicating by selector would discard a valid candidate.

## Build and query an index

The default database is `sift.sqlite3` in the working directory. Use
`--db PATH` to choose another file. Only `index` creates or updates the database.

```sh
sift --db contracts.sqlite3 index assets
sift --db contracts.sqlite3 lookup 0xa9059cbb --sources
sift --db contracts.sqlite3 search transfer --sources --json
sift --db contracts.sqlite3 stats
```

| Command | Behavior |
| --- | --- |
| `index PATH` | Import a file or directory and print totals for the whole database. |
| `lookup SELECTOR` | Return every indexed signature matching eight hex digits, with or without `0x`. |
| `search TEXT` | Find a literal substring anywhere in a signature, ignoring ASCII case. |
| `stats` | Count files, distinct signatures, distinct selectors and declaration occurrences. |
| `hash SIGNATURE` | Hash the exact input without opening a database. Use canonical ABI types such as `uint256` and omit spaces and parameter names. |

Use `--sources` with `lookup` or `search` to trace a match to its absolute
file path and declaring contract, interface or library. Text output gives
one row per origin. JSON keeps the total occurrence count for each signature
and adds a `sources` array with per-origin counts.

### Refresh an index

Run the same `index` command again. sift reads each file and compares its
Keccak digest with the last successful import. Unchanged files skip parsing
and database writes. Each changed file replaces its declarations in a single
transaction. Progress goes to stderr, so `index --json` and `stats --json`
share the same output format.

A successful directory scan removes entries for missing files under that
directory, including old paths after a rename. Indexing a single file never
prunes other files. Read errors and parser warnings preserve the previous
entries for affected files and defer pruning for the scan.

The first `index` command upgrades older databases automatically. Existing
counts remain available. Contract names appear as `null` in JSON or `-` in
text until the corresponding files are indexed again.

## Parser limits

sift uses a handwritten Solidity parser. It reads declarations in the source
and does not resolve imports, expand inherited members or fully canonicalize
user-defined types. Unsupported declarations may be skipped silently.
Check complex signatures against the compiler's method identifiers.

Direct extraction can return partial results with a successful exit status.
Check stderr for warnings with file, line and column. Rust callers can use
`sift::extract_with_diagnostics` to inspect warnings alongside the results.

## Related tools

- [scent](https://github.com/synthlike/scent) annotates bytecode listings with signatures from `sift --json`.
- [skim](https://github.com/synthlike/skim) labels storage reports with the same JSON.
- [slurp](https://github.com/synthlike/slurp) collects calldata whose selectors you can look up here.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
```

With `solc` 0.8.13 or a later 0.8.x release on your PATH, compare the
fixture signatures and selectors with the compiler.

```sh
cargo test --locked --test solc -- --ignored
```

## License

[MIT](LICENSE)
