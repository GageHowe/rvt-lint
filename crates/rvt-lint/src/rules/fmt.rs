use tree_sitter::Node;

#[derive(Default)]
pub struct Formatter;

impl Formatter {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    #[must_use]
    pub fn format(&self, node: Node, source: &str) -> String {
        let mut result = String::new();
        self.format_node(node, source, 0, &mut result);
        let trimmed = result.trim();
        let mut out = trimmed.to_owned();
        out.push('\n');
        out
    }

    fn format_node(&self, node: Node, source: &str, indent_level: usize, result: &mut String) {
        let kind = node.kind();
        let mut cursor = node.walk();

        match kind {
            "source_file" => {
                let mut first = true;
                for child in node.children(&mut cursor) {
                    let ck = child.kind();
                    if ck == "line_comment" || ck == "block_comment" {
                        self.format_node(child, source, indent_level, result);
                        continue;
                    }

                    if !first {
                        self.ensure_blank_line(result);
                    }
                    self.format_node(child, source, indent_level, result);
                    first = false;
                }
            }
            "function_definition" | "for_each_statement" | "on_statement" | "if_statement" | "enum_definition" | "inline_statement" => {
                self.ensure_newline(result);
                self.append_indent(indent_level, result);
                
                for child in node.children(&mut cursor) {
                    let ck = child.kind();
                    match ck {
                        "end" => {
                            self.ensure_newline(result);
                            self.append_indent(indent_level, result);
                            result.push_str("end\n");
                        }
                        "then" | "do" => {
                            result.push_str(" ");
                            result.push_str(ck);
                            result.push('\n');
                        }
                        ":" => {
                            result.push(':');
                        }
                        "(" => {
                            result.push('(');
                        }
                        ")" => {
                            result.push(')');
                        }
                        "," => {
                            result.push_str(", ");
                        }
                        "alt_clause" | "altif_clause" => {
                            self.ensure_newline(result);
                            self.append_indent(indent_level, result);
                            self.format_node(child, source, indent_level, result);
                        }
                        _ if self.is_statement(ck) => {
                            self.format_node(child, source, indent_level + 1, result);
                        }
                        "line_comment" | "block_comment" => {
                            self.format_node(child, source, indent_level + 1, result);
                        }
                        _ => {
                            let text = child.utf8_text(source.as_bytes()).unwrap_or("");
                            if !result.ends_with('\n') && !result.ends_with(':') && !result.ends_with(' ') && !result.ends_with('(') && !result.is_empty() {
                                result.push(' ');
                            }
                            if matches!(ck, "on" | "if" | "for" | "each" | "function" | "enum") {
                                result.push_str(&text.to_lowercase());
                            } else {
                                self.format_node(child, source, indent_level, result);
                            }
                        }
                    }
                }
            }
            "alt_clause" | "altif_clause" => {
                for child in node.children(&mut cursor) {
                    let ck = child.kind();
                    match ck {
                        "alt" | "altif" => {
                            result.push_str(&child.utf8_text(source.as_bytes()).unwrap_or("").to_lowercase());
                        }
                        "then" => {
                            result.push_str(" then\n");
                        }
                        _ if self.is_statement(ck) => {
                            self.format_node(child, source, indent_level + 1, result);
                        }
                        "line_comment" | "block_comment" => {
                            self.format_node(child, source, indent_level + 1, result);
                        }
                        _ => {
                            if result.ends_with("alt") || result.ends_with("altif") {
                                result.push('\n');
                            }
                            self.format_node(child, source, indent_level, result);
                        }
                    }
                }
            }
            "binary_expression" => {
                if let (Some(left), Some(op), Some(right)) = (
                    node.child_by_field_name("left"),
                    node.child_by_field_name("operator"),
                    node.child_by_field_name("right"),
                ) {
                    self.format_node(left, source, indent_level, result);
                    result.push(' ');
                    result.push_str(&op.utf8_text(source.as_bytes()).unwrap_or("").to_lowercase());
                    result.push(' ');
                    self.format_node(right, source, indent_level, result);
                }
            }
            "expression_statement" | "declaration_statement" | "alias_statement" => {
                self.ensure_newline(result);
                self.append_indent(indent_level, result);
                for child in node.children(&mut cursor) {
                    self.format_node(child, source, indent_level, result);
                }
                result.push('\n');
            }
            "call_expression" => {
                if let Some(func) = node.child_by_field_name("function") {
                    self.format_node(func, source, indent_level, result);
                }
                result.push('(');
                
                let mut first_arg = true;
                for child in node.children(&mut cursor) {
                    // Skip the function node (which we already handled) and punctuation
                    if Some(child) == node.child_by_field_name("function") || child.kind() == "(" || child.kind() == ")" || child.kind() == "," {
                        continue;
                    }
                    if !first_arg {
                        result.push_str(", ");
                    }
                    self.format_node(child, source, indent_level, result);
                    first_arg = false;
                }
                result.push(')');
            }
            "line_comment" | "block_comment" => {
                self.ensure_newline(result);
                self.append_indent(indent_level, result);
                result.push_str(node.utf8_text(source.as_bytes()).unwrap_or("").trim());
                result.push('\n');
            }
            "identifier" | "number" | "string" | "boolean" => {
                result.push_str(node.utf8_text(source.as_bytes()).unwrap_or(""));
            }
            _ => {
                if node.child_count() == 0 {
                    result.push_str(node.utf8_text(source.as_bytes()).unwrap_or(""));
                } else {
                    for child in node.children(&mut cursor) {
                        self.format_node(child, source, indent_level, result);
                    }
                }
            }
        }
    }

    fn is_statement(&self, kind: &str) -> bool {
        kind.ends_with("_statement") || kind == "function_definition" || kind == "enum_definition"
    }

    fn append_indent(&self, level: usize, result: &mut String) {
        result.push_str(&"\t".repeat(level));
    }

    fn ensure_newline(&self, result: &mut String) {
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
    }

    fn ensure_blank_line(&self, result: &mut String) {
        self.ensure_newline(result);
        if !result.ends_with("\n\n") {
            result.push('\n');
        }
    }
}
