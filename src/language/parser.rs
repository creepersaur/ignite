#![allow(unused)]

use crate::{
    boxed,
    ffi::signature_parser::{ExternFn, ExternType},
    hashmap,
    language::{
        lexer::Lexer,
        nodes::Node,
        token::{Token, TokenKind},
    },
    rc,
    virtual_machine::libs::types::type_lib::TypeValue,
};
use core::panic;
use std::{collections::HashMap, rc::Rc, thread::current};

type TokenResult = Result<Token, String>;
type NodeResult = Result<Node, String>;

macro_rules! expr_stmt {
    ($expr:expr) => {
        Ok(Node::ExprStmt(Box::new($expr?)))
    };
}

#[derive(Debug, Clone)]
struct Comment {
    at: usize,
    text: String,
    trailing: bool,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Ident(Rc<String>),
    Wildcard, // `_`
    Tuple(Vec<Pattern>),
}

impl Pattern {
    pub fn names(&self) -> Vec<Rc<String>> {
        match self {
            Pattern::Ident(n) => vec![n.clone()],
            Pattern::Wildcard => vec![],
            Pattern::Tuple(items) => items.iter().flat_map(Pattern::names).collect(),
        }
    }
}

impl std::fmt::Display for Pattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Pattern::Ident(name) => write!(f, "{name}"),
            Pattern::Wildcard => write!(f, "_"),
            Pattern::Tuple(items) => {
                let inner = items
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                let comma = if items.len() == 1 { "," } else { "" };
                write!(f, "({inner}{comma})")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Parser {
    source: String,
    tokens: Vec<Token>,
    pub pos: i32,

    comments: Vec<Comment>,
    pub keep_comments: bool,
}

impl Parser {
    pub fn new(source: String, tokens: Vec<Token>) -> Self {
        let mut clean: Vec<Token> = vec![];
        let mut comments = vec![];
        for t in tokens {
            if t.kind == TokenKind::COMMENT {
                let trailing = matches!(clean.last(), Some(p) if p.kind != TokenKind::NEWLINE);
                comments.push(Comment {
                    at: clean.len(),
                    text: t.get_text(&source),
                    trailing,
                });
            } else {
                clean.push(t);
            }
        }
        Self {
            source: source.trim().into(),
            tokens: clean,
            pos: 0,
            comments,
            keep_comments: false,
        }
    }

    fn advance(&mut self) -> TokenResult {
        let current = self.current();
        self.pos += 1;

        current
    }

    #[allow(unused)]
    pub fn current(&self) -> TokenResult {
        if self.pos < self.tokens.len() as i32 {
            Ok(self.tokens[self.pos as usize].clone())
        } else {
            // println!("EOF at pos {}", self.pos);
            // println!("{:?}", std::backtrace::Backtrace::capture());

            Err("Expected more tokens. Got [EOF]. (Current)".to_string())
        }
    }

    pub fn peek(&self) -> Option<Token> {
        if self.pos + 1 < self.tokens.len() as i32 {
            Some(self.tokens[(self.pos + 1) as usize].clone())
        } else {
            None
        }
    }

    pub fn check_current(&self, kind: TokenKind) -> Result<bool, String> {
        Ok(self.current()?.kind == kind)
    }

    fn expect_and_consume(&mut self, kind: TokenKind) -> Result<Token, String> {
        self.skip_new_lines();

        if let Ok(next) = self.current() {
            if next.kind != kind {
                Err(format!("Expected `{kind:?}`, got `{:?}`", next.kind))
            } else {
                self.advance()?;
                self.skip_new_lines();

                Ok(next)
            }
        } else {
            Err(format!("Expected `{kind:?}`, got [EOF]."))
        }
    }

    fn expect_and_consume_multiple(&mut self, kinds: &[TokenKind]) -> Result<Token, String> {
        self.skip_new_lines();

        if let Ok(next) = self.current() {
            if !kinds.contains(&next.kind) {
                Err(format!("Expected `{kinds:?}`, got `{:?}`", next.kind))
            } else {
                self.advance()?;
                self.skip_new_lines();

                Ok(next)
            }
        } else {
            Err(format!("Expected `{kinds:?}`, got [EOF]."))
        }
    }

    fn expect_and_consume_without_skipping(&mut self, kind: TokenKind) -> Result<Token, String> {
        self.skip_new_lines();

        if let Ok(next) = self.current() {
            if next.kind != kind {
                Err(format!("Expected `{kind:?}`, got `{:?}`", next.kind))
            } else {
                self.advance()?;
                Ok(next)
            }
        } else {
            Err(format!("Expected `{kind:?}`, got [EOF]."))
        }
    }

    fn parse_surrounded(
        &mut self,
        left: TokenKind,
        right: TokenKind,
        separator: Option<TokenKind>,
        mut f: impl FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.expect_and_consume(left)?;

        loop {
            self.skip_new_lines_and_semi();
            if self.check_current(right.clone())? {
                break;
            }

            f(self)?;

            if let Some(ref sep) = separator {
                if self.check_current(sep.clone())? {
                    self.advance()?;
                } else {
                    break;
                }
            }
        }

        self.expect_and_consume(right)?;

        Ok(())
    }

    fn take_comments(&mut self, pred: impl Fn(&Comment) -> bool) -> Vec<Comment> {
        let (taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.comments)
            .into_iter()
            .partition(|c| pred(c));
        self.comments = kept;
        taken
    }

    fn check(&mut self, kind: TokenKind) -> bool {
        if let Ok(x) = self.current() {
            x.kind == kind
        } else {
            false
        }
    }

    fn match_and_consume(&mut self, kind: TokenKind) -> bool {
        if self.check(kind) {
            let _ = self.advance();
            return true;
        }
        false
    }

    pub fn parse(&mut self) -> NodeResult {
        self.skip_new_lines_and_semi();
        if !self.keep_comments {
            return self.parse_inner();
        }

        let start = self.pos as usize;
        let leading = self.take_comments(|c| c.at <= start);
        let node = self.parse_inner()?;
        let end = self.pos as usize;
        let trailing = self
            .take_comments(|c| c.trailing && c.at <= end)
            .into_iter()
            .next();

        if leading.is_empty() && trailing.is_none() {
            return Ok(node);
        }
        Ok(Node::Commented {
            leading: leading.into_iter().map(|c| c.text).collect(),
            node: Box::new(node),
            trailing: trailing.map(|c| c.text),
        })
    }

    pub fn parse_inner(&mut self) -> NodeResult {
        self.skip_new_lines_and_semi();

        match self.current()?.kind {
            TokenKind::NAMESPACE => self.parse_namespace(),
            TokenKind::USING => self.parse_using(),
            TokenKind::EXPORT => self.parse_export(),
            TokenKind::IMPORT => self.parse_import(),
            TokenKind::EXTERN => self.parse_extern(),

            TokenKind::FN => self.parse_function_def(false, false),
            TokenKind::CLASS => self.parse_class_def(),

            // Expression-Statements
            TokenKind::LET => expr_stmt!(self.parse_let(false, false)),
            TokenKind::CONST => expr_stmt!(self.parse_const(false)),
            TokenKind::IF => expr_stmt!(self.parse_if()),
            TokenKind::WHILE => expr_stmt!(self.parse_while()),
            TokenKind::FOR => expr_stmt!(self.parse_for()),
            TokenKind::LOOP => expr_stmt!(self.parse_loop()),

            _ => {
                let checkpoint = self.pos;

                let first = self.parse_ternary_op()?;
                if self.check(TokenKind::COMMA) {
                    if let Some(multi) = self.try_parse_multi_assign(first) {
                        return multi;
                    }
                }

                self.pos = checkpoint;
                expr_stmt!(self.parse_expression())
            }
        }
    }

    fn parse_pattern(&mut self) -> Result<Pattern, String> {
        self.skip_new_lines();

        let tok = self.current()?;
        match tok.kind {
            TokenKind::LPAREN => {
                self.advance()?; // consume '('
                let mut elements = vec![];

                loop {
                    self.skip_new_lines();
                    if let Ok(next) = self.current()
                        && next.kind == TokenKind::RPAREN
                    {
                        self.advance()?;
                        break;
                    }

                    elements.push(self.parse_pattern()?);
                    self.skip_new_lines();

                    if let Ok(next) = self.current()
                        && next.kind == TokenKind::COMMA
                    {
                        self.advance()?;
                    } else {
                        self.expect_and_consume(TokenKind::RPAREN)?;
                        break;
                    }
                }

                Ok(Pattern::Tuple(elements))
            }
            TokenKind::Identifier => {
                let text = self.advance()?.get_text(&self.source).to_string();
                if text == "_" {
                    Ok(Pattern::Wildcard)
                } else {
                    Ok(Pattern::Ident(rc!(text)))
                }
            }
            other => Err(format!(
                "Expected pattern in destructuring, got `{other:?}`"
            )),
        }
    }
}

// EXPRESSIONS
impl Parser {
    fn parse_explicit_block(&mut self) -> NodeResult {
        self.advance();

        if let Ok(next) = self.current()
            && (next.kind == TokenKind::DOT || next.kind == TokenKind::DOUBLECOLON)
        {
            self.advance()?;

            let block_id = self.expect_and_consume(TokenKind::Identifier)?;
            let mut node = self.parse_block()?;

            if let Node::Block { name, body } = &mut node {
                *name = Some(block_id.get_text(&self.source))
            }

            Ok(node)
        } else {
            self.parse_block()
        }
    }

    fn parse_set_variable(&mut self, expr: Node) -> NodeResult {
        self.advance()?;

        Ok(Node::SetVariable {
            is_expr: true,
            target: boxed!(expr),
            value: boxed!(self.parse_expression()?),
        })
    }

    fn try_parse_multi_assign(&mut self, first: Node) -> Option<NodeResult> {
        if !self.match_and_consume(TokenKind::COMMA) {
            return None;
        }

        let mut names = vec![first];
        names.push(match self.parse_ternary_op() {
            Ok(n) => n,
            Err(e) => return Some(Err(e)),
        });

        while self.match_and_consume(TokenKind::COMMA) {
            names.push(match self.parse_ternary_op() {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            });
        }

        if !self.match_and_consume(TokenKind::EQUAL) {
            return None;
        }

        let mut values = Vec::with_capacity(names.len());
        values.push(match self.parse_ternary_op() {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        });

        while self.match_and_consume(TokenKind::COMMA) {
            values.push(match self.parse_ternary_op() {
                Ok(v) => v,
                Err(e) => return Some(Err(e)),
            });
        }

        if names.len() != values.len() {
            return Some(Err("Mismatched arity in multiple assignment".into()));
        }

        let mut nodes = vec![];
        nodes.extend(values.iter().rev().cloned());
        nodes.extend(names.iter().map(|x| Node::SetVariable {
            is_expr: false,
            target: x.clone().into(),
            value: boxed!(Node::Nop),
        }));

        Some(Ok(Node::Multiple(nodes)))
    }

    fn parse_shorthand_assignment(&mut self, expr: Node, token: TokenKind) -> NodeResult {
        self.advance()?;

        Ok(Node::ShorthandAssignment {
            token,
            target: boxed!(expr),
            value: boxed!(self.parse_expression()?),
        })
    }

    fn parse_add_sub(&mut self) -> NodeResult {
        let mut left = self.parse_mul_div()?;

        while let Ok(next) = self.current() {
            if !matches!(next.kind, TokenKind::PLUS | TokenKind::MINUS) {
                break;
            }

            self.skip_new_lines();
            let op = self.advance()?.kind;
            let right = self.parse_mul_div()?;

            left = Node::BinOp {
                left: boxed!(left),
                right: boxed!(right),
                op,
            };
        }

        Ok(left)
    }

    fn parse_mul_div(&mut self) -> NodeResult {
        let mut left = self.parse_unary()?;

        while let Ok(next) = self.current() {
            if !matches!(
                next.kind,
                TokenKind::STAR | TokenKind::SLASH | TokenKind::MOD
            ) {
                break;
            }

            self.skip_new_lines();
            let op = self.advance()?.kind;
            let right = self.parse_unary()?;

            left = Node::BinOp {
                left: boxed!(left),
                right: boxed!(right),
                op,
            };
        }

        Ok(left)
    }

    fn parse_unary(&mut self) -> NodeResult {
        self.skip_new_lines();

        if let Ok(next) = self.current()
            && matches!(
                next.kind,
                TokenKind::PLUS
                    | TokenKind::MINUS
                    | TokenKind::BANG
                    | TokenKind::INCREMENT
                    | TokenKind::DECREMENT
            )
        {
            let op = self.advance()?.kind;

            return Ok(Node::UnaryOp {
                op,
                right: boxed!(self.parse_fstring()?),
                is_prefix: true,
            });
        }

        let expr = self.parse_fstring()?;

        if let Ok(next) = self.current()
            && matches!(next.kind, TokenKind::INCREMENT | TokenKind::DECREMENT)
        {
            let op = self.advance()?.kind;

            return Ok(Node::UnaryOp {
                op,
                right: boxed!(expr),
                is_prefix: false,
            });
        }

        Ok(expr)
    }

    fn parse_fstring(&mut self) -> NodeResult {
        self.skip_new_lines();

        if let Ok(next) = self.current()
            && matches!(next.kind, TokenKind::DOLLAR)
        {
            self.advance()?;

            let expr = self.parse_exponent()?;
            if let Node::StringLiteral(s) = expr {
                let chars = s.chars().collect::<Vec<char>>();
                let mut idx = 0;
                let mut current_value = String::new();
                let mut values = vec![];
                let mut depth: i32 = 0;

                while idx < chars.len() {
                    let ch = chars[idx];

                    // Handle escape sequences for braces
                    if ch == '\\'
                        && idx + 1 < chars.len()
                        && (chars[idx + 1] == '{' || chars[idx + 1] == '}')
                    {
                        current_value.push(chars[idx + 1]);
                        idx += 2;
                        continue;
                    }

                    if ch == '{' {
                        if depth == 0 {
                            // Flush accumulated string before the interpolation
                            if !current_value.is_empty() {
                                values.push(Node::StringLiteral(current_value.clone()));
                                current_value.clear();
                            }
                        } else {
                            // Nested brace — keep it as part of the expression
                            current_value.push(ch);
                        }
                        depth += 1;
                    } else if ch == '}' {
                        depth -= 1;
                        if depth == 0 {
                            // Parse whatever was inside ${ ... }
                            values.push(
                                Parser::new(
                                    current_value.clone(),
                                    Lexer::new(&current_value).get_tokens(),
                                )
                                .parse_expression()?,
                            );
                            current_value.clear();
                        } else {
                            // Still inside a nested expression
                            current_value.push(ch);
                        }
                    } else {
                        current_value.push(ch);
                    }

                    idx += 1;
                }

                if depth != 0 {
                    return Err("Unclosed `{` in f-string interpolation.".to_string());
                }

                // Flush any trailing string literal after the last `}`
                if !current_value.is_empty() {
                    values.push(Node::StringLiteral(current_value));
                }

                return Ok(Node::FString(values));
            } else {
                panic!("`$` can only be applied to string literals")
            }
        } else {
            self.parse_exponent()
        }
    }

    fn parse_exponent(&mut self) -> NodeResult {
        let mut left = self.parse_postfix()?;

        while let Ok(next) = self.current() {
            if !matches!(next.kind, TokenKind::POW) {
                break;
            }

            self.skip_new_lines();
            let op = self.advance()?.kind;
            let right = self.parse_primary()?;

            left = Node::BinOp {
                left: boxed!(left),
                right: boxed!(right),
                op,
            };
        }

        Ok(left)
    }

    fn parse_postfix(&mut self) -> NodeResult {
        let mut expr = self.parse_primary()?;

        while let Ok(token) = self.current() {
            match token.kind {
                TokenKind::LPAREN => {
                    expr = self.parse_call(expr)?;
                }

                TokenKind::DOT | TokenKind::DOUBLECOLON | TokenKind::LBRACK => {
                    expr = self.parse_member(expr)?;
                }

                _ => break,
            }
        }

        Ok(expr)
    }

    fn parse_call(&mut self, mut expr: Node) -> NodeResult {
        loop {
            if let Ok(x) = self.current() {
                match x.kind {
                    TokenKind::LPAREN => {
                        expr = self.parse_function_call(expr)?;
                        continue;
                    }

                    _ => {}
                }
            }

            break;
        }

        return Ok(expr);
    }

    fn parse_member(&mut self, mut expr: Node) -> NodeResult {
        loop {
            if let Ok(x) = self.current() {
                match x.kind {
                    TokenKind::DOT => {
                        expr = self.parse_member_access(expr)?;
                        continue;
                    }
                    TokenKind::DOUBLECOLON => {
                        expr = self.parse_member_access(expr)?;
                        continue;
                    }
                    TokenKind::LBRACK => {
                        expr = self.parse_member_access(expr)?;
                        continue;
                    }

                    _ => {}
                }
            }

            break;
        }

        return Ok(expr);
    }

    fn parse_primary(&mut self) -> NodeResult {
        self.skip_new_lines();
        let start_pos = self.pos;
        let current = self.current()?;

        let node = match current.kind {
            TokenKind::NIL => Ok(Node::NIL),
            TokenKind::NumberLiteral(x) => Ok(Node::NumberLiteral(x)),
            TokenKind::BooleanLiteral(x) => Ok(Node::BooleanLiteral(x)),
            TokenKind::StringLiteral(x) => Ok(Node::StringLiteral(x)),

            TokenKind::Identifier => {
                let text = current.get_text(&self.source);

                if let Some(t) = self.is_type(&text) {
                    Ok(Node::Type(t))
                } else {
                    Ok(Node::Variable(rc!(text)))
                }
            }

            TokenKind::AT => self.parse_explicit_block(),

            // COLLECTIONS
            TokenKind::LPAREN => self.parse_tuple(),
            TokenKind::LBRACK => self.parse_list(),
            TokenKind::LBRACE => self.parse_dict(),

            TokenKind::LET => self.parse_let(false, true),
            TokenKind::CONST => self.parse_const(true),
            TokenKind::FN => self.parse_function_def(true, false),
            TokenKind::NEW => self.parse_new(),
            TokenKind::LOOP => self.parse_loop(),
            TokenKind::WHILE => self.parse_while(),
            TokenKind::FOR => self.parse_for(),
            TokenKind::RETURN => self.parse_return(),
            TokenKind::OUT => self.parse_out(),
            TokenKind::BREAK => self.parse_break(),
            TokenKind::CONTINUE => self.simple_parse_keyword(Node::ContinueStatement),
            TokenKind::IF => self.parse_if(),
            TokenKind::MATCH => self.parse_match(),
            TokenKind::STRUCT => self.parse_struct_def(),
            TokenKind::ENUM => self.parse_enum(),

            other => Err(format!(
                "Got unexpected token `{other:?}` while parsing primary."
            )),
        }?;

        if self.pos == start_pos {
            self.advance()?;
        }

        Ok(node)
    }

    fn is_type(&mut self, text: &str) -> Option<TypeValue> {
        match text {
            "number" => Some(TypeValue::Number),
            "bool" => Some(TypeValue::Bool),
            "char" => Some(TypeValue::Char),
            "string" => Some(TypeValue::String),
            "dict" => Some(TypeValue::Dict),
            // "function" => Some(TypeValue::Function),
            "list" => Some(TypeValue::List),

            _ => None,
        }
    }

    pub fn skip_new_lines(&mut self) {
        while let Ok(next) = self.current()
            && matches!(next.kind, TokenKind::NEWLINE)
        {
            self.advance().unwrap();
        }
    }

    pub fn skip_new_lines_and_semi(&mut self) {
        while let Ok(next) = self.current()
            && matches!(next.kind, TokenKind::NEWLINE | TokenKind::SEMI)
        {
            self.advance().unwrap();
        }
    }

    fn parse_tuple(&mut self) -> NodeResult {
        self.advance()?;
        self.skip_new_lines();

        let first = if self.current().is_ok() {
            self.parse_expression()
        } else {
            return Err("Unexpected end of input inside parentheses".to_string());
        };

        if let Ok(x) = self.current()
            && x.kind == TokenKind::COMMA
        {
            self.advance()?;

            let mut values = vec![first?];

            loop {
                self.skip_new_lines();
                if let Ok(x) = self.current()
                    && x.kind == TokenKind::RPAREN
                {
                    break;
                }

                values.push(self.parse_expression()?);

                self.skip_new_lines();

                if let Ok(x) = self.current()
                    && x.kind == TokenKind::COMMA
                {
                    self.advance()?;
                } else {
                    break;
                }
            }

            self.expect_and_consume(TokenKind::RPAREN)?;

            return Ok(Node::TupleNode(values));
        } else {
            self.expect_and_consume(TokenKind::RPAREN)?;
            first
        }
    }

    fn parse_list(&mut self) -> NodeResult {
        let mut values = vec![];

        self.parse_surrounded(
            TokenKind::LBRACK,
            TokenKind::RBRACK,
            Some(TokenKind::COMMA),
            |this| {
                values.push(this.parse_expression()?);
                Ok(())
            },
        )?;

        Ok(Node::ListNode(values))
    }

    fn parse_dict(&mut self) -> NodeResult {
        let mut data = vec![];

        self.parse_surrounded(TokenKind::LBRACE, TokenKind::RBRACE, Some(TokenKind::COMMA), |this| {
			// USE parse_ternary_op BECAUSE PARSE_EXPRESSION IS TOO HIGH LEVEL
            let key_base = this.parse_ternary_op()?;
            this.skip_new_lines();

            let (key, value) = if let Ok(next) = this.current()
                && (next.kind == TokenKind::COMMA || next.kind == TokenKind::RBRACE)
            {
                if let Node::Variable(ref x) = key_base {
                    (Node::StringLiteral(x.to_string()), key_base)
                } else {
                    return Err(format!(
                        "Can only use variables in dict field init shorthand."
                    ));
                }
            } else if let Ok(next) = this.current()
                && next.kind == TokenKind::EQUAL
            {
                this.advance();
                if let Node::Variable(x) = key_base {
                    (Node::StringLiteral(x.to_string()), this.parse_expression()?)
                } else {
                    return Err(format!(
                        "Expected identifier when parsing dict key. Have you tried using a colon (:)?"
                    ));
                }
            } else {
                this.expect_and_consume(TokenKind::COLON)?;
                if let Node::Variable(x) = key_base {
                    (Node::StringLiteral(x.to_string()), this.parse_expression()?)
                } else {
                    (key_base, this.parse_expression()?)
                }
            };

            data.push((key, value));

			Ok(())
		})?;

        Ok(Node::DictNode(data))
    }

    fn parse_struct_init(&mut self, target: Node) -> NodeResult {
        let mut data = vec![];

        self.parse_surrounded(
            TokenKind::LBRACE,
            TokenKind::RBRACE,
            Some(TokenKind::COMMA),
            |this| {

			// USE parse_ternary_op BECAUSE PARSE_EXPRESSION IS TOO HIGH LEVEL
            let key_base = this.parse_ternary_op()?;
            this.skip_new_lines();

            let (key, value) = if let Ok(next) = this.current()
                && (next.kind == TokenKind::COMMA || next.kind == TokenKind::RBRACE)
            {
                if let Node::Variable(ref x) = key_base {
                    (x.to_string(), key_base)
                } else {
                    return Err(format!(
                        "Can only use variables in struct field field init shorthand."
                    ));
                }
            } else {
				this.advance();
                if let Node::Variable(x) = key_base {
                    (x.to_string(), this.parse_expression()?)
                } else {
                    return Err(format!(
                        "Expected identifier when parsing struct field key. Have you tried using a colon (:)?"
                    ));
                }
            };

            data.push((key, value));

			Ok(())
	 } )?;

        Ok(Node::StructInit {
            target: boxed!(target),
            fields: data,
        })
    }

    fn parse_expression(&mut self) -> NodeResult {
        self.skip_new_lines();

        let expr = self.parse_ternary_op()?;

        self.skip_new_lines();

        if let Ok(next) = self.current() {
            match next.kind {
                TokenKind::EQUAL => return self.parse_set_variable(expr),

                TokenKind::ADD_SH
                | TokenKind::SUB_SH
                | TokenKind::MUL_SH
                | TokenKind::DIV_SH
                | TokenKind::MOD_SH
                | TokenKind::POW_SH => {
                    return self.parse_shorthand_assignment(expr, next.kind);
                }

                _ => {}
            }
        }

        Ok(expr)
    }

    fn parse_ternary_op(&mut self) -> NodeResult {
        let mut condition = self.parse_elvis_coalescing()?;

        while let Ok(next) = self.current() {
            if next.kind != TokenKind::QUESTION {
                break;
            }

            self.advance()?;
            let true_expr = self.parse_elvis_coalescing()?;

            if let Ok(next) = self.current()
                && next.kind != TokenKind::COLON
            {
                break;
            }

            self.advance()?;
            let false_expr = self.parse_elvis_coalescing()?;

            condition = Node::TernaryOp {
                condition: boxed!(condition),
                true_expr: boxed!(true_expr),
                false_expr: boxed!(false_expr),
            };
        }

        Ok(condition)
    }

    fn parse_elvis_coalescing(&mut self) -> NodeResult {
        let mut left = self.parse_null_coalescing()?;

        while let Ok(next) = self.current() {
            if next.kind != TokenKind::ELVIS {
                break;
            }

            self.advance()?;
            let right = self.parse_null_coalescing()?;

            left = Node::ElvisCoalesce {
                left: boxed!(left),
                right: boxed!(right),
            };
        }

        Ok(left)
    }

    fn parse_null_coalescing(&mut self) -> NodeResult {
        let mut left = self.parse_logical()?;

        while let Ok(next) = self.current() {
            if next.kind != TokenKind::DOUBLEQUESTION {
                break;
            }

            self.advance()?;
            let right = self.parse_logical()?;

            left = Node::NullCoalesce {
                left: boxed!(left),
                right: boxed!(right),
            };
        }

        Ok(left)
    }

    fn parse_logical(&mut self) -> NodeResult {
        self.parse_or()
    }

    fn parse_or(&mut self) -> NodeResult {
        let mut left = self.parse_and()?;

        while let Ok(next) = self.current() {
            if next.kind != TokenKind::OR {
                break;
            }

            let op = self.advance()?.kind;
            let right = self.parse_and()?;

            left = Node::BinOp {
                left: boxed!(left),
                right: boxed!(right),
                op,
            };
        }

        Ok(left)
    }

    fn parse_and(&mut self) -> NodeResult {
        let mut left = self.parse_equality()?;

        while let Ok(next) = self.current() {
            if next.kind != TokenKind::AND {
                break;
            }

            let op = self.advance()?.kind;
            let right = self.parse_equality()?;

            left = Node::BinOp {
                left: boxed!(left),
                right: boxed!(right),
                op,
            };
        }

        Ok(left)
    }

    fn parse_equality(&mut self) -> NodeResult {
        let mut left = self.parse_comparison()?;

        while let Ok(next) = self.current() {
            if !matches!(next.kind, TokenKind::EQ | TokenKind::NEQ | TokenKind::IS) {
                break;
            }

            let op = self.advance()?.kind;
            let right = self.parse_comparison()?;

            left = Node::BinOp {
                left: boxed!(left),
                right: boxed!(right),
                op,
            };
        }

        Ok(left)
    }

    fn parse_comparison(&mut self) -> NodeResult {
        let first = self.parse_range()?;

        let mut expressions = vec![first];
        let mut operators = vec![];

        while let Ok(next) = self.current() {
            if !matches!(
                next.kind,
                TokenKind::LT | TokenKind::LE | TokenKind::GT | TokenKind::GE
            ) {
                break;
            }

            operators.push(self.advance()?.kind);
            expressions.push(self.parse_range()?);
        }

        if operators.is_empty() {
            return Ok(expressions.remove(0));
        }

        Ok(Node::ComparisonChain {
            expressions,
            operators,
        })
    }

    fn parse_function_call(&mut self, expr: Node) -> NodeResult {
        self.advance()?; // consume LPAREN

        let mut args = vec![];
        let mut contains_unpack = false;

        loop {
            self.skip_new_lines();

            let next = match self.current() {
                Ok(x) => x,
                Err(_) => {
                    return {
                        Err(format!(
                            "Unexpected end of input in function call. Expected `)`."
                        ))
                    };
                }
            };

            if next.kind == TokenKind::RPAREN {
                break;
            }

            if self.check(TokenKind::UNPACK) {
                args.push(self.parse_unpack()?);
                contains_unpack = true;
            } else {
                args.push(self.parse_expression()?);
            }

            if let Ok(next) = self.current()
                && next.kind == TokenKind::COMMA
            {
                self.advance()?;
                continue;
            } else {
                break;
            }
        }

        self.expect_and_consume(TokenKind::RPAREN)?;

        Ok(Node::FunctionCall {
            target: boxed!(expr),
            args,
            keep: false,
            contains_unpack,
        })
    }

    fn parse_member_access(&mut self, expr: Node) -> NodeResult {
        let x = self.advance()?;

        if x.kind == TokenKind::DOT || x.kind == TokenKind::DOUBLECOLON {
            let member = self.expect_and_consume(TokenKind::Identifier)?;

            return Ok(Node::MemberAccess {
                expr: boxed!(expr),
                member: boxed!(Node::Symbol(member.get_text(&self.source).to_string())),
                is_static: x.kind == TokenKind::DOUBLECOLON,
            });
        } else if x.kind == TokenKind::LBRACK {
            let member = self.parse_expression()?;
            self.expect_and_consume(TokenKind::RBRACK)?;

            return Ok(Node::MemberAccess {
                expr: boxed!(expr),
                member: boxed!(member),
                is_static: false,
            });
        }

        panic!("Unknown member access parse token")
    }
}

// STATEMENTS
impl Parser {
    fn parse_export(&mut self) -> NodeResult {
        self.advance()?;

        let expr_stmt = |inner: Node| Node::ExprStmt(boxed!(inner));

        if let Ok(x) = self.current() {
            Ok(Node::Exported(boxed!(match x.kind {
                TokenKind::LET => self.parse_let(false, false)?,
                TokenKind::CONST => self.parse_const(false)?,
                TokenKind::FN => self.parse_function_def(false, false)?,
                TokenKind::CLASS => self.parse_class_def()?,
                TokenKind::STRUCT => self.parse_struct_def()?,
                TokenKind::ENUM => self.parse_enum()?,
                TokenKind::NAMESPACE => self.parse_namespace()?,

                _ => panic!("Unexpected export before parsing statement/expression"),
            })))
        } else {
            panic!("Unexpected [EOF] while parsing export");
        }
    }

    fn parse_import(&mut self) -> NodeResult {
        self.advance()?;

        let mut files = vec![];
        let mut members = vec![];

        self.skip_new_lines();

        if let Ok(next) = self.current() {
            if let TokenKind::StringLiteral(path) = next.kind {
                self.advance()?;
                self.skip_new_lines();

                let alias = if let Ok(next) = self.check_current(TokenKind::AS)
                    && next
                {
                    self.advance()?;
                    Some(
                        self.expect_and_consume(TokenKind::Identifier)?
                            .get_text(&self.source),
                    )
                } else {
                    None
                };

                files.push((path, alias));
            } else if let TokenKind::STAR = next.kind {
                self.advance()?;
                self.expect_and_consume(TokenKind::FROM);

                if let Ok(next) = self.current() {
                    if let TokenKind::StringLiteral(path) = next.kind {
                        self.advance()?;
                        self.skip_new_lines();

                        return Ok(Node::Multiple(vec![
                            Node::ImportStatement {
                                files: vec![(path, None)],
                                pop_module: false,
                            },
                            Node::UsingStatement {
                                sequence: vec![],
                                imports: members,
                                wildcard: true,
                            },
                        ]));
                    } else {
                        return Err(format!(
                            "Expected string literal for file path, got `{:?}`",
                            next.kind
                        ));
                    }
                }
            } else if let TokenKind::Identifier = next.kind {
                let member = self.advance()?.get_text(&self.source);

                let alias = if let Ok(check) = self.check_current(TokenKind::AS)
                    && check
                {
                    self.advance()?;
                    Some(
                        self.expect_and_consume(TokenKind::Identifier)?
                            .get_text(&self.source),
                    )
                } else {
                    None
                };

                members.push((member, alias));

                loop {
                    if let Ok(check) = self.check_current(TokenKind::COMMA)
                        && check
                    {
                        self.advance()?;
                    } else {
                        break;
                    }

                    if let Ok(next) = self.current()
                        && next.kind == TokenKind::Identifier
                    {
                        let member = self.advance()?.get_text(&self.source);

                        let alias = if let Ok(check) = self.check_current(TokenKind::AS)
                            && check
                        {
                            self.advance()?;
                            Some(
                                self.expect_and_consume(TokenKind::Identifier)?
                                    .get_text(&self.source),
                            )
                        } else {
                            None
                        };

                        members.push((member, alias));
                    } else {
                        return Err(format!(
                            "Expected identifier for import member name, got `{:?}`",
                            next.kind
                        ));
                    }
                }

                self.expect_and_consume(TokenKind::FROM);

                if let Ok(next) = self.current() {
                    if let TokenKind::StringLiteral(path) = next.kind {
                        self.advance()?;
                        self.skip_new_lines();

                        return Ok(Node::Multiple(vec![
                            Node::ImportStatement {
                                files: vec![(path, None)],
                                pop_module: false,
                            },
                            Node::UsingStatement {
                                sequence: vec![],
                                imports: members,
                                wildcard: false,
                            },
                        ]));
                    } else {
                        return Err(format!(
                            "Expected string literal for file path, got `{:?}`",
                            next.kind
                        ));
                    }
                }
            } else {
                return Err(format!(
                    "Expected file path or members for import, got `{:?}`",
                    next.kind
                ));
            }
        } else {
            return Err(format!("Expected string literal for file path, got [EOF]."));
        }

        loop {
            if let Ok(check) = self.check_current(TokenKind::COMMA)
                && check
            {
                self.advance()?;
            } else {
                break;
            }

            if let Ok(next) = self.current() {
                if let TokenKind::StringLiteral(path) = next.kind {
                    self.advance()?;
                    self.skip_new_lines();

                    let alias = if let Ok(next) = self.check_current(TokenKind::AS)
                        && next
                    {
                        self.advance()?;
                        Some(
                            self.expect_and_consume(TokenKind::Identifier)?
                                .get_text(&self.source),
                        )
                    } else {
                        None
                    };

                    files.push((path, alias));
                } else {
                    return Err(format!(
                        "Expected string literal for file path, got `{:?}`",
                        next.kind
                    ));
                }
            }
        }

        Ok(Node::ImportStatement {
            files,
            pop_module: true,
        })
    }

    fn parse_const(&mut self, restricted: bool) -> NodeResult {
        if let Some(x) = self.peek()
            && x.kind == TokenKind::FN
        {
            self.advance()?;
            self.parse_function_def(false, true)
        } else {
            self.parse_let(true, restricted)
        }
    }

    fn parse_let(&mut self, is_const: bool, restricted: bool) -> NodeResult {
        self.advance()?;

        let mut patterns = vec![];

        loop {
            self.skip_new_lines();

            if let Ok(x) = self.current()
                && x.kind == TokenKind::EQUAL
            {
                break;
            }

            let pat = self.parse_pattern()?;

            if matches!(pat, Pattern::Ident(_))
                && let Ok(x) = self.current()
                && x.kind == TokenKind::COLON
            {
                self.advance()?;
                self.expect_and_consume(TokenKind::Identifier)?;
            }

            patterns.push(pat);
            self.skip_new_lines();

            if let Ok(x) = self.current()
                && x.kind == TokenKind::COMMA
            {
                self.advance()?;
            } else {
                self.skip_new_lines();
                break;
            }
        }

        let mut values = vec![];

        if let Ok(next) = self.current()
            && next.kind == TokenKind::EQUAL
        {
            self.advance()?;

            if patterns.len() == 1 && matches!(patterns[0], Pattern::Tuple(_)) {
                let value = if restricted {
                    self.parse_equality()?
                } else {
                    self.parse_expression()?
                };
                values.push(Some(boxed!(value)));
            } else {
                for _ in patterns.iter() {
                    let value = if restricted {
                        self.parse_equality()?
                    } else {
                        self.parse_expression()?
                    };
                    values.push(Some(boxed!(value)));

                    if let Ok(x) = self.check_current(TokenKind::COMMA)
                        && x
                    {
                        self.advance()?;
                    } else {
                        break;
                    }
                }
            }
        }

        Ok(Node::LetStatement {
            patterns,
            values,
            is_const,
        })
    }

    fn parse_using(&mut self) -> NodeResult {
        self.advance()?;
        self.skip_new_lines();

        let mut sequence = vec![];
        let mut wildcard = false;
        let mut imports = vec![];

        loop {
            if let Ok(next) = self.current()
                && next.kind == TokenKind::LBRACE
            {
                self.advance()?;
                loop {
                    let token = self.expect_and_consume(TokenKind::Identifier)?;
                    let mut alias = None;

                    if let Ok(next) = self.current()
                        && next.kind == TokenKind::AS
                    {
                        self.advance()?;
                        let new_name = self.expect_and_consume(TokenKind::Identifier)?;
                        alias = Some(new_name.get_text(&self.source));
                    }

                    imports.push((token.get_text(&self.source), alias));

                    if let Ok(next) = self.current()
                        && next.kind == TokenKind::COMMA
                    {
                        self.advance()?;
                    } else {
                        break;
                    }
                }
                self.expect_and_consume(TokenKind::RBRACE)?;
            } else {
                let token = self.expect_and_consume(TokenKind::Identifier)?;
                sequence.push(token.get_text(&self.source));
            }

            if let Ok(next) = self.current() {
                if matches!(next.kind, TokenKind::NEWLINE | TokenKind::SEMI) {
                    self.advance()?;
                    break;
                } else if next.kind == TokenKind::AS {
                    self.advance()?;
                    let new_name = self.expect_and_consume(TokenKind::Identifier)?;
                    if let Some(last) = sequence.pop() {
                        imports.push((last, Some(new_name.get_text(&self.source))));
                    }
                    if let Ok(term) = self.current()
                        && matches!(term.kind, TokenKind::NEWLINE | TokenKind::SEMI)
                    {
                        self.advance()?;
                    }
                    break;
                } else if matches!(next.kind, TokenKind::DOUBLECOLON | TokenKind::DOT) {
                    self.advance()?;
                    if let Ok(next) = self.current()
                        && matches!(next.kind, TokenKind::STAR)
                    {
                        wildcard = true;
                        self.advance()?;
                        if let Ok(term) = self.current()
                            && matches!(term.kind, TokenKind::NEWLINE | TokenKind::SEMI)
                        {
                            self.advance()?;
                        }
                        break;
                    }
                    continue;
                }
            }

            break;
        }

        Ok(Node::UsingStatement {
            sequence,
            imports,
            wildcard,
        })
    }

    fn parse_block(&mut self) -> NodeResult {
        if let Ok(x) = self.current()
            && x.kind == TokenKind::FATARROW
        {
            self.advance();
            return Ok(Node::Block {
                name: None,
                body: vec![Node::OutStatement {
                    block_name: None,
                    value: Some(boxed!(self.parse_expression()?)),
                }],
            });
        }

        self.expect_and_consume(TokenKind::LBRACE)?;

        let mut body = vec![];

        loop {
            self.skip_new_lines_and_semi();

            let next = match self.current() {
                Ok(tok) => tok,
                Err(_) => return Err("Unexpected end of input inside block.".to_string()),
            };

            match next.kind {
                TokenKind::RBRACE => break,
                TokenKind::SEMI => {
                    self.advance()?;
                }

                _ => body.push(self.parse()?),
            }
        }

        self.expect_and_consume(TokenKind::RBRACE)?;

        self.parse_implicit_return(body.last_mut());

        Ok(Node::Block { name: None, body })
    }

    fn parse_function_def(&mut self, is_lambda: bool, is_const: bool) -> NodeResult {
        self.advance()?;
        self.skip_new_lines();

        let name = if is_lambda {
            None
        } else {
            Some(rc!(self
                .expect_and_consume(TokenKind::Identifier)?
                .get_text(&self.source)
                .to_string()))
        };

        let mut args = vec![];

        self.parse_surrounded(
            TokenKind::LPAREN,
            TokenKind::RPAREN,
            Some(TokenKind::COMMA),
            |this| {
                let arg_name = this
                    .expect_and_consume(TokenKind::Identifier)?
                    .get_text(&this.source)
                    .to_string();

                let arg_type = if let Ok(next) = this.current()
                    && next.kind == TokenKind::COLON
                {
                    this.expect_and_consume(TokenKind::COLON)?;
                    Some(rc!(this
                        .expect_and_consume(TokenKind::Identifier)?
                        .get_text(&this.source)
                        .to_string()))
                } else {
                    None
                };

                let mut default_value = None;
                if let Ok(x) = this.current()
                    && x.kind == TokenKind::EQUAL
                {
                    this.advance();
                    default_value = Some(this.parse_expression()?);
                }

                args.push((rc!(arg_name), arg_type, default_value));

                Ok(())
            },
        )?;

        let return_type = if let Ok(next) = self.current()
            && next.kind == TokenKind::ARROW
        {
            self.advance()?;
            Some(rc!(self
                .expect_and_consume_multiple(&[TokenKind::Identifier, TokenKind::NIL])?
                .get_text(&self.source)
                .to_string()))
        } else {
            None
        };

        Ok(Node::FunctionDefinition {
            name,
            args,
            return_type,
            is_const,
            block: boxed!(self.parse_block()?),
        })
    }

    fn parse_return(&mut self) -> NodeResult {
        self.advance()?; // consume `return`

        let is_end = matches!(
            self.current().map(|t| t.kind),
            Ok(TokenKind::NEWLINE)
                | Ok(TokenKind::SEMI)
                | Ok(TokenKind::RPAREN)
                | Ok(TokenKind::RBRACE)
                | Ok(TokenKind::RBRACK)
                | Ok(TokenKind::COMMA)
                | Err(_)
        );

        if is_end {
            return Ok(Node::ReturnStatement(None));
        }

        Ok(Node::ReturnStatement(Some(Box::new(
            self.parse_expression()?,
        ))))
    }
    fn parse_break(&mut self) -> NodeResult {
        self.advance()?;

        if let Ok(next) = self.current()
            && !matches!(next.kind, TokenKind::NEWLINE | TokenKind::SEMI)
        {
            Ok(Node::BreakStatement(Some(boxed!(self.parse_expression()?))))
        } else {
            Ok(Node::BreakStatement(None))
        }
    }
    fn parse_out(&mut self) -> NodeResult {
        self.advance()?;

        let block_name = if let Ok(next) = self.current()
            && (next.kind == TokenKind::DOT || next.kind == TokenKind::DOUBLECOLON)
        {
            self.advance()?;

            let block_id = self.expect_and_consume_without_skipping(TokenKind::Identifier)?;
            Some(block_id.get_text(&self.source))
        } else {
            None
        };

        if let Ok(next) = self.current()
            && !matches!(next.kind, TokenKind::NEWLINE | TokenKind::SEMI)
        {
            Ok(Node::OutStatement {
                block_name,
                value: Some(boxed!(self.parse_expression()?)),
            })
        } else {
            Ok(Node::OutStatement {
                block_name,
                value: None,
            })
        }
    }

    fn parse_if(&mut self) -> NodeResult {
        self.advance()?;

        let condition = self.parse_expression()?;
        let main_block = self.parse_block()?;
        let mut elifs = vec![];
        let mut else_block = None;

        loop {
            if let Ok(x) = self.check_current(TokenKind::ELSE)
                && x
            {
                self.advance()?;

                if let Ok(x) = self.check_current(TokenKind::IF)
                    && x
                {
                    self.advance()?;

                    let elif_condition = self.parse_expression()?;
                    let elif_block = self.parse_block()?;

                    elifs.push((elif_condition, elif_block));
                } else {
                    else_block = Some(boxed!(self.parse_block()?));
                }
            } else {
                break;
            }
        }

        Ok(Node::IfStatement {
            condition: boxed!(condition),
            block: boxed!(main_block),
            elifs,
            else_block,
        })
    }

    /// Just advance and return whatever you want.
    fn simple_parse_keyword(&mut self, node: Node) -> NodeResult {
        self.advance()?;
        Ok(node)
    }

    fn parse_loop(&mut self) -> NodeResult {
        self.advance()?;

        Ok(Node::Loop {
            block: boxed!(self.parse_block()?),
        })
    }

    fn parse_while(&mut self) -> NodeResult {
        self.advance()?;

        let condition = self.parse_ternary_op()?;
        let block = self.parse_block()?;

        let else_block = if let Ok(x) = self.check_current(TokenKind::ELSE)
            && x
        {
            self.advance()?;
            Some(boxed!(self.parse_block()?))
        } else {
            None
        };

        Ok(Node::WhileLoop {
            condition: boxed!(condition),
            block: boxed!(block),
            else_block,
        })
    }

    fn parse_for(&mut self) -> NodeResult {
        self.advance()?;

        let pattern = self.parse_pattern()?;

        self.expect_and_consume(TokenKind::IN)?;

        let expr = boxed!(self.parse_ternary_op()?);
        let block = boxed!(self.parse_block()?);

        let else_block = if let Ok(x) = self.check_current(TokenKind::ELSE)
            && x
        {
            self.advance()?;
            Some(boxed!(self.parse_block()?))
        } else {
            None
        };

        Ok(Node::ForLoop {
            pattern,
            expr,
            block,
            else_block,
        })
    }

    fn parse_class_def(&mut self) -> NodeResult {
        self.advance()?;
        self.skip_new_lines();

        let name = self
            .expect_and_consume(TokenKind::Identifier)?
            .get_text(&self.source)
            .to_string();

        self.skip_new_lines();

        let mut interfaces = vec![];
        if let Ok(x) = self.check_current(TokenKind::COLON)
            && x
        {
            self.expect_and_consume(TokenKind::COLON)?;
            interfaces.push(rc!(self
                .expect_and_consume(TokenKind::Identifier)?
                .get_text(&self.source)
                .to_string()));

            loop {
                self.skip_new_lines();

                if let Ok(next) = self.current() {
                    if next.kind == TokenKind::LBRACE {
                        break;
                    }
                } else {
                    return Err(
                        "Unexpected end of input while parsing class interfaces.".to_string()
                    );
                }

                self.expect_and_consume(TokenKind::COMMA)?;

                interfaces.push(rc!(self
                    .expect_and_consume(TokenKind::Identifier)?
                    .get_text(&self.source)
                    .to_string()));
            }
        }

        self.expect_and_consume(TokenKind::LBRACE)?;

        let mut let_statements = vec![];
        let mut functions = vec![];
        let mut constructor = None;

        loop {
            self.skip_new_lines_and_semi();

            if let Ok(next) = self.current() {
                if next.kind == TokenKind::RBRACE {
                    break;
                }
            } else {
                return Err("Unexpected end of input while parsing class.".to_string());
            }

            if let Ok(next) = self.current() {
                match next.kind {
                    TokenKind::LET => let_statements.push(self.parse_let(false, false)?),
                    TokenKind::CONST => {
                        if let Some(next) = self.peek()
                            && next.kind == TokenKind::FN
                        {
                            self.advance()?;
                            functions.push(self.parse_function_def(false, true)?)
                        } else {
                            let_statements.push(self.parse_let(true, false)?)
                        }
                    }
                    TokenKind::CONSTRUCTOR => {
                        constructor = Some(boxed!(self.parse_function_def(true, false)?))
                    }
                    TokenKind::FN => functions.push(self.parse_function_def(false, false)?),

                    _ => {
                        return Err(format!(
                            "Class definitions can only take functions, constructor or let statements."
                        ));
                    }
                }
            }
        }

        self.expect_and_consume(TokenKind::RBRACE)?;

        Ok(Node::ClassDef {
            name,
            interfaces,
            let_statements,
            functions,
            constructor,
        })
    }

    fn parse_new(&mut self) -> NodeResult {
        self.advance()?;

        let mut target = self.parse_primary()?;
        target = self.parse_member(target)?;

        let mut parameters = vec![];

        if let Ok(next) = self.current()
            && next.kind == TokenKind::LPAREN
        {
            self.parse_surrounded(
                TokenKind::LPAREN,
                TokenKind::RPAREN,
                Some(TokenKind::COMMA),
                |this| {
                    parameters.push(this.parse_expression()?);
                    Ok(())
                },
            )?;

            Ok(Node::ClassInit {
                target: boxed!(target),
                parameters,
            })
        } else {
            self.parse_struct_init(target)
        }
    }

    fn parse_range(&mut self) -> NodeResult {
        let left = self.parse_add_sub()?;

        if let Ok(x) = self.current()
            && x.kind == TokenKind::DOUBLEDOT
        {
            self.advance();
            self.skip_new_lines();

            let start = left;

            let inclusive = if let Ok(x) = self.current()
                && x.kind == TokenKind::EQUAL
            {
                self.advance();
                true
            } else {
                false
            };

            self.skip_new_lines();
            let end = self.parse_add_sub()?;

            let step = if let Ok(x) = self.current()
                && x.kind == TokenKind::DOUBLEDOT
            {
                self.advance();
                Some(boxed!(self.parse_add_sub()?))
            } else {
                None
            };

            self.skip_new_lines();
            return Ok(Node::RangeNode {
                start: boxed!(start),
                end: boxed!(end),
                step,
                inclusive,
            });
        }

        return Ok(left);
    }

    fn parse_implicit_return(&mut self, last: Option<&mut Node>) {
        if let Some(last) = last {
            if let Node::ExprStmt(expr) = last {
                let is_returnable = !matches!(
                    **expr,
                    Node::LetStatement { .. }
                        | Node::SetVariable { .. }
                        | Node::ShorthandAssignment { .. }
                        | Node::WhileLoop { .. }
                        | Node::ForLoop { .. }
                        | Node::Loop { .. }
                        | Node::OutStatement { .. }
                        | Node::ReturnStatement(..)
                        | Node::BreakStatement(..)
                );

                if is_returnable {
                    *last = Node::ExprStmt(boxed!(Node::OutStatement {
                        block_name: None,
                        value: Some(expr.clone()),
                    }));
                }
            }
        }
    }

    fn parse_match(&mut self) -> NodeResult {
        self.advance()?;

        let expr = self.parse_ternary_op()?;

        let mut branches = vec![];

        self.parse_surrounded(
            TokenKind::LBRACE,
            TokenKind::RBRACE,
            Some(TokenKind::COMMA),
            |this| {
                let condition = this.parse_expression()?;
                this.skip_new_lines();
                this.expect_and_consume(TokenKind::FATARROW);

                let value = this.parse_expression()?;

                branches.push((condition, value));

                Ok(())
            },
        )?;

        Ok(Node::MatchStatement {
            expr: boxed!(expr),
            branches,
        })
    }

    fn parse_enum(&mut self) -> NodeResult {
        self.advance()?;

        let name = self
            .expect_and_consume(TokenKind::Identifier)?
            .get_text(&self.source);

        let mut items = vec![];
        let mut id = 0;

        self.parse_surrounded(
            TokenKind::LBRACE,
            TokenKind::RBRACE,
            Some(TokenKind::COMMA),
            |this| {
                let item_name = this
                    .expect_and_consume(TokenKind::Identifier)?
                    .get_text(&this.source);

                let item_value = if let Ok(next) = this.current()
                    && next.kind == TokenKind::EQUAL
                {
                    this.advance()?;
                    this.parse_expression()?
                } else {
                    let v = Node::NumberLiteral(id as f64);
                    id += 1;
                    v
                };

                items.push((item_name, item_value));

                Ok(())
            },
        )?;

        Ok(Node::EnumDef { name, items })
    }

    fn parse_struct_def(&mut self) -> NodeResult {
        self.advance()?;

        let name = self
            .expect_and_consume(TokenKind::Identifier)?
            .get_text(&self.source);

        let mut fields = vec![];

        self.parse_surrounded(
            TokenKind::LBRACE,
            TokenKind::RBRACE,
            Some(TokenKind::COMMA),
            |this| {
                let field_name = this
                    .expect_and_consume(TokenKind::Identifier)?
                    .get_text(&this.source);

                this.expect_and_consume(TokenKind::COLON);

                let field_type = match this.current()?.kind {
                    TokenKind::STRUCT => this.parse_struct_def()?,
                    TokenKind::ENUM => this.parse_enum()?,
                    _ => {
                        let tok = this.expect_and_consume(TokenKind::Identifier)?;
                        let text = tok.get_text(&this.source);
                        Node::Variable(rc!(text))
                    }
                };

                fields.push((field_name, field_type));

                Ok(())
            },
        )?;

        Ok(Node::StructDef { name, fields })
    }

    fn parse_namespace(&mut self) -> NodeResult {
        self.advance()?;

        let name = self
            .expect_and_consume(TokenKind::Identifier)?
            .get_text(&self.source);

        let mut items = vec![];

        self.parse_surrounded(TokenKind::LBRACE, TokenKind::RBRACE, None, |this| {
            if let Ok(current) = this.current() {
                Ok(items.push(match current.kind {
                    TokenKind::LET => this.parse_let(false, false),
                    TokenKind::CONST => this.parse_const(false),
                    TokenKind::FN => this.parse_function_def(false, false),
                    TokenKind::ENUM => this.parse_enum(),
                    TokenKind::STRUCT => this.parse_struct_def(),
                    TokenKind::CLASS => this.parse_class_def(),
                    TokenKind::NAMESPACE => this.parse_namespace(),
                    TokenKind::EXTERN => this.parse_extern(),

                    _ => {
                        return Err(format!(
                            "Cannot use {:?} in a namespace environment",
                            current.kind
                        ));
                    }
                }?))
            } else {
                return Err("Expected RBRACE while parsing namespace, got [EOF]".into());
            }
        });

        Ok(Node::Namespace { name, items })
    }

    fn parse_extern(&mut self) -> NodeResult {
        self.advance()?;

        let file = if let TokenKind::StringLiteral(file_name) = self.advance()?.kind {
            file_name
        } else {
            return Err("Expected file path as string after `extern`.".into());
        };

        let mut functions = vec![];
        let mut type_aliases = hashmap!();

        self.parse_surrounded(TokenKind::LBRACE, TokenKind::RBRACE, None, |this| {
            match this.current() {
                Ok(Token { kind, .. }) => match kind {
                    TokenKind::CONST => functions.push(this.parse_extern_fn(&type_aliases)?),
                    TokenKind::FN => functions.push(this.parse_extern_fn(&type_aliases)?),
                    TokenKind::TYPE => {
                        this.advance()?;
                        type_aliases.insert(
                            this.expect_and_consume(TokenKind::Identifier)?
                                .get_text(&this.source),
                            {
                                this.expect_and_consume(TokenKind::EQUAL)?;
                                this.parse_extern_type(&type_aliases)?
                            },
                        );
                    }

                    _ => return Err("Unknown syntax inside `extern` block".into()),
                },
                _ => return Err("Unexpected [EOF] in `extern` block.".into()),
            }
            Ok(())
        });

        Ok(Node::Extern { file, functions })
    }

    fn parse_extern_fn(
        &mut self,
        aliases: &HashMap<String, ExternType>,
    ) -> Result<ExternFn, String> {
        let is_const = if let Ok(x) = self.current()
            && x.kind == TokenKind::CONST
        {
            self.advance()?;
            true
        } else {
            false
        };

        self.expect_and_consume(TokenKind::FN)?;

        let name = self
            .expect_and_consume(TokenKind::Identifier)?
            .get_text(&self.source);

        let alias = if let Ok(x) = self.current()
            && x.kind == TokenKind::AS
        {
            self.advance()?;
            Some(
                self.expect_and_consume(TokenKind::Identifier)?
                    .get_text(&self.source),
            )
        } else {
            None
        };

        let mut params = vec![];
        self.parse_surrounded(
            TokenKind::LPAREN,
            TokenKind::RPAREN,
            Some(TokenKind::COMMA),
            |this| {
                params.push(this.parse_extern_type(aliases)?);
                Ok(())
            },
        )?;

        let return_type = if self.check_current(TokenKind::ARROW)? {
            self.advance()?;
            Some(self.parse_extern_type(aliases)?)
        } else {
            None
        };

        Ok(ExternFn {
            name,
            alias,
            params,
            return_type,
            is_const,
        })
    }

    fn parse_extern_type(
        &mut self,
        aliases: &HashMap<String, ExternType>,
    ) -> Result<ExternType, String> {
        self.skip_new_lines();
        let tok = self.current()?;

        match tok.kind {
            TokenKind::STRUCT => {
                self.advance()?; // consume STRUCT
                let mut fields = vec![];
                self.parse_surrounded(
                    TokenKind::LBRACE,
                    TokenKind::RBRACE,
                    Some(TokenKind::COMMA),
                    |this| {
                        let field_ty = this.parse_extern_type(aliases)?;
                        let field_name = this
                            .expect_and_consume(TokenKind::Identifier)?
                            .get_text(&this.source);
                        fields.push((field_ty, field_name));
                        Ok(())
                    },
                )?;
                Ok(ExternType::Struct(fields))
            }
            TokenKind::STAR => {
                self.advance()?;
                let inner = self.parse_extern_type(aliases)?;
                Ok(ExternType::Pointer(Box::new(inner)))
            }
            TokenKind::Identifier => {
                self.advance()?;
                Ok(ExternType::Named(tok.get_text(&self.source)))
            }
            TokenKind::AT => {
                self.advance()?;
                let alias = &self
                    .expect_and_consume(TokenKind::Identifier)?
                    .get_text(&self.source);
                Ok(aliases
                    .get(alias)
                    .expect(&format!("Unknown type alias: {alias}"))
                    .clone())
            }
            other => Err(format!("Expected extern type, got {:?}", other)),
        }
    }

    fn parse_unpack(&mut self) -> NodeResult {
        self.advance()?;

        Ok(Node::Unpack(boxed!(self.parse_expression()?)))
    }
}
