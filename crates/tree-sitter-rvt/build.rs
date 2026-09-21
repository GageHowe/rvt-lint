fn main() {
    let src_dir = std::path::Path::new("../../vendor/tree-sitter-rvt/src");
    cc::Build::new()
        .include(src_dir)
        .file(src_dir.join("parser.c"))
        .compile("tree-sitter-rvt");
}
