use crate::ast::{
    BinOp, Expr, ExprKind, FnDecl, Item, Param, Program, Stmt, StmtKind, StructDecl, StructField,
    TypeAnn, UnaryOp,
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

static EMPTY_EOF_TOKEN: Token = Token {
    kind: TokenKind::Eof,
    span: Span { start: 0, end: 0 },
    newline_before: false,
};

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        if self.tokens.is_empty() {
            &EMPTY_EOF_TOKEN
        } else {
            &self.tokens[self.pos.min(self.tokens.len() - 1)]
        }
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
                _ => {
                    let span = self.peek().span;
                    self.diags.push(Diagnostic::error(
                        span,
                        "expected top-level `on`, `act`, or `shape` declaration",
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

    fn parse_struct(&mut self) -> Option<StructDecl> {
        let start = self.advance().span;
        let name_tok = self.expect(TokenKind::Ident, "expected shape name")?;
        let name = self.slice(name_tok.span).to_string();
        let uses_braces = self.peek_kind() == TokenKind::LBrace;
        if uses_braces {
            self.advance();
        }
        let mut fields = Vec::new();
        loop {
            let k = self.peek_kind();
            if k == TokenKind::Eof
                || (uses_braces && k == TokenKind::RBrace)
                || (!uses_braces && k == TokenKind::End)
            {
                break;
            }
            let f_tok = self.expect(TokenKind::Ident, "expected field name")?;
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
            fields,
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
            "vec3" | "Vec3" => Some(TypeAnn::Vec3),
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
                let after_open = raw.strip_prefix('"').unwrap_or(raw);
                let inner = after_open.strip_suffix('"').unwrap_or(after_open);
                Some(Expr {
                    kind: ExprKind::Str(inner.to_string()),
                    span: tok.span,
                })
            }
            TokenKind::Ident => {
                let name = self.slice(tok.span).to_string();
                if (name == "Vec3" || name == "vec3")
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

#[cfg(test)]
mod wave0_parser_tests {
    use super::*;
    use crate::lexer::lex;

    #[test]
    fn parser_handles_empty_tokens_lone_quote_and_multibyte_escape() {
        let _ = parse("", &[]);
        let src1 = "act main() { let s = \"";
        let toks1 = lex(src1);
        let _ = parse(src1, &toks1);
        let src2 = "act main() { let s = \"\\é";
        let toks2 = lex(src2);
        let _ = parse(src2, &toks2);
    }
}
