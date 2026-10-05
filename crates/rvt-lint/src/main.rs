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
            if path.is_dir() {
                // Option A: Recursive walk. Let's do a simple non-recursive walk for now
                // or just skip it to avoid the "FAILED" confusion.
                // Best for CLI UX: If they passed a dir, they probably want the files inside.
                for entry in std::fs::read_dir(&path)? {
                    let entry = entry?;
                    let p = entry.path();
                    if p.is_file() && p.extension().is_some_and(|ext| ext == "rvt") {
                        let passed = process_file(&mut parser, &p, &args).is_ok_and(|p| p);
                        if !passed {
                            exit_code = 1;
                        }
                        results.push((p, passed));
                    }
                }
            } else {
                let passed = process_file(&mut parser, &path, &args).is_ok_and(|p| p);
                if !passed {
                    exit_code = 1;
                }
                results.push((path, passed));
            }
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

        let lines: Vec<&str> = source.lines().collect();
        let start_row = self.range.start_point.row;
        let end_row = self.range.end_point.row;

        // Show a bit of context (1 line before)
        if start_row > 0 {
            if let Some(line) = lines.get(start_row - 1) {
                eprintln!(" {:>3} | {}", start_row.to_string().blue(), line);
            }
        }

        // Show the primary error line(s)
        for row in start_row..=end_row {
            if let Some(line) = lines.get(row) {
                eprintln!(" {:>3} | {}", (row + 1).to_string().blue(), line);
                
                let col_start = if row == start_row { self.range.start_point.column } else { 0 };
                let col_end = if row == end_row { self.range.end_point.column } else { line.len() };
                
                let width = if col_end > col_start { col_end - col_start } else { 1 };
                let color_func = match self.level {
                    DiagnosticLevel::Error => Color::Red,
                    DiagnosticLevel::Warning => Color::Yellow,
                };
                
                eprintln!(
                    "     | {:>padding$}{}",
                    "",
                    "^".repeat(width).color(color_func),
                    padding = col_start
                );
            }
        }

        // Show a bit of context (1 line after)
        if end_row + 1 < lines.len() {
            if let Some(line) = lines.get(end_row + 1) {
                eprintln!(" {:>3} | {}", (end_row + 2).to_string().blue(), line);
            }
        }

        if let Some(url) = self.url {
            eprintln!("   {}   {} help: for more information, see {}", "=".blue(), ">".blue(), url.underline());
        }
        eprintln!();
    }
}

fn collect_syntax_errors(node: Node, diagnostics: &mut Vec<Diagnostic>) {
    if node.is_error() || node.is_missing() {
        let msg = if node.is_missing() {
            match node.kind() {
                "identifier" => "Expected a name (identifier) here.".to_string(),
                "end" => "Expected 'end' to close this block.".to_string(),
                "do" => "Expected 'do' keyword.".to_string(),
                "then" => "Expected 'then' keyword.".to_string(),
                _ => format!("Missing expected element: '{}'", node.kind()),
            }
        } else {
            // Logic for "Unexpected token" - check if it looks like a common mistake
            let mut message = "Unexpected syntax here.".to_string();
            
            // Heuristic: Check for hyphens in identifiers which is a common mistake
            let mut cursor = node.walk();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    if child.kind() == "-" {
                        message = "Unexpected hyphen. Identifiers in RVT use underscore_case, not hyphen-case.".to_string();
                        break;
                    }
                    if !cursor.goto_next_sibling() { break; }
                }
            }
            message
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
                        url: Some("https://davidjcobb.github.io/ReachVariantEditor/script/events.html"),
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
                url: Some("https://davidjcobb.github.io/ReachVariantEditor/script/alias.html"),
                fix: None,
            });
        }
    }
}
