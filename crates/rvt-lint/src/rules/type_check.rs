use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};
use std::collections::HashMap;

pub struct TypeChecker {
    declarations: HashMap<String, String>, // identifier -> type
}

impl TypeChecker {
    pub fn new() -> Self {
        Self {
            declarations: HashMap::new(),
        }
    }

    pub fn check(&mut self, root: Node, source: &str) -> Vec<String> {
        let mut errors = Vec::new();
        self.collect_declarations(root, source);
        self.validate_expressions(root, source, &mut errors);
        errors
    }

    fn collect_declarations(&mut self, root: Node, source: &str) {
        let language = tree_sitter_rvt::language();
        // Updated query to capture type context more effectively
        let query_str = "(declaration_statement name: (_) @name)";
        let query = Query::new(&language, query_str).expect("Valid query");
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, root, source.as_bytes());

        while let Some(m) = matches.next() {
            let node = m.captures[0].node;
            let text = node.utf8_text(source.as_bytes()).unwrap_or("");
            
            // Heuristic for type inference: if it contains .number, .timer, etc.
            let inferred_type = if text.contains(".number") { "number" }
                                else if text.contains(".team") { "team" }
                                else if text.contains(".player") { "player" }
                                else if text.contains(".object") { "object" }
                                else if text.contains(".timer") { "timer" }
                                else { "unknown" };
            
            self.declarations.insert(text.to_string(), inferred_type.to_string());
        }
    }

    fn validate_expressions(&self, node: Node, source: &str, errors: &mut Vec<String>) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.kind() == "binary_expression" {
                let left = child.child_by_field_name("left").unwrap();
                let right = child.child_by_field_name("right").unwrap();
                
                let left_type = self.infer_type(left, source);
                let right_type = self.infer_type(right, source);

                if left_type != "unknown" && right_type != "unknown" && left_type != right_type {
                    errors.push(format!("Type mismatch: cannot compare/assign {} and {}", left_type, right_type));
                }
            }
            self.validate_expressions(child, source, errors);
        }
    }

    fn infer_type(&self, node: Node, source: &str) -> String {
        match node.kind() {
            "number" => "number".to_string(),
            "string" => "string".to_string(),
            "boolean" => "boolean".to_string(),
            "identifier" => {
                let name = node.utf8_text(source.as_bytes()).unwrap_or("");
                self.declarations.get(name).cloned().unwrap_or_else(|| "unknown".to_string())
            }
            _ => "unknown".to_string(),
        }
    }
}
