use anyhow::Context;
use clap::Parser;
use std::path::{Path, PathBuf};
use tree_sitter::Parser as TSParser;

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

    let mut parser = TSParser::new();
    let language = tree_sitter_rvt::language();
    parser.set_language(&language).context("Error loading RVT grammar")?;

    for file_path in &args.files {
        if let Err(e) = lint_file(&mut parser, file_path, &args) {
            eprintln!("Error processing {}: {:?}", file_path.display(), e);
        }
    }

    Ok(())
}

fn lint_file(parser: &mut TSParser, path: &Path, args: &Args) -> anyhow::Result<()> {
    let source_code = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read file: {}", path.display()))?;
    
    let tree = parser.parse(&source_code, None)
        .context("Failed to parse")?;

    let root = tree.root_node();
    
    if args.show_ast {
        println!("AST for {}:", path.display());
        println!("{}", root.to_sexp());
    }

    if root.has_error() {
        eprintln!("LINT ERROR: {} contains syntax errors.", path.display());
        report_errors(root, path);
    } else {
        println!("{} passed syntax check.", path.display());
    }

    Ok(())
}

fn report_errors(node: tree_sitter::Node, path: &Path) {
    if node.is_error() {
        let range = node.range();
        eprintln!(
            "  -> Syntax error at line {}, col {}",
            range.start_point.row + 1,
            range.start_point.column + 1
        );
    } else if node.is_missing() {
        let range = node.range();
        eprintln!(
            "  -> Missing node '{}' at line {}, col {}",
            node.kind(),
            range.start_point.row + 1,
            range.start_point.column + 1
        );
    }

    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            report_errors(cursor.node(), path);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}
