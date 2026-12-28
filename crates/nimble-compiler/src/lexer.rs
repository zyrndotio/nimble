use crate::diagnostic::{Diagnostic, Span};
use crate::token::{keyword, StrPart, Token, TokenKind};

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let start = if source.starts_with('\u{feff}') { 3 } else { 0 };
    lex_range(source, start, source.len())
}

/// Lex `source[start..end]`; spans stay relative to the whole file.
pub(crate) fn lex_range(source: &str, start: usize, end: usize) -> Result<Vec<Token>, Diagnostic> {
    let mut lx = Lexer {
        src: &source[..end],
        pos: start,
    };
    let mut tokens = Vec::new();
    loop {
        let newline_before = lx.skip_trivia()?;
        let begin = lx.pos;
        let kind = match lx.peek() {
            None => TokenKind::Eof,
            Some(c) => lx.token(c)?,
        };
        let done = kind == TokenKind::Eof;
        tokens.push(Token {
            kind,
            span: Span::new(begin, lx.pos),
            newline_before,
        });
        if done {
            return Ok(tokens);
        }
    }
}

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }
    fn peek_second(&self) -> Option<char> {
        self.src[self.pos..].chars().nth(1)
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }
    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.pos += c.len_utf8();
        }
        found
    }
    fn error(&self, start: usize, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(message, Span::new(start, self.pos))
    }

    /// Skips whitespace and comments; reports whether a line break was crossed.
    fn skip_trivia(&mut self) -> Result<bool, Diagnostic> {
        let mut newline = false;
        loop {
            match (self.peek(), self.peek_second()) {
                (Some('\n'), _) => {
                    newline = true;
                    self.bump();
                }
                (Some(' ' | '\t' | '\r'), _) => {
                    self.bump();
                }
                (Some('/'), Some('/')) => {
                    while !matches!(self.peek(), None | Some('\n')) {
                        self.bump();
                    }
                }
                (Some('/'), Some('*')) => {
                    let start = self.pos;
                    self.pos += 2;
                    match self.src[self.pos..].find("*/") {
                        Some(i) => {
                            newline |= self.src[self.pos..self.pos + i].contains('\n');
                            self.pos += i + 2;
                        }
                        None => {
                            return Err(Diagnostic::new(
                                "unterminated block comment",
                                Span::new(start, start + 2),
                            ))
                        }
                    }
                }
                _ => return Ok(newline),
            }
        }
    }

    fn token(&mut self, c: char) -> Result<TokenKind, Diagnostic> {
        use TokenKind::*;
        if c.is_alphabetic() || c == '_' {
            return Ok(self.word());
        }
        if c.is_ascii_digit() {
            return self.number();
        }
        if c == '"' {
            return self.string();
        }
        if c == '\'' {
            return self.character();
        }
        let start = self.pos;
        self.bump();
        Ok(match c {
            '(' => LParen,
            ')' => RParen,
            '{' => LBrace,
            '}' => RBrace,
            '[' => LBracket,
            ']' => RBracket,
            ',' => Comma,
            ':' => Colon,
            '.' => {
                if self.eat('.') {
                    DotDot
                } else {
                    Dot
                }
            }
            '?' => Question,
            '+' => Plus,
            '-' => {
                if self.eat('>') {
                    Arrow
                } else {
                    Minus
                }
            }
            '*' => Star,
            '/' => Slash,
            '%' => Percent,
            '=' => {
                if self.eat('=') {
                    Eq
                } else {
                    Assign
                }
            }
            '!' => {
                if self.eat('=') {
                    Ne
                } else {
                    Bang
                }
            }
            '<' => {
                if self.eat('=') {
                    Le
                } else {
                    Lt
                }
            }
            '>' => {
                if self.eat('=') {
                    Ge
                } else {
                    Gt
                }
            }
            '&' => {
                if self.eat('&') {
                    AndAnd
                } else {
                    Amp
                }
            }
            '|' if self.eat('|') => OrOr,
            ';' => {
                return Err(self.error(
                    start,
                    "Nimble has no semicolons; end the statement with a new line",
                ))
            }
            other => {
                return Err(self.error(
                    start,
                    format!("unexpected character `{}`", other.escape_default()),
                ))
            }
        })
    }

    fn word(&mut self) -> TokenKind {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            self.bump();
        }
        let word = &self.src[start..self.pos];
        keyword(word).unwrap_or_else(|| TokenKind::Ident(word.to_string()))
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '_') {
            self.bump();
        }
    }

    fn number(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        self.digits();
        // `1..10` is a range, so a float needs a digit after the dot.
        let float =
            self.peek() == Some('.') && self.peek_second().is_some_and(|c| c.is_ascii_digit());
        if float {
            self.bump();
            self.digits();
        }
        if self.peek().is_some_and(|c| c.is_alphabetic()) {
            self.word();
            return Err(self.error(start, "invalid number literal"));
        }
        let text = self.src[start..self.pos].replace('_', "");
        if float {
            match text.parse::<f64>() {
                Ok(v) if v.is_finite() => Ok(TokenKind::Float(v)),
                _ => Err(self.error(start, "float literal is out of range")),
            }
        } else {
            text.parse()
                .map(TokenKind::Int)
                .map_err(|_| self.error(start, "integer literal is too large"))
        }
    }

    fn escape(&mut self) -> Result<char, Diagnostic> {
        let start = self.pos - 1;
        Ok(match self.bump() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('0') => '\0',
            Some(c @ ('\\' | '"' | '\'' | '{' | '}')) => c,
            _ => return Err(self.error(start, "unknown escape sequence")),
        })
    }

    fn string(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        self.bump();
        let mut parts = Vec::new();
        let mut text = String::new();
        loop {
            match self.bump() {
                None | Some('\n') => {
                    return Err(Diagnostic::new(
                        "unterminated string",
                        Span::new(start, start + 1),
                    ))
                }
                Some('"') => break,
                Some('\\') => text.push(self.escape()?),
                Some('{') => {
                    if !text.is_empty() {
                        parts.push(StrPart::Text(std::mem::take(&mut text)));
                    }
                    parts.push(StrPart::Expr(self.interpolation()?));
                }
                Some('}') => {
                    return Err(self.error(
                        self.pos - 1,
                        "write `\\}` for a literal `}` inside a string",
                    ))
                }
                Some(c) => text.push(c),
            }
        }
        if !text.is_empty() {
            parts.push(StrPart::Text(text));
        }
        Ok(TokenKind::Str(parts))
    }

    /// Finds the `}` closing an interpolation and returns the range inside it.
    fn interpolation(&mut self) -> Result<Span, Diagnostic> {
        let open = self.pos - 1;
        let start = self.pos;
        let mut depth = 0usize;
        let mut quoted = false;
        loop {
            match self.bump() {
                None | Some('\n') => {
                    return Err(Diagnostic::new(
                        "unterminated `{` in string (write `\\{` for a literal brace)",
                        Span::new(open, open + 1),
                    ))
                }
                Some('\\') if quoted => {
                    self.bump();
                }
                Some('"') => quoted = !quoted,
                Some('{') if !quoted => depth += 1,
                Some('}') if !quoted && depth > 0 => depth -= 1,
                Some('}') if !quoted => return Ok(Span::new(start, self.pos - 1)),
                _ => {}
            }
        }
    }

    fn character(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        self.bump();
        let value = match self.bump() {
            Some('\\') => self.escape()?,
            Some(c) if c != '\'' && c != '\n' => c,
            _ => return Err(self.error(start, "invalid character literal")),
        };
        if !self.eat('\'') {
            return Err(self.error(
                start,
                "unterminated character literal (lifetime annotations are not supported yet)",
            ));
        }
        Ok(TokenKind::Char(value))
    }
}
