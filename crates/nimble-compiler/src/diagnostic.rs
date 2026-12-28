/// Half-open byte range into the source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }
    pub fn to(self, other: Span) -> Span {
        Span::new(self.start, other.end.max(self.end))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Diagnostic { message: message.into(), span }
    }

    /// 1-based line and column (columns count characters, not bytes).
    pub fn line_col(&self, source: &str) -> (usize, usize) {
        let before = &source[..self.span.start.min(source.len())];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let line = before.matches('\n').count() + 1;
        let col = before[line_start..].trim_start_matches('\u{feff}').chars().count() + 1;
        (line, col)
    }

    pub fn render(&self, path: &str, source: &str) -> String {
        let (line, col) = self.line_col(source);
        let text = source.lines().nth(line - 1).unwrap_or("").trim_start_matches('\u{feff}');
        // Keep tabs in the padding so the caret lines up.
        let pad: String = text.chars().take(col - 1).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let start = self.span.start.min(source.len());
        let end = self.span.end.clamp(start, source.len());
        let width = source[start..end].lines().next().unwrap_or("").chars().count().max(1);
        let gutter = " ".repeat(line.to_string().len());
        format!(
            "error: {}\n{gutter}--> {path}:{line}:{col}\n{gutter} |\n{line} | {text}\n{gutter} | {pad}{}\n",
            self.message,
            "^".repeat(width)
        )
    }
}
