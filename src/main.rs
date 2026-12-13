use clap::Parser;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use sift::output::{output_json, output_tsv};

#[derive(Parser)]
#[command(name = "sift")]
struct Cli {
    #[arg(value_name = "PATH")]
    path: PathBuf,

    #[arg(short, long)]
    json: bool,
}

fn main() {
    let cli = Cli::parse();

    let files = if cli.path.is_dir() {
        find_solidity_files(&cli.path)
    } else if cli.path.is_file() {
        vec![cli.path.clone()]
    } else {
        eprintln!("error: path does not exist: {}", cli.path.display());
        std::process::exit(1);
    };

    let mut all_functions = Vec::new();

    for file in files {
        match std::fs::read_to_string(&file) {
            Ok(source) => {
                let (functions, diagnostics) = sift::extract_with_diagnostics(&source);
                for error in diagnostics {
                    eprintln!(
                        "{}:{}:{}: warning: {}",
                        file.display(),
                        error.line,
                        error.column,
                        error.message
                    );
                }
                all_functions.extend(functions);
            }
            Err(e) => {
                eprintln!("warning: failed to read {}: {}", file.display(), e);
            }
        }
    }

    if cli.json {
        if let Err(e) = output_json(&all_functions) {
            eprintln!("error formatting JSON: {}", e);
            std::process::exit(1);
        }
    } else {
        output_tsv(&all_functions)
    }
}

fn find_solidity_files(dir: &Path) -> Vec<PathBuf> {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "sol"))
        .map(|e| e.path().to_path_buf())
        .collect()
}
