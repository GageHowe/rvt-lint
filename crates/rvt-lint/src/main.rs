use anyhow::Context;
use clap::Parser;
use colored::*;
use glob::glob;
use std::path::{Path, PathBuf};
use tree_sitter::{Parser as TSParser, Query, QueryCursor, StreamingIterator};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to the RVT file(s) or glob patterns to lint
    #[arg(required = true)]
    files: Vec<String>,

    /// Print the abstract syntax tree
    #[arg(long)]
    show_ast: bool,

    /// Automatically fix some issues
    #[arg(long)]
    fix: bool,
}

struct LintResult {
    path: PathBuf,
    passed: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    let mut parser = TSParser::new();
    let language = tree_sitter_rvt::language();
    parser.set_language(&language).context("Error loading RVT grammar")?;

    let mut results = Vec::new();
    let mut exit_code = 0;

    for pattern in &args.files {
        if pattern.contains('*') || pattern.contains('?') {
            for entry in glob(pattern).context("Failed to read glob pattern")? {
                let path = entry?;
                if path.is_file() {
                    let passed = process_file(&mut parser, &path, &args).is_ok_and(|p| p);
                    if !passed {
                        exit_code = 1;
                    }
                    results.push((path, passed));
                }
            }
        } else {
            let path = PathBuf::from(pattern);
            let passed = process_file(&mut parser, &path, &args).is_ok_and(|p| p);
            if !passed {
                exit_code = 1;
            }
            results.push((path, passed));
        }
    }

    for (path, passed) in results {
        if passed {
            println!("{} {}", path.display(), "PASSED".green());
        } else {
            println!("{} {}", path.display(), "FAILED".red());
        }
    }

    std::process::exit(exit_code);
}

fn process_file(parser: &mut TSParser, path: &Path, args: &Args) -> anyhow::Result<bool> {
    let source_code = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read file: {}", path.display()))?;
    let display_name = path.display().to_string();

    let tree = parser.parse(&source_code, None)
        .context("Failed to parse")?;

    if args.show_ast {
        println!("AST for {}:", display_name);
        println!("{}", tree.root_node().to_sexp());
    }

    let mut lint_errors = Vec::new();

    // 1. Syntax Check
    let has_syntax_errors = if tree.root_node().has_error() {
        report_syntax_errors(tree.root_node(), &display_name, &source_code);
        true
    } else {
        false
    };

    // 2. Logic Checks
    check_duplicate_on_death(&tree, &source_code, &display_name, &mut lint_errors);
    check_duplicate_on_init(&tree, &source_code, &display_name, &mut lint_errors);

    let has_lint_errors = !lint_errors.is_empty();

    if args.fix && has_lint_errors {
        let mut fixed_source = source_code.clone();
        let mut offset: i64 = 0;

        lint_errors.sort_by_key(|e| e.range.start_byte);

        for error in &lint_errors {
            if let Some(fix) = &error.fix {
                let start = (error.range.start_byte as i64 + offset) as usize;
                let end = (error.range.end_byte as i64 + offset) as usize;
                
                fixed_source.replace_range(start..end, &fix.replacement);
                offset += fix.replacement.len() as i64 - (end - start) as i64;
                println!("FIXED: {} at line {}", error.message, error.range.start_point.row + 1);
            }
        }

        if source_code != fixed_source {
            std::fs::write(path, fixed_source)?;
            println!("Successfully wrote fixes to {}", path.display());
        }
    } else {
        for error in &lint_errors {
            eprintln!(
                "{} [{}:{}:{}]: {}",
                "LINT ERROR".bold().red(),
                display_name,
                error.range.start_point.row + 1,
                error.range.start_point.column + 1,
                error.message
            );
        }
    }

    Ok(!has_syntax_errors && !has_lint_errors)
}

struct LintError {
    message: String,
    range: tree_sitter::Range,
    fix: Option<LintFix>,
}

struct LintFix {
    replacement: String,
}

fn check_duplicate_on_death(tree: &tree_sitter::Tree, source: &str, _display_name: &str, errors: &mut Vec<LintError>) {
    let language = tree_sitter_rvt::language();
    let query_str = "(on_statement) @on_death"; 
    let query = Query::new(&language, query_str).expect("Valid query");
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    let mut death_blocks = Vec::new();

    while let Some(m) = matches.next() {
        for capture in m.captures {
            let text = capture.node.utf8_text(source.as_bytes()).unwrap_or("");
            if text.starts_with("on death") {
                death_blocks.push(capture.node);
            }
        }
    }

    if death_blocks.len() > 1 {
        for node in death_blocks.iter().skip(1) {
            errors.push(LintError {
                message: "Duplicate 'on death' block found. Only one 'on death' block is allowed.".to_string(),
                range: node.range(),
                fix: None, 
            });
        }
    }
}

fn check_duplicate_on_init(tree: &tree_sitter::Tree, source: &str, _display_name: &str, errors: &mut Vec<LintError>) {
    let language = tree_sitter_rvt::language();
    let query_str = "(on_statement) @on_init"; 
    let query = Query::new(&language, query_str).expect("Valid query");
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    let mut init_blocks = Vec::new();

    while let Some(m) = matches.next() {
        for capture in m.captures {
            let text = capture.node.utf8_text(source.as_bytes()).unwrap_or("");
            if text.starts_with("on init") {
                init_blocks.push(capture.node);
            }
        }
    }

    if init_blocks.len() > 1 {
        for node in init_blocks.iter().skip(1) {
            errors.push(LintError {
                message: "Duplicate 'on init' block found. Only one 'on init' block is allowed.".to_string(),
                range: node.range(),
                fix: None, 
            });
        }
    }
}

fn report_syntax_errors(node: tree_sitter::Node, display_name: &str, source: &str) {
    if node.is_error() || node.is_missing() {
        let range = node.range();
        let line_idx = range.start_point.row;
        let col_idx = range.start_point.column;
        let lines: Vec<&str> = source.lines().collect();
        let line_content = lines.get(line_idx).unwrap_or(&"");

        let msg = if node.is_missing() {
            format!("Missing expected '{}'", node.kind())
        } else {
            "Unexpected token(s)".to_string()
        };

        eprintln!(
            "{} [{}:{}:{}]: {}",
            "SYNTAX ERROR".bold().red(),
            display_name,
            line_idx + 1,
            col_idx + 1,
            msg
        );
        eprintln!(" {:5} |", line_idx + 1);
        eprintln!(" {:5} | {}", line_idx + 1, line_content);
        eprintln!("       | {:>width$}^", "", width = col_idx);
        eprintln!("       |");
    }

    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            report_syntax_errors(cursor.node(), display_name, source);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}
