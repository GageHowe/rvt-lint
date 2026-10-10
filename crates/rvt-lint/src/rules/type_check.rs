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
        self.validate_expressions(root, source, &mut errors, "global");
        
        let mut allocate_count = 0;
        self.count_allocations(root, &mut allocate_count);
        if allocate_count > 100 {
            errors.push(format!("Allocation limit exceeded: {}/100 temporary objects", allocate_count));
        }
        
        errors
    }

    fn collect_declarations(&mut self, root: Node, source: &str) {
        let language = tree_sitter_rvt::language();
        let query_str = "(declaration_statement name: (_) @name)";
        let query = Query::new(&language, query_str).expect("Valid query");
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, root, source.as_bytes());

        while let Some(m) = matches.next() {
            let node = m.captures[0].node;
            let text = node.utf8_text(source.as_bytes()).unwrap_or("");
            
            let inferred_type = if text.contains(".number") { "number" }
                                else if text.contains(".team") { "team" }
                                else if text.contains(".player") { "player" }
                                else if text.contains(".object") { "object" }
                                else if text.contains(".timer") { "timer" }
                                else { "unknown" };
            
            self.declarations.insert(text.to_string(), inferred_type.to_string());
        }
    }

    fn validate_expressions(&self, node: Node, source: &str, errors: &mut Vec<String>, context: &str) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            match child.kind() {
                "binary_expression" => {
                    let left = child.child_by_field_name("left").unwrap();
                    let op = child.child_by_field_name("operator").unwrap();
                    let right = child.child_by_field_name("right").unwrap();
                    
                    let left_type = self.infer_type(left, source);
                    let right_type = self.infer_type(right, source);
                    let op_text = op.utf8_text(source.as_bytes()).unwrap_or("");

                    if matches!(op_text, "+" | "-" | "*" | "/") {
                        if left_type != "number" || right_type != "number" {
                            errors.push(format!("Arithmetic operator '{}' requires numbers, found {} and {}", op_text, left_type, right_type));
                        }
                    } else if matches!(op_text, "and" | "or") {
                        if left_type != "boolean" || right_type != "boolean" {
                            errors.push(format!("Logical operator '{}' requires booleans, found {} and {}", op_text, left_type, right_type));
                        }
                    }
                }
                "on_statement" => {
                    let new_context = child.child_by_field_name("event").map(|n| n.utf8_text(source.as_bytes()).unwrap_or("")).unwrap_or("");
                    self.validate_expressions(child, source, errors, new_context);
                    continue;
                }
                _ => {}
            }
            self.validate_expressions(child, source, errors, context);
        }
    }

    fn count_allocations(&self, node: Node, count: &mut usize) {
        if node.kind() == "allocate_expression" {
            *count += 1;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.count_allocations(child, count);
        }
    }

    fn get_function_signature(func_name: &str) -> Vec<&str> {
        match func_name {
            "set_score" => vec!["team", "number"],
            "place_at_me" => vec!["object", "string", "number", "number", "number", "number", "string"],
            "set_visibility" => vec!["player", "boolean"],
            _ => vec![],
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
            "call_expression" => "number".to_string(),
            _ => "unknown".to_string(),
        }
    }
}
