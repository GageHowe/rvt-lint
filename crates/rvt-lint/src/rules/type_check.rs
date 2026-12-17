use std::collections::HashMap;

use anyhow::Context;
use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};

pub struct TypeChecker {
    declarations: HashMap<String, String>, // identifier -> type
}

impl TypeChecker {
    pub fn new() -> Self {
        Self {
            declarations: HashMap::new(),
        }
    }

    pub fn check(&mut self, root: Node, source: &str) -> anyhow::Result<Vec<String>> {
        let mut errors = Vec::new();
        self.collect_declarations(root, source)?;
        self.validate_expressions(root, source, &mut errors, "global");

        let mut allocate_count = 0;
        count_allocations(root, &mut allocate_count);
        if allocate_count > 100 {
            errors.push(format!(
                "Allocation limit exceeded: {allocate_count}/100 temporary objects"
            ));
        }

        Ok(errors)
    }

    fn collect_declarations(&mut self, root: Node, source: &str) -> anyhow::Result<()> {
        let language = tree_sitter_rvt::language();
        let query_str = "(declaration_statement name: (_) @name)";
        let query =
            Query::new(&language, query_str).context("Invalid tree-sitter query for declarations")?;
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, root, source.as_bytes());

        while let Some(m) = matches.next() {
            let Some(capture) = m.captures.first() else {
                continue;
            };
            let node = capture.node;
            let text = node.utf8_text(source.as_bytes()).unwrap_or("");

            let inferred_type = if text.contains(".number") {
                "number"
            } else if text.contains(".team") {
                "team"
            } else if text.contains(".player") {
                "player"
            } else if text.contains(".object") {
                "object"
            } else if text.contains(".timer") {
                "timer"
            } else {
                "unknown"
            };

            self.declarations
                .insert(text.to_owned(), inferred_type.to_owned());
        }

        Ok(())
    }

    fn validate_expressions(
        &self,
        node: Node,
        source: &str,
        errors: &mut Vec<String>,
        context: &str,
    ) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            match child.kind() {
                "binary_expression" => {
                    if let (Some(left), Some(op), Some(right)) = (
                        child.child_by_field_name("left"),
                        child.child_by_field_name("operator"),
                        child.child_by_field_name("right"),
                    ) {
                        let left_type = self.infer_type(left, source);
                        let right_type = self.infer_type(right, source);
                        let op_text = op.utf8_text(source.as_bytes()).unwrap_or("");

                        if matches!(op_text, "+" | "-" | "*" | "/")
                            && ((left_type != "number" && left_type != "unknown")
                                || (right_type != "number" && right_type != "unknown"))
                        {
                            errors.push(format!(
                                "Arithmetic operator '{op_text}' requires numbers, found {left_type} and {right_type}"
                            ));
                        }
                    }
                }
                "on_statement" => {
                    let new_context = child
                        .child_by_field_name("event")
                        .and_then(|n| n.utf8_text(source.as_bytes()).ok())
                        .unwrap_or("");
                    self.validate_expressions(child, source, errors, new_context);
                    continue;
                }
                _ => {}
            }
            self.validate_expressions(child, source, errors, context);
        }
    }

    fn infer_type(&self, node: Node, source: &str) -> String {
        match node.kind() {
            "number" => "number".to_owned(),
            "string" => "string".to_owned(),
            "boolean" => "boolean".to_owned(),
            "identifier" | "subscript_expression" | "member_expression" => {
                let name = node.utf8_text(source.as_bytes()).unwrap_or("");
                self.declarations
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| "unknown".to_owned())
            }
            "call_expression" => "number".to_owned(),
            _ => "unknown".to_owned(),
        }
    }
}

impl Default for TypeChecker {
    fn default() -> Self {
        Self::new()
    }
}

fn count_allocations(node: Node, count: &mut usize) {
    if node.kind() == "allocate_expression" {
        *count += 1;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        count_allocations(child, count);
    }
}

