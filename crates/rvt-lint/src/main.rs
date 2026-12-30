use anyhow::Context;
use clap::Parser;
use colored::{Color, Colorize};
use glob::glob;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tree_sitter::{Node, Parser as TSParser, Query, QueryCursor, StreamingIterator};

mod rules;

#[derive(Parser, Debug, Clone, Copy, Eq, PartialEq)]
enum IndentStyle {
    Tabs,
    Spaces,
}

impl std::str::FromStr for IndentStyle {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "tabs" | "tab" => Ok(Self::Tabs),
            "spaces" | "space" => Ok(Self::Spaces),
            _ => Err("expected 'tabs' or 'spaces'".to_owned()),
        }
    }
}

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to the RVT file(s) or glob patterns to lint
    #[arg(required = true)]
    files: Vec<String>,

    /// Print the abstract syntax tree
    #[arg(long)]
    show_ast: bool,

    /// Automatically fix some issues and format code
    #[arg(long)]
    fix: bool,

    /// Only print error diagnostics (suppress warnings)
    #[arg(long)]
    errors_only: bool,

    /// Indentation style used by --fix formatting (tabs or spaces)
    #[arg(long, default_value = "tabs")]
    indent_style: IndentStyle,

    /// Number of spaces per indentation level when --indent-style=spaces
    #[arg(long, default_value_t = 4)]
    indent_width: usize,
}

fn main() -> anyhow::Result<std::process::ExitCode> {
    let args = Args::parse();

    let mut parser = TSParser::new();
    let language = tree_sitter_rvt::language();
    parser
        .set_language(&language)
        .context("Error loading RVT grammar")?;

    let mut results = Vec::new();
    let mut exit_code = 0;

    for pattern in &args.files {
        if pattern.contains('*') || pattern.contains('?') {
            let mut matched_any = false;
            for entry in glob(pattern).context("Failed to read glob pattern")? {
                let path = entry.context("Failed to read glob entry")?;
                if path.is_dir() {
                    collect_rvt_files(&path, &mut |p| {
                        matched_any = true;
                        let passed = match process_file(&mut parser, &p, &args) {
                            Ok(passed) => passed,
                            Err(err) => {
                                eprintln!("{}: {err:#}", p.display());
                                false
                            }
                        };
                        if !passed {
                            exit_code = 1;
                        }
                        results.push((p, passed));
                    })?;
                    continue;
                }
                if path.is_file() {
                    matched_any = true;
                    let passed = match process_file(&mut parser, &path, &args) {
                        Ok(passed) => passed,
                        Err(err) => {
                            eprintln!("{}: {err:#}", path.display());
                            false
                        }
                    };
                    if !passed {
                        exit_code = 1;
                    }
                    results.push((path, passed));
                }
            }
            if !matched_any {
                eprintln!("{pattern}: no .rvt files matched pattern");
                exit_code = 1;
            }
        } else {
            let path = PathBuf::from(pattern);
            if path.is_dir() {
                let mut found = false;
                collect_rvt_files(&path, &mut |p| {
                    found = true;
                    let passed = match process_file(&mut parser, &p, &args) {
                        Ok(passed) => passed,
                        Err(err) => {
                            eprintln!("{}: {err:#}", p.display());
                            false
                        }
                    };
                    if !passed {
                        exit_code = 1;
                    }
                    results.push((p, passed));
                })?;
                if !found {
                    eprintln!("{}: no .rvt files found in directory", path.display());
                    exit_code = 1;
                }
            } else if path.is_file() {
                let passed = match process_file(&mut parser, &path, &args) {
                    Ok(passed) => passed,
                    Err(err) => {
                        eprintln!("{}: {err:#}", path.display());
                        false
                    }
                };
                if !passed {
                    exit_code = 1;
                }
                results.push((path, passed));
            } else {
                eprintln!("{}: file or directory not found", path.display());
                exit_code = 1;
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

    Ok(std::process::ExitCode::from(u8::from(exit_code != 0)))
}

fn collect_rvt_files(dir: &Path, visit: &mut impl FnMut(PathBuf)) -> anyhow::Result<()> {
    let mut entries = std::fs::read_dir(dir)
        .with_context(|| format!("Failed to read directory: {}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()
        .with_context(|| format!("Failed to read directory entry in: {}", dir.display()))?;
    entries.sort_by_key(std::fs::DirEntry::path);

    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_rvt_files(&path, visit)?;
        } else if path.is_file() && path.extension().is_some_and(|ext| ext == "rvt") {
            visit(path);
        }
    }
    Ok(())
}

fn process_file(parser: &mut TSParser, path: &Path, args: &Args) -> anyhow::Result<bool> {
    let source_code = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read file: {}", path.display()))?;
    let display_name = path.display().to_string();

    let tree = parser
        .parse(&source_code, None)
        .context("Failed to parse")?;

    if args.show_ast {
        println!("AST for {display_name}:");
        println!("{}", tree.root_node().to_sexp());
    }

    let mut diagnostics = Vec::new();

    // 1. Syntax Check
    if tree.root_node().has_error() {
        collect_syntax_errors(tree.root_node(), &mut diagnostics);
    }

    // 2. Behavior/Logic Checks
    check_event_blocks(&tree, &source_code, &mut diagnostics)?;
    check_raw_indices(&tree, &source_code, &mut diagnostics)?;
    check_magic_numbers(&tree, &source_code, &mut diagnostics)?;

    // 3. Type Checking
    let mut type_checker = rules::type_check::TypeChecker::default();
    diagnostics.extend(type_checker.check(tree.root_node(), &source_code)?);

    let has_errors = diagnostics
        .iter()
        .any(|d| d.level == DiagnosticLevel::Error);

    // Report diagnostics
    for diag in &diagnostics {
        if should_report_diagnostic(diag.level, args.errors_only) {
            diag.report(&display_name, &source_code);
        }
    }

    if args.fix {
        let formatter = rules::fmt::Formatter::new(rules::fmt::FormatConfig {
            indent_style: match args.indent_style {
                IndentStyle::Tabs => rules::fmt::IndentStyle::Tabs,
                IndentStyle::Spaces => rules::fmt::IndentStyle::Spaces,
            },
            indent_width: args.indent_width.max(1),
        });
        let formatted_source = formatter.format(tree.root_node(), &source_code);

        if formatted_source != source_code {
            std::fs::write(path, formatted_source)
                .with_context(|| format!("Failed to write formatted file: {}", path.display()))?;
            println!("{} {}", "FIXED:".bold().green(), display_name);
        }
    }

    Ok(!has_errors)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum DiagnosticLevel {
    Error,
    Warning,
}

fn should_report_diagnostic(level: DiagnosticLevel, errors_only: bool) -> bool {
    !errors_only || level == DiagnosticLevel::Error
}

pub(crate) struct Diagnostic {
    level: DiagnosticLevel,
    message: String,
    range: tree_sitter::Range,
    code: Option<&'static str>,
    url: Option<&'static str>,
    _fix: Option<LintFix>,
}

impl Diagnostic {
    fn error(
        message: impl Into<String>,
        range: tree_sitter::Range,
        code: &'static str,
        url: &'static str,
    ) -> Self {
        Self {
            level: DiagnosticLevel::Error,
            message: message.into(),
            range,
            code: Some(code),
            url: Some(url),
            _fix: None,
        }
    }

    fn warning(
        message: impl Into<String>,
        range: tree_sitter::Range,
        code: &'static str,
        url: &'static str,
    ) -> Self {
        Self {
            level: DiagnosticLevel::Warning,
            message: message.into(),
            range,
            code: Some(code),
            url: Some(url),
            _fix: None,
        }
    }
}

#[allow(dead_code)]
struct LintFix {
    _replacement: String,
}

impl Diagnostic {
    fn report(&self, display_name: &str, source: &str) {
        let label = match self.level {
            DiagnosticLevel::Error => "error".bold().red(),
            DiagnosticLevel::Warning => "warning".bold().yellow(),
        };

        let code_str = self.code.map_or(String::new(), |c| format!("[{c}]"));

        eprintln!("{}{} {}", label, ":".bold(), self.message.bold());
        if !code_str.is_empty() {
            eprintln!("  {} {}", "code:".blue(), code_str.cyan());
        }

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

        if start_row > 0 {
            if let Some(line) = lines.get(start_row.saturating_sub(1)) {
                eprintln!(" {:>3} | {}", start_row.to_string().blue(), line);
            }
        }

        for row in start_row..=end_row {
            if let Some(line) = lines.get(row) {
                eprintln!(" {:>3} | {}", (row + 1).to_string().blue(), line);

                let col_start = if row == start_row {
                    self.range.start_point.column
                } else {
                    0
                };
                let col_end = if row == end_row {
                    self.range.end_point.column
                } else {
                    line.len()
                };

                let width = if col_end > col_start {
                    col_end - col_start
                } else {
                    1
                };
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

        if let Some(line) = lines.get(end_row + 1) {
            eprintln!(" {:>3} | {}", (end_row + 2).to_string().blue(), line);
        }

        if let Some(url) = self.url {
            eprintln!(
                "   {}   {} help: for more information, see {}",
                "=".blue(),
                ">".blue(),
                url.underline()
            );
        }
        eprintln!();
    }
}

fn collect_syntax_errors(node: Node, diagnostics: &mut Vec<Diagnostic>) {
    if node.is_error() || node.is_missing() {
        let msg = if node.is_missing() {
            match node.kind() {
                "identifier" => "Expected a name here.".to_string(),
                "end" => "Expected `end` to close this block.".to_string(),
                "do" => "Expected `do` here.".to_string(),
                "then" => "Expected `then` here.".to_string(),
                kind => format!("Missing `{kind}` here."),
            }
        } else {
            let mut message = "This code doesn't match RVT syntax here.".to_string();

            let mut cursor = node.walk();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    if child.kind() == "-" {
                        message = "Use underscores (_) in names, not hyphens (-).".to_string();
                        break;
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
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
            _fix: None,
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

fn check_event_blocks(
    tree: &tree_sitter::Tree,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> anyhow::Result<()> {
    let language = tree_sitter_rvt::language();
    let query_str = "(on_statement) @on";
    let query =
        Query::new(&language, query_str).context("Invalid tree-sitter query for event blocks")?;
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    let mut seen_events = HashSet::new();

    while let Some(m) = matches.next() {
        for capture in m.captures {
            let node = capture.node;
            if let Some(event_node) = node.child_by_field_name("event") {
                let event_name = event_node.utf8_text(source.as_bytes()).unwrap_or_default();
                if !seen_events.insert(event_name.to_owned()) {
                    diagnostics.push(Diagnostic::error(
                        format!(
                            "This script already has an '{event_name}' block. Keep only one '{event_name}' block."
                        ),
                        node.range(),
                        "E002",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/events.html",
                    ));
                }
            }
        }
    }

    Ok(())
}

fn check_magic_numbers(
    tree: &tree_sitter::Tree,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> anyhow::Result<()> {
    let language = tree_sitter_rvt::language();
    let query =
        Query::new(&language, "(number) @n").context("Invalid tree-sitter query for numbers")?;
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    while let Some(m) = matches.next() {
        for capture in m.captures {
            let node = capture.node;
            let text = node.utf8_text(source.as_bytes()).unwrap_or_default();
            if matches!(text, "0" | "1" | "-1" | "2") {
                continue;
            }

            // Ignore numbers that are part of declaration subscripts like global.number[0]
            if let Some(parent) = node.parent() {
                if parent.kind() == "subscript_expression" {
                    if let Some(grand) = parent.parent() {
                        if grand.kind() == "declaration_target"
                            || grand.kind() == "declaration_statement"
                        {
                            continue;
                        }
                    }
                }
                // Ignore small literal offsets in attach_to(...) calls (common engine coordinates).
                if parent.kind() == "call_expression" {
                    if let Some(func) = parent.child_by_field_name("function") {
                        let name = func.utf8_text(source.as_bytes()).unwrap_or_default();
                        if name.ends_with("attach_to") {
                            continue;
                        }
                    }
                }
            }

            diagnostics.push(Diagnostic::warning(
                format!("The number '{text}' is used directly here. Consider giving it a name with `alias` so its purpose is clear."),
                node.range(),
                "W003",
                "https://davidjcobb.github.io/ReachVariantEditor/script/variables.html",
            ));
        }
    }

    Ok(())
}
fn check_raw_indices(
    tree: &tree_sitter::Tree,
    source: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> anyhow::Result<()> {
    let language = tree_sitter_rvt::language();
    let query_str = "(subscript_expression 
        object: (member_expression 
            object: (identifier) @obj 
            property: (identifier) @prop)
        index: (number) @idx) @full";

    let query =
        Query::new(&language, query_str).context("Invalid tree-sitter query for raw indices")?;
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());

    while let Some(m) = matches.next() {
        let Some(full_capture) = m.captures.first() else {
            continue;
        };
        let Some(obj_capture) = m.captures.get(1) else {
            continue;
        };
        let full_node = full_capture.node;
        let obj_text = obj_capture
            .node
            .utf8_text(source.as_bytes())
            .unwrap_or_default();

        if matches!(obj_text, "global" | "player" | "object" | "team") {
            diagnostics.push(Diagnostic {
                level: DiagnosticLevel::Warning,
                message: format!(
                    "Using '{obj_text}[...]' directly makes scripts harder to read. Give it a name with `alias` and use that instead."
                ),
                range: full_node.range(),
                code: Some("W001"),
                url: Some("https://davidjcobb.github.io/ReachVariantEditor/script/alias.html"),
                _fix: None,
            });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{should_report_diagnostic, DiagnosticLevel};

    #[test]
    fn reports_everything_by_default() {
        assert!(should_report_diagnostic(DiagnosticLevel::Error, false));
        assert!(should_report_diagnostic(DiagnosticLevel::Warning, false));
    }

    #[test]
    fn reports_only_errors_when_requested() {
        assert!(should_report_diagnostic(DiagnosticLevel::Error, true));
        assert!(!should_report_diagnostic(DiagnosticLevel::Warning, true));
    }
}
