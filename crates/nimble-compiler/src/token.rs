use crate::diagnostic::Span;

#[derive(Debug, Clone, PartialEq)]
pub enum StrPart {
    Text(String),
    /// Source range of an interpolated `{expression}`.
    Expr(Span),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Int(u64),
    Float(f64),
    Str(Vec<StrPart>),
    Char(char),

    Module,
    Use,
    As,
    Const,
    Let,
    Var,
    State,
    Derive,
    Depends,
    Fn,
    Give,
    Update,
    Type,
    Enum,
    When,
    Otherwise,
    While,
    Each,
    In,
    Public,
    Private,
    True,
    False,
    Mut,
    /// A word in the specification that this phase does not implement.
    Reserved(&'static str),

    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Dot,
    DotDot,
    Arrow,
    Question,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    Amp,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// True if at least one line break separates this token from the previous one.
    pub newline_before: bool,
}

pub const RESERVED: &[&str] = &[
    "system", "rule", "on", "emit", "event", "output", "run", "match", "async", "await", "spawn",
    "unsafe",
];

pub fn keyword(word: &str) -> Option<TokenKind> {
    use TokenKind::*;
    Some(match word {
        "module" => Module,
        "use" => Use,
        "as" => As,
        "const" => Const,
        "let" => Let,
        "var" => Var,
        "state" => State,
        "derive" => Derive,
        "depends" => Depends,
        "fn" => Fn,
        "give" => Give,
        "update" => Update,
        "type" => Type,
        "enum" => Enum,
        "when" => When,
        "otherwise" => Otherwise,
        "while" => While,
        "each" => Each,
        "in" => In,
        "public" => Public,
        "private" => Private,
        "true" => True,
        "false" => False,
        "mut" => Mut,
        _ => return RESERVED.iter().find(|r| **r == word).map(|r| Reserved(r)),
    })
}
