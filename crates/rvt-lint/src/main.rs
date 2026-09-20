use anyhow::Context;
use clap::Parser;
use std::path::{Path, PathBuf};

mod parser;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to the RVT file(s) to lint
    #[arg(required = true)]
    files: Vec<PathBuf>,

    /// Print the abstract syntax tree
    #[arg(long)]
    show_ast: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    for file_path in &args.files {
        if let Err(e) = lint_file(file_path, &args) {
            eprintln!("Error processing {}: {:?}", file_path.display(), e);
        }
    }

    Ok(())
}

fn lint_file(path: &Path, args: &Args) -> anyhow::Result<()> {
    let source_code = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read file: {}", path.display()))?;
    
    let ast = parser::parse(&source_code)
        .with_context(|| format!("Failed to parse file: {}", path.display()))?;

    if args.show_ast {
        println!("AST for {}: (Dummy AST implemented)", path.display());
    }

    // Run lint rules against the AST here
    check_rules(&ast, path);

    println!("Finished linting {}", path.display());
    Ok(())
}

fn check_rules(_ast: &parser::Ast, _path: &Path) {
    // Implement linting logic here
}
