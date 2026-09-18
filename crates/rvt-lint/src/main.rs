use clap::Parser;
use std::path::{Path, PathBuf};
use tree_sitter::{Language, Parser as TSParser, Query, QueryCursor};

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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    // TODO: Load the RVT language grammar
    // extern "C" { fn tree_sitter_rvt() -> Language; }
    // let language = unsafe { tree_sitter_rvt() };
    
    let mut parser = TSParser::new();
    // parser.set_language(&language)?;

    for file_path in args.files {
        if let Err(e) = lint_file(&mut parser, &file_path, &args) {
            eprintln!("Error processing {}: {}", file_path.display(), e);
        }
    }

    Ok(())
}

fn lint_file(parser: &mut TSParser, path: &Path, args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let source_code = std::fs::read_to_string(path)?;
    let tree = parser.parse(&source_code, None).ok_or("Failed to parse")?;

    if args.show_ast {
        println!("AST for {}:", path.display());
        println!("{}", tree.root_node().to_sexp());
    }

    // Example: Run a query to find issues
    // let query_source = "(some_node_type) @error";
    // let query = Query::new(&parser.language().unwrap(), query_source)?;
    // let mut cursor = QueryCursor::new();
    // let matches = cursor.matches(&query, tree.root_node(), source_code.as_bytes());

    // for m in matches {
    //     for capture in m.captures {
    //         let range = capture.node.range();
    //         println!("{}:{}:{}: Found issue", path.display(), range.start_point.row + 1, range.start_point.column + 1);
    //     }
    // }

    println!("Finished linting {}", path.display());
    Ok(())
}
