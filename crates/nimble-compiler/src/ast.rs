use crate::diagnostic::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug)]
pub struct Program {
    pub module: Vec<Ident>,
    pub uses: Vec<Use>,
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub struct Use {
    pub path: Vec<Ident>,
    pub alias: Option<Ident>,
}

#[derive(Debug)]
pub struct Item {
    pub public: bool,
    pub kind: ItemKind,
}

#[derive(Debug)]
pub enum ItemKind {
    Function(Function),
    Struct {
        name: Ident,
        generics: Vec<Ident>,
        fields: Vec<Param>,
    },
    Enum {
        name: Ident,
        generics: Vec<Ident>,
        variants: Vec<Variant>,
    },
    Binding(Binding),
    State(State),
    Derive(Derive),
}

#[derive(Debug)]
pub struct Function {
    pub name: Ident,
    pub generics: Vec<Ident>,
    pub params: Vec<Param>,
    pub return_type: Option<Type>,
    pub body: Block,
}

#[derive(Debug)]
pub struct Param {
    pub name: Ident,
    pub ty: Type,
}

#[derive(Debug)]
pub struct Variant {
    pub name: Ident,
    pub payload: Vec<Type>,
}

#[derive(Debug)]
pub enum Type {
    Named {
        path: Vec<Ident>,
        args: Vec<Type>,
    },
    /// A number used as a type argument, as in `Array<Float, 10>`.
    Length(u64),
    Ref {
        mutable: bool,
        inner: Box<Type>,
    },
}

pub type Block = Vec<Stmt>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    Let,
    Var,
    Const,
}

#[derive(Debug)]
pub struct Binding {
    pub kind: BindingKind,
    pub name: Ident,
    pub ty: Option<Type>,
    pub value: Expr,
}

#[derive(Debug)]
pub struct State {
    pub name: Ident,
    pub ty: Type,
    pub value: Expr,
}

#[derive(Debug)]
pub struct Derive {
    pub name: Ident,
    pub ty: Type,
    pub dependencies: Vec<Ident>,
    pub value: Expr,
}

#[derive(Debug)]
pub enum Stmt {
    Binding(Binding),
    Update {
        name: Ident,
        value: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    /// The span is that of the `give` keyword.
    Give(Option<Expr>, Span),
    When {
        condition: Expr,
        then: Block,
        otherwise: Option<Block>,
    },
    While {
        condition: Expr,
        body: Block,
    },
    Each {
        name: Ident,
        iterable: Expr,
        body: Block,
    },
    Expr(Expr),
}

#[derive(Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug)]
pub enum StringPart {
    Text(String),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
    Deref,
    Borrow,
    BorrowMut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug)]
pub enum ExprKind {
    Int(u64),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(Vec<StringPart>),
    Name(Ident),
    List(Vec<Expr>),
    Map(Vec<(Expr, Expr)>),
    Struct {
        path: Vec<Ident>,
        fields: Vec<(Ident, Expr)>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        type_args: Vec<Type>,
        args: Vec<Expr>,
    },
    Field {
        object: Box<Expr>,
        field: Ident,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    Try(Box<Expr>),
}
