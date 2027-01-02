use crate::ast::{
    BinOp, EnumDecl, ExportHint, Expr, ExprKind, FnDecl, GlobalDecl, Item, Param, Program, Stmt,
    StmtKind, StructDecl, StructField, TypeAnn, UnaryOp,
};
use crate::lexer::{Token, TokenKind};
use crate::span::{Diagnostic, Span};

pub fn parse(src: &str, tokens: &[Token]) -> Result<Program, Vec<Diagnostic>> {
    let mut p = Parser {
        src,
        tokens,
        pos: 0,
        diags: Vec::new(),
    };
    let prog = p.parse_program();
    if p.diags.is_empty() {
        Ok(prog)
    } else {
        Err(p.diags)
    }
}

struct Parser<'a> {
    src: &'a str,
    tokens: &'a [Token],
    pos: usize,
    diags: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_kind(&self) -> TokenKind {
        self.peek().kind
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn slice(&self, span: Span) -> &'a str {
        &self.src[span.start as usize..span.end as usize]
    }

    fn expect(&mut self, kind: TokenKind, msg: &str) -> Option<Token> {
        if self.peek_kind() == kind {
            Some(self.advance())
        } else {
            self.diags
                .push(Diagnostic::error(self.peek().span, msg.to_string()));
            None
        }
    }

    fn parse_program(&mut self) -> Program {
        let mut items = Vec::new();
        while self.peek_kind() != TokenKind::Eof {
            match self.peek_kind() {
                TokenKind::Act | TokenKind::On | TokenKind::Fn => {
                    if let Some(f) = self.parse_fn() {
                        items.push(Item::Fn(f));
                    } else {
                        self.sync_item();
                    }
                }
                TokenKind::Shape | TokenKind::Struct => {
                    if let Some(s) = self.parse_struct() {
                        items.push(Item::Struct(s));
                    } else {
                        self.sync_item();
                    }
                }
                TokenKind::Bite
                | TokenKind::Lock
                | TokenKind::Let
                | TokenKind::Var
                | TokenKind::Export => {
                    if let Some(g) = self.parse_global() {
                        items.push(Item::Global(g));
                    } else {
                        self.sync_item();
                    }
                }
                TokenKind::Enum => {
                    if let Some(e) = self.parse_enum() {
                        items.push(Item::Enum(e));
                    } else {
                        self.sync_item();
                    }
                }
                _ => {
                    let span = self.peek().span;
                    self.diags.push(Diagnostic::error(
                        span,
                        "expected top-level `on`, `act`, `shape`, `enum`, `export`, or variable declaration",
                    ));
                    self.advance();
                }
            }
        }
        Program { items }
    }

    fn sync_item(&mut self) {
        while !matches!(
            self.peek_kind(),
            TokenKind::Act
                | TokenKind::On
                | TokenKind::Fn
                | TokenKind::Shape
                | TokenKind::Struct
                | TokenKind::Bite
                | TokenKind::Lock
                | TokenKind::Let
                | TokenKind::Var
                | TokenKind::Export
                | TokenKind::Enum
                | TokenKind::Eof
        ) {
            self.advance();
        }
    }

    fn parse_fn(&mut self) -> Option<FnDecl> {
        let kw = self.advance();
        let is_on_hook = kw.kind == TokenKind::On;
        let name_tok = if is_on_hook && self.peek_kind() == TokenKind::Repeat {
            self.advance()
        } else {
            self.expect(TokenKind::Ident, "expected action or event name")?
        };
        let raw_name = self.slice(name_tok.span);
        let name = if is_on_hook {
            if raw_name.starts_with("on_") {
                raw_name.to_string()
            } else {
                format!("on_{}", raw_name)
            }
        } else {
            raw_name.to_string()
        };
        let mut params = Vec::new();
        if self.peek_kind() == TokenKind::LParen && !self.peek().newline_before {
            self.advance();
            while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
                let p_tok = self.expect(TokenKind::Ident, "expected parameter name")?;
                let p_name = self.slice(p_tok.span).to_string();
                let ty = if self.peek_kind() == TokenKind::Colon {
                    self.advance();
                    self.parse_type()?
                } else {
                    TypeAnn::F64
                };
                params.push(Param {
                    name: p_name,
                    ty,
                    span: p_tok.span,
                });
                if self.peek_kind() == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "expected `)`")?;
        }
        let ret = if matches!(self.peek_kind(), TokenKind::Arrow | TokenKind::Colon)
            && !self.peek().newline_before
        {
            self.advance();
            self.parse_type()?
        } else if kw.kind == TokenKind::Fn {
            TypeAnn::Void
        } else {
            TypeAnn::Inferred
        };
        let (body, end) = self.parse_block()?;
        Some(FnDecl {
            name,
            params,
            ret,
            body,
            span: kw.span.merge(end),
        })
    }

    fn parse_global(&mut self) -> Option<GlobalDecl> {
        let exported = if self.peek_kind() == TokenKind::Export {
            self.advance();
            true
        } else {
            false
        };
        let start = self.advance();
        let mutable = match start.kind {
            TokenKind::Bite | TokenKind::Var => {
                if self.peek_kind() == TokenKind::Mut {
                    self.advance();
                }
                true
            }
            TokenKind::Lock => false,
            TokenKind::Let => {
                if self.peek_kind() == TokenKind::Mut {
                    self.advance();
                    true
                } else {
                    false
                }
            }
            _ => {
                self.diags.push(Diagnostic::error(
                    start.span,
                    "expected `bite`, `lock`, `let`, or `var` after `export`",
                ));
                return None;
            }
        };
        let name_tok = self.expect(TokenKind::Ident, "expected variable name")?;
        let name = self.slice(name_tok.span).to_string();
        let ty = if self.peek_kind() == TokenKind::Colon {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Eq, "expected `=` in binding")?;
        let init = self.parse_expr(0)?;
        let hint = self.parse_export_hint();
        let span = start.span.merge(init.span);
        if self.peek_kind() == TokenKind::Semicolon {
            self.advance();
        }
        Some(GlobalDecl {
            name,
            mutable,
            exported,
            ty,
            init,
            hint,
            span,
        })
    }

    fn parse_export_hint(&mut self) -> Option<ExportHint> {
        if self.peek_kind() == TokenKind::Enum {
            self.advance();
            self.expect(TokenKind::LParen, "expected `(` after `enum`")?;
            let mut names = Vec::new();
            while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
                if self.peek_kind() == TokenKind::Str {
                    let tok = self.advance();
                    let raw = self.slice(tok.span);
                    names.push(raw[1..raw.len().saturating_sub(1)].to_string());
                } else if self.peek_kind() == TokenKind::Ident {
                    let tok = self.advance();
                    names.push(self.slice(tok.span).to_string());
                } else {
                    break;
                }
                if self.peek_kind() == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(TokenKind::RParen, "expected `)` after enum hint")?;
            return Some(ExportHint::Enum(names));
        }
        if self.peek_kind() != TokenKind::Ident {
            return None;
        }
        let word = self.slice(self.peek().span);
        match word {
            "range" => {
                self.advance();
                self.expect(TokenKind::LParen, "expected `(` after `range`")?;
                let min = self.parse_number_literal()?;
                self.expect(TokenKind::Comma, "expected `,` in range hint")?;
                let max = self.parse_number_literal()?;
                self.expect(TokenKind::RParen, "expected `)` after range hint")?;
                Some(ExportHint::Range { min, max })
            }
            "enum" => {
                self.advance();
                self.expect(TokenKind::LParen, "expected `(` after `enum`")?;
                let mut names = Vec::new();
                while self.peek_kind() != TokenKind::RParen && self.peek_kind() != TokenKind::Eof {
                    if self.peek_kind() == TokenKind::Str {
                        let tok = self.advance();
                        let raw = self.slice(tok.span);
                        names.push(raw[1..raw.len().saturating_sub(1)].to_string());
                    } else if self.peek_kind() == TokenKind::Ident {
                        let tok = self.advance();
                        names.push(self.slice(tok.span).to_string());
                    } else {
                        break;
                    }
                    if self.peek_kind() == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RParen, "expected `)` after enum hint")?;
                Some(ExportHint::Enum(names))
            }
            "file" => {
                self.advance();
                let ext = if self.peek_kind() == TokenKind::LParen {
                    self.advance();
                    let ext = if self.peek_kind() == TokenKind::Str {
                        let tok = self.advance();
                        let raw = self.slice(tok.span);
                        raw[1..raw.len().saturating_sub(1)].to_string()
                    } else if self.peek_kind() == TokenKind::Ident {
                        let tok = self.advance();
                        self.slice(tok.span).to_string()
                    } else {
                        String::new()
                    };
                    self.expect(TokenKind::RParen, "expected `)` after file hint")?;
                    ext
                } else {
                    String::new()
                };
                Some(ExportHint::File { ext })
            }
            "color" => {
                self.advance();
                Some(ExportHint::Color)
            }
            "node" => {
                self.advance();
                Some(ExportHint::Node)
            }
            _ => None,
        }
    }

    fn parse_number_literal(&mut self) -> Option<f64> {
        let neg = if self.peek_kind() == TokenKind::Minus {
            self.advance();
            true
        } else {
            false
        };
        let tok = self.advance();
        let raw = self.slice(tok.span);
        let mut v = match tok.kind {
            TokenKind::Int => raw.parse::<f64>().ok()?,
            TokenKind::Float => raw.parse::<f64>().ok()?,
            _ => {
                self.diags
                    .push(Diagnostic::error(tok.span, "expected number"));
                return None;
            }
        };
        if neg {
            v = -v;
        }
        Some(v)
    }

    fn parse_enum(&mut self) -> Option<EnumDecl> {
        let start = self.advance().span;
        let name_tok = self.expect(TokenKind::Ident, "expected enum name")?;
        let name = self.slice(name_tok.span).to_string();
        let uses_braces = self.peek_kind() == TokenKind::LBrace;
        if uses_braces {
            self.advance();
        }
        let mut variants = Vec::new();
        let mut next_value = 0i32;
        loop {
            let k = self.peek_kind();
            if k == TokenKind::Eof
                || (uses_braces && k == TokenKind::RBrace)
                || (!uses_braces && k == TokenKind::End)
            {
                break;
            }
            let v_tok = self.expect(TokenKind::Ident, "expected enum variant")?;
            let v_name = self.slice(v_tok.span).to_string();
            if self.peek_kind() == TokenKind::Eq {
                self.advance();
                if let Some(n) = self.parse_number_literal() {
                    next_value = n as i32;
                }
            }
            variants.push((v_name, next_value));
            next_value = next_value.saturating_add(1);
            if self.peek_kind() == TokenKind::Comma {
                self.advance();
            }
        }
        let end = if uses_braces {
            self.expect(TokenKind::RBrace, "expected `}`")?.span
        } else {
            self.expect(TokenKind::End, "expected `end` to close enum")?.span
        };
        Some(EnumDecl {
            name,
            variants,
            span: start.merge(end),
        })
    }

    fn parse_struct(&mut self) -> Option<StructDecl> {
        let start = self.advance().span;
        let name_tok = self.expect(TokenKind::Ident, "expected shape name")?;
        let name = self.slice(name_tok.span).to_string();
        let parent = if self.peek_kind() == TokenKind::Colon {
            self.advance();
            let p_tok = self.expect(TokenKind::Ident, "expected parent shape name")?;
            Some(self.slice(p_tok.span).to_string())
        } else {
            None
        };
        let uses_braces = self.peek_kind() == TokenKind::LBrace;
        if uses_braces {
            self.advance();
        }
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        loop {
            let k = self.peek_kind();
            if k == TokenKind::Eof
                || (uses_braces && k == TokenKind::RBrace)
                || (!uses_braces && k == TokenKind::End)
            {
                break;
            }
            if matches!(k, TokenKind::Act | TokenKind::Fn) {
                if let Some(m) = self.parse_fn() {
                    methods.push(m);
                } else {
                    self.advance();
                }
                continue;
            }
            let f_tok = self.expect(TokenKind::Ident, "expected field or method")?;
            let f_name = self.slice(f_tok.span).to_string();
            let ty = if self.peek_kind() == TokenKind::Colon {
                self.advance();
                self.parse_type()?
            } else {
                TypeAnn::F64
            };
            fields.push(StructField {
                name: f_name,
                ty,
                span: f_tok.span,
            });
            if self.peek_kind() == TokenKind::Comma {
                self.advance();
            }
        }
        let end = if uses_braces {
            self.expect(TokenKind::RBrace, "expected `}`")?.span
        } else {
            self.expect(TokenKind::End, "expected `end` to close shape")?.span
        };
        Some(StructDecl {
            name,
            parent,
            fields,
            methods,
            span: start.merge(end),
        })
    }

    fn parse_type(&mut self) -> Option<TypeAnn> {
        if self.peek_kind() == TokenKind::Nil {
            self.advance();
            return Some(TypeAnn::Void);
        }
        let tok = self.expect(TokenKind::Ident, "expected type name")?;
        let name = self.slice(tok.span);
        match name {
            "int" | "i32" => Some(TypeAnn::I32),
            "num" | "f64" => Some(TypeAnn::F64),
            "bool" | "flag" => Some(TypeAnn::Bool),
            "text" | "str" => Some(TypeAnn::Str),
            "vec2" | "Vec2" => Some(TypeAnn::Vec2),
            "vec3" | "Vec3" => Some(TypeAnn::Vec3),
            "color" | "Color" => Some(TypeAnn::Color),
            "map" | "Map" => Some(TypeAnn::Map),
            "none" | "void" => Some(TypeAnn::Void),
            "list" | "List" => {
                self.expect(TokenKind::Lt, "expected `<` after `list`")?;
                let inner = self.parse_type()?;
                self.expect(TokenKind::Gt, "expected `>` after list element type")?;
                Some(TypeAnn::List(Box::new(inner)))
            }
            other => Some(TypeAnn::Named(other.to_string())),
        }
    }

    fn parse_block(&mut self) -> Option<(Vec<Stmt>, Span)> {
        if self.peek_kind() == TokenKind::LBrace {
            self.advance();
            let mut stmts = Vec::new();
            while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
                if let Some(s) = self.parse_stmt() {
                    stmts.push(s);
                } else {
                    self.advance();
                }
            }
            let end = self.expect(TokenKind::RBrace, "expected `}`")?.span;
            Some((stmts, end))
        } else {
            let mut stmts = Vec::new();
            while self.peek_kind() != TokenKind::End && self.peek_kind() != TokenKind::Eof {
                if let Some(s) = self.parse_stmt() {
                    stmts.push(s);
                } else {
                    self.advance();
                }
            }
            let end = self.expect(TokenKind::End, "expected `end`")?.span;
            Some((stmts, end))
        }
    }

    fn parse_if_branch_body(&mut self) -> Vec<Stmt> {
        let mut stmts = Vec::new();
        while !matches!(
            self.peek_kind(),
            TokenKind::Elif | TokenKind::Else | TokenKind::End | TokenKind::Eof
        ) {
            if let Some(s) = self.parse_stmt() {
                stmts.push(s);
            } else {
                self.advance();
            }
        }
        stmts
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        match self.peek_kind() {
            TokenKind::Bite | TokenKind::Lock | TokenKind::Let | TokenKind::Var => {
                let start = self.advance();
                let mutable = match start.kind {
                    TokenKind::Bite | TokenKind::Var => {
                        if self.peek_kind() == TokenKind::Mut {
                            self.advance();
                        }
                        true
                    }
                    TokenKind::Lock => false,
                    TokenKind::Let => {
                        if self.peek_kind() == TokenKind::Mut {
                            self.advance();
                            true
                        } else {
                            false
                        }
                    }
                    _ => unreachable!(),
                };
                let name_tok = self.expect(TokenKind::Ident, "expected variable name")?;
                let name = self.slice(name_tok.span).to_string();
                let ty = if self.peek_kind() == TokenKind::Colon {
                    self.advance();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(TokenKind::Eq, "expected `=` in binding")?;
                let init = self.parse_expr(0)?;
                let span = start.span.merge(init.span);
                if self.peek_kind() == TokenKind::Semicolon {
                    self.advance();
                }
                Some(Stmt {
                    kind: StmtKind::Let {
                        name,
                        mutable,
                        ty,
                        init,
                    },
                    span,
                })
            }
            TokenKind::If => self.parse_if(),
            TokenKind::While => {
                let start = self.advance().span;
                let cond = self.parse_expr(0)?;
                let (body, end) = self.parse_block()?;
                Some(Stmt {
                    kind: StmtKind::While { cond, body },
                    span: start.merge(end),
                })
            }
            TokenKind::For => {
                let start = self.advance().span;
                let var_tok = self.expect(TokenKind::Ident, "expected loop variable")?;
                let var = self.slice(var_tok.span).to_string();
                self.expect(TokenKind::In, "expected `in`")?;
                let start_expr = self.parse_expr(0)?;
                self.expect(TokenKind::DotDot, "expected `..` in for range")?;
                let end_expr = self.parse_expr(0)?;
                let (body, end) = self.parse_block()?;
                Some(Stmt {
                    kind: StmtKind::ForRange {
                        var,
                        start: start_expr,
                        end: end_expr,
                        body,
                    },
                    span: start.merge(end),
                })
            }
            TokenKind::Repeat => {
                let start = self.advance().span;
                let count = self.parse_expr(0)?;
                self.expect(TokenKind::Times, "expected `times` after repeat count")?;
                let (body, end) = self.parse_block()?;
                Some(Stmt {
                    kind: StmtKind::Repeat { count, body },
                    span: start.merge(end),
                })
            }
            TokenKind::Break => {
                let start = self.advance().span;
                if self.peek_kind() == TokenKind::Semicolon {
                    self.advance();
                }
                Some(Stmt {
                    kind: StmtKind::Break,
                    span: start,
                })
            }
            TokenKind::Continue => {
                let start = self.advance().span;
                if self.peek_kind() == TokenKind::Semicolon {
                    self.advance();
                }
                Some(Stmt {
                    kind: StmtKind::Continue,
                    span: start,
                })
            }
            TokenKind::Give | TokenKind::Return => {
                let start = self.advance().span;
                let val = if !self.peek().newline_before
                    && !matches!(
                        self.peek_kind(),
                        TokenKind::RBrace
                            | TokenKind::End
                            | TokenKind::Elif
                            | TokenKind::Else
                            | TokenKind::Semicolon
                            | TokenKind::Eof
                    )
                {
                    Some(self.parse_expr(0)?)
                } else {
                    None
                };
                if self.peek_kind() == TokenKind::Semicolon {
                    self.advance();
                }
                let span = val.as_ref().map_or(start, |v| start.merge(v.span));
                Some(Stmt {
                    kind: StmtKind::Return(val),
                    span,
                })
            }
            _ => {
                let lhs = self.parse_expr(0)?;
                let compound_op = match self.peek_kind() {
                    TokenKind::PlusEq => Some(BinOp::Add),
                    TokenKind::MinusEq => Some(BinOp::Sub),
                    TokenKind::StarEq => Some(BinOp::Mul),
                    TokenKind::SlashEq => Some(BinOp::Div),
                    _ => None,
                };
                if let Some(op) = compound_op {
                    self.advance();
                    let rhs = self.parse_expr(0)?;
                    let span = lhs.span.merge(rhs.span);
                    if self.peek_kind() == TokenKind::Semicolon {
                        self.advance();
                    }
                    let combined = Expr {
                        kind: ExprKind::Binary {
                            op,
                            left: Box::new(lhs.clone()),
                            right: Box::new(rhs),
                        },
                        span,
                    };
                    Some(Stmt {
                        kind: StmtKind::Assign {
                            target: lhs,
                            value: combined,
                        },
                        span,
                    })
                } else if self.peek_kind() == TokenKind::Eq {
                    self.advance();
                    let rhs = self.parse_expr(0)?;
                    let span = lhs.span.merge(rhs.span);
                    if self.peek_kind() == TokenKind::Semicolon {
                        self.advance();
                    }
                    Some(Stmt {
                        kind: StmtKind::Assign {
                            target: lhs,
                            value: rhs,
                        },
                        span,
                    })
                } else {
                    let span = lhs.span;
                    if self.peek_kind() == TokenKind::Semicolon {
                        self.advance();
                    }
                    Some(Stmt {
                        kind: StmtKind::Expr(lhs),
                        span,
                    })
                }
            }
        }
    }

    fn parse_if(&mut self) -> Option<Stmt> {
        let start = self.expect(TokenKind::If, "expected `if`")?.span;
        let cond = self.parse_expr(0)?;
        if self.peek_kind() == TokenKind::LBrace {
            let (then_block, mut end) = self.parse_block()?;
            let else_block = if self.peek_kind() == TokenKind::Elif {
                let nested = self.parse_elif_braced()?;
                end = nested.span;
                Some(vec![nested])
            } else if self.peek_kind() == TokenKind::Else {
                self.advance();
                if self.peek_kind() == TokenKind::If {
                    let nested = self.parse_if()?;
                    end = nested.span;
                    Some(vec![nested])
                } else {
                    let (eb, e_end) = self.parse_block()?;
                    end = e_end;
                    Some(eb)
                }
            } else {
                None
            };
            Some(Stmt {
                kind: StmtKind::If {
                    cond,
                    then_block,
                    else_block,
                },
                span: start.merge(end),
            })
        } else {
            let then_block = self.parse_if_branch_body();
            let (else_block, end) = self.parse_if_tail_end()?;
            Some(Stmt {
                kind: StmtKind::If {
                    cond,
                    then_block,
                    else_block,
                },
                span: start.merge(end),
            })
        }
    }

    fn parse_elif_braced(&mut self) -> Option<Stmt> {
        let start = self.expect(TokenKind::Elif, "expected `elif`")?.span;
        let cond = self.parse_expr(0)?;
        let (then_block, mut end) = self.parse_block()?;
        let else_block = if self.peek_kind() == TokenKind::Elif {
            let nested = self.parse_elif_braced()?;
            end = nested.span;
            Some(vec![nested])
        } else if self.peek_kind() == TokenKind::Else {
            self.advance();
            let (eb, e_end) = self.parse_block()?;
            end = e_end;
            Some(eb)
        } else {
            None
        };
        Some(Stmt {
            kind: StmtKind::If {
                cond,
                then_block,
                else_block,
            },
            span: start.merge(end),
        })
    }

    fn parse_if_tail_end(&mut self) -> Option<(Option<Vec<Stmt>>, Span)> {
        if self.peek_kind() == TokenKind::Elif {
            let start = self.advance().span;
            let cond = self.parse_expr(0)?;
            let then_block = self.parse_if_branch_body();
            let (nested_else, end) = self.parse_if_tail_end()?;
            let nested = Stmt {
                kind: StmtKind::If {
                    cond,
                    then_block,
                    else_block: nested_else,
                },
                span: start.merge(end),
            };
            Some((Some(vec![nested]), end))
        } else if self.peek_kind() == TokenKind::Else {
            self.advance();
            if self.peek_kind() == TokenKind::If && !self.peek().newline_before {
                let start = self.advance().span;
                let cond = self.parse_expr(0)?;
                let then_block = self.parse_if_branch_body();
                let (nested_else, end) = self.parse_if_tail_end()?;
                let nested = Stmt {
                    kind: StmtKind::If {
                        cond,
                        then_block,
                        else_block: nested_else,
                    },
                    span: start.merge(end),
                };
                Some((Some(vec![nested]), end))
            } else {
                let else_body = self.parse_if_branch_body();
                let end = self.expect(TokenKind::End, "expected `end` to close `if`")?.span;
                Some((Some(else_body), end))
            }
        } else {
            let end = self.expect(TokenKind::End, "expected `end` to close `if`")?.span;
            Some((None, end))
        }
    }

    fn parse_expr(&mut self, min_bp: u8) -> Option<Expr> {
        let mut lhs = self.parse_prefix()?;
        loop {
            while matches!(
                self.peek_kind(),
                TokenKind::LParen | TokenKind::Dot | TokenKind::LBracket
            ) {
                if self.peek().newline_before
                    && matches!(self.peek_kind(), TokenKind::LParen | TokenKind::LBracket)
                {
                    break;
                }
                match self.peek_kind() {
                    TokenKind::LParen => {
                        self.advance();
                        let mut args = Vec::new();
                        while self.peek_kind() != TokenKind::RParen
                            && self.peek_kind() != TokenKind::Eof
                        {
                            args.push(self.parse_expr(0)?);
                            if self.peek_kind() == TokenKind::Comma {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                        let end = self.expect(TokenKind::RParen, "expected `)`")?.span;
                        let span = lhs.span.merge(end);
                        lhs = Expr {
                            kind: ExprKind::Call {
                                callee: Box::new(lhs),
                                args,
                            },
                            span,
                        };
                    }
                    TokenKind::Dot => {
                        self.advance();
                        let f_tok = self.expect(TokenKind::Ident, "expected field name")?;
                        let field = self.slice(f_tok.span).to_string();
                        let span = lhs.span.merge(f_tok.span);
                        lhs = Expr {
                            kind: ExprKind::Field {
                                object: Box::new(lhs),
                                field,
                            },
                            span,
                        };
                    }
                    TokenKind::LBracket => {
                        self.advance();
                        let idx = self.parse_expr(0)?;
                        let end = self.expect(TokenKind::RBracket, "expected `]`")?.span;
                        let span = lhs.span.merge(end);
                        lhs = Expr {
                            kind: ExprKind::Index {
                                object: Box::new(lhs),
                                index: Box::new(idx),
                            },
                            span,
                        };
                    }
                    _ => unreachable!(),
                }
            }

            if self.peek().newline_before && self.peek_kind() == TokenKind::Minus {
                break;
            }
            let Some((op, l_bp, r_bp)) = infix_bp(self.peek_kind()) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            self.advance();
            let rhs = self.parse_expr(r_bp)?;
            let span = lhs.span.merge(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(lhs),
                    right: Box::new(rhs),
                },
                span,
            };
        }
        Some(lhs)
    }

    fn parse_prefix(&mut self) -> Option<Expr> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Int => {
                let s = self.slice(tok.span);
                let v = s.parse::<i32>().map_err(|_| ()).ok()?;
                Some(Expr {
                    kind: ExprKind::Int(v),
                    span: tok.span,
                })
            }
            TokenKind::Float => {
                let s = self.slice(tok.span);
                let v = s.parse::<f64>().map_err(|_| ()).ok()?;
                Some(Expr {
                    kind: ExprKind::Float(v),
                    span: tok.span,
                })
            }
            TokenKind::True => Some(Expr {
                kind: ExprKind::Bool(true),
                span: tok.span,
            }),
            TokenKind::False => Some(Expr {
                kind: ExprKind::Bool(false),
                span: tok.span,
            }),
            TokenKind::Nil => Some(Expr {
                kind: ExprKind::Nil,
                span: tok.span,
            }),
            TokenKind::Str => {
                let raw = self.slice(tok.span);
                let inner = &raw[1..raw.len().saturating_sub(1)];
                Some(Expr {
                    kind: ExprKind::Str(inner.to_string()),
                    span: tok.span,
                })
            }
            TokenKind::LBrace => {
                let mut entries = Vec::new();
                while self.peek_kind() != TokenKind::RBrace && self.peek_kind() != TokenKind::Eof {
                    let key = self.parse_expr(0)?;
                    self.expect(TokenKind::Colon, "expected `:` in map literal")?;
                    let value = self.parse_expr(0)?;
                    entries.push((key, value));
                    if self.peek_kind() == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                let end = self.expect(TokenKind::RBrace, "expected `}` to close map")?.span;
                Some(Expr {
                    kind: ExprKind::MapLit(entries),
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Ident => {
                let name = self.slice(tok.span).to_string();
                if (name == "Vec2" || name == "vec2")
                    && self.peek_kind() == TokenKind::LParen
                    && !self.peek().newline_before
                {
                    self.advance();
                    let x = self.parse_expr(0)?;
                    self.expect(TokenKind::Comma, "expected `,` in vec2")?;
                    let y = self.parse_expr(0)?;
                    let end = self.expect(TokenKind::RParen, "expected `)`")?.span;
                    Some(Expr {
                        kind: ExprKind::Vec2Lit {
                            x: Box::new(x),
                            y: Box::new(y),
                        },
                        span: tok.span.merge(end),
                    })
                } else if (name == "Vec3" || name == "vec3")
                    && self.peek_kind() == TokenKind::LParen
                    && !self.peek().newline_before
                {
                    self.advance();
                    let x = self.parse_expr(0)?;
                    self.expect(TokenKind::Comma, "expected `,` in vec3")?;
                    let y = self.parse_expr(0)?;
                    self.expect(TokenKind::Comma, "expected `,` in vec3")?;
                    let z = self.parse_expr(0)?;
                    let end = self.expect(TokenKind::RParen, "expected `)`")?.span;
                    Some(Expr {
                        kind: ExprKind::Vec3Lit {
                            x: Box::new(x),
                            y: Box::new(y),
                            z: Box::new(z),
                        },
                        span: tok.span.merge(end),
                    })
                } else if (name == "Color" || name == "color")
                    && self.peek_kind() == TokenKind::LParen
                    && !self.peek().newline_before
                {
                    self.advance();
                    let r = self.parse_expr(0)?;
                    self.expect(TokenKind::Comma, "expected `,` in color")?;
                    let g = self.parse_expr(0)?;
                    self.expect(TokenKind::Comma, "expected `,` in color")?;
                    let b = self.parse_expr(0)?;
                    let a = if self.peek_kind() == TokenKind::Comma {
                        self.advance();
                        self.parse_expr(0)?
                    } else {
                        Expr {
                            kind: ExprKind::Float(1.0),
                            span: tok.span,
                        }
                    };
                    let end = self.expect(TokenKind::RParen, "expected `)`")?.span;
                    Some(Expr {
                        kind: ExprKind::ColorLit {
                            r: Box::new(r),
                            g: Box::new(g),
                            b: Box::new(b),
                            a: Box::new(a),
                        },
                        span: tok.span.merge(end),
                    })
                } else {
                    Some(Expr {
                        kind: ExprKind::Ident(name),
                        span: tok.span,
                    })
                }
            }
            TokenKind::Minus => {
                let inner = self.parse_expr(13)?;
                let span = tok.span.merge(inner.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::Not => {
                let inner = self.parse_expr(13)?;
                let span = tok.span.merge(inner.span);
                Some(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(inner),
                    },
                    span,
                })
            }
            TokenKind::LParen => {
                let inner = self.parse_expr(0)?;
                self.expect(TokenKind::RParen, "expected `)`")?;
                Some(inner)
            }
            TokenKind::LBracket => {
                let mut items = Vec::new();
                while self.peek_kind() != TokenKind::RBracket
                    && self.peek_kind() != TokenKind::Eof
                {
                    items.push(self.parse_expr(0)?);
                    if self.peek_kind() == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                let end = self.expect(TokenKind::RBracket, "expected `]`")?.span;
                Some(Expr {
                    kind: ExprKind::ListLit(items),
                    span: tok.span.merge(end),
                })
            }
            _ => {
                self.diags
                    .push(Diagnostic::error(tok.span, "unexpected token in expression"));
                None
            }
        }
    }
}

fn infix_bp(kind: TokenKind) -> Option<(BinOp, u8, u8)> {
    match kind {
        TokenKind::Or => Some((BinOp::Or, 1, 2)),
        TokenKind::And => Some((BinOp::And, 3, 4)),
        TokenKind::EqEq => Some((BinOp::Eq, 5, 6)),
        TokenKind::BangEq => Some((BinOp::Neq, 5, 6)),
        TokenKind::Lt => Some((BinOp::Lt, 7, 8)),
        TokenKind::LtEq => Some((BinOp::Le, 7, 8)),
        TokenKind::Gt => Some((BinOp::Gt, 7, 8)),
        TokenKind::GtEq => Some((BinOp::Ge, 7, 8)),
        TokenKind::Plus => Some((BinOp::Add, 9, 10)),
        TokenKind::Minus => Some((BinOp::Sub, 9, 10)),
        TokenKind::Star => Some((BinOp::Mul, 11, 12)),
        TokenKind::Slash => Some((BinOp::Div, 11, 12)),
        TokenKind::Percent => Some((BinOp::Mod, 11, 12)),
        _ => None,
    }
}
