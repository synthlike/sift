use clap::{Parser, Subcommand};
use sift::{
    database::{Database, Entry, Stats},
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
    Lookup { selector: String },
    /// Match a literal substring of a signature, ignoring ASCII case
    Search { query: String },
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
        Some(Command::Lookup { selector }) => {
            let hex = selector
                .strip_prefix("0x")
                .or_else(|| selector.strip_prefix("0X"))
                .unwrap_or(&selector);
            if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("expected eight hexadecimal digits with optional 0x prefix".into());
            }
            entries(
                Database::read(&cli.db)?.lookup(&format!("0x{}", hex.to_ascii_lowercase()))?,
                cli.json,
            )?;
        }
        Some(Command::Search { query }) => {
            entries(Database::read(&cli.db)?.search(&query)?, cli.json)?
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

fn entries(rows: Vec<Entry>, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else {
        println!("selector\tsignature\toccurrences");
        for row in rows {
            println!("{}\t{}\t{}", row.selector, row.signature, row.occurrences);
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
    let files = if path.is_dir() {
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
    for file in files {
        let source = match std::fs::read_to_string(&file) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("warning: failed to read {}: {error}", file.display());
                continue;
            }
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
        if let Some(db) = &mut db {
            if !diagnostics.is_empty() {
                eprintln!("warning: skipped indexing {}", file.display());
                continue;
            }
            db.replace(
                file.canonicalize()?
                    .to_str()
                    .ok_or("source path is not UTF-8")?,
                &functions,
            )?;
        } else {
            all_functions.extend(functions);
        }
    }
    if let Some(db) = db {
        stats(db.stats()?, json)?;
    } else if json {
        output_json(&all_functions)?;
    } else {
        output_tsv(&all_functions);
    }
    Ok(())
}
