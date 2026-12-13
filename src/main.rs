use clap::{Parser, Subcommand};
use sift::{
    database::{Database, Entry, Stats, fingerprint},
    output::{output_json, output_tsv},
    selector::{compute_selector, format_selector},
};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(
    name = "sift",
    version,
    subcommand_precedence_over_arg = true,
    arg_required_else_help = true
)]
struct Cli {
    /// Extract selectors from a Solidity file or directory
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
    /// Emit JSON on stdout
    #[arg(short, long, global = true)]
    json: bool,
    /// SQLite index location
    #[arg(long, global = true, default_value = "sift.sqlite3")]
    db: PathBuf,
}

#[derive(Subcommand)]
enum Command {
    /// Index a file or directory and print database totals
    Index { path: PathBuf },
    /// Find all signatures for a four-byte hex selector
    Lookup {
        selector: String,
        /// Include source paths, declaring contracts and counts
        #[arg(long)]
        sources: bool,
    },
    /// Match a literal substring of a signature, ignoring ASCII case
    Search {
        query: String,
        /// Include source paths, declaring contracts and counts
        #[arg(long)]
        sources: bool,
    },
    /// Hash a canonical ABI signature verbatim
    Hash { signature: String },
    /// Show database totals
    Stats,
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    if cli.path.is_some() && cli.command.is_some() {
        return Err("provide either a source path or a command".into());
    }
    match cli.command {
        Some(Command::Hash { signature }) => {
            let selector = format_selector(&compute_selector(&signature));
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({"selector": selector, "signature": signature})
                );
            } else {
                println!("{selector}");
            }
        }
        Some(Command::Lookup { selector, sources }) => {
            let hex = selector
                .strip_prefix("0x")
                .or_else(|| selector.strip_prefix("0X"))
                .unwrap_or(&selector);
            if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("expected eight hexadecimal digits with optional 0x prefix".into());
            }
            let db = Database::read(&cli.db)?;
            entries(
                &db,
                db.lookup(&format!("0x{}", hex.to_ascii_lowercase()))?,
                sources,
                cli.json,
            )?;
        }
        Some(Command::Search { query, sources }) => {
            let db = Database::read(&cli.db)?;
            entries(&db, db.search(&query)?, sources, cli.json)?
        }
        Some(Command::Stats) => stats(Database::read(&cli.db)?.stats()?, cli.json)?,
        Some(Command::Index { path }) => scan(&path, Some(&cli.db), cli.json)?,
        None => scan(
            &cli.path.ok_or("expected a path or command")?,
            None,
            cli.json,
        )?,
    }
    Ok(())
}

fn entries(db: &Database, mut rows: Vec<Entry>, sources: bool, json: bool) -> Result<()> {
    if sources {
        db.include_sources(&mut rows)?;
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else {
        println!(
            "selector\tsignature\toccurrences{}",
            if sources { "\tpath\tcontract" } else { "" }
        );
        for row in rows {
            if let Some(origins) = row.sources {
                for origin in origins {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        row.selector,
                        row.signature,
                        origin.occurrences,
                        origin.path,
                        origin.contract.as_deref().unwrap_or("-")
                    );
                }
            } else {
                println!("{}\t{}\t{}", row.selector, row.signature, row.occurrences);
            }
        }
    }
    Ok(())
}

fn stats(s: Stats, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(&s)?);
    } else {
        println!(
            "files\t{}\nsignatures\t{}\nselectors\t{}\noccurrences\t{}",
            s.files, s.signatures, s.selectors, s.occurrences
        );
    }
    Ok(())
}

fn scan(path: &Path, database: Option<&Path>, json: bool) -> Result<()> {
    let directory = path.is_dir();
    let root = if directory && database.is_some() {
        Some(path.canonicalize()?)
    } else {
        None
    };
    let files = if directory {
        let mut files = Vec::new();
        for entry in WalkDir::new(path) {
            let entry = entry?;
            if entry.path().extension().is_some_and(|ext| ext == "sol") && entry.path().is_file() {
                files.push(entry.into_path());
            }
        }
        files.sort();
        files
    } else if path.is_file() {
        vec![path.to_owned()]
    } else {
        return Err(format!("path does not exist: {}", path.display()).into());
    };
    let mut db = database.map(Database::open).transpose()?;
    let mut all_functions = Vec::new();
    let mut updated = 0;
    let mut unchanged = 0;
    let mut failed = 0;
    for file in files {
        let source = match std::fs::read_to_string(&file) {
            Ok(source) => source,
            Err(error) => {
                failed += 1;
                eprintln!("warning: failed to read {}: {error}", file.display());
                continue;
            }
        };
        let indexed = if let Some(db) = &mut db {
            let path = file
                .canonicalize()?
                .into_os_string()
                .into_string()
                .map_err(|_| "source path is not UTF-8")?;
            let digest = fingerprint(&source);
            if db.unchanged(&path, &digest)? {
                unchanged += 1;
                continue;
            }
            Some((db, path, digest))
        } else {
            None
        };
        let (functions, diagnostics) = sift::extract_with_diagnostics(&source);
        for error in &diagnostics {
            eprintln!(
                "{}:{}:{}: warning: {}",
                file.display(),
                error.line,
                error.column,
                error.message
            );
        }
        if let Some((db, path, digest)) = indexed {
            if !diagnostics.is_empty() {
                failed += 1;
                eprintln!("warning: skipped indexing {}", file.display());
                continue;
            }
            db.store(&path, &functions, Some(&digest))?;
            updated += 1;
        } else {
            all_functions.extend(functions);
        }
    }
    if let Some(mut db) = db {
        let removed = match root {
            Some(root) if failed == 0 && root.is_dir() => db.prune_missing(&root)?,
            _ => 0,
        };
        eprintln!("updated {updated}, unchanged {unchanged}, removed {removed}, failed {failed}");
        stats(db.stats()?, json)?;
    } else if json {
        output_json(&all_functions)?;
    } else {
        output_tsv(&all_functions);
    }
    Ok(())
}
