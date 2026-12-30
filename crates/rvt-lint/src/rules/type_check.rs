use std::collections::HashMap;

use anyhow::Context;
use tree_sitter::{Node, Query, QueryCursor, StreamingIterator};

use crate::Diagnostic;

#[derive(Clone, Debug)]
struct SymbolInfo {
    ty: String,
    kind: SymbolKind,
    range: tree_sitter::Range,
    used: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SymbolKind {
    Alias,
    Declaration,
}

pub struct TypeChecker {
    symbols: HashMap<String, SymbolInfo>,
    event_stack: Vec<String>,
}

impl TypeChecker {
    pub fn new() -> Self {
        Self {
            symbols: HashMap::new(),
            event_stack: Vec::new(),
        }
    }

    pub fn check(&mut self, root: Node, source: &str) -> anyhow::Result<Vec<Diagnostic>> {
        let mut diagnostics = Vec::new();
        self.collect_symbols(root, source, &mut diagnostics)?;
        self.validate_node(root, source, &mut diagnostics)?;

        let mut allocate_count = 0;
        count_allocations(root, &mut allocate_count);
        if allocate_count > 100 {
            diagnostics.push(Diagnostic::error(
                format!("This script allocates too many temporary objects ({allocate_count}/100)."),
                root.range(),
                "E010",
                "https://davidjcobb.github.io/ReachVariantEditor/script/variables.html",
            ));
        }

        for (name, info) in &self.symbols {
            if !info.used && matches!(info.kind, SymbolKind::Alias | SymbolKind::Declaration) {
                let kind = match info.kind {
                    SymbolKind::Alias => "alias",
                    SymbolKind::Declaration => "declaration",
                };
                diagnostics.push(Diagnostic::warning(
                    format!("`{name}` ({kind}) is declared but never used."),
                    info.range,
                    "W004",
                    "https://davidjcobb.github.io/ReachVariantEditor/script/alias.html",
                ));
            }
            if !is_snake_case(name) {
                diagnostics.push(Diagnostic::warning(
                    format!("Name `{name}` should use snake_case (for example: `my_name`)."),
                    info.range,
                    "W005",
                    "https://davidjcobb.github.io/ReachVariantEditor/script/syntax.html",
                ));
            }
        }

        Ok(diagnostics)
    }

    fn collect_symbols(
        &mut self,
        root: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> anyhow::Result<()> {
        let language = tree_sitter_rvt::language();
        self.collect_aliases(&language, root, source, diagnostics)?;
        self.collect_declarations(&language, root, source, diagnostics)?;
        self.collect_enum_symbols(&language, root, source)?;
        self.collect_function_symbols(&language, root, source)?;
        Ok(())
    }

    fn collect_aliases(
        &mut self,
        language: &tree_sitter::Language,
        root: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> anyhow::Result<()> {
        let query = Query::new(
            language,
            "(alias_statement name: (identifier) @name value: (_) @value)",
        )
        .context("Invalid tree-sitter query for aliases")?;
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, root, source.as_bytes());
        while let Some(m) = matches.next() {
            let Some(name_cap) = m.captures.iter().find(|c| c.index == 0) else {
                continue;
            };
            let Some(value_cap) = m.captures.iter().find(|c| c.index == 1) else {
                continue;
            };
            let name = node_text(name_cap.node, source);
            let ty = self.infer_type(value_cap.node, source);
            self.insert_symbol(
                name,
                ty,
                SymbolKind::Alias,
                name_cap.node.range(),
                diagnostics,
            );
        }
        Ok(())
    }

    fn collect_declarations(
        &mut self,
        language: &tree_sitter::Language,
        root: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> anyhow::Result<()> {
        let query = Query::new(
            language,
            "(declaration_statement name: (declaration_target) @name)",
        )
        .context("Invalid tree-sitter query for declarations")?;
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, root, source.as_bytes());
        while let Some(m) = matches.next() {
            let Some(cap) = m.captures.first() else {
                continue;
            };
            let name = node_text(cap.node, source);
            let ty = infer_type_from_name(&name).to_owned();
            self.insert_symbol(
                name,
                ty,
                SymbolKind::Declaration,
                cap.node.range(),
                diagnostics,
            );

            if let Some(parent) = cap.node.parent() {
                let has_priority = parent
                    .children(&mut parent.walk())
                    .any(|c| c.kind() == "network_priority_clause");
                if !has_priority {
                    diagnostics.push(Diagnostic::warning(
                        "This declaration is missing a network priority. Add one to make sync behavior explicit.",
                        parent.range(),
                        "W006",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/variables.html",
                    ));
                }
            }
        }
        Ok(())
    }

    fn collect_enum_symbols(
        &mut self,
        language: &tree_sitter::Language,
        root: Node,
        source: &str,
    ) -> anyhow::Result<()> {
        let name_query = Query::new(language, "(enum_definition name: (identifier) @name)")
            .context("Invalid tree-sitter query for enum names")?;
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&name_query, root, source.as_bytes());
        while let Some(m) = matches.next() {
            let Some(cap) = m.captures.first() else {
                continue;
            };
            let name = node_text(cap.node, source);
            self.symbols.entry(name).or_insert_with(|| SymbolInfo {
                ty: "enum".to_owned(),
                kind: SymbolKind::Declaration,
                range: cap.node.range(),
                used: true,
            });
        }

        if let Ok(value_query) = Query::new(
            language,
            "(enum_value name: [(identifier) (boolean)] @name)",
        ) {
            let mut cursor = QueryCursor::new();
            let mut matches = cursor.matches(&value_query, root, source.as_bytes());
            while let Some(m) = matches.next() {
                let Some(cap) = m.captures.first() else {
                    continue;
                };
                let name = node_text(cap.node, source);
                self.symbols.entry(name).or_insert_with(|| SymbolInfo {
                    ty: "enum_value".to_owned(),
                    kind: SymbolKind::Declaration,
                    range: cap.node.range(),
                    used: true,
                });
            }
        }
        Ok(())
    }

    fn collect_function_symbols(
        &mut self,
        language: &tree_sitter::Language,
        root: Node,
        source: &str,
    ) -> anyhow::Result<()> {
        let query = Query::new(language, "(function_definition name: (identifier) @name)")
            .context("Invalid tree-sitter query for functions")?;
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&query, root, source.as_bytes());
        while let Some(m) = matches.next() {
            let Some(cap) = m.captures.first() else {
                continue;
            };
            let name = node_text(cap.node, source);
            self.symbols.entry(name).or_insert_with(|| SymbolInfo {
                ty: "function".to_owned(),
                kind: SymbolKind::Declaration,
                range: cap.node.range(),
                used: true,
            });
        }
        Ok(())
    }

    fn insert_symbol(
        &mut self,
        name: String,
        ty: String,
        kind: SymbolKind,
        range: tree_sitter::Range,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if is_reserved_keyword(&name) {
            diagnostics.push(Diagnostic::error(
                format!("`{name}` is a reserved word, so it can't be used as a name."),
                range,
                "E011",
                "https://davidjcobb.github.io/ReachVariantEditor/script/syntax.html",
            ));
        }

        if self.symbols.contains_key(&name) {
            // RVT scripts commonly reuse alias names in different blocks/loops.
            // Without full scope resolution, treat as a warning to avoid false positives.
            diagnostics.push(Diagnostic::warning(
                format!(
                    "`{name}` is declared more than once. Use a different name to avoid confusion."
                ),
                range,
                "W007",
                "https://davidjcobb.github.io/ReachVariantEditor/script/variables.html",
            ));
            return;
        }

        self.symbols.insert(
            name,
            SymbolInfo {
                ty,
                kind,
                range,
                used: false,
            },
        );
    }

    fn validate_node(
        &mut self,
        node: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> anyhow::Result<()> {
        match node.kind() {
            "on_statement" => {
                let event = node
                    .child_by_field_name("event")
                    .map_or_default(|n| node_text(n, source));
                self.event_stack.push(event);
                let mut cursor = node.walk();
                for child in node.children(&mut cursor) {
                    self.validate_node(child, source, diagnostics)?;
                }
                self.event_stack.pop();
                return Ok(());
            }
            "declaration_statement" => {
                self.validate_declaration_statement(node, source, diagnostics);
            }
            "binary_expression" => {
                self.validate_binary_expression(node, source, diagnostics);
            }
            "call_expression" => {
                self.validate_call_expression(node, source, diagnostics);
            }
            "identifier" => {
                self.mark_identifier_used(node, source, diagnostics);
            }
            _ => {}
        }

        // Member/property access checks
        if node.kind() == "member_expression" {
            self.validate_member_expression(node, source, diagnostics);
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            // avoid double-walking the identifier we already handled except in contexts where needed;
            // mark_identifier_used is cheap and guards duplicates by kind context.
            self.validate_node(child, source, diagnostics)?;
        }
        Ok(())
    }

    fn validate_declaration_statement(
        &self,
        node: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let Some(name_node) = node.child_by_field_name("name") else {
            return;
        };
        let Some(value_node) = node.child_by_field_name("value") else {
            return;
        };
        let left_ty = infer_type_from_name(&node_text(name_node, source)).to_owned();
        let right_ty = self.infer_type(value_node, source);
        if !types_assignable(&left_ty, &right_ty) {
            diagnostics.push(Diagnostic::error(
                format!("Can't assign a {right_ty} value to a {left_ty} value here."),
                node.range(),
                "E006",
                "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
            ));
        }
    }

    fn validate_binary_expression(
        &self,
        node: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let (Some(left), Some(op), Some(right)) = (
            node.child_by_field_name("left"),
            node.child_by_field_name("operator"),
            node.child_by_field_name("right"),
        ) else {
            return;
        };

        let op_text = node_text(op, source);
        let left_ty = self.infer_type(left, source);
        let right_ty = self.infer_type(right, source);

        match op_text.as_str() {
            "+" | "-" | "*" | "/" | "%" => {
                if !is_numeric_like(&left_ty) || !is_numeric_like(&right_ty) {
                    diagnostics.push(Diagnostic::error(
                        format!(
                            "`{op_text}` only works with numbers, but this uses {left_ty} and {right_ty}."
                        ),
                        node.range(),
                        "E003",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
                    ));
                }
            }
            "<" | "<=" | ">" | ">=" => {
                if !is_numeric_like(&left_ty) || !is_numeric_like(&right_ty) {
                    diagnostics.push(Diagnostic::error(
                        format!(
                            "`{op_text}` compares numbers, but this uses {left_ty} and {right_ty}."
                        ),
                        node.range(),
                        "E004",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
                    ));
                }
            }
            "==" | "!=" => {
                if !types_compatible(&left_ty, &right_ty) {
                    diagnostics.push(Diagnostic::error(
                        format!("Can't compare {left_ty} and {right_ty} with `{op_text}`."),
                        node.range(),
                        "E005",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
                    ));
                }
            }
            "and" | "or" => {
                if !is_bool_like(&left_ty) || !is_bool_like(&right_ty) {
                    diagnostics.push(Diagnostic::error(
                        format!(
                            "`{op_text}` expects yes/no values, but this uses {left_ty} and {right_ty}."
                        ),
                        node.range(),
                        "E014",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
                    ));
                }
            }
            "=" => {
                // assignment compatibility
                if !types_assignable(&left_ty, &right_ty) {
                    diagnostics.push(Diagnostic::error(
                        format!("Can't assign a {right_ty} value to a {left_ty} value here."),
                        node.range(),
                        "E006",
                        "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
                    ));
                }
                // scoping hint for left side declarations/aliases is handled by symbol collection
            }
            _ => {}
        }
    }

    fn validate_call_expression(
        &self,
        node: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let Some(func) = node.child_by_field_name("function") else {
            return;
        };
        let func_name = node_text(func, source);
        let args = call_args(node);

        // Function argument validation (small built-in set; extend as grammar/language support grows)
        match func_name.as_str() {
            "rand" => {
                if args.len() != 1 {
                    diagnostics.push(arg_count_error(&func_name, 1, args.len(), node.range()));
                } else if let Some(arg) = args.first() {
                    let ty = self.infer_type(*arg, source);
                    if !is_numeric_like(&ty) {
                        diagnostics.push(arg_type_error(&func_name, 0, "number", &ty, arg.range()));
                    }
                }
            }
            "set_score" => {
                if args.len() == 2 {
                    let t0 = self.infer_type(args[0], source);
                    let t1 = self.infer_type(args[1], source);
                    if !matches!(t0.as_str(), "team" | "player" | "unknown") {
                        diagnostics.push(arg_type_error(
                            &func_name,
                            0,
                            "team|player",
                            &t0,
                            args[0].range(),
                        ));
                    }
                    if !is_numeric_like(&t1) {
                        diagnostics.push(arg_type_error(
                            &func_name,
                            1,
                            "number",
                            &t1,
                            args[1].range(),
                        ));
                    }
                } else {
                    diagnostics.push(arg_count_error(&func_name, 2, args.len(), node.range()));
                }
            }
            "send_incident" if args.is_empty() => {
                diagnostics.push(arg_count_error(&func_name, 1, 0, node.range()));
            }
            _ => {}
        }
    }

    fn validate_member_expression(
        &self,
        node: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let Some(object) = node.child_by_field_name("object") else {
            return;
        };
        let Some(property) = node.child_by_field_name("property") else {
            return;
        };
        let obj_ty = self.infer_type(object, source);
        let prop = node_text(property, source);

        // Minimal member-access validation for common cases.
        // Unknown/object-like builtins are allowed to avoid false positives on engine-provided APIs.
        if obj_ty == "number" && matches!(prop.as_str(), "score" | "team" | "frags" | "deaths") {
            diagnostics.push(Diagnostic::error(
                format!("`.{prop}` can't be used on a {obj_ty} value."),
                node.range(),
                "E007",
                "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
            ));
        }
        if obj_ty == "team" && matches!(prop.as_str(), "health" | "is_of_type" | "place_at_me") {
            diagnostics.push(Diagnostic::error(
                format!("`.{prop}` can't be used on a {obj_ty} value."),
                node.range(),
                "E007",
                "https://davidjcobb.github.io/ReachVariantEditor/script/types.html",
            ));
        }
    }

    fn mark_identifier_used(
        &mut self,
        node: Node,
        source: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        // Only count identifier uses (not definition sites in alias/declaration name fields).
        if let Some(parent) = node.parent() {
            match parent.kind() {
                "alias_statement" | "function_definition" => {
                    if parent
                        .child_by_field_name("name")
                        .is_some_and(|n| n.id() == node.id())
                    {
                        return;
                    }
                }
                "declaration_target" | "enum_definition" | "enum_value" => {
                    return;
                }
                "member_expression" => {
                    // property side is not a variable reference
                    if parent
                        .child_by_field_name("property")
                        .is_some_and(|n| n.id() == node.id())
                    {
                        // Event-context validation for common pseudo-properties/keywords if represented as identifiers.
                        // (Most are parsed as keywords/nodes; this is a safe no-op.)
                        return;
                    }
                }
                _ => {}
            }
        }

        let name = node_text(node, source);
        if name.is_empty() {
            return;
        }

        // Event context validation for known context-sensitive names when they appear as identifiers.
        if let Some(msg) = event_context_error(&name, self.current_event()) {
            diagnostics.push(Diagnostic::error(
                msg,
                node.range(),
                "E013",
                "https://davidjcobb.github.io/ReachVariantEditor/script/events.html",
            ));
        }

        // Ignore builtins/keywords-like globals commonly used in scripts.
        if is_builtin_identifier(&name) {
            return;
        }

        if let Some(sym) = self.symbols.get_mut(&name) {
            sym.used = true;
        } else if is_reserved_keyword(&name) {
            diagnostics.push(Diagnostic::error(
                format!("`{name}` is a reserved word, so it can't be used as a name."),
                node.range(),
                "E011",
                "https://davidjcobb.github.io/ReachVariantEditor/script/syntax.html",
            ));
        }
        // Unknown identifiers may be engine-provided; avoid false-positive hard errors.
    }

    fn current_event(&self) -> Option<&str> {
        self.event_stack.last().map(String::as_str)
    }

    fn infer_type(&self, node: Node, source: &str) -> String {
        match node.kind() {
            "number" | "percent" => "number".to_owned(),
            "string" => "string".to_owned(),
            "boolean" => "boolean".to_owned(),
            "identifier" => {
                let name = node_text(node, source);
                if let Some(sym) = self.symbols.get(&name) {
                    return sym.ty.clone();
                }
                infer_builtin_identifier_type(&name).unwrap_or_else(|| "unknown".to_owned())
            }
            "member_expression" => {
                let name = node_text(node, source);
                if let Some(sym) = self.symbols.get(&name) {
                    return sym.ty.clone();
                }
                // property-based fallback
                if let Some(prop) = node
                    .child_by_field_name("property")
                    .map(|n| node_text(n, source))
                {
                    return infer_member_property_type(&prop)
                        .unwrap_or_else(|| "unknown".to_owned());
                }
                "unknown".to_owned()
            }
            "subscript_expression" => {
                // Try to infer from object name (global.number[0], player.number[0], etc.)
                if let Some(obj) = node.child_by_field_name("object") {
                    let obj_text = node_text(obj, source);
                    let ty = infer_type_from_name(&obj_text);
                    if ty != "unknown" {
                        return ty.to_owned();
                    }
                    // e.g. player.number[...] where obj is member_expression "player.number"
                    if let Some((_, member_ty)) = obj_text.rsplit_once('.') {
                        if is_known_type_name(member_ty) {
                            return member_ty.to_owned();
                        }
                    }
                }
                "unknown".to_owned()
            }
            "call_expression" => {
                // Most builtin calls return numbers/bools depending on API; unknown by default.
                // A few common ones:
                if let Some(func) = node.child_by_field_name("function") {
                    let name = node_text(func, source);
                    return infer_call_return_type(&name).unwrap_or_else(|| "unknown".to_owned());
                }
                "unknown".to_owned()
            }
            "binary_expression" => {
                if let Some(op) = node.child_by_field_name("operator") {
                    let op_text = node_text(op, source);
                    return match op_text.as_str() {
                        "+" | "-" | "*" | "/" | "%" => "number".to_owned(),
                        "==" | "!=" | "<" | "<=" | ">" | ">=" | "and" | "or" => "bool".to_owned(),
                        _ => "unknown".to_owned(),
                    };
                }
                "unknown".to_owned()
            }
            "parenthesized_expression" => node
                .named_child(0)
                .map_or_else(|| "unknown".to_owned(), |n| self.infer_type(n, source)),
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

fn node_text(node: Node, source: &str) -> String {
    node.utf8_text(source.as_bytes())
        .unwrap_or_default()
        .to_owned()
}

fn infer_type_from_name(name: &str) -> &str {
    if name.contains(".number") || name.ends_with("number") {
        "number"
    } else if name.contains(".timer") || name.ends_with("timer") {
        "timer"
    } else if name.contains(".team") || name.ends_with("team") {
        "team"
    } else if name.contains(".player") || name.ends_with("player") {
        "player"
    } else if name.contains(".object") || name.ends_with("object") {
        "object"
    } else {
        "unknown"
    }
}

fn is_known_type_name(name: &str) -> bool {
    matches!(name, "number" | "timer" | "team" | "player" | "object")
}

fn is_numeric_like(ty: &str) -> bool {
    matches!(ty, "number" | "timer" | "unknown")
}

fn is_bool_like(ty: &str) -> bool {
    matches!(ty, "bool" | "unknown")
}

fn types_compatible(left: &str, right: &str) -> bool {
    if left == "unknown" || right == "unknown" {
        return true;
    }
    if left == right {
        return true;
    }
    // allow timer/number comparisons/assignments in practice
    is_numeric_like(left) && is_numeric_like(right) || left == "bool" || right == "bool"
}

fn types_assignable(left: &str, right: &str) -> bool {
    if left == "unknown" || right == "unknown" {
        return true;
    }
    if left == right {
        return true;
    }
    // Be permissive with numeric-ish assignments (timers/numbers) to avoid false positives.
    is_numeric_like(left) && is_numeric_like(right)
}

fn is_snake_case(name: &str) -> bool {
    if name.is_empty() {
        return true;
    }
    // Allow namespaced engine-style names like global.number[0] by checking segments.
    if name.chars().any(|c| c == '.' || c == '[' || c == ']') {
        return name
            .split(['.', '[', ']'])
            .filter(|s| !s.is_empty() && !s.chars().all(|c| c.is_ascii_digit()))
            .all(is_snake_case);
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return true;
    };
    if !(first.is_ascii_lowercase() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_reserved_keyword(name: &str) -> bool {
    matches!(
        name,
        "alias"
            | "declare"
            | "function"
            | "if"
            | "then"
            | "alt"
            | "altif"
            | "end"
            | "for"
            | "each"
            | "do"
            | "on"
            | "true"
            | "false"
            | "and"
            | "or"
            | "not"
            | "enum"
            | "inline"
    )
}

fn is_builtin_identifier(name: &str) -> bool {
    matches!(
        name,
        "global"
            | "player"
            | "object"
            | "team"
            | "current_player"
            | "current_object"
            | "current_team"
            | "no_object"
            | "no_player"
            | "no_team"
            | "none"
            | "relative"
            | "default"
    ) || is_known_type_name(name)
}

fn infer_builtin_identifier_type(name: &str) -> Option<String> {
    match name {
        "current_player" | "no_player" => Some("player".to_owned()),
        "current_object" | "no_object" => Some("object".to_owned()),
        "current_team" | "no_team" => Some("team".to_owned()),
        _ => None,
    }
}

fn infer_member_property_type(prop: &str) -> Option<String> {
    match prop {
        "timer" => Some("timer".to_owned()),
        "team" => Some("team".to_owned()),
        "player" => Some("player".to_owned()),
        "object" => Some("object".to_owned()),
        "number" | "score" | "frags" | "deaths" | "health" | "max_health" => {
            Some("number".to_owned())
        }
        _ => None,
    }
}

fn infer_call_return_type(name: &str) -> Option<String> {
    match name {
        "rand" | "get_distance_to" => Some("number".to_owned()),
        "is_of_type" => Some("bool".to_owned()),
        _ => None,
    }
}

fn call_args(node: Node) -> Vec<Node> {
    let function_id = node.child_by_field_name("function").map(|n| n.id());
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| Some(child.id()) != function_id)
        .collect()
}

fn arg_count_error(
    name: &str,
    expected: usize,
    actual: usize,
    range: tree_sitter::Range,
) -> Diagnostic {
    Diagnostic::error(
        format!("`{name}` expects {expected} argument(s), but {actual} were provided."),
        range,
        "E008",
        "https://davidjcobb.github.io/ReachVariantEditor/script/functions.html",
    )
}

fn arg_type_error(
    name: &str,
    index: usize,
    expected: &str,
    actual: &str,
    range: tree_sitter::Range,
) -> Diagnostic {
    Diagnostic::error(
        format!(
            "`{name}` argument {} should be a {expected}, but this is a {actual}.",
            index + 1
        ),
        range,
        "E009",
        "https://davidjcobb.github.io/ReachVariantEditor/script/functions.html",
    )
}

fn event_context_error(name: &str, current_event: Option<&str>) -> Option<String> {
    match (name, current_event) {
        ("current_player", Some(event @ ("pregame" | "init" | "object death"))) => Some(format!(
            "'current_player' is not valid in '{event}' event context"
        )),
        // `current_object` is commonly used in object loops too; only hard-error in clearly wrong event blocks.
        ("current_object", Some("pregame")) => {
            Some("'current_object' is not valid in 'pregame' event context".to_owned())
        }
        _ => None,
    }
}
