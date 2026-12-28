//! Indentation-aware lexer for the SEPL console runtime.
//!
//! Mirrors sepl.py's lexer: 4-space indentation blocks, `#` comments,
//! `Note that ...` lines vanish entirely, strings understand \n \t \r \\ \"
//! and keep unknown escapes, numbers split into whole and decimal.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Int(i128),
    Float(f64),
    Str(String),
    Ident(String),
    Keyword(String),
    Op(String),
    Indent,
    Dedent,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.tok {
            Tok::Int(v) => write!(f, "{}", v),
            Tok::Float(v) => write!(f, "{}", v),
            Tok::Str(s) => write!(f, "\"{}\"", s),
            Tok::Ident(s) | Tok::Keyword(s) | Tok::Op(s) => write!(f, "{}", s),
            Tok::Indent => write!(f, "INDENT"),
            Tok::Dedent => write!(f, "DEDENT"),
            Tok::Eof => write!(f, "end of file"),
        }
    }
}

#[derive(Debug)]
pub struct LexError {
    pub msg: String,
    pub line: usize,
    pub source: String,
    pub correction: String,
}

const KEYWORDS: &[&str] = &[
    "create", "program", "called", "module", "class", "task", "define", "as",
    "receive", "return", "call", "say", "ask", "for", "answer", "number",
    "text", "boolean", "if", "otherwise", "repeat", "times", "while", "until",
    "each", "in", "skip", "this", "repetition", "stop", "repeating", "and",
    "or", "not", "true", "false", "nothing", "list", "dictionary", "add",
    "remove", "from", "to", "set", "clear", "sort", "reverse", "first",
    "last", "of", "items", "contains", "keys", "values", "has", "key", "try",
    "an", "error", "occurs", "raise", "saying", "read", "the", "file",
    "write", "append", "exists", "use", "import", "menu", "submenu", "undo",
    "redo", "cut", "copy", "paste", "select", "aligned", "center", "convert",
    "give", "it", "property", "new", "constructor", "extends", "window",
    "button", "label", "box", "heading", "layout", "vertical", "horizontal",
    "grid", "scrollable", "tab", "its", "title", "size", "by", "show",
    "caption", "when", "clicked", "entered", "run", "event", "loop", "bind",
    "open", "database", "table", "column", "find", "all", "whose", "is",
    "change", "query", "parameters", "with", "default", "value", "current",
    "directory", "cls", "close", "red", "green", "blue", "yellow", "magenta",
    "cyan", "white", "black", "gray", "brightred", "brightgreen",
    "brightblue", "brightyellow", "brightmagenta", "brightcyan",
    "brightwhite",
];

pub fn is_keyword(s: &str) -> bool {
    KEYWORDS.contains(&s)
}

/// Case-insensitive keyword match against a token, as sepl.py's
/// match_keyword does (IDENT or KEYWORD both accepted).
pub fn word_is(tok: &Token, word: &str) -> bool {
    match &tok.tok {
        Tok::Ident(s) | Tok::Keyword(s) => s.eq_ignore_ascii_case(word),
        _ => false,
    }
}

pub fn lex(src: &str) -> Result<Vec<Token>, LexError> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut indent_stack: Vec<usize> = vec![0];
    let mut paren_depth: usize = 0;
    let raw_lines: Vec<&str> = src.lines().collect();
    let nlines = raw_lines.len();

    for (i, raw) in raw_lines.iter().enumerate() {
        let line_num = i + 1;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let stripped = line.trim();
        if stripped.is_empty()
            || stripped.starts_with('#')
            || stripped.to_lowercase().starts_with("note that")
        {
            continue;
        }
        let indent = line.len() - line.trim_start_matches(' ').len();
        if indent % 4 != 0 {
            return Err(LexError {
                msg: "Invalid indentation".into(),
                line: line_num,
                source: stripped.to_string(),
                correction: "Indentation must be a multiple of 4 spaces".into(),
            });
        }
        if paren_depth == 0 {
            let top = *indent_stack.last().unwrap();
            if indent > top {
                indent_stack.push(indent);
                tokens.push(Token { tok: Tok::Indent, line: line_num });
            } else if indent < top {
                while indent < *indent_stack.last().unwrap() {
                    indent_stack.pop();
                    tokens.push(Token { tok: Tok::Dedent, line: line_num });
                }
                if indent != *indent_stack.last().unwrap() {
                    return Err(LexError {
                        msg: "Inconsistent indentation".into(),
                        line: line_num,
                        source: stripped.to_string(),
                        correction: "Indentation must match a previous block level".into(),
                    });
                }
            }
        }
        let chars: Vec<char> = line.chars().collect();
        let n = chars.len();
        let mut pos = line.chars().take_while(|c| *c == ' ').count();
        while pos < n {
            let ch = chars[pos];
            match ch {
                ' ' | '\t' => {
                    pos += 1;
                }
                '#' => break,
                '"' => {
                    let mut buf = String::new();
                    let mut end = pos + 1;
                    while end < n && chars[end] != '"' {
                        let c = chars[end];
                        if c == '\\' && end + 1 < n {
                            let nx = chars[end + 1];
                            match nx {
                                'n' => buf.push('\n'),
                                't' => buf.push('\t'),
                                'r' => buf.push('\r'),
                                '\\' | '"' => buf.push(nx),
                                _ => {
                                    buf.push('\\');
                                    buf.push(nx);
                                }
                            }
                            end += 2;
                        } else {
                            buf.push(c);
                            end += 1;
                        }
                    }
                    if end >= n {
                        return Err(LexError {
                            msg: "Unterminated string".into(),
                            line: line_num,
                            source: stripped.to_string(),
                            correction: "Add closing quote".into(),
                        });
                    }
                    tokens.push(Token { tok: Tok::Str(buf), line: line_num });
                    pos = end + 1;
                }
                '0'..='9' => {
                    let mut end = pos;
                    let mut is_float = false;
                    while end < n && (chars[end].is_ascii_digit() || chars[end] == '.') {
                        if chars[end] == '.' {
                            if is_float || (end + 1 >= n || !chars[end + 1].is_ascii_digit()) {
                                break;
                            }
                            is_float = true;
                        }
                        end += 1;
                    }
                    if end < n && (chars[end] == 'e' || chars[end] == 'E') {
                        let mut e2 = end + 1;
                        if e2 < n && (chars[e2] == '+' || chars[e2] == '-') {
                            e2 += 1;
                        }
                        if e2 < n && chars[e2].is_ascii_digit() {
                            is_float = true;
                            e2 += 1;
                            while e2 < n && chars[e2].is_ascii_digit() {
                                e2 += 1;
                            }
                            end = e2;
                        }
                    }
                    let text: String = chars[pos..end].iter().collect();
                    if is_float {
                        tokens.push(Token {
                            tok: Tok::Float(text.parse::<f64>().map_err(|_| LexError {
                                msg: format!("Bad number '{}'", text),
                                line: line_num,
                                source: stripped.to_string(),
                                correction: String::new(),
                            })?),
                            line: line_num,
                        });
                    } else {
                        tokens.push(Token {
                            tok: Tok::Int(text.parse::<i128>().map_err(|_| LexError {
                                msg: format!("Bad number '{}'", text),
                                line: line_num,
                                source: stripped.to_string(),
                                correction: String::new(),
                            })?),
                            line: line_num,
                        });
                    }
                    pos = end;
                }
                c if c == '_' || c.is_ascii_alphabetic() => {
                    let mut end = pos;
                    while end < n {
                        let c2 = chars[end];
                        if c2 == '_' || c2.is_ascii_alphanumeric() {
                            end += 1;
                        } else {
                            break;
                        }
                    }
                    let word: String = chars[pos..end].iter().collect();
                    // sepl.py convention: a word whose lowercase form is a
                    // keyword lexes as the lowercase keyword, so `Say` and
                    // `say` are the same word
                    let low = word.to_lowercase();
                    if is_keyword(&low) {
                        tokens.push(Token { tok: Tok::Keyword(low), line: line_num });
                    } else {
                        tokens.push(Token { tok: Tok::Ident(word), line: line_num });
                    }
                    pos = end;
                }
                '=' | '!' | '>' | '<' => {
                    if pos + 1 < n && chars[pos + 1] == '=' {
                        tokens.push(Token {
                            tok: Tok::Op(format!("{}=", ch)),
                            line: line_num,
                        });
                        pos += 2;
                    } else {
                        tokens.push(Token { tok: Tok::Op(ch.to_string()), line: line_num });
                        pos += 1;
                    }
                }
                '+' | '-' | '*' | '/' | '%' | '^' | '(' | ')' | '[' | ']' | '{' | '}'
                | ',' | ':' | '.' => {
                    if ch == '(' || ch == '[' || ch == '{' {
                        paren_depth += 1;
                    } else if ch == ')' || ch == ']' || ch == '}' {
                        paren_depth = paren_depth.saturating_sub(1);
                    }
                    tokens.push(Token { tok: Tok::Op(ch.to_string()), line: line_num });
                    pos += 1;
                }
                other => {
                    return Err(LexError {
                        msg: format!("Unexpected character '{}'", other),
                        line: line_num,
                        source: stripped.to_string(),
                        correction: String::new(),
                    });
                }
            }
        }
    }
    while indent_stack.len() > 1 {
        indent_stack.pop();
        tokens.push(Token { tok: Tok::Dedent, line: nlines });
    }
    tokens.push(Token { tok: Tok::Eof, line: nlines + 1 });
    Ok(tokens)
}

/// Render a token for error messages and clause matching.
pub fn tok_text(t: &Token) -> String {
    match &t.tok {
        Tok::Int(v) => v.to_string(),
        Tok::Float(v) => v.to_string(),
        Tok::Str(s) | Tok::Ident(s) | Tok::Keyword(s) | Tok::Op(s) => s.clone(),
        Tok::Indent => "INDENT".into(),
        Tok::Dedent => "DEDENT".into(),
        Tok::Eof => String::new(),
    }
}
