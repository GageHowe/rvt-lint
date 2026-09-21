#![allow(unsafe_code)]
use tree_sitter::Language;

extern "C" {
    fn tree_sitter_rvt() -> Language;
}

pub fn language() -> Language {
    unsafe { tree_sitter_rvt() }
}
