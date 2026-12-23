//! SEPL lexer: turns source text into tokens with INDENT/DEDENT structure.

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Keyword(String),
    Str(String),
    Num(f64),
    Op(String),
    Punct(String),
    Indent,
    Dedent,
    Eof,
}

impl Tok {
    pub fn as_text(&self) -> String {
        match self {
            Tok::Ident(s) | Tok::Keyword(s) | Tok::Str(s) => s.clone(),
            Tok::Op(s) | Tok::Punct(s) => s.clone(),
            Tok::Num(n) => format!("{}", n),
            Tok::Indent | Tok::Dedent | Tok::Eof => String::new(),
        }
    }
    pub fn as_num(&self) -> f64 {
        match self {
            Tok::Num(n) => *n,
            _ => 0.0,
        }
    }
    pub fn kw_is(&self, w: &str) -> bool {
        match self {
            Tok::Keyword(k) => k == w,
            Tok::Ident(x) => x.eq_ignore_ascii_case(w),
            _ => false,
        }
    }
    pub fn is_keyword(&self) -> bool {
        matches!(self, Tok::Keyword(_))
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub col: usize,
}

pub const KEYWORDS: &[&str] = &[
    // structure
    "create", "program", "called", "module", "class", "task",
    "define", "as", "receive", "return", "call",
    // io
    "say", "ask", "for", "answer", "number", "text", "boolean",
    // control
    "if", "otherwise", "repeat", "times", "while", "until",
    "each", "in", "skip", "this", "repetition", "stop", "repeating",
    // logic
    "and", "or", "not",
    // values
    "true", "false", "nothing",
    // collections
    "list", "dictionary", "add", "remove", "from", "to", "set",
    "clear", "sort", "reverse", "first", "last", "of", "items",
    "contains", "keys", "values", "has", "key",
    // errors
    "try", "an", "error", "occurs", "raise", "saying",
    // files
    "read", "the", "file", "write", "append", "exists",
    // modules
    "use", "import", "menu", "submenu",
    // editing
    "undo", "redo", "cut", "copy", "paste", "select",
    "aligned", "center",
    // types
    "convert",
    // oop
    "give", "it", "property", "new", "constructor", "extends",
    // gui
    "window", "button", "label", "box", "heading", "layout",
    "vertical", "horizontal", "grid", "scrollable", "tab",
    "its", "title", "size", "by", "show", "caption", "when",
    "clicked", "entered", "run", "event", "loop", "bind",
    // database
    "open", "database", "table", "column", "find", "all", "whose",
    "is", "change", "query", "parameters",
    "update", "delete", "where", "record", "records",
    "integer", "decimal", "date", "primary",
    // common
    "with", "default", "value", "current", "directory",
    // output colors and screen
    "cls", "close", "red", "green", "blue", "yellow", "magenta", "cyan",
    "white", "black", "gray", "brightred", "brightgreen", "brightblue",
    "brightyellow", "brightmagenta", "brightcyan", "brightwhite",
];

const IDENT_START: fn(char) -> bool = |c| c.is_ascii_alphabetic() || c == '_';
const IDENT_CONT: fn(char) -> bool = |c| c.is_ascii_alphanumeric() || c == '_';

#[derive(Debug, Clone)]
pub struct SeplError {
    pub code: &'static str,
    pub message: String,
    pub line: usize,
    pub col: usize,
    pub correction: Option<String>,
}

impl std::fmt::Display for SeplError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {} (line {}, col {})", self.code, self.message, self.line, self.col)?;
        if let Some(c) = &self.correction {
            write!(f, "\n  Expected: {}", c)?;
        }
        Ok(())
    }
}

pub type Result<T> = std::result::Result<T, SeplError>;

fn err(code: &'static str, message: impl Into<String>, line: usize, col: usize,
       correction: Option<&str>) -> SeplError {
    SeplError { code, message: message.into(), line, col, correction: correction.map(String::from) }
}

/// Tokenize SEPL source. Lines are split on '\n' (CR stripped); blank lines
/// and comments (`#`, `Note that ...`) produce nothing; indentation is
/// tracked in multiples of 4 spaces and emitted as Indent/Dedent tokens.
pub fn tokenize(source: &str) -> Result<Vec<Token>> {
    let mut out: Vec<Token> = Vec::new();
    let mut indents: Vec<usize> = vec![0];
    let mut paren_depth: usize = 0;

    for (i, raw_line) in source.split('\n').enumerate() {
        let line_num = i + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let stripped = line.trim();
        if stripped.is_empty() || stripped.starts_with('#')
            || stripped.to_ascii_lowercase().starts_with("note that") {
            continue;
        }

        let indent = line.len() - line.trim_start_matches(' ').len();
        if indent % 4 != 0 {
            return Err(err("E1000", "Invalid indentation", line_num, indent + 1,
                Some("Indentation must be a multiple of 4 spaces")));
        }

        if paren_depth == 0 {
            let top = *indents.last().unwrap();
            if indent > top {
                indents.push(indent);
                out.push(Token { tok: Tok::Indent, line: line_num, col: 1 });
            } else if indent < top {
                while indent < *indents.last().unwrap() {
                    indents.pop();
                    out.push(Token { tok: Tok::Dedent, line: line_num, col: 1 });
                }
                if indent != *indents.last().unwrap() {
                    return Err(err("E1000", "Inconsistent indentation", line_num, indent + 1,
                        Some("Indentation must match a previous block level")));
                }
            }
        }

        let bytes = line;
        let n = bytes.len();
        let mut pos = indent;
        while pos < n {
            let ch = bytes[pos..].chars().next().unwrap();
            let col = pos + 1;
            if ch == ' ' || ch == '\t' {
                pos += 1;
                continue;
            }
            if ch == '#' {
                break;
            }
            if ch == '"' {
                let mut end = pos + 1;
                let mut buf = String::new();
                while end < n && !bytes[end..].starts_with('"') {
                    let c = bytes[end..].chars().next().unwrap();
                    if c == '\\' && end + c.len_utf8() < n {
                        // SEPL consumes the next character raw ("\n" -> "n")
                        let nc = bytes[end + c.len_utf8()..].chars().next().unwrap();
                        buf.push(nc);
                        end += c.len_utf8() + nc.len_utf8();
                    } else {
                        buf.push(c);
                        end += c.len_utf8();
                    }
                }
                if end >= n {
                    return Err(err("E1000", "Unterminated string", line_num, col,
                        Some("Add closing quote")));
                }
                out.push(Token { tok: Tok::Str(buf), line: line_num, col });
                pos = end + 1;
                continue;
            }
            let is_digit = ch.is_ascii_digit();
            let is_neg_num = ch == '-' && pos + 1 < n
                && bytes[pos + 1..].chars().next().map_or(false, |c| c.is_ascii_digit())
                && (pos == 0 || "+-*/%^=(<>, ".contains(bytes.as_bytes()[pos - 1] as char));
            if is_digit || is_neg_num {
                let start = pos;
                if ch == '-' {
                    pos += 1;
                }
                while pos < n && (bytes[pos..].chars().next().map_or(false, |c| c.is_ascii_digit() || c == '.')) {
                    pos += 1;
                }
                let text = &bytes[start..pos];
                let num: f64 = text.parse().map_err(|_| {
                    err("E1000", format!("Bad number '{}'", text), line_num, start + 1, None)
                })?;
                out.push(Token { tok: Tok::Num(num), line: line_num, col: start + 1 });
                continue;
            }
            if IDENT_START(ch) {
                let start = pos;
                while pos < n && IDENT_CONT(bytes[pos..].chars().next().unwrap()) {
                    pos += 1;
                }
                let word = &bytes[start..pos];
                let low = word.to_ascii_lowercase();
                if KEYWORDS.contains(&low.as_str()) {
                    out.push(Token { tok: Tok::Keyword(low), line: line_num, col: start + 1 });
                } else {
                    out.push(Token { tok: Tok::Ident(word.to_string()), line: line_num, col: start + 1 });
                }
                continue;
            }
            let two = &bytes[pos..(pos + 2).min(n)];
            if ["==", "!=", ">=", "<=", "->"].contains(&two) {
                out.push(Token { tok: Tok::Op(two.to_string()), line: line_num, col });
                pos += 2;
                continue;
            }
            if "+-*/%^=<>!()".contains(ch) {
                if ch == '(' {
                    paren_depth += 1;
                } else if ch == ')' {
                    paren_depth = paren_depth.saturating_sub(1);
                }
                out.push(Token { tok: Tok::Op(ch.to_string()), line: line_num, col });
                pos += 1;
                continue;
            }
            if "[]{},".contains(ch) {
                if ch == '[' {
                    paren_depth += 1;
                } else if ch == ']' {
                    paren_depth = paren_depth.saturating_sub(1);
                }
                out.push(Token { tok: Tok::Punct(ch.to_string()), line: line_num, col });
                pos += 1;
                continue;
            }
            if ch == ':' || ch == '.' {
                // ':' and '.' are contextual: outside parens they end a
                // statement header / join names, so emit Punct.
                if ch == ':' {
                    out.push(Token { tok: Tok::Op(":".into()), line: line_num, col });
                } else {
                    out.push(Token { tok: Tok::Punct(".".into()), line: line_num, col });
                }
                pos += 1;
                continue;
            }
            return Err(err("E1000", format!("Unexpected character '{}'", ch), line_num, col,
                Some("Remove or escape the character")));
        }
    }

    let last = out.last().map(|t| t.line).unwrap_or(1);
    while indents.len() > 1 {
        indents.pop();
        out.push(Token { tok: Tok::Dedent, line: last, col: 1 });
    }
    out.push(Token { tok: Tok::Eof, line: last + 1, col: 1 });
    Ok(out)
}
