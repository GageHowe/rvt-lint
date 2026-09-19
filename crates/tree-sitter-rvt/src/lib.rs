#![allow(unsafe_code)]
use tree_sitter::Language;

extern "C" {
    fn tree_sitter_rvt() -> Language;
}

/// Get the tree-sitter [Language] for this grammar.
pub fn language() -> Language {
    unsafe { tree_sitter_rvt() }
}

/// The content of the queries, if any.
pub const HIGHLIGHTS_QUERY: &str = include_str!("../../../vendor/tree-sitter-rvt/languages/rvt/highlights.scm");
pub const BRACKETS_QUERY: &str = include_str!("../../../vendor/tree-sitter-rvt/languages/rvt/brackets.scm");
pub const INDENTS_QUERY: &str = include_str!("../../../vendor/tree-sitter-rvt/languages/rvt/indents.scm");

#[cfg(test)]
mod tests {
    #[test]
    fn test_can_load_grammar() {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&super::language()).expect("Error loading RVT grammar");
    }
}
