use anyhow::Context;
use clap::Parser;
use colored::*;
use glob::glob;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tree_sitter::{Node, Parser as TSParser, Query, QueryCursor, StreamingIterator};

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

    let mut diagnostics = Vec::new();

    // 1. Syntax Check
    if tree.root_node().has_error() {
        collect_syntax_errors(tree.root_node(), &mut diagnostics);
    }

    // 2. Behavior/Logic Checks
    check_event_blocks(&tree, &source_code, &mut diagnostics);
    check_raw_indices(&tree, &source_code, &mut diagnostics);

    let has_errors = diagnostics.iter().any(|d| d.level == DiagnosticLevel::Error);

    // Report diagnostics
    for diag in &diagnostics {
        diag.report(&display_name, &source_code);
    }

    if args.fix && !diagnostics.is_empty() {
        // Fixes will be implemented here
    }

    Ok(!has_errors)
}

#[derive(Debug, PartialEq, Eq)]
enum DiagnosticLevel {
    Error,
    Warning,
}

struct Diagnostic {
    level: DiagnosticLevel,
    message: String,
    range: tree_sitter::Range,
    code: Option<&'static str>,
    url: Option<&'static str>,
    fix: Option<LintFix>,
}

struct LintFix {
    replacement: String,
}

impl Diagnostic {
    fn report(&self, display_name: &str, source: &str) {
        let label = match self.level {
            DiagnosticLevel::Error => "error".bold().red(),
            DiagnosticLevel::Warning => "warning".bold().yellow(),
        };

        let code_str = self.code.map(|c| format!("[{}]", c)).unwrap_or_default();
        
        eprintln!(
            "{}: {} {}",
            label,
            self.message.bold(),
            code_str.cyan()
        );

        eprintln!(
            "  {} {}:{}:{}",
            "-->".blue(),
            display_name,
            self.range.start_point.row + 1,
            self.range.start_point.column + 1
        );

        // Show code snippet
        let line_idx = self.range.start_point.row;
        let lines: Vec<&str> = source.lines().collect();
        if let Some(line) = lines.get(line_idx) {
            eprintln!("   {} |", " ".repeat((line_idx + 1).to_string().len()).blue());
            eprintln!(" {} | {}", (line_idx + 1).to_string().blue(), line);
            let col = self.range.start_point.column;
            let end_col = if self.range.end_point.row == line_idx {
                self.range.end_point.column
            } else {
                line.len()
            };
            let width = if end_col > col { end_col - col } else { 1 };
            eprintln!("   {} | {:>col$}{:^>width$}", " ".repeat((line_idx + 1).to_string().len()).blue(), "", "^".red(), col = col, width = width);
        }

        if let Some(url) = self.url {
            eprintln!("   {}   {} for more information, see {}", "=".blue(), ">".blue(), url.underline());
        }
        eprintln!();
    }
}

fn collect_syntax_errors(node: Node, diagnostics: &mut Vec<Diagnostic>) {
    if node.is_error() || node.is_missing() {
        let msg = if node.is_missing() {
            format!("Missing expected '{}'", node.kind())
        } else {
            "Unexpected syntax".to_string()
        };

        diagnostics.push(Diagnostic {
            level: DiagnosticLevel::Error,
            message: msg,
            range: node.range(),
            code: Some("E001"),
            url: Some("https://davidjcobb.github.io/ReachVariantEditor/script/syntax.html"),
            fix: None,
        });
    }

    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            collect_syntax_errors(cursor.node(), diagnostics);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

fn check_event_blocks(tree: &tree_sitter::Tree, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    let language = tree_sitter_rvt::language();
    let query_str = "(on_statement) @on"; 
    let query = Query::new(&language, query_str).expect("Valid query");
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    let mut seen_events = HashSet::new();

    while let Some(m) = matches.next() {
        for capture in m.captures {
            let node = capture.node;
            // The grammar uses field "event" for the event name
            if let Some(event_node) = node.child_by_field_name("event") {
                let event_name = event_node.utf8_text(source.as_bytes()).unwrap_or("");
                if !seen_events.insert(event_name.to_string()) {
                    diagnostics.push(Diagnostic {
                        level: DiagnosticLevel::Error,
                        message: format!("Duplicate '{}' block found. Only one '{}' block is allowed.", event_name, event_name),
                        range: node.range(),
                        code: Some("E002"),
                        url: Some("https://davidjcobb.github.io/ReachVariantEditor/script/events/index.html"),
                        fix: None,
                    });
                }
            }
        }
    }
}

fn check_raw_indices(tree: &tree_sitter::Tree, source: &str, diagnostics: &mut Vec<Diagnostic>) {
    let language = tree_sitter_rvt::language();
    // Match member_expression or subscript_expression that looks like global.number[0]
    let query_str = "(subscript_expression 
        object: (member_expression 
            object: (identifier) @obj 
            property: (identifier) @prop)
        index: (number) @idx) @full";
        
    let query = Query::new(&language, query_str).expect("Valid query");
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    while let Some(m) = matches.next() {
        let full_node = m.captures[0].node;
        let obj_text = m.captures[1].node.utf8_text(source.as_bytes()).unwrap_or("");
        
        // Only warn for common script variables that should be aliased
        if matches!(obj_text, "global" | "player" | "object" | "team") {
            diagnostics.push(Diagnostic {
                level: DiagnosticLevel::Warning,
                message: format!("Directly accessing index of '{}' is discouraged. Use an 'alias' for clarity.", obj_text),
                range: full_node.range(),
                code: Some("W001"),
                url: Some("https://davidjcobb.github.io/ReachVariantEditor/script/aliases.html"),
                fix: None,
            });
        }
    }
}
