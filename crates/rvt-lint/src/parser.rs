use anyhow::Result;

pub enum Node {
    Block(Vec<Node>),
    Statement(String),
}

pub struct Ast {
    pub root: Node,
}

pub fn parse(source: &str) -> Result<Ast> {
    // Basic placeholder for a recursive descent parser
    // For now, it just creates a dummy AST
    Ok(Ast {
        root: Node::Block(vec![Node::Statement(source.to_string())]),
    })
}
