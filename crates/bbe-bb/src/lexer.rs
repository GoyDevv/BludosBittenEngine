use crate::span::Span;

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TokenKind {
    Bite,
    Lock,
    Mut,
    Let,
    Var,
    Act,
    On,
    Fn,
    Shape,
    Struct,
    Export,
    Enum,
    End,
    If,
    Elif,
    Else,
    While,
    For,
    Break,
    Continue,
    In,
    Repeat,
    Times,
    Give,
    Return,
    True,
    False,
    Nil,
    And,
    Or,
    Not,
    Ident,
    Int,
    Float,
    Str,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    Eq,
    EqEq,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Arrow,
    DotDot,
    Dot,
    Comma,
    Colon,
    Semicolon,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Eof,
    Invalid,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub newline_before: bool,
}

pub fn lex(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut saw_newline = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            saw_newline = true;
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'#' || (b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/') {
            i += if b == b'#' { 1 } else { 2 };
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let nl = saw_newline;
        saw_newline = false;

        if b == b'"' {
            let start = i as u32;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < bytes.len() {
                i += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Str,
                span: Span::new(start, i as u32),
                newline_before: nl,
            });
            continue;
        }
        if b.is_ascii_digit() {
            let start = i as u32;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let mut is_float = false;
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                is_float = true;
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            tokens.push(Token {
                kind: if is_float {
                    TokenKind::Float
                } else {
                    TokenKind::Int
                },
                span: Span::new(start, i as u32),
                newline_before: nl,
            });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i as u32;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &src[start as usize..i];
            let kind = match word {
                "bite" => TokenKind::Bite,
                "lock" => TokenKind::Lock,
                "mut" => TokenKind::Mut,
                "let" => TokenKind::Let,
                "var" => TokenKind::Var,
                "act" => TokenKind::Act,
                "on" => TokenKind::On,
                "fn" => TokenKind::Fn,
                "shape" => TokenKind::Shape,
                "struct" => TokenKind::Struct,
                "export" => TokenKind::Export,
                "enum" => TokenKind::Enum,
                "end" => TokenKind::End,
                "if" => TokenKind::If,
                "elif" => TokenKind::Elif,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "for" => TokenKind::For,
                "break" => TokenKind::Break,
                "continue" => TokenKind::Continue,
                "in" => TokenKind::In,
                "repeat" => TokenKind::Repeat,
                "times" => TokenKind::Times,
                "give" => TokenKind::Give,
                "return" => TokenKind::Return,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "nil" | "none" => TokenKind::Nil,
                "and" => TokenKind::And,
                "or" => TokenKind::Or,
                "not" => TokenKind::Not,
                "is" => TokenKind::EqEq,
                "isnt" => TokenKind::BangEq,
                _ => TokenKind::Ident,
            };
            tokens.push(Token {
                kind,
                span: Span::new(start, i as u32),
                newline_before: nl,
            });
            continue;
        }

        let start = i as u32;
        let next = bytes.get(i + 1).copied();
        let (kind, adv) = match (b, next) {
            (b'=', Some(b'=')) => (TokenKind::EqEq, 2),
            (b'!', Some(b'=')) => (TokenKind::BangEq, 2),
            (b'<', Some(b'=')) => (TokenKind::LtEq, 2),
            (b'>', Some(b'=')) => (TokenKind::GtEq, 2),
            (b'&', Some(b'&')) => (TokenKind::And, 2),
            (b'|', Some(b'|')) => (TokenKind::Or, 2),
            (b'+', Some(b'=')) => (TokenKind::PlusEq, 2),
            (b'-', Some(b'=')) => (TokenKind::MinusEq, 2),
            (b'*', Some(b'=')) => (TokenKind::StarEq, 2),
            (b'/', Some(b'=')) => (TokenKind::SlashEq, 2),
            (b'-', Some(b'>')) => (TokenKind::Arrow, 2),
            (b'.', Some(b'.')) => (TokenKind::DotDot, 2),
            (b'!', _) => (TokenKind::Not, 1),
            (b'+', _) => (TokenKind::Plus, 1),
            (b'-', _) => (TokenKind::Minus, 1),
            (b'*', _) => (TokenKind::Star, 1),
            (b'/', _) => (TokenKind::Slash, 1),
            (b'%', _) => (TokenKind::Percent, 1),
            (b'=', _) => (TokenKind::Eq, 1),
            (b'<', _) => (TokenKind::Lt, 1),
            (b'>', _) => (TokenKind::Gt, 1),
            (b'.', _) => (TokenKind::Dot, 1),
            (b',', _) => (TokenKind::Comma, 1),
            (b':', _) => (TokenKind::Colon, 1),
            (b';', _) => (TokenKind::Semicolon, 1),
            (b'(', _) => (TokenKind::LParen, 1),
            (b')', _) => (TokenKind::RParen, 1),
            (b'{', _) => (TokenKind::LBrace, 1),
            (b'}', _) => (TokenKind::RBrace, 1),
            (b'[', _) => (TokenKind::LBracket, 1),
            (b']', _) => (TokenKind::RBracket, 1),
            _ => (TokenKind::Invalid, 1),
        };
        i += adv;
        tokens.push(Token {
            kind,
            span: Span::new(start, i as u32),
            newline_before: nl,
        });
    }

    let eof = bytes.len() as u32;
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(eof, eof),
        newline_before: true,
    });
    tokens
}
