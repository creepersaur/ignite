use crate::language::{ast::AST, nodes::Node, token::TokenKind};
use std::rc::Rc;

const WIDTH: usize = 60;
const ARROW_MAX: usize = 50;

impl AST {
    pub fn print_from_ast(&mut self) -> String {
        let parts: Vec<String> = self.nodes.iter().map(Self::print_node).collect();
        Self::stack(&parts, 0) + "\n"
    }

    pub fn print_node(node: &Node) -> String {
        Self::print_at(node, 0)
    }

    // ---------- helpers ----------

    fn pad(indent: usize) -> String {
        "    ".repeat(indent)
    }

    fn escape(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\t', "\\t")
    }

    fn op_str(kind: &TokenKind) -> String {
        match kind {
            TokenKind::PLUS => "+",
            TokenKind::MINUS => "-",
            TokenKind::STAR => "*",
            TokenKind::SLASH => "/",
            TokenKind::MOD => "%",
            TokenKind::POW => "^",
            TokenKind::BANG => "!",
            TokenKind::INCREMENT => "++",
            TokenKind::DECREMENT => "--",
            TokenKind::EQ => "==",
            TokenKind::NEQ => "!=",
            TokenKind::IS => "is",
            TokenKind::LT => "<",
            TokenKind::LE => "<=",
            TokenKind::GT => ">",
            TokenKind::GE => ">=",
            TokenKind::AND => "and",
            TokenKind::OR => "or",
            TokenKind::ADD_SH => "+=",
            TokenKind::SUB_SH => "-=",
            TokenKind::MUL_SH => "*=",
            TokenKind::DIV_SH => "/=",
            TokenKind::MOD_SH => "%=",
            TokenKind::POW_SH => "^=",
            other => return format!("{other:?}"),
        }
        .to_string()
    }

    fn prec(n: &Node) -> u8 {
        match n {
            Node::Commented { node, .. } => Self::prec(node),
            Node::ExprStmt(i) => Self::prec(i),
            Node::SetVariable { .. } | Node::ShorthandAssignment { .. } => 0,
            Node::TernaryOp { .. } => 1,
            Node::ElvisCoalesce { .. } => 2,
            Node::NullCoalesce { .. } => 3,
            Node::BinOp { op, .. } => match op {
                TokenKind::OR => 4,
                TokenKind::AND => 5,
                TokenKind::EQ | TokenKind::NEQ | TokenKind::IS => 6,
                TokenKind::STAR | TokenKind::SLASH | TokenKind::MOD => 10,
                TokenKind::POW => 12,
                _ => 9,
            },
            Node::ComparisonChain { .. } => 7,
            Node::RangeNode { .. } => 8,
            Node::UnaryOp { .. } => 11,
            _ => 13,
        }
    }

    /// Print `n`, adding parens only if it binds looser than `min`.
    fn child(n: &Node, min: u8, indent: usize) -> String {
        let s = Self::print_at(n, indent);
        if Self::prec(n) < min {
            format!("({s})")
        } else {
            s
        }
    }

    /// Inline if short, otherwise one item per line with trailing commas.
    fn wrap(open: &str, items: Vec<String>, close: &str, indent: usize) -> String {
        let one = format!("{open}{}{close}", items.join(", "));
        if items.is_empty() || (!one.contains('\n') && one.len() + indent * 4 <= WIDTH) {
            return one;
        }
        let mut s = format!("{open}\n");
        for i in items {
            s.push_str(&format!("{}{i},\n", Self::pad(indent + 1)));
        }
        s.push_str(&Self::pad(indent));
        s.push_str(close);
        s
    }

    /// Blank line around multi-line statements, none between one-liners.
    fn stack(parts: &[String], indent: usize) -> String {
        let mut s = String::new();
        for (i, p) in parts.iter().enumerate() {
            if i > 0 {
                s.push('\n');
                if parts[i - 1].contains('\n') || p.contains('\n') {
                    s.push('\n');
                }
            }
            s.push_str(&Self::pad(indent));
            s.push_str(p);
        }
        s
    }

    fn args(nodes: &[Node], indent: usize) -> Vec<String> {
        nodes
            .iter()
            .map(|n| Self::print_at(n, indent + 1))
            .collect()
    }

    // ---------- method chains ----------

    fn chain(node: &Node, indent: usize) -> (String, Vec<String>) {
        match node {
            Node::ExprStmt(n) => Self::chain(n, indent),
            Node::FunctionCall { target, args, .. } => {
                let (mut root, mut segs) = Self::chain(target, indent);
                let call = Self::call_args(args, indent);
                if let Some(l) = segs.last_mut() {
                    l.push_str(&call)
                } else {
                    root.push_str(&call)
                }
                (root, segs)
            }
            Node::MemberAccess {
                expr,
                member,
                is_static,
            } => {
                let (mut root, mut segs) = Self::chain(expr, indent);
                match &**member {
                    Node::Symbol(n) => {
                        segs.push(format!("{}{n}", if *is_static { "::" } else { "." }))
                    }
                    other => {
                        let idx = format!("[{}]", Self::print_at(other, indent));
                        if let Some(l) = segs.last_mut() {
                            l.push_str(&idx)
                        } else {
                            root.push_str(&idx)
                        }
                    }
                }
                (root, segs)
            }
            other => (Self::child(other, 13, indent), vec![]),
        }
    }

    fn print_chain(node: &Node, indent: usize) -> String {
        let (root, segs) = Self::chain(node, indent);
        let flat = format!("{root}{}", segs.concat());
        let dots = segs.iter().filter(|s| s.starts_with('.')).count();
        if dots < 2 || flat.len() + indent * 4 <= WIDTH {
            return flat;
        }

        let mut out = root;
        let mut first = true;
        for seg in segs {
            if seg.starts_with('.') {
                if !first {
                    out.push_str(&format!("\n{}", Self::pad(indent + 1)));
                }
                first = false;
            }
            out.push_str(&seg);
        }
        out
    }

    // ---------- blocks ----------

    /// If `node` is an unnamed `out <value>`, returns the inner value.
    fn strip_implicit_out(node: &Node) -> Option<&Node> {
        let inner = match node {
            Node::ExprStmt(n) => &**n,
            n => n,
        };
        match inner {
            Node::OutStatement {
                block_name: None,
                value: Some(v),
            } => Some(&**v),
            _ => None,
        }
    }

    fn print_block(node: &Node, indent: usize) -> String {
        match node {
            Node::Block { name, body } => {
                let mut s = String::new();
                if let Some(n) = name {
                    s.push_str(&format!("@.{n} "));
                }
                if body.is_empty() {
                    s.push_str("{}");
                    return s;
                }

                let last = body.len() - 1;
                let parts: Vec<String> = body
                    .iter()
                    .enumerate()
                    .map(|(i, st)| {
                        match (i == last).then(|| Self::strip_implicit_out(st)).flatten() {
                            Some(v) => Self::print_at(v, indent + 1),
                            None => Self::print_at(st, indent + 1),
                        }
                    })
                    .collect();

                s.push_str("{\n");
                s.push_str(&Self::stack(&parts, indent + 1));
                s.push('\n');
                s.push_str(&Self::pad(indent));
                s.push('}');
                s
            }
            other => Self::print_at(other, indent),
        }
    }

    /// `=> expr` for short single-expression bodies, otherwise `{ ... }`.
    fn print_body(block: &Node, indent: usize, allow_arrow: bool) -> String {
        if allow_arrow {
            if let Node::Block { name: None, body } = block {
                if body.len() == 1 {
                    if let Some(v) = Self::strip_implicit_out(&body[0]) {
                        let s = Self::print_at(v, indent);
                        if !s.contains('\n') && s.len() <= ARROW_MAX {
                            return format!("=> {s}");
                        }
                    }
                }
            }
        }
        Self::print_block(block, indent)
    }

    fn print_fn(
        name: &Option<Rc<String>>,
        args: &[(Rc<String>, Option<Rc<String>>, Option<Node>)],
        return_type: &Option<Rc<String>>,
        is_const: bool,
        block: &Node,
        indent: usize,
    ) -> String {
        let mut s = String::new();
        if is_const {
            s.push_str("const ");
        }
        s.push_str("fn");
        if let Some(n) = name {
            s.push(' ');
            s.push_str(n);
        }

        let args = args
            .iter()
            .map(|(name, ty, default)| {
                let mut a = name.to_string();
                if let Some(t) = ty {
                    a.push_str(&format!(": {t}"));
                }
                if let Some(d) = default {
                    a.push_str(&format!(" = {}", Self::print_at(d, indent)));
                }
                a
            })
            .collect::<Vec<_>>()
            .join(", ");

        s.push_str(&format!("({args})"));

        if let Some(r) = return_type {
            s.push_str(&format!(" -> {r}"));
        }

        s.push(' ');
        // only lambdas get the `=>` shorthand
        s.push_str(&Self::print_body(block, indent, name.is_none()));
        s
    }

    /// `f({ ... })` / `f([ ... ])` hug the parens when the only argument is a
    /// non-empty dict or list; otherwise normal wrapping.
    fn call_args(args: &[Node], indent: usize) -> String {
        if let [only] = args {
            let inner = match only {
                Node::ExprStmt(n) => &**n,
                n => n,
            };
            let hug = match inner {
                Node::DictNode(p) => !p.is_empty(),
                Node::ListNode(i) => !i.is_empty(),
                _ => false,
            };
            if hug {
                let s = Self::print_at(inner, indent);
                if s.contains('\n') {
                    return format!("({s})");
                }
            }
        }
        Self::wrap("(", Self::args(args, indent), ")", indent)
    }

    // ---------- main printer ----------

    fn print_at(node: &Node, indent: usize) -> String {
        match node {
            Node::Commented {
                leading,
                node,
                trailing,
            } => {
                let mut s = String::new();
                for c in leading {
                    s.push_str(&format!("{c}\n{}", Self::pad(indent)));
                }
                s.push_str(&Self::print_at(node, indent));
                if let Some(t) = trailing {
                    s.push_str(&format!(" {t}"));
                }
                s
            }
            Node::Nop => "".into(),

            // Expressions vs Statements
            Node::ExprStmt(node) => Self::print_at(node, indent),
            Node::Unpack(node) => format!("...{}", Self::print_at(node, indent)),
            Node::Multiple(nodes) => {
                // `import A, B as C from "path"` / `import * from "path"` desugar to
                // [ImportStatement { pop_module: false }, UsingStatement { sequence: [] }]
                if let [
                    Node::ImportStatement {
                        files,
                        pop_module: false,
                    },
                    Node::UsingStatement {
                        sequence,
                        imports,
                        wildcard,
                    },
                ] = nodes.as_slice()
                {
                    if sequence.is_empty() && files.len() == 1 {
                        let what = if *wildcard {
                            "*".to_string()
                        } else {
                            imports
                                .iter()
                                .map(|(name, alias)| match alias {
                                    Some(a) => format!("{name} as {a}"),
                                    None => name.clone(),
                                })
                                .collect::<Vec<_>>()
                                .join(", ")
                        };
                        return format!("import {what} from \"{}\"", Self::escape(&files[0].0));
                    }
                }

                nodes
                    .iter()
                    .map(|n| Self::print_at(n, indent))
                    .collect::<Vec<_>>()
                    .join(&format!("\n{}", Self::pad(indent)))
            }

            // LITERALS
            Node::NIL => "nil".into(),
            Node::Variable(name) => name.to_string(),
            Node::Symbol(symbol) => symbol.clone(),
            Node::Type(t) => t.to_string(),

            Node::NumberLiteral(x) => x.to_string(),
            Node::BooleanLiteral(x) => x.to_string(),
            Node::StringLiteral(s) => format!("\"{}\"", Self::escape(s)),
            Node::FString(parts) => {
                let mut s = String::from("$\"");
                for part in parts {
                    match part {
                        Node::StringLiteral(t) => {
                            s.push_str(&Self::escape(t).replace('{', "\\{").replace('}', "\\}"))
                        }
                        other => s.push_str(&format!("{{{}}}", Self::print_at(other, indent))),
                    }
                }
                s.push('"');
                s
            }

            // COLLECTIONS
            Node::ListNode(items) => Self::wrap("[", Self::args(items, indent), "]", indent),
            Node::TupleNode(items) if items.len() == 1 => {
                format!("({},)", Self::print_at(&items[0], indent))
            }
            Node::TupleNode(items) => Self::wrap("(", Self::args(items, indent), ")", indent),
            Node::DictNode(pairs) => {
                if pairs.is_empty() {
                    return "{}".into();
                }
                let mut s = String::from("{\n");
                for (k, v) in pairs {
                    s.push_str(&format!(
                        "{}{}: {},\n",
                        Self::pad(indent + 1),
                        Self::print_at(k, indent + 1),
                        Self::print_at(v, indent + 1)
                    ));
                }
                s.push_str(&Self::pad(indent));
                s.push('}');
                s
            }

            // Range
            Node::RangeNode {
                start,
                end,
                step,
                inclusive,
            } => {
                let mut s = format!(
                    "{}..{}{}",
                    Self::child(start, 9, indent),
                    if *inclusive { "=" } else { "" },
                    Self::child(end, 9, indent)
                );
                if let Some(st) = step {
                    s.push_str(&format!("..{}", Self::child(st, 9, indent)));
                }
                s
            }

            // OPERATORS
            Node::BinOp { left, right, op } => {
                let p = Self::prec(node);
                let pow = matches!(op, TokenKind::POW);
                format!(
                    "{} {} {}",
                    Self::child(left, if pow { 12 } else { p }, indent),
                    Self::op_str(op),
                    Self::child(right, if pow { 13 } else { p + 1 }, indent)
                )
            }
            Node::UnaryOp {
                op,
                right,
                is_prefix,
            } => {
                if *is_prefix {
                    format!("{}{}", Self::op_str(op), Self::child(right, 12, indent))
                } else {
                    format!("{}{}", Self::child(right, 13, indent), Self::op_str(op))
                }
            }
            Node::ComparisonChain {
                expressions,
                operators,
            } => {
                let mut s = Self::child(&expressions[0], 8, indent);
                for (op, e) in operators.iter().zip(expressions.iter().skip(1)) {
                    s.push_str(&format!(
                        " {} {}",
                        Self::op_str(op),
                        Self::child(e, 8, indent)
                    ));
                }
                s
            }
            Node::NullCoalesce { left, right } => {
                let (l, r) = (Self::child(left, 3, indent), Self::child(right, 4, indent));
                if l.len() + r.len() + indent * 4 > WIDTH {
                    format!("{l} ??\n{}{r}", Self::pad(indent))
                } else {
                    format!("{l} ?? {r}")
                }
            }
            Node::ElvisCoalesce { left, right } => format!(
                "{} ?: {}",
                Self::child(left, 2, indent),
                Self::child(right, 3, indent)
            ),
            Node::TernaryOp {
                condition,
                true_expr,
                false_expr,
            } => format!(
                "{} ? {} : {}",
                Self::child(condition, 2, indent),
                Self::child(true_expr, 2, indent),
                Self::child(false_expr, 2, indent)
            ),

            // MEMBER ACCESS / CALLS
            Node::MemberAccess { .. } | Node::FunctionCall { .. } => {
                Self::print_chain(node, indent)
            }

            // STATEMENTS
            Node::LetStatement {
                patterns,
                values,
                is_const,
            } => {
                let mut s = format!(
                    "{} {}",
                    if *is_const { "const" } else { "let" },
                    patterns
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let vals = values
                    .iter()
                    .flatten()
                    .map(|v| Self::print_at(v, indent))
                    .collect::<Vec<_>>();
                if !vals.is_empty() {
                    s.push_str(&format!(" = {}", vals.join(", ")));
                }
                s
            }
            Node::SetVariable { target, value, .. } => format!(
                "{} = {}",
                Self::print_at(target, indent),
                Self::print_at(value, indent)
            ),
            Node::ShorthandAssignment {
                token,
                target,
                value,
            } => format!(
                "{} {} {}",
                Self::print_at(target, indent),
                Self::op_str(token),
                Self::print_at(value, indent)
            ),

            // unnamed blocks in expression position (match arms etc.)
            Node::Block { name, .. } => {
                let b = Self::print_block(node, indent);
                if name.is_none() { format!("@ {b}") } else { b }
            }

            Node::FunctionDefinition {
                name,
                return_type,
                args,
                is_const,
                block,
            } => Self::print_fn(name, args, return_type, *is_const, block, indent),

            Node::ReturnStatement(value) => match value {
                Some(v) => format!("return {}", Self::print_at(v, indent)),
                None => "return".into(),
            },
            Node::BreakStatement(value) => match value {
                Some(v) => format!("break {}", Self::print_at(v, indent)),
                None => "break".into(),
            },
            Node::OutStatement { block_name, value } => {
                let mut s = String::from("out");
                if let Some(name) = block_name {
                    s.push_str(&format!(".{name}"));
                }
                if let Some(v) = value {
                    s.push(' ');
                    s.push_str(&Self::print_at(v, indent));
                }
                s
            }
            Node::ContinueStatement => "continue".into(),

            // Loops
            Node::Loop { block } => format!("loop {}", Self::print_body(block, indent, false)),
            Node::WhileLoop {
                condition,
                block,
                else_block,
            } => {
                let mut s = format!(
                    "while {} {}",
                    Self::print_at(condition, indent),
                    Self::print_body(block, indent, false)
                );
                if let Some(e) = else_block {
                    s.push_str(&format!(" else {}", Self::print_body(e, indent, false)));
                }
                s
            }
            Node::ForLoop {
                pattern,
                expr,
                block,
                else_block,
            } => {
                let mut s = format!(
                    "for {pattern} in {} {}",
                    Self::print_at(expr, indent),
                    Self::print_body(block, indent, false)
                );
                if let Some(e) = else_block {
                    s.push_str(&format!(" else {}", Self::print_body(e, indent, false)));
                }
                s
            }

            // Logical Operations
            Node::IfStatement {
                condition,
                block,
                elifs,
                else_block,
            } => {
                let mut s = format!(
                    "if {} {}",
                    Self::print_at(condition, indent),
                    Self::print_body(block, indent, true)
                );
                for (cond, blk) in elifs {
                    s.push_str(&format!(
                        " else if {} {}",
                        Self::print_at(cond, indent),
                        Self::print_body(blk, indent, true)
                    ));
                }
                if let Some(e) = else_block {
                    s.push_str(&format!(" else {}", Self::print_body(e, indent, true)));
                }
                s
            }
            Node::MatchStatement { expr, branches } => {
                let arms: Vec<String> = branches
                    .iter()
                    .map(|(c, v)| {
                        format!(
                            "{}{} => {}",
                            Self::pad(indent + 1),
                            Self::print_at(c, indent + 1),
                            Self::print_at(v, indent + 1)
                        )
                    })
                    .collect();
                format!(
                    "match {} {{\n{}\n{}}}",
                    Self::print_at(expr, indent),
                    arms.join(",\n"),
                    Self::pad(indent)
                )
            }

            // Class stuff
            Node::ClassDef {
                name,
                interfaces,
                let_statements,
                functions,
                constructor,
            } => {
                let mut s = format!("class {name}");
                if !interfaces.is_empty() {
                    s.push_str(&format!(
                        ": {}",
                        interfaces
                            .iter()
                            .map(|i| i.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }

                let mut members: Vec<String> = vec![];
                for l in let_statements {
                    members.push(Self::print_at(l, indent + 1));
                }
                if let Some(c) = constructor {
                    let printed = Self::print_at(c, indent + 1);
                    members.push(match printed.strip_prefix("fn") {
                        Some(rest) => format!("constructor{rest}"),
                        None => printed,
                    });
                }
                for f in functions {
                    members.push(Self::print_at(f, indent + 1));
                }

                if members.is_empty() {
                    s.push_str(" {}");
                } else {
                    s.push_str(&format!(
                        " {{\n{}\n{}}}",
                        Self::stack(&members, indent + 1),
                        Self::pad(indent)
                    ));
                }
                s
            }
            Node::ClassInit { target, parameters } => format!(
                "new {}{}",
                Self::print_at(target, indent),
                Self::call_args(parameters, indent)
            ),

            Node::StructDef { name, fields } => {
                let mut s = format!("struct {name} {{\n");
                for (key, ty) in fields {
                    s.push_str(&format!(
                        "{}{}: {},\n",
                        Self::pad(indent + 1),
                        key,
                        Self::print_at(ty, indent + 1)
                    ));
                }
                s.push_str(&Self::pad(indent));
                s.push('}');
                s
            }
            Node::StructInit { target, fields } => {
                let items: Vec<String> = fields
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", Self::print_at(v, indent + 1)))
                    .collect();
                let t = Self::print_at(target, indent);
                let inline = format!("new {t} {{ {} }}", items.join(", "));
                if !inline.contains('\n') && inline.len() + indent * 4 <= WIDTH {
                    inline
                } else {
                    format!("new {t} {}", Self::wrap("{", items, "}", indent))
                }
            }

            Node::InterfaceDef {
                name,
                let_statements,
                functions,
            } => {
                let parts: Vec<String> = let_statements
                    .iter()
                    .chain(functions.iter())
                    .map(|n| Self::print_at(n, indent + 1))
                    .collect();
                if parts.is_empty() {
                    format!("interface {name} {{}}")
                } else {
                    format!(
                        "interface {name} {{\n{}\n{}}}",
                        Self::stack(&parts, indent + 1),
                        Self::pad(indent)
                    )
                }
            }

            Node::EnumDef { name, items } => {
                let mut s = format!("enum {name} {{\n");
                let mut id = 0.0;
                for (item, value) in items {
                    // omit `= n` when it matches the auto-assigned id
                    if matches!(value, Node::NumberLiteral(n) if *n == id) {
                        id += 1.0;
                        s.push_str(&format!("{}{item},\n", Self::pad(indent + 1)));
                    } else {
                        s.push_str(&format!(
                            "{}{item} = {},\n",
                            Self::pad(indent + 1),
                            Self::print_at(value, indent + 1)
                        ));
                    }
                }
                s.push_str(&Self::pad(indent));
                s.push('}');
                s
            }

            Node::Namespace { name, items } => {
                if items.is_empty() {
                    return format!("namespace {name} {{}}");
                }
                let parts: Vec<String> = items
                    .iter()
                    .map(|i| Self::print_at(i, indent + 1))
                    .collect();
                format!(
                    "namespace {name} {{\n{}\n{}}}",
                    Self::stack(&parts, indent + 1),
                    Self::pad(indent)
                )
            }

            Node::UsingStatement {
                sequence,
                imports,
                wildcard,
            } => {
                let path = sequence.join("::");
                if *wildcard {
                    return format!("using {path}::*");
                }
                if imports.is_empty() {
                    return format!("using {path}");
                }
                let items = imports
                    .iter()
                    .map(|(name, alias)| match alias {
                        Some(a) => format!("{name} as {a}"),
                        None => name.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                if path.is_empty() {
                    format!("using {{{items}}}")
                } else {
                    format!("using {path}::{{{items}}}")
                }
            }
            Node::Exported(inner) => format!("export {}", Self::print_at(inner, indent)),
            Node::ImportStatement { files, .. } => {
                let items = files
                    .iter()
                    .map(|(path, alias)| match alias {
                        Some(a) => format!("\"{path}\" as {a}"),
                        None => format!("\"{path}\""),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("import {items}")
            }
            Node::Extern { file, functions } => {
                if functions.is_empty() {
                    return format!("extern \"{}\" {{}}", Self::escape(file));
                }
                let items: Vec<String> = functions
                    .iter()
                    .map(|func| {
                        format!(
                            "{}{}{}",
                            Self::pad(indent + 1),
                            func.name,
                            func.build_signature()
                        )
                    })
                    .collect();
                format!(
                    "extern \"{}\" {{\n{}\n{}}}",
                    Self::escape(file),
                    items.join("\n"),
                    Self::pad(indent)
                )
            }
        }
    }
}
