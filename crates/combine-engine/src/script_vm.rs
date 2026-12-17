//! Sandboxed Luau-Compatible Macro / Controller Scripting VM (`V2-087`).
//!
//! Pure-Rust deterministic embedded scripting engine with:
//! - Luau-compatible syntax (`local`, optional `: type` annotations, `if/elseif/else/end`,
//!   `while/do/end`, `for i = a, b, c do/end`, `repeat/until`, `function`, tables, closures-free
//!   scoped locals & globals, `--` and `--[[ ]]` comments)
//! - Deterministic execution fuel/instruction budget & recursion depth cap
//! - Strict NaN/Infinity rejection at engine command boundaries
//! - Atomic hot-reload (`ScriptRuntime::reload`) preserving last-known-good script on error
//! - Direct bindings to [`EngineDoorRouter`], [`EngineServiceState`], [`CommandTx`], and MIDI macros
//! - Deterministic [`ScriptTestBench`] harness
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::collections::BTreeMap;

use combine_api::{CommandEnvelope, CommandSource, DeckId, TimestampNs};

use crate::cmd_ring::CommandTx;
use crate::json_lite::JsonValue;
use crate::service::{EngineDoorRouter, EngineServiceState};

/// Default per-invocation instruction/fuel cap preventing runaway scripts.
pub const DEFAULT_FUEL_LIMIT: u64 = 10_000;
/// Maximum call stack depth.
pub const DEFAULT_MAX_CALL_DEPTH: usize = 32;
/// Maximum entries permitted in a single script table.
pub const MAX_TABLE_ENTRIES: usize = 512;
/// Maximum print log lines retained per VM instance.
pub const MAX_LOG_LINES: usize = 128;

/// Error returned by script compilation, hot-reload, or sandboxed execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptError {
    LexError(String),
    ParseError(String),
    FuelExhausted { executed: u64, limit: u64 },
    StackOverflow { depth: usize },
    RuntimeError(String),
    InvalidNumber(String),
    InvalidDeck(i64),
    BridgeError(String),
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LexError(m) => write!(f, "lex error: {m}"),
            Self::ParseError(m) => write!(f, "parse error: {m}"),
            Self::FuelExhausted { executed, limit } => {
                write!(f, "fuel exhausted ({executed}/{limit})")
            }
            Self::StackOverflow { depth } => write!(f, "call stack overflow at depth {depth}"),
            Self::RuntimeError(m) => write!(f, "runtime error: {m}"),
            Self::InvalidNumber(m) => write!(f, "invalid number: {m}"),
            Self::InvalidDeck(d) => write!(f, "invalid deck index {d}"),
            Self::BridgeError(m) => write!(f, "engine bridge error: {m}"),
        }
    }
}

/// Dynamic Luau-compatible runtime value.
#[derive(Debug, Clone, PartialEq)]
pub enum ScriptValue {
    Nil,
    Bool(bool),
    Number(f64),
    String(String),
    Table(BTreeMap<String, ScriptValue>),
}

impl ScriptValue {
    pub fn is_truthy(&self) -> bool {
        !matches!(self, Self::Nil | Self::Bool(false))
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_finite_f32(&self, label: &str) -> Result<f32, ScriptError> {
        match self {
            Self::Number(n) if n.is_finite() => Ok(*n as f32),
            Self::Number(_) => Err(ScriptError::InvalidNumber(format!("{label} is non-finite"))),
            _ => Err(ScriptError::RuntimeError(format!("{label} expected number"))),
        }
    }

    pub fn as_bool(&self) -> bool {
        self.is_truthy()
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Nil => "nil",
            Self::Bool(_) => "boolean",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Table(_) => "table",
        }
    }

    pub fn display_string(&self) -> String {
        match self {
            Self::Nil => "nil".to_string(),
            Self::Bool(b) => b.to_string(),
            Self::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Self::String(s) => s.clone(),
            Self::Table(m) => format!("table({})", m.len()),
        }
    }
}

/// Incoming or outgoing MIDI controller event processed by script macros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiMacroEvent {
    /// MIDI status nibble (`0xB0` = CC, `0x90` = NoteOn, `0x80` = NoteOff).
    pub status: u8,
    pub channel: u8,
    pub control: u8,
    pub value: u8,
}

impl MidiMacroEvent {
    pub const fn cc(channel: u8, cc: u8, value: u8) -> Self {
        Self {
            status: 0xB0,
            channel: channel & 0x0F,
            control: cc & 0x7F,
            value: value & 0x7F,
        }
    }

    pub const fn note_on(channel: u8, note: u8, velocity: u8) -> Self {
        Self {
            status: 0x90,
            channel: channel & 0x0F,
            control: note & 0x7F,
            value: velocity & 0x7F,
        }
    }

    #[inline]
    pub fn value_norm(&self) -> f64 {
        self.value as f64 / 127.0
    }
}

/// Policy controlling global variable retention across hot-reload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotReloadPolicy {
    PreserveGlobals,
    ResetState,
}

// -----------------------------------------------------------------------------
// Lexer
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Number(f64),
    Str(String),
    Local,
    Function,
    If,
    Then,
    ElseIf,
    Else,
    End,
    While,
    Do,
    For,
    Repeat,
    Until,
    Break,
    Return,
    True,
    False,
    Nil,
    And,
    Or,
    Not,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Hash,
    DotDot,
    Dot,
    Colon,
    Comma,
    Semi,
    Assign,
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
}

fn tokenize(src: &str) -> Result<Vec<Token>, ScriptError> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut tokens = Vec::new();

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Comments: -- or --[[ ... ]]
        if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            i += 2;
            if i + 1 < bytes.len() && bytes[i] == b'[' && bytes[i + 1] == b'[' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b']' && bytes[i + 1] == b']') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            } else {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            continue;
        }

        // Strings
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < bytes.len() {
                let c = bytes[i];
                i += 1;
                if c == quote {
                    closed = true;
                    break;
                }
                if c == b'\\' && i < bytes.len() {
                    let esc = bytes[i];
                    i += 1;
                    match esc {
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'\\' => s.push('\\'),
                        b'"' => s.push('"'),
                        b'\'' => s.push('\''),
                        other => s.push(other as char),
                    }
                } else {
                    s.push(c as char);
                }
            }
            if !closed {
                return Err(ScriptError::LexError("unterminated string literal".into()));
            }
            tokens.push(Token::Str(s));
            continue;
        }

        // Numbers (hex 0x... or decimal/float)
        if b.is_ascii_digit() {
            let start = i;
            if b == b'0' && i + 1 < bytes.len() && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
                i += 2;
                let hex_start = i;
                while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                    i += 1;
                }
                let hex_str = &src[hex_start..i];
                let val = u64::from_str_radix(hex_str, 16)
                    .map_err(|_| ScriptError::LexError(format!("bad hex literal 0x{hex_str}")))?;
                tokens.push(Token::Number(val as f64));
                continue;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let num_str = &src[start..i];
            let val: f64 = num_str
                .parse()
                .map_err(|_| ScriptError::LexError(format!("bad number literal `{num_str}`")))?;
            tokens.push(Token::Number(val));
            continue;
        }

        // Identifiers & keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            let tok = match word {
                "local" => Token::Local,
                "function" => Token::Function,
                "if" => Token::If,
                "then" => Token::Then,
                "elseif" => Token::ElseIf,
                "else" => Token::Else,
                "end" => Token::End,
                "while" => Token::While,
                "do" => Token::Do,
                "for" => Token::For,
                "repeat" => Token::Repeat,
                "until" => Token::Until,
                "break" => Token::Break,
                "return" => Token::Return,
                "true" => Token::True,
                "false" => Token::False,
                "nil" => Token::Nil,
                "and" => Token::And,
                "or" => Token::Or,
                "not" => Token::Not,
                _ => Token::Ident(word.to_string()),
            };
            tokens.push(tok);
            continue;
        }

        // Two-char operators
        let two = if i + 1 < bytes.len() {
            Some((b, bytes[i + 1]))
        } else {
            None
        };
        if let Some((a, c)) = two {
            let matched = match (a, c) {
                (b'=', b'=') => Some(Token::Eq),
                (b'~', b'=') => Some(Token::Neq),
                (b'<', b'=') => Some(Token::Le),
                (b'>', b'=') => Some(Token::Ge),
                (b'.', b'.') => Some(Token::DotDot),
                _ => None,
            };
            if let Some(tok) = matched {
                tokens.push(tok);
                i += 2;
                continue;
            }
        }

        let single = match b {
            b'+' => Token::Plus,
            b'-' => Token::Minus,
            b'*' => Token::Star,
            b'/' => Token::Slash,
            b'%' => Token::Percent,
            b'^' => Token::Caret,
            b'#' => Token::Hash,
            b'.' => Token::Dot,
            b':' => Token::Colon,
            b',' => Token::Comma,
            b';' => Token::Semi,
            b'=' => Token::Assign,
            b'<' => Token::Lt,
            b'>' => Token::Gt,
            b'(' => Token::LParen,
            b')' => Token::RParen,
            b'{' => Token::LBrace,
            b'}' => Token::RBrace,
            b'[' => Token::LBracket,
            b']' => Token::RBracket,
            other => {
                return Err(ScriptError::LexError(format!(
                    "unexpected character `{}`",
                    other as char
                )));
            }
        };
        tokens.push(single);
        i += 1;
    }

    Ok(tokens)
}

// -----------------------------------------------------------------------------
// AST & Parser
// -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Expr {
    Nil,
    Bool(bool),
    Number(f64),
    Str(String),
    Var(String),
    Table(Vec<(Option<Expr>, Expr)>),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Field {
        base: Box<Expr>,
        name: String,
    },
    Index {
        base: Box<Expr>,
        key: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    MethodCall {
        base: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Neg,
    Not,
    Len,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Concat,
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone)]
enum LValue {
    Var(String),
    Field { base: Expr, name: String },
    Index { base: Expr, key: Expr },
}

#[derive(Debug, Clone)]
enum Stmt {
    Local {
        name: String,
        value: Expr,
    },
    Assign {
        target: LValue,
        value: Expr,
    },
    Expr(Expr),
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_block: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Repeat {
        body: Vec<Stmt>,
        until: Expr,
    },
    ForNumeric {
        var: String,
        start: Expr,
        stop: Expr,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    FuncDef {
        name: String,
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    Break,
    Return(Option<Expr>),
}

#[derive(Debug, Clone)]
struct FunctionDef {
    params: Vec<String>,
    body: Vec<Stmt>,
}

/// Compiled AST representation of a Luau-compatible script.
#[derive(Debug, Clone)]
pub struct CompiledScript {
    stmts: Vec<Stmt>,
    source_hash: u64,
}

fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn expect(&mut self, expected: Token) -> Result<(), ScriptError> {
        match self.next() {
            Some(ref t) if t == &expected => Ok(()),
            other => Err(ScriptError::ParseError(format!(
                "expected {expected:?}, got {other:?}"
            ))),
        }
    }

    fn expect_ident(&mut self) -> Result<String, ScriptError> {
        match self.next() {
            Some(Token::Ident(s)) => Ok(s),
            other => Err(ScriptError::ParseError(format!(
                "expected identifier, got {other:?}"
            ))),
        }
    }

    /// Skip optional Luau type annotation `: TypeName` (including optional `?` or `|`).
    fn skip_optional_type_annotation(&mut self) {
        if matches!(self.peek(), Some(Token::Colon)) {
            self.pos += 1;
            // Consume type name tokens until `=`, `,`, `)`, or statement keyword.
            while let Some(tok) = self.peek() {
                match tok {
                    Token::Ident(_) | Token::Nil | Token::True | Token::False | Token::Dot => {
                        self.pos += 1;
                    }
                    _ => break,
                }
            }
        }
    }

    fn is_block_end(&self) -> bool {
        matches!(
            self.peek(),
            None | Some(Token::End | Token::Else | Token::ElseIf | Token::Until)
        )
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ScriptError> {
        let mut out = Vec::new();
        while !self.is_block_end() {
            while matches!(self.peek(), Some(Token::Semi)) {
                self.pos += 1;
            }
            if self.is_block_end() {
                break;
            }
            out.push(self.parse_stmt()?);
        }
        Ok(out)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ScriptError> {
        match self.peek() {
            Some(Token::Local) => {
                self.pos += 1;
                if matches!(self.peek(), Some(Token::Function)) {
                    self.pos += 1;
                    return self.parse_func_def();
                }
                let name = self.expect_ident()?;
                self.skip_optional_type_annotation();
                let value = if matches!(self.peek(), Some(Token::Assign)) {
                    self.pos += 1;
                    self.parse_expr()?
                } else {
                    Expr::Nil
                };
                Ok(Stmt::Local { name, value })
            }
            Some(Token::Function) => {
                self.pos += 1;
                self.parse_func_def()
            }
            Some(Token::If) => self.parse_if(),
            Some(Token::While) => {
                self.pos += 1;
                let cond = self.parse_expr()?;
                self.expect(Token::Do)?;
                let body = self.parse_block()?;
                self.expect(Token::End)?;
                Ok(Stmt::While { cond, body })
            }
            Some(Token::Repeat) => {
                self.pos += 1;
                let body = self.parse_block()?;
                self.expect(Token::Until)?;
                let until = self.parse_expr()?;
                Ok(Stmt::Repeat { body, until })
            }
            Some(Token::For) => {
                self.pos += 1;
                let var = self.expect_ident()?;
                self.expect(Token::Assign)?;
                let start = self.parse_expr()?;
                self.expect(Token::Comma)?;
                let stop = self.parse_expr()?;
                let step = if matches!(self.peek(), Some(Token::Comma)) {
                    self.pos += 1;
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                self.expect(Token::Do)?;
                let body = self.parse_block()?;
                self.expect(Token::End)?;
                Ok(Stmt::ForNumeric {
                    var,
                    start,
                    stop,
                    step,
                    body,
                })
            }
            Some(Token::Break) => {
                self.pos += 1;
                Ok(Stmt::Break)
            }
            Some(Token::Return) => {
                self.pos += 1;
                if self.is_block_end() || matches!(self.peek(), Some(Token::Semi)) {
                    Ok(Stmt::Return(None))
                } else {
                    Ok(Stmt::Return(Some(self.parse_expr()?)))
                }
            }
            _ => {
                let expr = self.parse_suffixed_expr()?;
                if matches!(self.peek(), Some(Token::Assign)) {
                    self.pos += 1;
                    let value = self.parse_expr()?;
                    let target = match expr {
                        Expr::Var(name) => LValue::Var(name),
                        Expr::Field { base, name } => LValue::Field { base: *base, name },
                        Expr::Index { base, key } => LValue::Index {
                            base: *base,
                            key: *key,
                        },
                        _ => {
                            return Err(ScriptError::ParseError(
                                "invalid assignment target".into(),
                            ));
                        }
                    };
                    Ok(Stmt::Assign { target, value })
                } else {
                    Ok(Stmt::Expr(expr))
                }
            }
        }
    }

    fn parse_func_def(&mut self) -> Result<Stmt, ScriptError> {
        let mut name = self.expect_ident()?;
        while matches!(self.peek(), Some(Token::Dot)) {
            self.pos += 1;
            let part = self.expect_ident()?;
            name.push('.');
            name.push_str(&part);
        }
        self.expect(Token::LParen)?;
        let mut params = Vec::new();
        while !matches!(self.peek(), Some(Token::RParen)) {
            params.push(self.expect_ident()?);
            self.skip_optional_type_annotation();
            if matches!(self.peek(), Some(Token::Comma)) {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect(Token::RParen)?;
        self.skip_optional_type_annotation();
        let body = self.parse_block()?;
        self.expect(Token::End)?;
        Ok(Stmt::FuncDef {
            name,
            params,
            body,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, ScriptError> {
        self.expect(Token::If)?;
        let mut branches = Vec::new();
        let cond = self.parse_expr()?;
        self.expect(Token::Then)?;
        let body = self.parse_block()?;
        branches.push((cond, body));

        while matches!(self.peek(), Some(Token::ElseIf)) {
            self.pos += 1;
            let c = self.parse_expr()?;
            self.expect(Token::Then)?;
            let b = self.parse_block()?;
            branches.push((c, b));
        }

        let else_block = if matches!(self.peek(), Some(Token::Else)) {
            self.pos += 1;
            self.parse_block()?
        } else {
            Vec::new()
        };
        self.expect(Token::End)?;
        Ok(Stmt::If {
            branches,
            else_block,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, ScriptError> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Or)) {
            self.pos += 1;
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.parse_cmp()?;
        while matches!(self.peek(), Some(Token::And)) {
            self.pos += 1;
            let right = self.parse_cmp()?;
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.parse_concat()?;
        loop {
            let op = match self.peek() {
                Some(Token::Eq) => BinOp::Eq,
                Some(Token::Neq) => BinOp::Neq,
                Some(Token::Lt) => BinOp::Lt,
                Some(Token::Le) => BinOp::Le,
                Some(Token::Gt) => BinOp::Gt,
                Some(Token::Ge) => BinOp::Ge,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_concat()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_concat(&mut self) -> Result<Expr, ScriptError> {
        let left = self.parse_add()?;
        if matches!(self.peek(), Some(Token::DotDot)) {
            self.pos += 1;
            let right = self.parse_concat()?;
            Ok(Expr::Binary {
                op: BinOp::Concat,
                left: Box::new(left),
                right: Box::new(right),
            })
        } else {
            Ok(left)
        }
    }

    fn parse_add(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_mul()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, ScriptError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                Some(Token::Percent) => BinOp::Mod,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ScriptError> {
        match self.peek() {
            Some(Token::Minus) => {
                self.pos += 1;
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            Some(Token::Not) => {
                self.pos += 1;
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            Some(Token::Hash) => {
                self.pos += 1;
                Ok(Expr::Unary {
                    op: UnaryOp::Len,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            _ => self.parse_pow(),
        }
    }

    fn parse_pow(&mut self) -> Result<Expr, ScriptError> {
        let base = self.parse_suffixed_expr()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let exp = self.parse_unary()?;
            Ok(Expr::Binary {
                op: BinOp::Pow,
                left: Box::new(base),
                right: Box::new(exp),
            })
        } else {
            Ok(base)
        }
    }

    fn parse_suffixed_expr(&mut self) -> Result<Expr, ScriptError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Token::Dot) => {
                    self.pos += 1;
                    let name = self.expect_ident()?;
                    expr = Expr::Field {
                        base: Box::new(expr),
                        name,
                    };
                }
                Some(Token::LBracket) => {
                    self.pos += 1;
                    let key = self.parse_expr()?;
                    self.expect(Token::RBracket)?;
                    expr = Expr::Index {
                        base: Box::new(expr),
                        key: Box::new(key),
                    };
                }
                Some(Token::LParen) => {
                    let args = self.parse_arg_list()?;
                    expr = Expr::Call {
                        callee: Box::new(expr),
                        args,
                    };
                }
                Some(Token::Colon) => {
                    self.pos += 1;
                    let method = self.expect_ident()?;
                    let args = self.parse_arg_list()?;
                    expr = Expr::MethodCall {
                        base: Box::new(expr),
                        method,
                        args,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, ScriptError> {
        self.expect(Token::LParen)?;
        let mut args = Vec::new();
        while !matches!(self.peek(), Some(Token::RParen)) {
            args.push(self.parse_expr()?);
            if matches!(self.peek(), Some(Token::Comma)) {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect(Token::RParen)?;
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, ScriptError> {
        match self.next() {
            Some(Token::Nil) => Ok(Expr::Nil),
            Some(Token::True) => Ok(Expr::Bool(true)),
            Some(Token::False) => Ok(Expr::Bool(false)),
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Str(s)) => Ok(Expr::Str(s)),
            Some(Token::Ident(name)) => Ok(Expr::Var(name)),
            Some(Token::LParen) => {
                let e = self.parse_expr()?;
                self.expect(Token::RParen)?;
                Ok(e)
            }
            Some(Token::LBrace) => self.parse_table_literal(),
            other => Err(ScriptError::ParseError(format!(
                "unexpected token in expression: {other:?}"
            ))),
        }
    }

    fn parse_table_literal(&mut self) -> Result<Expr, ScriptError> {
        let mut entries = Vec::new();
        while !matches!(self.peek(), Some(Token::RBrace)) {
            if matches!(self.peek(), Some(Token::LBracket)) {
                self.pos += 1;
                let key = self.parse_expr()?;
                self.expect(Token::RBracket)?;
                self.expect(Token::Assign)?;
                let val = self.parse_expr()?;
                entries.push((Some(key), val));
            } else if matches!(self.peek(), Some(Token::Ident(_)))
                && matches!(self.tokens.get(self.pos + 1), Some(Token::Assign))
            {
                let name = self.expect_ident()?;
                self.expect(Token::Assign)?;
                let val = self.parse_expr()?;
                entries.push((Some(Expr::Str(name)), val));
            } else {
                let val = self.parse_expr()?;
                entries.push((None, val));
            }
            if matches!(self.peek(), Some(Token::Comma | Token::Semi)) {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect(Token::RBrace)?;
        Ok(Expr::Table(entries))
    }
}

/// Compile a Luau-compatible source string into a validated [`CompiledScript`].
pub fn compile_script(source: &str) -> Result<CompiledScript, ScriptError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser::new(tokens);
    let stmts = parser.parse_block()?;
    if parser.pos < parser.tokens.len() {
        return Err(ScriptError::ParseError(format!(
            "unexpected trailing token {:?}",
            parser.tokens[parser.pos]
        )));
    }
    Ok(CompiledScript {
        stmts,
        source_hash: fnv1a_64(source),
    })
}

// -----------------------------------------------------------------------------
// Sandboxed Execution Context & Engine Bindings
// -----------------------------------------------------------------------------

/// Mutable engine bindings exposed to a sandboxed script invocation.
pub struct ScriptHostContext<'a> {
    pub service: Option<&'a mut EngineServiceState>,
    pub door: Option<&'a mut EngineDoorRouter>,
    pub cmd_tx: Option<&'a mut CommandTx>,
    pub seq: u64,
    pub timestamp_ns: u64,
    pub midi_out: Vec<MidiMacroEvent>,
}

impl<'a> ScriptHostContext<'a> {
    pub fn standalone() -> Self {
        Self {
            service: None,
            door: None,
            cmd_tx: None,
            seq: 1,
            timestamp_ns: 0,
            midi_out: Vec::new(),
        }
    }

    pub fn with_engine(
        service: &'a mut EngineServiceState,
        door: &'a mut EngineDoorRouter,
        cmd_tx: Option<&'a mut CommandTx>,
    ) -> Self {
        Self {
            service: Some(service),
            door: Some(door),
            cmd_tx,
            seq: 1,
            timestamp_ns: 0,
            midi_out: Vec::new(),
        }
    }

    fn send_cmd(
        &mut self,
        payload: combine_api::ControllerCommand,
    ) -> Result<(), ScriptError> {
        let seq = self.seq;
        self.seq = self.seq.saturating_add(1);
        let env = CommandEnvelope::new(
            seq,
            TimestampNs(self.timestamp_ns),
            CommandSource::Controller,
            payload,
        );
        if let Some(tx) = self.cmd_tx.as_deref_mut() {
            tx.try_send(env)
                .map_err(|e| ScriptError::BridgeError(format!("{e:?}")))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ControlFlow {
    None,
    Break,
    Return(ScriptValue),
}

/// Deterministic, fuel-metered Luau-compatible VM with hot-reload & MIDI macro table.
pub struct ScriptVm {
    pub fuel_limit: u64,
    pub max_call_depth: usize,
    pub last_fuel_used: u64,
    globals: BTreeMap<String, ScriptValue>,
    chunk_locals: BTreeMap<String, ScriptValue>,
    functions: BTreeMap<String, FunctionDef>,
    midi_bindings: BTreeMap<(u8, u8), String>,
    pub log: Vec<String>,
}

impl Default for ScriptVm {
    fn default() -> Self {
        Self::new(DEFAULT_FUEL_LIMIT)
    }
}

impl ScriptVm {
    pub fn new(fuel_limit: u64) -> Self {
        Self {
            fuel_limit: fuel_limit.max(1),
            max_call_depth: DEFAULT_MAX_CALL_DEPTH,
            last_fuel_used: 0,
            globals: BTreeMap::new(),
            chunk_locals: BTreeMap::new(),
            functions: BTreeMap::new(),
            midi_bindings: BTreeMap::new(),
            log: Vec::new(),
        }
    }

    pub fn get_global(&self, name: &str) -> Option<&ScriptValue> {
        self.globals.get(name)
    }

    pub fn set_global(&mut self, name: impl Into<String>, value: ScriptValue) {
        self.globals.insert(name.into(), value);
    }

    pub fn midi_bindings(&self) -> &BTreeMap<(u8, u8), String> {
        &self.midi_bindings
    }

    /// Execute a compiled script top-level chunk under the configured fuel budget.
    pub fn execute_chunk(
        &mut self,
        script: &CompiledScript,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        let mut fuel = 0u64;
        self.chunk_locals.clear();
        let mut scopes: Vec<BTreeMap<String, ScriptValue>> = vec![BTreeMap::new()];
        let flow = self.exec_stmts(&script.stmts, &mut scopes, &mut fuel, 0, ctx)?;
        if let Some(top) = scopes.into_iter().next() {
            self.chunk_locals = top;
        }
        self.last_fuel_used = fuel;
        match flow {
            ControlFlow::Return(v) => Ok(v),
            _ => Ok(ScriptValue::Nil),
        }
    }

    /// Call a named Lua/Luau function defined in the script (e.g. `on_beat`, `on_midi_cc`).
    pub fn call_function(
        &mut self,
        name: &str,
        args: &[ScriptValue],
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        let Some(func) = self.functions.get(name).cloned() else {
            return Err(ScriptError::RuntimeError(format!(
                "function `{name}` is not defined"
            )));
        };
        let mut fuel = 0u64;
        let val = self.invoke_user_fn(&func, args, &mut fuel, 1, ctx)?;
        self.last_fuel_used = fuel;
        Ok(val)
    }

    /// Dispatch a MIDI event to any bound `midi.bind(ch, ctrl, fn_name)` handler or
    /// fallback `on_midi(status, ch, control, value_norm)` callback if defined.
    pub fn dispatch_midi(
        &mut self,
        ev: MidiMacroEvent,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<bool, ScriptError> {
        if let Some(fn_name) = self.midi_bindings.get(&(ev.channel, ev.control)).cloned() {
            self.call_function(
                &fn_name,
                &[
                    ScriptValue::Number(ev.value_norm()),
                    ScriptValue::Number(ev.value as f64),
                    ScriptValue::Number(ev.channel as f64),
                    ScriptValue::Number(ev.control as f64),
                ],
                ctx,
            )?;
            return Ok(true);
        }
        if self.functions.contains_key("on_midi") {
            self.call_function(
                "on_midi",
                &[
                    ScriptValue::Number(ev.status as f64),
                    ScriptValue::Number(ev.channel as f64),
                    ScriptValue::Number(ev.control as f64),
                    ScriptValue::Number(ev.value_norm()),
                ],
                ctx,
            )?;
            return Ok(true);
        }
        Ok(false)
    }

    fn consume_fuel(&self, fuel: &mut u64) -> Result<(), ScriptError> {
        *fuel += 1;
        if *fuel > self.fuel_limit {
            Err(ScriptError::FuelExhausted {
                executed: *fuel,
                limit: self.fuel_limit,
            })
        } else {
            Ok(())
        }
    }

    fn lookup_var(&self, scopes: &[BTreeMap<String, ScriptValue>], name: &str) -> ScriptValue {
        for s in scopes.iter().rev() {
            if let Some(v) = s.get(name) {
                return v.clone();
            }
        }
        if let Some(v) = self.chunk_locals.get(name) {
            return v.clone();
        }
        self.globals.get(name).cloned().unwrap_or(ScriptValue::Nil)
    }

    fn assign_var(
        &mut self,
        scopes: &mut [BTreeMap<String, ScriptValue>],
        name: String,
        val: ScriptValue,
    ) {
        for s in scopes.iter_mut().rev() {
            if let Some(slot) = s.get_mut(&name) {
                *slot = val;
                return;
            }
        }
        if let Some(slot) = self.chunk_locals.get_mut(&name) {
            *slot = val;
            return;
        }
        self.globals.insert(name, val);
    }

    fn exec_stmts(
        &mut self,
        stmts: &[Stmt],
        scopes: &mut Vec<BTreeMap<String, ScriptValue>>,
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ControlFlow, ScriptError> {
        for stmt in stmts {
            self.consume_fuel(fuel)?;
            let flow = self.exec_stmt(stmt, scopes, fuel, depth, ctx)?;
            if !matches!(flow, ControlFlow::None) {
                return Ok(flow);
            }
        }
        Ok(ControlFlow::None)
    }

    fn exec_stmt(
        &mut self,
        stmt: &Stmt,
        scopes: &mut Vec<BTreeMap<String, ScriptValue>>,
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ControlFlow, ScriptError> {
        match stmt {
            Stmt::Local { name, value } => {
                let v = self.eval_expr(value, scopes, fuel, depth, ctx)?;
                if let Some(top) = scopes.last_mut() {
                    top.insert(name.clone(), v);
                }
                Ok(ControlFlow::None)
            }
            Stmt::Assign { target, value } => {
                let v = self.eval_expr(value, scopes, fuel, depth, ctx)?;
                match target {
                    LValue::Var(name) => self.assign_var(scopes, name.clone(), v),
                    LValue::Field { base, name } => {
                        self.assign_table_field(base, name.clone(), v, scopes, fuel, depth, ctx)?;
                    }
                    LValue::Index { base, key } => {
                        let k = self.eval_expr(key, scopes, fuel, depth, ctx)?;
                        let key_str = k.display_string();
                        self.assign_table_field(base, key_str, v, scopes, fuel, depth, ctx)?;
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::Expr(expr) => {
                let _ = self.eval_expr(expr, scopes, fuel, depth, ctx)?;
                Ok(ControlFlow::None)
            }
            Stmt::If {
                branches,
                else_block,
            } => {
                for (cond, body) in branches {
                    let c = self.eval_expr(cond, scopes, fuel, depth, ctx)?;
                    if c.is_truthy() {
                        scopes.push(BTreeMap::new());
                        let flow = self.exec_stmts(body, scopes, fuel, depth, ctx)?;
                        scopes.pop();
                        return Ok(flow);
                    }
                }
                if !else_block.is_empty() {
                    scopes.push(BTreeMap::new());
                    let flow = self.exec_stmts(else_block, scopes, fuel, depth, ctx)?;
                    scopes.pop();
                    return Ok(flow);
                }
                Ok(ControlFlow::None)
            }
            Stmt::While { cond, body } => {
                loop {
                    self.consume_fuel(fuel)?;
                    let c = self.eval_expr(cond, scopes, fuel, depth, ctx)?;
                    if !c.is_truthy() {
                        break;
                    }
                    scopes.push(BTreeMap::new());
                    let flow = self.exec_stmts(body, scopes, fuel, depth, ctx)?;
                    scopes.pop();
                    match flow {
                        ControlFlow::None => {}
                        ControlFlow::Break => break,
                        ret @ ControlFlow::Return(_) => return Ok(ret),
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::Repeat { body, until } => {
                loop {
                    self.consume_fuel(fuel)?;
                    scopes.push(BTreeMap::new());
                    let flow = self.exec_stmts(body, scopes, fuel, depth, ctx)?;
                    let done = match flow {
                        ControlFlow::None => self.eval_expr(until, scopes, fuel, depth, ctx)?.is_truthy(),
                        ControlFlow::Break => {
                            scopes.pop();
                            break;
                        }
                        ret @ ControlFlow::Return(_) => {
                            scopes.pop();
                            return Ok(ret);
                        }
                    };
                    scopes.pop();
                    if done {
                        break;
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::ForNumeric {
                var,
                start,
                stop,
                step,
                body,
            } => {
                let mut cur = self
                    .eval_expr(start, scopes, fuel, depth, ctx)?
                    .as_number()
                    .ok_or_else(|| ScriptError::RuntimeError("for start must be number".into()))?;
                let end = self
                    .eval_expr(stop, scopes, fuel, depth, ctx)?
                    .as_number()
                    .ok_or_else(|| ScriptError::RuntimeError("for stop must be number".into()))?;
                let st = match step {
                    Some(e) => self
                        .eval_expr(e, scopes, fuel, depth, ctx)?
                        .as_number()
                        .ok_or_else(|| {
                            ScriptError::RuntimeError("for step must be number".into())
                        })?,
                    None => 1.0,
                };
                if st == 0.0 || !st.is_finite() || !cur.is_finite() || !end.is_finite() {
                    return Err(ScriptError::InvalidNumber("invalid numeric for bounds".into()));
                }
                loop {
                    self.consume_fuel(fuel)?;
                    if (st > 0.0 && cur > end) || (st < 0.0 && cur < end) {
                        break;
                    }
                    let mut loop_scope = BTreeMap::new();
                    loop_scope.insert(var.clone(), ScriptValue::Number(cur));
                    scopes.push(loop_scope);
                    let flow = self.exec_stmts(body, scopes, fuel, depth, ctx)?;
                    scopes.pop();
                    match flow {
                        ControlFlow::None => {}
                        ControlFlow::Break => break,
                        ret @ ControlFlow::Return(_) => return Ok(ret),
                    }
                    cur += st;
                }
                Ok(ControlFlow::None)
            }
            Stmt::FuncDef {
                name,
                params,
                body,
            } => {
                self.functions.insert(
                    name.clone(),
                    FunctionDef {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                Ok(ControlFlow::None)
            }
            Stmt::Break => Ok(ControlFlow::Break),
            Stmt::Return(expr) => {
                let val = match expr {
                    Some(e) => self.eval_expr(e, scopes, fuel, depth, ctx)?,
                    None => ScriptValue::Nil,
                };
                Ok(ControlFlow::Return(val))
            }
        }
    }

    fn assign_table_field(
        &mut self,
        base: &Expr,
        key: String,
        val: ScriptValue,
        scopes: &mut [BTreeMap<String, ScriptValue>],
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<(), ScriptError> {
        let Expr::Var(tbl_name) = base else {
            return Err(ScriptError::RuntimeError(
                "nested table mutation requires named table variable".into(),
            ));
        };
        let _ = (fuel, depth, ctx);
        for s in scopes.iter_mut().rev() {
            if let Some(ScriptValue::Table(map)) = s.get_mut(tbl_name) {
                if map.len() >= MAX_TABLE_ENTRIES && !map.contains_key(&key) {
                    return Err(ScriptError::RuntimeError("table entry limit exceeded".into()));
                }
                map.insert(key, val);
                return Ok(());
            }
        }
        if let Some(ScriptValue::Table(map)) = self.chunk_locals.get_mut(tbl_name) {
            if map.len() >= MAX_TABLE_ENTRIES && !map.contains_key(&key) {
                return Err(ScriptError::RuntimeError("table entry limit exceeded".into()));
            }
            map.insert(key, val);
            return Ok(());
        }
        if let Some(ScriptValue::Table(map)) = self.globals.get_mut(tbl_name) {
            if map.len() >= MAX_TABLE_ENTRIES && !map.contains_key(&key) {
                return Err(ScriptError::RuntimeError("table entry limit exceeded".into()));
            }
            map.insert(key, val);
            return Ok(());
        }
        Err(ScriptError::RuntimeError(format!(
            "`{tbl_name}` is not a table"
        )))
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        scopes: &[BTreeMap<String, ScriptValue>],
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        self.consume_fuel(fuel)?;
        match expr {
            Expr::Nil => Ok(ScriptValue::Nil),
            Expr::Bool(b) => Ok(ScriptValue::Bool(*b)),
            Expr::Number(n) => Ok(ScriptValue::Number(*n)),
            Expr::Str(s) => Ok(ScriptValue::String(s.clone())),
            Expr::Var(name) => Ok(self.lookup_var(scopes, name)),
            Expr::Table(entries) => {
                if entries.len() > MAX_TABLE_ENTRIES {
                    return Err(ScriptError::RuntimeError("table entry limit exceeded".into()));
                }
                let mut map = BTreeMap::new();
                let mut next_idx = 1usize;
                for (k_opt, v_expr) in entries {
                    let v = self.eval_expr(v_expr, scopes, fuel, depth, ctx)?;
                    let k = match k_opt {
                        Some(ke) => self.eval_expr(ke, scopes, fuel, depth, ctx)?.display_string(),
                        None => {
                            let s = next_idx.to_string();
                            next_idx += 1;
                            s
                        }
                    };
                    map.insert(k, v);
                }
                Ok(ScriptValue::Table(map))
            }
            Expr::Unary { op, expr } => {
                let v = self.eval_expr(expr, scopes, fuel, depth, ctx)?;
                match op {
                    UnaryOp::Neg => {
                        let n = v.as_number().ok_or_else(|| {
                            ScriptError::RuntimeError("unary `-` requires number".into())
                        })?;
                        Ok(ScriptValue::Number(-n))
                    }
                    UnaryOp::Not => Ok(ScriptValue::Bool(!v.is_truthy())),
                    UnaryOp::Len => match v {
                        ScriptValue::String(s) => Ok(ScriptValue::Number(s.len() as f64)),
                        ScriptValue::Table(t) => Ok(ScriptValue::Number(t.len() as f64)),
                        _ => Err(ScriptError::RuntimeError(
                            "`#` requires string or table".into(),
                        )),
                    },
                }
            }
            Expr::Binary { op, left, right } => {
                if matches!(op, BinOp::And) {
                    let l = self.eval_expr(left, scopes, fuel, depth, ctx)?;
                    return if !l.is_truthy() {
                        Ok(l)
                    } else {
                        self.eval_expr(right, scopes, fuel, depth, ctx)
                    };
                }
                if matches!(op, BinOp::Or) {
                    let l = self.eval_expr(left, scopes, fuel, depth, ctx)?;
                    return if l.is_truthy() {
                        Ok(l)
                    } else {
                        self.eval_expr(right, scopes, fuel, depth, ctx)
                    };
                }
                let l = self.eval_expr(left, scopes, fuel, depth, ctx)?;
                let r = self.eval_expr(right, scopes, fuel, depth, ctx)?;
                eval_binary(*op, l, r)
            }
            Expr::Field { base, name } => {
                let b = self.eval_expr(base, scopes, fuel, depth, ctx)?;
                match b {
                    ScriptValue::Table(map) => {
                        Ok(map.get(name).cloned().unwrap_or(ScriptValue::Nil))
                    }
                    _ => Err(ScriptError::RuntimeError(format!(
                        "cannot index `{}` with `.{name}`",
                        b.type_name()
                    ))),
                }
            }
            Expr::Index { base, key } => {
                let b = self.eval_expr(base, scopes, fuel, depth, ctx)?;
                let k = self.eval_expr(key, scopes, fuel, depth, ctx)?;
                match b {
                    ScriptValue::Table(map) => Ok(map
                        .get(&k.display_string())
                        .cloned()
                        .unwrap_or(ScriptValue::Nil)),
                    _ => Err(ScriptError::RuntimeError("cannot index non-table".into())),
                }
            }
            Expr::Call { callee, args } => {
                let mut eval_args = Vec::with_capacity(args.len());
                for a in args {
                    eval_args.push(self.eval_expr(a, scopes, fuel, depth, ctx)?);
                }
                self.dispatch_call(callee, &eval_args, fuel, depth, ctx)
            }
            Expr::MethodCall { base, method, args } => {
                let recv = self.eval_expr(base, scopes, fuel, depth, ctx)?;
                let mut eval_args = Vec::with_capacity(args.len() + 1);
                eval_args.push(recv);
                for a in args {
                    eval_args.push(self.eval_expr(a, scopes, fuel, depth, ctx)?);
                }
                if let Expr::Var(ns) = base.as_ref() {
                    let full = format!("{ns}.{method}");
                    if self.is_builtin_or_user(&full) {
                        return self.call_by_name(&full, &eval_args[1..], fuel, depth, ctx);
                    }
                }
                self.call_by_name(method, &eval_args, fuel, depth, ctx)
            }
        }
    }

    fn is_builtin_or_user(&self, name: &str) -> bool {
        self.functions.contains_key(name)
            || matches!(
                name,
                "print"
                    | "type"
                    | "tostring"
                    | "tonumber"
                    | "math.abs"
                    | "math.min"
                    | "math.max"
                    | "math.clamp"
                    | "math.floor"
                    | "math.ceil"
                    | "math.sin"
                    | "math.cos"
                    | "midi.norm"
                    | "midi.send_feedback"
                    | "midi.bind"
                    | "engine.play_toggle"
                    | "engine.cue"
                    | "engine.set_fader"
                    | "engine.jog"
                    | "engine.stem_mute"
                    | "engine.set_bpm"
                    | "engine.set_active_decks"
                    | "engine.set_deck_kind"
                    | "engine.trigger_drum_fill"
                    | "engine.toggle_buildup"
                    | "engine.get_bpm"
                    | "engine.get_fader"
                    | "engine.get_playing"
                    | "engine.get_active_decks"
                    | "door.do_action"
                    | "door.ask"
            )
    }

    fn dispatch_call(
        &mut self,
        callee: &Expr,
        args: &[ScriptValue],
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        let name = match callee {
            Expr::Var(n) => n.clone(),
            Expr::Field { base, name } => {
                if let Expr::Var(ns) = base.as_ref() {
                    format!("{ns}.{name}")
                } else {
                    return Err(ScriptError::RuntimeError("unsupported callee".into()));
                }
            }
            _ => return Err(ScriptError::RuntimeError("unsupported callee".into())),
        };
        self.call_by_name(&name, args, fuel, depth, ctx)
    }

    fn invoke_user_fn(
        &mut self,
        func: &FunctionDef,
        args: &[ScriptValue],
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        if depth > self.max_call_depth {
            return Err(ScriptError::StackOverflow { depth });
        }
        let mut fn_scope = BTreeMap::new();
        for (idx, param) in func.params.iter().enumerate() {
            fn_scope.insert(
                param.clone(),
                args.get(idx).cloned().unwrap_or(ScriptValue::Nil),
            );
        }
        let mut scopes = vec![fn_scope];
        let flow = self.exec_stmts(&func.body, &mut scopes, fuel, depth, ctx)?;
        match flow {
            ControlFlow::Return(v) => Ok(v),
            _ => Ok(ScriptValue::Nil),
        }
    }

    fn call_by_name(
        &mut self,
        name: &str,
        args: &[ScriptValue],
        fuel: &mut u64,
        depth: usize,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        if let Some(func) = self.functions.get(name).cloned() {
            return self.invoke_user_fn(&func, args, fuel, depth + 1, ctx);
        }

        match name {
            "print" => {
                let line = args
                    .iter()
                    .map(ScriptValue::display_string)
                    .collect::<Vec<_>>()
                    .join("\t");
                if self.log.len() >= MAX_LOG_LINES {
                    self.log.remove(0);
                }
                self.log.push(line);
                Ok(ScriptValue::Nil)
            }
            "type" => {
                let t = args.first().map(ScriptValue::type_name).unwrap_or("nil");
                Ok(ScriptValue::String(t.to_string()))
            }
            "tostring" => {
                let s = args
                    .first()
                    .map(ScriptValue::display_string)
                    .unwrap_or_else(|| "nil".to_string());
                Ok(ScriptValue::String(s))
            }
            "tonumber" => match args.first() {
                Some(ScriptValue::Number(n)) => Ok(ScriptValue::Number(*n)),
                Some(ScriptValue::String(s)) => Ok(s
                    .trim()
                    .parse::<f64>()
                    .map(ScriptValue::Number)
                    .unwrap_or(ScriptValue::Nil)),
                _ => Ok(ScriptValue::Nil),
            },
            "math.abs" => num_arg(args, 0, "math.abs").map(|x| ScriptValue::Number(x.abs())),
            "math.floor" => num_arg(args, 0, "math.floor").map(|x| ScriptValue::Number(x.floor())),
            "math.ceil" => num_arg(args, 0, "math.ceil").map(|x| ScriptValue::Number(x.ceil())),
            "math.sin" => num_arg(args, 0, "math.sin").map(|x| ScriptValue::Number(x.sin())),
            "math.cos" => num_arg(args, 0, "math.cos").map(|x| ScriptValue::Number(x.cos())),
            "math.min" => {
                let a = num_arg(args, 0, "math.min")?;
                let b = num_arg(args, 1, "math.min")?;
                Ok(ScriptValue::Number(a.min(b)))
            }
            "math.max" => {
                let a = num_arg(args, 0, "math.max")?;
                let b = num_arg(args, 1, "math.max")?;
                Ok(ScriptValue::Number(a.max(b)))
            }
            "math.clamp" => {
                let x = num_arg(args, 0, "math.clamp")?;
                let lo = num_arg(args, 1, "math.clamp")?;
                let hi = num_arg(args, 2, "math.clamp")?;
                Ok(ScriptValue::Number(x.clamp(lo, hi)))
            }
            "midi.norm" => {
                let v = finite_num_arg(args, 0, "midi.norm")?;
                Ok(ScriptValue::Number((v / 127.0).clamp(0.0, 1.0)))
            }
            "midi.send_feedback" => {
                let ch = finite_num_arg(args, 0, "channel")? as u8;
                let ctrl = finite_num_arg(args, 1, "control")? as u8;
                let val = finite_num_arg(args, 2, "value")? as u8;
                ctx.midi_out.push(MidiMacroEvent::cc(ch, ctrl, val));
                Ok(ScriptValue::Bool(true))
            }
            "midi.bind" => {
                let ch = finite_num_arg(args, 0, "channel")? as u8;
                let ctrl = finite_num_arg(args, 1, "control")? as u8;
                let fn_name = args
                    .get(2)
                    .and_then(ScriptValue::as_str)
                    .ok_or_else(|| ScriptError::RuntimeError("midi.bind expects function name string".into()))?
                    .to_string();
                self.midi_bindings.insert((ch & 0x0F, ctrl & 0x7F), fn_name);
                Ok(ScriptValue::Bool(true))
            }
            "engine.play_toggle" => {
                let deck = deck_idx_arg(args, 0)?;
                if let Some(d_id) = DeckId::from_index(deck) {
                    ctx.send_cmd(combine_api::ControllerCommand::PlayToggle(d_id))?;
                }
                if ctx.service.is_some() && ctx.door.is_some() {
                    dispatch_door_do(
                        ctx,
                        "play_toggle",
                        vec![("deck", JsonValue::Int(deck as i64))],
                    )?;
                }
                Ok(ScriptValue::Bool(true))
            }
            "engine.cue" => {
                let deck = deck_idx_arg(args, 0)?;
                let active = args.get(1).is_some_and(ScriptValue::is_truthy);
                if let Some(d_id) = DeckId::from_index(deck) {
                    ctx.send_cmd(combine_api::ControllerCommand::Cue(d_id, active))?;
                }
                if ctx.service.is_some() && ctx.door.is_some() {
                    dispatch_door_do(
                        ctx,
                        "deck_cue",
                        vec![
                            ("deck", JsonValue::Int(deck as i64)),
                            ("active", JsonValue::Bool(active)),
                        ],
                    )?;
                }
                Ok(ScriptValue::Bool(true))
            }
            "engine.set_fader" => {
                let deck = deck_idx_arg(args, 0)?;
                let val = args
                    .get(1)
                    .ok_or_else(|| ScriptError::RuntimeError("missing fader value".into()))?
                    .as_finite_f32("fader")?
                    .clamp(0.0, 1.0);
                if let Some(d_id) = DeckId::from_index(deck) {
                    ctx.send_cmd(combine_api::ControllerCommand::ChannelFader(d_id, val))?;
                }
                if ctx.service.is_some() && ctx.door.is_some() {
                    dispatch_door_do(
                        ctx,
                        "deck_fader",
                        vec![
                            ("deck", JsonValue::Int(deck as i64)),
                            ("value", JsonValue::Float(val as f64)),
                        ],
                    )?;
                }
                Ok(ScriptValue::Bool(true))
            }
            "engine.jog" => {
                let deck = deck_idx_arg(args, 0)?;
                let delta = args
                    .get(1)
                    .ok_or_else(|| ScriptError::RuntimeError("missing jog delta".into()))?
                    .as_finite_f32("jog_delta")?;
                if let Some(d_id) = DeckId::from_index(deck) {
                    ctx.send_cmd(combine_api::ControllerCommand::JogDelta(d_id, delta))?;
                }
                Ok(ScriptValue::Bool(true))
            }
            "engine.stem_mute" => {
                let deck = deck_idx_arg(args, 0)?;
                let stem = finite_num_arg(args, 1, "stem")? as u8;
                let muted = args.get(2).is_some_and(ScriptValue::is_truthy);
                if let Some(d_id) = DeckId::from_index(deck) {
                    ctx.send_cmd(combine_api::ControllerCommand::StemMute(d_id, stem, muted))?;
                }
                if ctx.service.is_some() && ctx.door.is_some() {
                    dispatch_door_do(
                        ctx,
                        "stem_mute",
                        vec![
                            ("deck", JsonValue::Int(deck as i64)),
                            ("stem", JsonValue::Int(stem as i64)),
                            ("muted", JsonValue::Bool(muted)),
                        ],
                    )?;
                }
                Ok(ScriptValue::Bool(true))
            }
            "engine.set_bpm" => {
                let bpm = finite_num_arg(args, 0, "bpm")?;
                dispatch_door_do(ctx, "master_bpm", vec![("bpm", JsonValue::Float(bpm))])?;
                Ok(ScriptValue::Bool(true))
            }
            "engine.set_active_decks" => {
                let count = finite_num_arg(args, 0, "count")? as i64;
                dispatch_door_do(ctx, "active_decks", vec![("count", JsonValue::Int(count))])?;
                Ok(ScriptValue::Bool(true))
            }
            "engine.set_deck_kind" => {
                let deck = deck_idx_arg(args, 0)?;
                let kind = args
                    .get(1)
                    .and_then(ScriptValue::as_str)
                    .ok_or_else(|| ScriptError::RuntimeError("expected deck kind string".into()))?;
                dispatch_door_do(
                    ctx,
                    "deck_kind",
                    vec![
                        ("deck", JsonValue::Int(deck as i64)),
                        ("kind", JsonValue::String(kind.to_string())),
                    ],
                )?;
                Ok(ScriptValue::Bool(true))
            }
            "engine.trigger_drum_fill" => {
                let density = finite_num_arg(args, 0, "density")?.clamp(0.0, 1.0);
                dispatch_door_do(
                    ctx,
                    "drum_fill",
                    vec![("density", JsonValue::Float(density))],
                )?;
                Ok(ScriptValue::Bool(true))
            }
            "engine.toggle_buildup" => {
                dispatch_door_do(
                    ctx,
                    "drum_fill",
                    vec![("buildup", JsonValue::String("toggle".into()))],
                )?;
                Ok(ScriptValue::Bool(true))
            }
            "engine.get_bpm" => {
                let bpm = ctx
                    .service
                    .as_deref()
                    .map(|s| s.master_bpm as f64)
                    .unwrap_or(124.0);
                Ok(ScriptValue::Number(bpm))
            }
            "engine.get_fader" => {
                let deck = deck_idx_arg(args, 0)?;
                let val = ctx
                    .service
                    .as_deref()
                    .and_then(|s| s.deck_faders.get(deck).copied())
                    .unwrap_or(1.0);
                Ok(ScriptValue::Number(val as f64))
            }
            "engine.get_playing" => {
                let deck = deck_idx_arg(args, 0)?;
                let p = ctx
                    .service
                    .as_deref()
                    .and_then(|s| s.decks.get(deck).map(|d| d.playing))
                    .unwrap_or(false);
                Ok(ScriptValue::Bool(p))
            }
            "engine.get_active_decks" => {
                let n = ctx.service.as_deref().map(|s| s.active_decks).unwrap_or(4);
                Ok(ScriptValue::Number(n as f64))
            }
            "door.do_action" => {
                let target = args
                    .first()
                    .and_then(ScriptValue::as_str)
                    .ok_or_else(|| ScriptError::RuntimeError("door.do_action requires target".into()))?;
                let mut pairs = Vec::new();
                if let Some(ScriptValue::Table(tbl)) = args.get(1) {
                    for (k, v) in tbl {
                        pairs.push((k.clone(), script_to_json(v)?));
                    }
                }
                let owned: Vec<(&str, JsonValue)> =
                    pairs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
                dispatch_door_do(ctx, target, owned)?;
                Ok(ScriptValue::Bool(true))
            }
            "door.ask" => {
                let target = args
                    .first()
                    .and_then(ScriptValue::as_str)
                    .unwrap_or("snapshot");
                let Some(service) = ctx.service.as_deref_mut() else {
                    return Err(ScriptError::BridgeError("no EngineServiceState bound".into()));
                };
                let Some(door) = ctx.door.as_deref_mut() else {
                    return Err(ScriptError::BridgeError("no EngineDoorRouter bound".into()));
                };
                let req = format!(
                    r#"{{"jsonrpc":"2.0","id":1,"method":"Ask","params":{{"target":"{target}"}}}}"#
                );
                let resp = door
                    .handle_request(&req, service)
                    .ok_or_else(|| ScriptError::BridgeError("empty door reply".into()))?;
                let parsed = JsonValue::parse(&resp).map_err(ScriptError::BridgeError)?;
                if let Some(res) = parsed.get("result") {
                    Ok(json_to_script(res))
                } else {
                    Err(ScriptError::BridgeError(resp))
                }
            }
            _ => Err(ScriptError::RuntimeError(format!(
                "unknown function `{name}`"
            ))),
        }
    }
}

fn dispatch_door_do(
    ctx: &mut ScriptHostContext<'_>,
    target: &str,
    fields: Vec<(&str, JsonValue)>,
) -> Result<(), ScriptError> {
    let Some(service) = ctx.service.as_deref_mut() else {
        return Err(ScriptError::BridgeError("no EngineServiceState bound".into()));
    };
    let Some(door) = ctx.door.as_deref_mut() else {
        return Err(ScriptError::BridgeError("no EngineDoorRouter bound".into()));
    };
    let mut params = BTreeMap::new();
    params.insert("target".to_string(), JsonValue::String(target.to_string()));
    for (k, v) in fields {
        params.insert(k.to_string(), v);
    }
    let mut req = BTreeMap::new();
    req.insert("jsonrpc".to_string(), JsonValue::String("2.0".into()));
    req.insert("id".to_string(), JsonValue::Int(1));
    req.insert("method".to_string(), JsonValue::String("Do".into()));
    req.insert("params".to_string(), JsonValue::Object(params));

    let raw = JsonValue::Object(req).to_json_string();
    let reply = door
        .handle_request(&raw, service)
        .ok_or_else(|| ScriptError::BridgeError("empty door reply".into()))?;
    let parsed = JsonValue::parse(&reply).map_err(ScriptError::BridgeError)?;
    if let Some(err) = parsed.get("error") {
        Err(ScriptError::BridgeError(err.to_json_string()))
    } else {
        Ok(())
    }
}

fn script_to_json(v: &ScriptValue) -> Result<JsonValue, ScriptError> {
    match v {
        ScriptValue::Nil => Ok(JsonValue::Null),
        ScriptValue::Bool(b) => Ok(JsonValue::Bool(*b)),
        ScriptValue::Number(n) => {
            if !n.is_finite() {
                return Err(ScriptError::InvalidNumber("non-finite number".into()));
            }
            if n.fract() == 0.0 && *n >= i64::MIN as f64 && *n <= i64::MAX as f64 {
                Ok(JsonValue::Int(*n as i64))
            } else {
                Ok(JsonValue::Float(*n))
            }
        }
        ScriptValue::String(s) => Ok(JsonValue::String(s.clone())),
        ScriptValue::Table(map) => {
            let mut obj = BTreeMap::new();
            for (k, val) in map {
                obj.insert(k.clone(), script_to_json(val)?);
            }
            Ok(JsonValue::Object(obj))
        }
    }
}

fn json_to_script(v: &JsonValue) -> ScriptValue {
    match v {
        JsonValue::Null => ScriptValue::Nil,
        JsonValue::Bool(b) => ScriptValue::Bool(*b),
        JsonValue::Int(i) => ScriptValue::Number(*i as f64),
        JsonValue::Float(f) => ScriptValue::Number(*f),
        JsonValue::String(s) => ScriptValue::String(s.clone()),
        JsonValue::Array(arr) => {
            let mut map = BTreeMap::new();
            for (idx, item) in arr.iter().enumerate() {
                map.insert((idx + 1).to_string(), json_to_script(item));
            }
            ScriptValue::Table(map)
        }
        JsonValue::Object(obj) => {
            let mut map = BTreeMap::new();
            for (k, val) in obj {
                map.insert(k.clone(), json_to_script(val));
            }
            ScriptValue::Table(map)
        }
    }
}

fn num_arg(args: &[ScriptValue], idx: usize, label: &str) -> Result<f64, ScriptError> {
    args.get(idx)
        .and_then(ScriptValue::as_number)
        .ok_or_else(|| ScriptError::RuntimeError(format!("{label} expected number at arg {idx}")))
}

fn finite_num_arg(args: &[ScriptValue], idx: usize, label: &str) -> Result<f64, ScriptError> {
    let n = num_arg(args, idx, label)?;
    if n.is_finite() {
        Ok(n)
    } else {
        Err(ScriptError::InvalidNumber(format!("{label} is non-finite")))
    }
}

fn deck_idx_arg(args: &[ScriptValue], idx: usize) -> Result<usize, ScriptError> {
    let n = finite_num_arg(args, idx, "deck")?;
    let d = n as i64;
    if (0..8).contains(&d) {
        Ok(d as usize)
    } else {
        Err(ScriptError::InvalidDeck(d))
    }
}

fn eval_binary(op: BinOp, left: ScriptValue, right: ScriptValue) -> Result<ScriptValue, ScriptError> {
    match op {
        BinOp::Concat => Ok(ScriptValue::String(format!(
            "{}{}",
            left.display_string(),
            right.display_string()
        ))),
        BinOp::Eq => Ok(ScriptValue::Bool(left == right)),
        BinOp::Neq => Ok(ScriptValue::Bool(left != right)),
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => match (&left, &right) {
            (ScriptValue::Number(a), ScriptValue::Number(b)) => Ok(ScriptValue::Bool(match op {
                BinOp::Lt => a < b,
                BinOp::Le => a <= b,
                BinOp::Gt => a > b,
                BinOp::Ge => a >= b,
                _ => false,
            })),
            (ScriptValue::String(a), ScriptValue::String(b)) => Ok(ScriptValue::Bool(match op {
                BinOp::Lt => a < b,
                BinOp::Le => a <= b,
                BinOp::Gt => a > b,
                BinOp::Ge => a >= b,
                _ => false,
            })),
            _ => Err(ScriptError::RuntimeError(
                "comparison requires matching number or string".into(),
            )),
        },
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::Pow => {
            let a = left
                .as_number()
                .ok_or_else(|| ScriptError::RuntimeError("arithmetic requires number".into()))?;
            let b = right
                .as_number()
                .ok_or_else(|| ScriptError::RuntimeError("arithmetic requires number".into()))?;
            let res = match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => a / b,
                BinOp::Mod => a % b,
                BinOp::Pow => a.powf(b),
                _ => unreachable!(),
            };
            Ok(ScriptValue::Number(res))
        }
        BinOp::And | BinOp::Or => unreachable!(),
    }
}

// -----------------------------------------------------------------------------
// Hot-Reloadable Script Runtime & Test Bench
// -----------------------------------------------------------------------------

/// Hot-reloadable controller/macro runtime holding the active [`CompiledScript`] and [`ScriptVm`].
pub struct ScriptRuntime {
    pub vm: ScriptVm,
    active: Option<CompiledScript>,
    last_good_source: String,
    pub revision: u64,
    pub last_error: Option<ScriptError>,
}

impl Default for ScriptRuntime {
    fn default() -> Self {
        Self::new(DEFAULT_FUEL_LIMIT)
    }
}

impl ScriptRuntime {
    pub fn new(fuel_limit: u64) -> Self {
        Self {
            vm: ScriptVm::new(fuel_limit),
            active: None,
            last_good_source: String::new(),
            revision: 0,
            last_error: None,
        }
    }

    pub fn active_hash(&self) -> Option<u64> {
        self.active.as_ref().map(|s| s.source_hash)
    }

    pub fn last_good_source(&self) -> &str {
        &self.last_good_source
    }

    /// Compile and atomically swap in `source`; on syntax/runtime error keeps the last-known-good
    /// script untouched and records `last_error`.
    pub fn reload(
        &mut self,
        source: &str,
        policy: HotReloadPolicy,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<u64, ScriptError> {
        let compiled = match compile_script(source) {
            Ok(c) => c,
            Err(e) => {
                self.last_error = Some(e.clone());
                return Err(e);
            }
        };

        if self.active.as_ref().is_some_and(|a| a.source_hash == compiled.source_hash)
            && self.last_error.is_none()
        {
            return Ok(self.revision);
        }

        let mut next_vm = ScriptVm::new(self.vm.fuel_limit);
        if policy == HotReloadPolicy::PreserveGlobals {
            next_vm.globals = self.vm.globals.clone();
        }
        next_vm.execute_chunk(&compiled, ctx)?;
        if next_vm.functions.contains_key("on_reload") {
            next_vm.call_function("on_reload", &[ScriptValue::Number((self.revision + 1) as f64)], ctx)?;
        }

        self.vm = next_vm;
        self.active = Some(compiled);
        self.last_good_source = source.to_string();
        self.revision += 1;
        self.last_error = None;
        Ok(self.revision)
    }

    pub fn dispatch_midi(
        &mut self,
        ev: MidiMacroEvent,
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<bool, ScriptError> {
        self.vm.dispatch_midi(ev, ctx)
    }

    pub fn call_hook(
        &mut self,
        hook_name: &str,
        args: &[ScriptValue],
        ctx: &mut ScriptHostContext<'_>,
    ) -> Result<ScriptValue, ScriptError> {
        self.vm.call_function(hook_name, args, ctx)
    }
}

/// Summary produced by [`ScriptTestBench::run`].
#[derive(Debug, Clone)]
pub struct ScriptBenchReport {
    pub revision: u64,
    pub total_fuel_used: u64,
    pub ring_commands: Vec<combine_api::ControllerCommand>,
    pub door_actions_count: usize,
    pub midi_feedback: Vec<MidiMacroEvent>,
    pub logs: Vec<String>,
}

/// Deterministic test bench executing a script against live [`EngineServiceState`],
/// [`EngineDoorRouter`], and [`crate::cmd_ring`] channels.
pub struct ScriptTestBench;

impl ScriptTestBench {
    pub fn run(
        source: &str,
        midi_events: &[MidiMacroEvent],
        beats: &[f64],
        fuel_limit: u64,
    ) -> Result<ScriptBenchReport, ScriptError> {
        let mut service = EngineServiceState::new(124.0);
        service.active_decks = 8;
        let mut door = EngineDoorRouter::new(combine_api::console::Scope::Admin);
        // Negotiate Control scope via Hello so `Do` actions succeed.
        let _ = door.handle_request(
            r#"{"jsonrpc":"2.0","id":0,"method":"Hello","params":{"scope":"control"}}"#,
            &mut service,
        );
        let (mut tx, mut rx) = crate::cmd_ring::channel(128);

        let mut rt = ScriptRuntime::new(fuel_limit);
        let mut total_fuel_used = 0u64;
        let mut midi_feedback = Vec::new();

        {
            let mut ctx = ScriptHostContext::with_engine(&mut service, &mut door, Some(&mut tx));
            rt.reload(source, HotReloadPolicy::ResetState, &mut ctx)?;
            total_fuel_used += rt.vm.last_fuel_used;

            for &ev in midi_events {
                rt.dispatch_midi(ev, &mut ctx)?;
                total_fuel_used += rt.vm.last_fuel_used;
            }
            for &b in beats {
                if rt.vm.functions.contains_key("on_beat") {
                    rt.call_hook("on_beat", &[ScriptValue::Number(b)], &mut ctx)?;
                    total_fuel_used += rt.vm.last_fuel_used;
                }
            }
            midi_feedback.extend(ctx.midi_out);
        }

        let mut ring_commands = Vec::new();
        while let Some(cmd) = rx.try_recv() {
            ring_commands.push(cmd.payload);
        }

        Ok(ScriptBenchReport {
            revision: rt.revision,
            total_fuel_used,
            ring_commands,
            door_actions_count: service.applied_actions.len(),
            midi_feedback,
            logs: rt.vm.log,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_api::ControllerCommand;

    #[test]
    fn script_vm_executes_luau_conditionals_loops_macros_and_binds_engine_and_cmd_ring() {
        let script = r#"
            -- Luau-compatible controller macro script
            local gain_scale: number = 1.0
            local last_cc = 0

            function on_fader_cc(norm: number, raw: number, ch: number, cc: number)
                last_cc = raw
                local clamped = math.clamp(norm * gain_scale, 0.0, 1.0)
                if clamped > 0.5 then
                    engine.set_fader(0, clamped)
                    midi.send_feedback(ch, cc, 127)
                else
                    engine.set_fader(0, 0.0)
                    midi.send_feedback(ch, cc, 0)
                end
            end

            function on_beat(beat: number)
                if beat == 4 then
                    engine.play_toggle(4)
                    engine.set_deck_kind(4, "Synth")
                    engine.trigger_drum_fill(0.75)
                end
            end

            midi.bind(0, 7, "on_fader_cc")
            local sum = 0
            for i = 1, 4 do
                sum = sum + i
            end
            print("sum=" .. sum)
        "#;

        let report_a = ScriptTestBench::run(
            script,
            &[MidiMacroEvent::cc(0, 7, 100), MidiMacroEvent::cc(0, 7, 20)],
            &[1.0, 4.0],
            DEFAULT_FUEL_LIMIT,
        )
        .expect("script bench run");

        let report_b = ScriptTestBench::run(
            script,
            &[MidiMacroEvent::cc(0, 7, 100), MidiMacroEvent::cc(0, 7, 20)],
            &[1.0, 4.0],
            DEFAULT_FUEL_LIMIT,
        )
        .expect("deterministic repeat run");

        assert_eq!(report_a.total_fuel_used, report_b.total_fuel_used);
        assert_eq!(report_a.ring_commands, report_b.ring_commands);
        assert_eq!(report_a.midi_feedback.len(), 2);
        assert_eq!(report_a.midi_feedback[0].value, 127);
        assert_eq!(report_a.midi_feedback[1].value, 0);
        assert_eq!(report_a.logs, vec!["sum=10".to_string()]);
        assert!(matches!(
            report_a.ring_commands[0],
            ControllerCommand::ChannelFader(DeckId::A, v) if v > 0.75
        ));
        assert!(matches!(
            report_a.ring_commands[1],
            ControllerCommand::ChannelFader(DeckId::A, v) if v == 0.0
        ));
        assert!(report_a.door_actions_count >= 4);
    }

    #[test]
    fn script_vm_enforces_fuel_budget_nan_guard_and_safe_hot_reload() {
        let mut service = EngineServiceState::new(124.0);
        let mut door = EngineDoorRouter::new(combine_api::console::Scope::Control);
        let _ = door.handle_request(
            r#"{"jsonrpc":"2.0","id":0,"method":"Hello","params":{"scope":"control"}}"#,
            &mut service,
        );
        let mut rt = ScriptRuntime::new(200);
        let mut ctx = ScriptHostContext::with_engine(&mut service, &mut door, None);

        // Load valid v1 script with global state.
        let v1 = r#"
            counter = 10
            function on_reload(rev)
                counter = counter + rev
            end
        "#;
        let rev1 = rt.reload(v1, HotReloadPolicy::PreserveGlobals, &mut ctx).unwrap();
        assert_eq!(rev1, 1);
        assert_eq!(rt.vm.get_global("counter"), Some(&ScriptValue::Number(11.0)));

        // Broken v2 syntax must NOT clobber v1 or increment revision.
        let bad = "if true then broken(";
        let err = rt.reload(bad, HotReloadPolicy::PreserveGlobals, &mut ctx).unwrap_err();
        assert!(matches!(err, ScriptError::ParseError(_)));
        assert_eq!(rt.revision, 1);
        assert_eq!(rt.vm.get_global("counter"), Some(&ScriptValue::Number(11.0)));

        // Infinite loop hits fuel budget deterministically.
        let runaway = "while true do local x = 1 end";
        let fuel_err = rt.reload(runaway, HotReloadPolicy::PreserveGlobals, &mut ctx).unwrap_err();
        assert!(matches!(fuel_err, ScriptError::FuelExhausted { .. }));
        assert_eq!(rt.revision, 1);

        // NaN guard rejects 0/0 passed into engine.set_fader.
        let nan_script = "engine.set_fader(0, 0 / 0)";
        let nan_err = rt.reload(nan_script, HotReloadPolicy::PreserveGlobals, &mut ctx).unwrap_err();
        assert!(matches!(nan_err, ScriptError::InvalidNumber(_)));
    }
}
