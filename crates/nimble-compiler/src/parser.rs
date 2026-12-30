//! Hand-written recursive descent parser.
//!
//! Statement rule: a new line ends a statement, except inside `()`/`[]`,
//! after a trailing operator, or before a leading `.`.

use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::lex_range;
use crate::token::{StrPart, Token, TokenKind as T};

const MAX_DEPTH: usize = 64;
const MAX_CHAIN: usize = 256;
const MAX_ERRORS: usize = 20;

type Parse<X> = Result<X, Diagnostic>;

pub fn parse(source: &str, tokens: Vec<Token>) -> Result<Program, Vec<Diagnostic>> {
    let mut p = Parser {
        source,
        tokens,
        pos: 0,
        depth: 0,
        grouped: 0,
        no_struct: false,
        errors: Vec::new(),
    };
    let program = p.program();
    if p.errors.is_empty() {
        Ok(program)
    } else {
        p.errors.truncate(MAX_ERRORS);
        Err(p.errors)
    }
}

struct Parser<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
    /// Non-zero inside `()` or `[]`, where line breaks are insignificant.
    grouped: usize,
    /// Set in `when`/`while`/`each` headers, where `{` opens the body.
    no_struct: bool,
    errors: Vec<Diagnostic>,
}

impl Parser<'_> {
    // ----- token helpers -----

    fn peek(&self) -> &T {
        &self.tokens[self.pos].kind
    }
    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }
    fn newline(&self) -> bool {
        self.tokens[self.pos].newline_before
    }
    fn at(&self, kind: &T) -> bool {
        self.peek() == kind
    }
    /// True if the current token may continue the expression on this line.
    fn continues(&self) -> bool {
        self.grouped > 0 || !self.newline()
    }
    fn previous_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }
    fn advance(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        token
    }
    fn eat(&mut self, kind: &T) -> bool {
        let found = self.at(kind);
        if found {
            self.advance();
        }
        found
    }
    fn error(&self, expected: &str) -> Diagnostic {
        let message = match self.peek() {
            T::Reserved(word) => format!("`{word}` is reserved by Nimble but not supported yet"),
            T::Eof => format!("expected {expected}, found end of file"),
            _ => {
                let s = self.span();
                format!(
                    "expected {expected}, found `{}`",
                    &self.source[s.start..s.end]
                )
            }
        };
        Diagnostic::new(message, self.span())
    }
    fn expect(&mut self, kind: T, what: &str) -> Parse<()> {
        if self.eat(&kind) {
            Ok(())
        } else {
            Err(self.error(what))
        }
    }
    fn ident(&mut self) -> Parse<Ident> {
        match self.peek().clone() {
            T::Ident(name) => Ok(Ident {
                name,
                span: self.advance().span,
            }),
            T::State | T::Derive | T::Depends | T::Update => {
                let token = self.advance();
                let name = self.source[token.span.start..token.span.end].to_owned();
                Ok(Ident {
                    name,
                    span: token.span,
                })
            }
            _ => Err(self.error("a name")),
        }
    }
    fn path(&mut self) -> Parse<Vec<Ident>> {
        let mut path = vec![self.ident()?];
        while self.eat(&T::Dot) {
            path.push(self.ident()?);
        }
        Ok(path)
    }
    fn end_line(&self) -> Parse<()> {
        if self.newline() || matches!(self.peek(), T::Eof | T::RBrace) {
            return Ok(());
        }
        Err(match self.peek() {
            T::Reserved(_) => self.error("a new line"),
            _ => self.error("a new line after this statement"),
        })
    }
    fn nested<X>(&mut self, f: impl FnOnce(&mut Self) -> Parse<X>) -> Parse<X> {
        if self.depth >= MAX_DEPTH {
            return Err(Diagnostic::new("code is nested too deeply", self.span()));
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    /// Comma-separated list up to `close`; a trailing comma is allowed.
    fn list<X>(
        &mut self,
        close: T,
        what: &str,
        mut item: impl FnMut(&mut Self) -> Parse<X>,
    ) -> Parse<Vec<X>> {
        let saved = (self.grouped, self.no_struct);
        self.grouped += 1;
        self.no_struct = false;
        let mut items = Vec::new();
        let result = loop {
            if self.eat(&close) {
                break Ok(());
            }
            match item(self) {
                Ok(x) => items.push(x),
                Err(e) => break Err(e),
            }
            if !self.eat(&T::Comma) {
                break self.expect(close.clone(), what);
            }
        };
        (self.grouped, self.no_struct) = saved;
        result.map(|()| items)
    }

    // ----- error recovery -----

    /// Skip the broken construct that began at `start`, matching braces so that
    /// one mistake does not cascade into many.
    fn recover(&mut self, start: usize, error: Diagnostic, top_level: bool) {
        self.errors.push(error);
        let failed_at = self.pos;
        self.pos = start;
        self.grouped = 0;
        self.no_struct = false;
        let mut braces = 0usize;
        loop {
            match self.peek() {
                T::Eof => return,
                T::LBrace => braces += 1,
                T::RBrace if braces > 0 => braces -= 1,
                T::RBrace if !top_level && self.pos > start => return,
                _ => {}
            }
            self.advance();
            let boundary = braces == 0 && self.pos > failed_at && self.newline();
            let item_start = matches!(
                self.peek(),
                T::Fn
                    | T::Type
                    | T::Enum
                    | T::Const
                    | T::Let
                    | T::Var
                    | T::State
                    | T::Derive
                    | T::Public
                    | T::Private
                    | T::Use
                    | T::Reserved(_)
            );
            if (boundary && (!top_level || item_start))
                || (!top_level && braces == 0 && self.at(&T::RBrace))
            {
                return;
            }
        }
    }

    // ----- declarations -----

    fn program(&mut self) -> Program {
        let mut program = Program {
            module: Vec::new(),
            uses: Vec::new(),
            items: Vec::new(),
        };
        let header = self
            .expect(T::Module, "`module` declaration at the start of the file")
            .and_then(|()| self.path())
            .and_then(|path| self.end_line().map(|()| path));
        match header {
            Ok(path) => program.module = path,
            Err(e) => self.recover(0, e, true),
        }
        while !self.at(&T::Eof) && self.errors.len() < MAX_ERRORS {
            let start = self.pos;
            let result = if self.at(&T::Use) {
                if program.items.is_empty() {
                    self.use_decl().map(|u| program.uses.push(u))
                } else {
                    Err(Diagnostic::new(
                        "`use` must come before other declarations",
                        self.span(),
                    ))
                }
            } else {
                self.item().map(|i| program.items.push(i))
            };
            if let Err(e) = result.and_then(|()| self.end_line()) {
                self.recover(start, e, true);
            }
        }
        program
    }

    fn use_decl(&mut self) -> Parse<Use> {
        self.advance();
        let path = self.path()?;
        let alias = if self.eat(&T::As) {
            Some(self.ident()?)
        } else {
            None
        };
        Ok(Use { path, alias })
    }

    fn item(&mut self) -> Parse<Item> {
        let public = self.eat(&T::Public);
        if !public {
            self.eat(&T::Private);
        }
        let kind = match self.peek() {
            T::Fn => ItemKind::Function(self.function()?),
            T::Type => self.structure()?,
            T::Enum => self.enumeration()?,
            T::Let | T::Var | T::Const => ItemKind::Binding(self.binding()?),
            T::State => ItemKind::State(self.state_decl()?),
            T::Derive => ItemKind::Derive(self.derive_decl()?),
            _ => return Err(self.error(
                "a declaration (`fn`, `type`, `enum`, `const`, `let`, `var`, `state` or `derive`)",
            )),
        };
        Ok(Item { public, kind })
    }

    fn state_decl(&mut self) -> Parse<State> {
        self.advance();
        let name = self.ident()?;
        self.expect(T::Colon, "`:` and a type")?;
        let ty = self.ty()?;
        self.expect(T::Assign, "`=` and an initial value")?;
        let value = self.expr()?;
        Ok(State { name, ty, value })
    }

    fn derive_decl(&mut self) -> Parse<Derive> {
        self.advance();
        let name = self.ident()?;
        self.expect(T::Colon, "`:` and a type")?;
        let ty = self.ty()?;
        self.expect(T::Depends, "`depends` and an explicit dependency list")?;
        self.expect(T::LParen, "`(` after `depends`")?;
        let dependencies = self.list(T::RParen, "`,` or `)`", Self::ident)?;
        self.expect(T::Assign, "`=` and an expression")?;
        let value = self.expr()?;
        Ok(Derive {
            name,
            ty,
            dependencies,
            value,
        })
    }

    fn generics(&mut self) -> Parse<Vec<Ident>> {
        if !self.eat(&T::Lt) {
            return Ok(Vec::new());
        }
        self.list(T::Gt, "`,` or `>`", Self::ident)
    }

    fn param(&mut self) -> Parse<Param> {
        let name = self.ident()?;
        self.expect(T::Colon, "`:` and a type")?;
        Ok(Param {
            name,
            ty: self.ty()?,
        })
    }

    fn function(&mut self) -> Parse<Function> {
        self.advance();
        let name = self.ident()?;
        let generics = self.generics()?;
        self.expect(T::LParen, "`(`")?;
        let params = self.list(T::RParen, "`,` or `)`", Self::param)?;
        let return_type = if self.eat(&T::Arrow) {
            Some(self.ty()?)
        } else {
            None
        };
        let body = self.block()?;
        Ok(Function {
            name,
            generics,
            params,
            return_type,
            body,
        })
    }

    /// `{ member (newline | ,) ... }` used by `type` and `enum`.
    fn members<X>(&mut self, mut member: impl FnMut(&mut Self) -> Parse<X>) -> Parse<Vec<X>> {
        self.expect(T::LBrace, "`{`")?;
        let mut members = Vec::new();
        while !self.eat(&T::RBrace) {
            members.push(member(self)?);
            if !self.eat(&T::Comma) && !self.newline() && !self.at(&T::RBrace) {
                return Err(self.error("a new line, `,` or `}`"));
            }
        }
        Ok(members)
    }

    fn structure(&mut self) -> Parse<ItemKind> {
        self.advance();
        let name = self.ident()?;
        let generics = self.generics()?;
        let fields = self.members(Self::param)?;
        Ok(ItemKind::Struct {
            name,
            generics,
            fields,
        })
    }

    fn enumeration(&mut self) -> Parse<ItemKind> {
        self.advance();
        let name = self.ident()?;
        let generics = self.generics()?;
        let variants = self.members(|p| {
            let name = p.ident()?;
            let payload = if p.eat(&T::LParen) {
                p.list(T::RParen, "`,` or `)`", Self::ty)?
            } else {
                Vec::new()
            };
            Ok(Variant { name, payload })
        })?;
        Ok(ItemKind::Enum {
            name,
            generics,
            variants,
        })
    }

    fn ty(&mut self) -> Parse<Type> {
        self.nested(|p| {
            if p.eat(&T::Amp) {
                let mutable = p.eat(&T::Mut);
                return Ok(Type::Ref {
                    mutable,
                    inner: Box::new(p.ty()?),
                });
            }
            if let T::Int(n) = *p.peek() {
                p.advance();
                return Ok(Type::Length(n));
            }
            if !matches!(p.peek(), T::Ident(_)) {
                return Err(p.error("a type"));
            }
            let path = p.path()?;
            let args = if p.eat(&T::Lt) {
                p.list(T::Gt, "`,` or `>`", Self::ty)?
            } else {
                Vec::new()
            };
            Ok(Type::Named { path, args })
        })
    }

    // ----- statements -----

    fn block(&mut self) -> Parse<Block> {
        self.nested(|p| {
            p.expect(T::LBrace, "`{`")?;
            let saved = (p.grouped, p.no_struct);
            (p.grouped, p.no_struct) = (0, false);
            let mut body = Vec::new();
            while !p.at(&T::RBrace) && !p.at(&T::Eof) && p.errors.len() < MAX_ERRORS {
                let start = p.pos;
                match p.statement().and_then(|s| p.end_line().map(|()| s)) {
                    Ok(s) => body.push(s),
                    Err(e) => p.recover(start, e, false),
                }
            }
            (p.grouped, p.no_struct) = saved;
            p.expect(T::RBrace, "`}`")?;
            Ok(body)
        })
    }

    fn binding(&mut self) -> Parse<Binding> {
        let kind = match self.advance().kind {
            T::Let => BindingKind::Let,
            T::Var => BindingKind::Var,
            _ => BindingKind::Const,
        };
        let name = self.ident()?;
        let ty = if self.eat(&T::Colon) {
            Some(self.ty()?)
        } else {
            None
        };
        self.expect(T::Assign, "`=` and an initial value")?;
        let value = self.expr()?;
        Ok(Binding {
            kind,
            name,
            ty,
            value,
        })
    }

    fn update(&mut self) -> Parse<Stmt> {
        self.advance();
        let name = self.ident()?;
        self.expect(T::Assign, "`=` after the state name")?;
        Ok(Stmt::Update {
            name,
            value: self.expr()?,
        })
    }

    fn starts_update_statement(&self) -> bool {
        let Some(name) = self.tokens.get(self.pos + 1) else {
            return false;
        };
        matches!(name.kind, T::Ident(_)) && !name.newline_before
    }

    /// The expression in a `when`, `while` or `each` header.
    fn header(&mut self) -> Parse<Expr> {
        let saved = std::mem::replace(&mut self.no_struct, true);
        let result = self.expr();
        self.no_struct = saved;
        result
    }

    fn when(&mut self) -> Parse<Stmt> {
        self.advance();
        let condition = self.header()?;
        let then = self.block()?;
        let otherwise = if self.eat(&T::Otherwise) {
            if self.at(&T::When) {
                Some(vec![self.nested(Self::when)?])
            } else {
                Some(self.block()?)
            }
        } else {
            None
        };
        Ok(Stmt::When {
            condition,
            then,
            otherwise,
        })
    }

    fn statement(&mut self) -> Parse<Stmt> {
        Ok(match self.peek() {
            T::Let | T::Var | T::Const => Stmt::Binding(self.binding()?),
            T::Update if self.starts_update_statement() => self.update()?,
            T::When => self.when()?,
            T::While => {
                self.advance();
                let condition = self.header()?;
                Stmt::While {
                    condition,
                    body: self.block()?,
                }
            }
            T::Each => {
                self.advance();
                let name = self.ident()?;
                self.expect(T::In, "`in`")?;
                let iterable = self.header()?;
                Stmt::Each {
                    name,
                    iterable,
                    body: self.block()?,
                }
            }
            T::Give => {
                let keyword = self.advance().span;
                if self.newline() || matches!(self.peek(), T::RBrace | T::Eof) {
                    Stmt::Give(None, keyword)
                } else {
                    Stmt::Give(Some(self.expr()?), keyword)
                }
            }
            T::Ident(word) if word == "else" => {
                return Err(Diagnostic::new(
                    "Nimble uses `otherwise`, not `else`",
                    self.span(),
                ))
            }
            T::Ident(word) if word == "return" => {
                return Err(Diagnostic::new(
                    "Nimble uses `give`, not `return`",
                    self.span(),
                ))
            }
            _ => {
                let target = self.expr()?;
                if !self.at(&T::Assign) {
                    Stmt::Expr(target)
                } else {
                    let assignable = matches!(
                        target.kind,
                        ExprKind::Name(_)
                            | ExprKind::Field { .. }
                            | ExprKind::Index { .. }
                            | ExprKind::Unary {
                                op: UnaryOp::Deref,
                                ..
                            }
                    );
                    if !assignable {
                        return Err(Diagnostic::new(
                            "this expression cannot be assigned to",
                            target.span,
                        ));
                    }
                    self.advance();
                    Stmt::Assign {
                        target,
                        value: self.expr()?,
                    }
                }
            }
        })
    }

    // ----- expressions (lowest precedence first) -----

    fn expr(&mut self) -> Parse<Expr> {
        self.nested(|p| {
            let start = p.binary(0)?;
            if !(p.at(&T::DotDot) && p.continues()) {
                return Ok(start);
            }
            p.advance();
            let end = p.binary(0)?;
            let span = start.span.to(end.span);
            Ok(Expr {
                kind: ExprKind::Range {
                    start: Box::new(start),
                    end: Box::new(end),
                },
                span,
            })
        })
    }

    fn operator(&self) -> Option<(BinaryOp, u8)> {
        use BinaryOp::*;
        Some(match self.peek() {
            T::OrOr => (Or, 1),
            T::AndAnd => (And, 2),
            T::Eq => (Eq, 3),
            T::Ne => (Ne, 3),
            T::Lt => (Lt, 3),
            T::Le => (Le, 3),
            T::Gt => (Gt, 3),
            T::Ge => (Ge, 3),
            T::Plus => (Add, 4),
            T::Minus => (Sub, 4),
            T::Star => (Mul, 5),
            T::Slash => (Div, 5),
            T::Percent => (Rem, 5),
            _ => return None,
        })
    }

    fn binary(&mut self, min: u8) -> Parse<Expr> {
        let mut left = self.unary()?;
        let mut count = 0;
        let mut compared = false;
        while let Some((op, level)) = self.operator() {
            if level < min || !self.continues() {
                break;
            }
            if level == 3 && std::mem::replace(&mut compared, true) {
                return Err(Diagnostic::new(
                    "comparisons cannot be chained; combine them with `&&`",
                    self.span(),
                ));
            }
            count += 1;
            if count > MAX_CHAIN {
                return Err(Diagnostic::new(
                    "expression is too long; split it up",
                    self.span(),
                ));
            }
            self.advance();
            let right = self.binary(level + 1)?;
            let span = left.span.to(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Parse<Expr> {
        let start = self.span();
        let op = match self.peek() {
            T::Minus => UnaryOp::Negate,
            T::Bang => UnaryOp::Not,
            T::Star => UnaryOp::Deref,
            T::Amp => UnaryOp::Borrow,
            // `await` and friends fall through to a clear "not supported" error.
            _ => return self.postfix(),
        };
        self.advance();
        let op = if op == UnaryOp::Borrow && self.eat(&T::Mut) {
            UnaryOp::BorrowMut
        } else {
            op
        };
        let operand = self.nested(Self::unary)?;
        let span = start.to(operand.span);
        Ok(Expr {
            kind: ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
            span,
        })
    }

    /// `<Type, ...>` directly before `(`. Backtracks if it was a comparison.
    fn type_args(&mut self) -> Vec<Type> {
        let saved = self.pos;
        if self.eat(&T::Lt) {
            if let Ok(args) = self.list(T::Gt, "`>`", Self::ty) {
                if self.at(&T::LParen) && !args.is_empty() {
                    return args;
                }
            }
        }
        self.pos = saved;
        Vec::new()
    }

    fn postfix(&mut self) -> Parse<Expr> {
        let mut expr = self.primary()?;
        let mut count = 0;
        loop {
            count += 1;
            if count > MAX_CHAIN {
                return Err(Diagnostic::new(
                    "expression is too long; split it up",
                    self.span(),
                ));
            }
            let named = matches!(expr.kind, ExprKind::Name(_) | ExprKind::Field { .. });
            let type_args = if named && self.at(&T::Lt) && self.continues() {
                self.type_args()
            } else {
                Vec::new()
            };
            let kind = match self.peek() {
                T::Dot => {
                    self.advance();
                    let field = self.ident()?;
                    ExprKind::Field {
                        object: Box::new(expr_take(&mut expr)),
                        field,
                    }
                }
                T::LParen if self.continues() => {
                    self.advance();
                    let args = self.list(T::RParen, "`,` or `)`", Self::expr)?;
                    ExprKind::Call {
                        callee: Box::new(expr_take(&mut expr)),
                        type_args,
                        args,
                    }
                }
                T::LBracket if self.continues() => {
                    self.advance();
                    let mut index = self.list(T::RBracket, "`]`", Self::expr)?;
                    if index.len() != 1 {
                        return Err(Diagnostic::new(
                            "an index needs exactly one value",
                            self.previous_span(),
                        ));
                    }
                    ExprKind::Index {
                        object: Box::new(expr_take(&mut expr)),
                        index: Box::new(index.remove(0)),
                    }
                }
                T::Question if self.continues() => {
                    self.advance();
                    ExprKind::Try(Box::new(expr_take(&mut expr)))
                }
                T::LBrace if !self.no_struct && self.continues() => match path_of(&expr) {
                    Some(path) => {
                        self.advance();
                        let fields = self.list(T::RBrace, "`,` or `}`", |p| {
                            let name = p.ident()?;
                            p.expect(T::Colon, "`:`")?;
                            Ok((name, p.expr()?))
                        })?;
                        ExprKind::Struct { path, fields }
                    }
                    None => return Ok(expr),
                },
                _ => return Ok(expr),
            };
            expr.kind = kind;
            expr.span = expr.span.to(self.previous_span());
        }
    }

    fn primary(&mut self) -> Parse<Expr> {
        let span = self.span();
        let kind = match self.peek().clone() {
            T::Int(n) => ExprKind::Int(n),
            T::Float(n) => ExprKind::Float(n),
            T::Char(c) => ExprKind::Char(c),
            T::True => ExprKind::Bool(true),
            T::False => ExprKind::Bool(false),
            T::Ident(name) => ExprKind::Name(Ident { name, span }),
            T::State | T::Derive | T::Depends | T::Update => ExprKind::Name(Ident {
                name: self.source[span.start..span.end].to_owned(),
                span,
            }),
            T::Str(parts) => ExprKind::Str(self.string(parts)?),
            T::LParen => {
                self.advance();
                let mut inner = self.list(T::RParen, "`)`", Self::expr)?;
                if inner.len() != 1 {
                    return Err(Diagnostic::new(
                        "expected one expression in parentheses",
                        span.to(self.previous_span()),
                    ));
                }
                return Ok(inner.remove(0));
            }
            T::LBracket => {
                self.advance();
                let items = self.list(T::RBracket, "`,` or `]`", Self::expr)?;
                return Ok(Expr {
                    kind: ExprKind::List(items),
                    span: span.to(self.previous_span()),
                });
            }
            T::LBrace if !self.no_struct => {
                self.advance();
                let entries = self.list(T::RBrace, "`,` or `}`", |p| {
                    let key = p.expr()?;
                    p.expect(T::Colon, "`:`")?;
                    Ok((key, p.expr()?))
                })?;
                return Ok(Expr {
                    kind: ExprKind::Map(entries),
                    span: span.to(self.previous_span()),
                });
            }
            _ => return Err(self.error("an expression")),
        };
        self.advance();
        Ok(Expr { kind, span })
    }

    fn string(&mut self, parts: Vec<StrPart>) -> Parse<Vec<StringPart>> {
        let mut result = Vec::new();
        for part in parts {
            result.push(match part {
                StrPart::Text(t) => StringPart::Text(t),
                StrPart::Expr(range) => {
                    let tokens = lex_range(self.source, range.start, range.end)?;
                    let mut inner = Parser {
                        source: self.source,
                        tokens,
                        pos: 0,
                        depth: self.depth,
                        grouped: 1,
                        no_struct: false,
                        errors: Vec::new(),
                    };
                    let expr = inner.expr()?;
                    if !inner.at(&T::Eof) {
                        return Err(inner.error("`}`"));
                    }
                    StringPart::Expr(expr)
                }
            });
        }
        Ok(result)
    }
}

/// Moves an expression out, leaving a placeholder that the caller overwrites.
fn expr_take(expr: &mut Expr) -> Expr {
    let span = expr.span;
    std::mem::replace(
        expr,
        Expr {
            kind: ExprKind::Bool(false),
            span,
        },
    )
}

/// `a.b.C` as a path, if the expression is only names and dots.
fn path_of(expr: &Expr) -> Option<Vec<Ident>> {
    match &expr.kind {
        ExprKind::Name(name) => Some(vec![name.clone()]),
        ExprKind::Field { object, field } => {
            let mut path = path_of(object)?;
            path.push(field.clone());
            Some(path)
        }
        _ => None,
    }
}
