use clap::Parser;
use std::path::PathBuf;
use tree_sitter::{Language, Parser as TSParser};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to the RVT file(s) to lint
    #[arg(required = true)]
    files: Vec<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    // TODO: Load the RVT language grammar
    // let language = tree_sitter_rvt::language();
    
    let mut parser = TSParser::new();
    // parser.set_language(&language)?;

    for file_path in args.files {
        let source_code = std::fs::read_to_string(&file_path)?;
        let tree = parser.parse(&source_code, None);

        if let Some(tree) = tree {
            println!("Parsed {}: root node has {} children", file_path.display(), tree.root_node().child_count());
            // TODO: Implement linting logic
        } else {
            eprintln!("Failed to parse {}", file_path.display());
        }
    }

    Ok(())
}
