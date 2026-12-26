use crate::{
    boxed,
    compiler::native_functions::NativeFunction,
    ffi::signature_parser::ExternFn,
    hash_u64,
    language::{
        lexer::Lexer,
        nodes::Node,
        parser::{Parser, Pattern},
        token::TokenKind,
    },
    patch, patch_execute, rc, rc_str,
    virtual_machine::{
        inst::{
            ClassLayout, ClosureLayout,
            Inst::{self, RANGE_EXCLUSIVE, RANGE_INCLUSIVE},
            NamespaceLayout,
        },
        modules::Module,
        types::{list::TList, structdef::TStructDef},
        value::Value,
        vm::VM,
    },
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

pub struct Compiler {
    pub constants: Vec<Value>,
    pub offset: usize,
    pub instructions: Vec<Inst>,
    pub intern_table: HashMap<u64, Rc<str>>,
    pub scopes: Vec<HashSet<String>>,
    pub scope_base: usize,
    pub scope_base_stack: Vec<usize>,
    pub current_captures: Vec<usize>,
    pub unpack_count: usize,

    pub entry_path: Rc<str>,
    pub base_dir: PathBuf,
    pub modules: HashMap<Rc<str>, Rc<RefCell<Module>>>,
}

impl Compiler {
    pub fn new(entry_file: Rc<str>) -> (Self, Rc<RefCell<Module>>) {
        let mut path_buf = PathBuf::from(entry_file.as_ref());

        if path_buf.extension().is_none() {
            path_buf.set_extension("ign");
        }

        let canon_path = std::fs::canonicalize(path_buf).unwrap();
        let entry_module = Rc::new(RefCell::new(Module {
            name: canon_path.file_name().unwrap().to_str().unwrap().into(),
            path: rc_str!(canon_path.to_str().unwrap()),
            cached: true,
            globals: Rc::new(RefCell::new(VM::initialize_globals())),
            exports: HashSet::new(),
            instructions: Arc::from(vec![]),
        }));

        let this = Self {
            offset: 0,
            constants: vec![],
            instructions: vec![],
            scopes: vec![HashSet::new()],
            intern_table: HashMap::new(),
            scope_base: 0,
            scope_base_stack: vec![],
            current_captures: vec![],
            unpack_count: 0,

            entry_path: entry_file.clone(),
            base_dir: canon_path.parent().unwrap().to_path_buf(),
            modules: {
                let mut map = HashMap::new();
                map.insert(entry_file.clone(), entry_module.clone());
                map
            },
        };

        (this, entry_module)
    }

    pub fn cache_entry_instructions(&mut self) {
        if let Some(entry_mod) = self.modules.get(&self.entry_path) {
            entry_mod.borrow_mut().instructions = Arc::from(self.instructions.clone())
        }
    }

    pub fn intern(&mut self, s: &str) -> u64 {
        let id = hash_u64!(s);
        self.intern_table.entry(id).or_insert_with(|| Rc::from(s));
        id
    }

    pub fn comment(&mut self, data: &str) {
        self.instructions.push(Inst::COMMENT(data.into()))
    }

    pub fn push_scope(&mut self) {
        self.instructions.push(Inst::PUSH_SCOPE);
        self.scopes.push(HashSet::new());
    }

    pub fn pop_scope(&mut self) {
        self.instructions.push(Inst::POP_SCOPE);
        self.scopes.pop();
    }

    pub fn emit_store_local(&mut self, name: &str, is_const: bool) {
        let id = self.intern(name);
        let depth = (self.scopes.len() - 1 - self.scope_base) as u16;

        if self.scopes.len() == 1 {
            if is_const {
                self.instructions.push(Inst::STORE_GLOBAL_CONST(id));
            } else {
                self.instructions.push(Inst::STORE_GLOBAL(id));
            }
            self.scopes[0].insert(name.to_string());
            return;
        }

        self.instructions.push(if is_const {
            Inst::STORE_LOCAL_CONST { id, depth }
        } else {
            Inst::STORE_LOCAL { id, depth }
        });

        if let Some(current_scope) = self.scopes.last_mut() {
            current_scope.insert(name.to_string());
        }
    }

    pub fn emit_load_local(&mut self, name: &str) {
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            if scope.contains(name) {
                let id = self.intern(name);

                if depth == 0 {
                    self.instructions.push(Inst::LOAD_GLOBAL(id));
                } else if depth < self.scope_base {
                    let owner_base = self
                        .scope_base_stack
                        .iter()
                        .rev()
                        .find(|&&b| b <= depth)
                        .copied()
                        .unwrap_or(0);
                    let relative = depth - owner_base;

                    if !self.current_captures.contains(&relative) {
                        self.current_captures.push(relative);
                    }
                    let scope_idx = self
                        .current_captures
                        .iter()
                        .position(|&d| d == relative)
                        .unwrap() as u16;
                    self.instructions.push(Inst::LOAD_UPVALUE { id, scope_idx });
                } else {
                    let relative = depth - self.scope_base;
                    self.instructions.push(Inst::LOAD_LOCAL {
                        id,
                        depth: relative as u16,
                    });
                }
                return;
            }
        }

        let id = self.intern(name);
        self.instructions.push(Inst::LOAD(id));
    }

    pub fn emit_set_var(&mut self, name: &str) {
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            if scope.contains(name) {
                let id = self.intern(name);

                if depth == 0 {
                    self.instructions.push(Inst::SET_GLOBAL(id));
                } else if depth < self.scope_base {
                    let owner_base = self
                        .scope_base_stack
                        .iter()
                        .rev()
                        .find(|&&b| b <= depth)
                        .copied()
                        .unwrap_or(0);
                    let relative = depth - owner_base;

                    if !self.current_captures.contains(&relative) {
                        self.current_captures.push(relative);
                    }
                    let scope_idx = self
                        .current_captures
                        .iter()
                        .position(|&d| d == relative)
                        .unwrap() as u16;
                    self.instructions.push(Inst::SET_UPVALUE { id, scope_idx });
                } else {
                    let relative = depth - self.scope_base;
                    self.instructions.push(Inst::SET_LOCAL {
                        id,
                        scope_idx: relative as u16,
                    });
                }
                return;
            }
        }

        let id = self.intern(name);
        self.instructions.push(Inst::SET(id));
    }

    pub fn emit_load_const(&mut self, value: Value) {
        if let Some((idx, _)) = self
            .constants
            .iter()
            .enumerate()
            .find(|(_, thing)| thing == &&value)
        {
            self.instructions.push(Inst::LOAD_CONST(idx as u32));
            return;
        }
        self.constants.push(value);
        self.instructions
            .push(Inst::LOAD_CONST(self.constants.len() as u32 - 1));
    }

    fn emit_get_prop(&mut self, member: &Node, is_static: bool) {
        match member {
            Node::Symbol(name) => {
                let id = self.intern(name);
                self.instructions.push(Inst::GET_PROP_BY_ID(id, is_static));
            }
            _ => {
                self.compile_node(member);
                self.instructions.push(Inst::GET_PROP(is_static));
            }
        }
    }

    fn emit_set_prop(&mut self, member: &Node, is_static: bool) {
        match member {
            Node::Symbol(name) => {
                let id = self.intern(name);
                self.instructions.push(Inst::SET_PROP_BY_ID(id, is_static));
            }
            _ => {
                self.compile_node(member);
                self.instructions.push(Inst::SET_PROP(is_static));
            }
        }
    }

    #[allow(unused)]
    fn dup_n(&mut self, n: usize) {
        self.instructions.push(Inst::DUP_N(n as u16))
    }

    pub fn compile_node(&mut self, node: &Node) {
        match node {
            Node::Commented { .. } => {}
            Node::Nop => {}

            Node::NIL => self.instructions.push(Inst::PUSH(boxed!(Value::NIL))),
            Node::Type(t) => self.instructions.push(Inst::PUSH(boxed!(Value::Type(*t)))),
            Node::Variable(x) => self.emit_load_local(x.as_str()),
            Node::NumberLiteral(x) => self
                .instructions
                .push(Inst::PUSH(boxed!(Value::Number(*x)))),
            Node::BooleanLiteral(x) => self.instructions.push(Inst::PUSH(boxed!(Value::Bool(*x)))),
            Node::StringLiteral(x) => self.emit_load_const(Value::string(x)),
            Node::FString(values) => self.compile_fstring(values),

            Node::ListNode(values) => self.compile_list(values, false),
            Node::TupleNode(values) => self.compile_list(values, true),
            Node::DictNode(values) => self.compile_dict(values),

            Node::RangeNode {
                start,
                end,
                step,
                inclusive,
            } => self.compile_range(start, end, step, *inclusive),

            Node::ExprStmt(x) => match x.as_ref() {
                Node::SetVariable { target, value, .. } => {
                    self.compile_set_variable(false, target, value)
                }

                Node::ShorthandAssignment {
                    token,
                    target,
                    value,
                } => self.compile_shorthand_assignment(false, target, value, token),

                Node::UnaryOp {
                    op,
                    right,
                    is_prefix,
                } => self.compile_unary_op(false, op, right, *is_prefix),

                x => {
                    self.compile_node(&*x);
                    self.instructions.push(Inst::TRY_POP);
                }
            },
            Node::Multiple(nodes) => self.compile_multiple(nodes),
            Node::Unpack(node) => self.compile_unpack(node),

            Node::UnaryOp {
                op,
                right,
                is_prefix,
            } => self.compile_unary_op(true, op, right, *is_prefix),
            Node::BinOp { left, right, op } => self.compile_bin_op(left, right, op),
            Node::ComparisonChain {
                expressions,
                operators,
            } => self.compile_comparison_chain(expressions, operators),

            Node::NullCoalesce { left, right } => self.compile_null_coalesce(left, right),
            Node::ElvisCoalesce { left, right } => self.compile_elvis_coalesce(left, right),
            Node::TernaryOp {
                condition,
                true_expr,
                false_expr,
            } => self.compile_ternary_op(condition, true_expr, false_expr),

            Node::LetStatement {
                patterns,
                values,
                is_const,
            } => self.compile_let(patterns, &mut values.clone(), *is_const),
            Node::SetVariable {
                target,
                value,
                is_expr,
            } => self.compile_set_variable(*is_expr, target, value),
            Node::ShorthandAssignment {
                token,
                target,
                value,
            } => self.compile_shorthand_assignment(true, target, value, token),

            Node::MemberAccess {
                expr,
                member,
                is_static,
            } => self.compile_member_access(expr, member, *is_static),

            Node::Block { name, body } => self.compile_block(name, body, true),

            Node::FunctionDefinition {
                name,
                return_type,
                args,
                is_const,
                block,
            } => self.compile_function_def(
                args.len() > 0 || block.requires_scope(),
                name,
                return_type,
                args,
                *is_const,
                block,
                name.is_none(),
            ),
            Node::FunctionCall {
                target,
                args,
                keep,
                contains_unpack,
            } => self.compile_function_call(target, args, keep, contains_unpack),

            Node::IfStatement {
                condition,
                block,
                elifs,
                else_block,
            } => self.compile_if_statement(
                condition.requires_scope()
                    || block.requires_scope()
                    || elifs.iter().any(|(condition, block)| {
                        condition.requires_scope() || block.requires_scope()
                    })
                    || else_block.as_deref().is_some_and(Node::requires_scope),
                condition,
                block,
                elifs,
                else_block,
            ),
            Node::MatchStatement { expr, branches } => self.compile_match(expr, branches),

            Node::Loop { block } => self.compile_loop(block),
            Node::WhileLoop {
                condition,
                block,
                else_block,
            } => self.compile_while_loop(
                condition.requires_scope() || block.requires_scope(),
                condition,
                block,
                else_block,
            ),
            Node::ForLoop {
                pattern,
                expr,
                block,
                else_block,
            } => self.compile_for(true, pattern, expr, block, else_block),

            Node::BreakStatement(value) => self.compile_break(value),
            Node::ContinueStatement => self.compile_continue(),
            Node::ReturnStatement(value) => self.compile_return(value),

            Node::StructDef { name, fields } => self.compile_struct_def(name, fields, true, false),
            Node::StructInit { target, fields } => self.compile_struct_init(target, fields),

            Node::EnumDef { name, items } => self.compile_enum_def(name, items, true, false),

            Node::ClassDef {
                name,
                let_statements,
                functions,
                constructor,
                ..
            } => self.compile_class_def(name, let_statements, functions, constructor, false),
            Node::ClassInit { target, parameters } => self.compile_class_init(target, parameters),

            Node::Namespace { name, items } => self.compile_namespace(name, items, false),
            Node::UsingStatement {
                sequence,
                imports,
                wildcard,
            } => self.compile_using(sequence, imports, *wildcard),
            Node::Exported(node) => self.compile_export(node),
            Node::ImportStatement { files, pop_module } => self.compile_import(files, *pop_module),

            Node::Extern { file, functions } => self.compile_extern(file, functions, false),

            _ => panic!("Cannot compile unknown node: `{node:?}`"),
        }
    }
}

impl Compiler {
    pub fn compile_multiple(&mut self, nodes: &Vec<Node>) {
        for node in nodes {
            self.compile_node(node);
        }
    }

    pub fn compile_unpack(&mut self, node: &Box<Node>) {
        self.compile_node(node);
        self.instructions.push(Inst::UNPACK);
        self.unpack_count += 1;
    }

    pub fn compile_export(&mut self, node: &Box<Node>) {
        self.compile_node(node);

        match node.as_ref() {
            Node::LetStatement { patterns, .. } => {
                for name in patterns.iter().flat_map(Pattern::names) {
                    let id = self.intern(&name);
                    self.emit_load_local(&name);
                    self.instructions.push(Inst::EXPORT(id));
                    self.instructions.push(Inst::POP);
                }
            }
            Node::FunctionDefinition { name, .. } => {
                let id = self.intern(name.as_ref().unwrap());
                self.emit_load_local(name.as_ref().unwrap());
                self.instructions.push(Inst::EXPORT(id));
            }
            Node::ClassDef { name, .. } => {
                let id = self.intern(name);
                self.emit_load_local(name);
                self.instructions.push(Inst::EXPORT(id));
            }
            Node::StructDef { name, .. } => {
                let id = self.intern(name);
                self.emit_load_local(name);
                self.instructions.push(Inst::EXPORT(id));
            }
            Node::EnumDef { name, .. } => {
                let id = self.intern(name);
                self.emit_load_local(name);
                self.instructions.push(Inst::EXPORT(id));
            }
            Node::Namespace { name, .. } => {
                let id = self.intern(name);
                self.emit_load_local(name);
                self.instructions.push(Inst::EXPORT(id));
            }

            _ => panic!("Tried exporting unknown statement"),
        }

        self.instructions.push(Inst::POP)
    }

    pub fn compile_import(&mut self, files: &Vec<(String, Option<String>)>, pop_module: bool) {
        for (path, alias) in files {
            let old_instructions = self.instructions.clone();
            self.instructions = vec![];

            let mut path_buf = PathBuf::from(path);
            if path_buf.extension().is_none() {
                path_buf.set_extension("ign");
            }

            let joined = self.base_dir.join(&path_buf);
            let canon = std::fs::canonicalize(&joined)
                .unwrap_or_else(|e| panic!("Failed to find file \"{path}\" at {joined:?}: {e}"));
            let full_path = canon.to_str().unwrap().to_string();

            let text = std::fs::read_to_string(&full_path)
                .expect(&format!("Failed to find file \"{path}\""));
            let tokens = Lexer::new(&text).get_tokens();

            let mut parser = Parser::new(text, tokens);
            let mut nodes = vec![];

            parser.skip_new_lines_and_semi();
            while parser.current().is_ok() {
                nodes.push(parser.parse().unwrap());
                parser.skip_new_lines_and_semi();
            }

            let old_base =
                std::mem::replace(&mut self.base_dir, canon.parent().unwrap().to_path_buf());

            for i in nodes.iter() {
                self.compile_node(i);
            }

            self.base_dir = old_base;

            let new_instructions = self.instructions.clone();
            let path = rc_str!(full_path);

            self.modules.insert(
                path.clone(),
                Rc::new(RefCell::new(Module {
                    name: path_buf.file_name().unwrap().to_str().unwrap().into(),
                    path: path.clone(),
                    cached: false,
                    globals: Rc::new(RefCell::new(VM::initialize_globals())),
                    exports: HashSet::new(),
                    instructions: Arc::from(new_instructions),
                })),
            );

            self.instructions = old_instructions;

            self.instructions.push(Inst::IMPORT(path));

            if let Some(alias) = alias {
                self.emit_store_local(alias, false);
            } else if pop_module {
                self.instructions.push(Inst::POP);
            }
        }
    }

    pub fn compile_fstring(&mut self, values: &Vec<Node>) {
        for i in values.iter().rev() {
            self.compile_node(i);
        }
        self.instructions
            .push(Inst::CONCAT_STR(values.len() as u16));
    }

    pub fn compile_range(
        &mut self,
        start: &Box<Node>,
        end: &Box<Node>,
        step: &Option<Box<Node>>,
        inclusive: bool,
    ) {
        self.compile_node(&**start);
        self.compile_node(&**end);
        if let Some(step) = step {
            self.compile_node(&**step);
        } else {
            self.instructions
                .push(Inst::PUSH(boxed!(Value::Number(1.0))))
        }
        self.instructions.push(match inclusive {
            true => RANGE_INCLUSIVE,
            false => RANGE_EXCLUSIVE,
        });
    }

    pub fn compile_list(&mut self, values: &Vec<Node>, is_tuple: bool) {
        let mut folded_values = Vec::with_capacity(values.len() * 2);
        let mut all_literals = true;

        for node in values {
            match node {
                Node::NumberLiteral(n) => folded_values.push(Value::Number(*n)),
                Node::BooleanLiteral(b) => folded_values.push(Value::Bool(*b)),
                Node::StringLiteral(s) => folded_values.push(Value::string(s)),
                Node::NIL => folded_values.push(Value::NIL),

                _ => {
                    all_literals = false;
                    break;
                }
            }
        }

        if all_literals && is_tuple && !values.is_empty() {
            self.instructions
                .push(Inst::PUSH(boxed!(Value::Tuple(TList::new(rc!(
                    RefCell::new(folded_values)
                ))))));
            return;
        }

        values.iter().rev().for_each(|node| self.compile_node(node));
        self.instructions.push(if is_tuple {
            Inst::TUPLE(values.len() as u16)
        } else {
            Inst::LIST(values.len() as u16)
        });
    }

    pub fn compile_dict(&mut self, values: &Vec<(Node, Node)>) {
        for (k, v) in values.iter().rev() {
            self.compile_node(k);
            self.compile_node(v);
        }
        self.instructions.push(Inst::DICT(values.len() as u16));
    }

    pub fn compile_unary_op(
        &mut self,
        is_expr: bool,
        op: &TokenKind,
        target: &Box<Node>,
        is_prefix: bool,
    ) {
        // increment/decrement
        if matches!(op, TokenKind::INCREMENT | TokenKind::DECREMENT) {
            let operator_inst = match op {
                TokenKind::INCREMENT => Inst::ADD,
                TokenKind::DECREMENT => Inst::SUB,

                _ => unreachable!(),
            };

            if let Node::Variable(x) = &**target {
                self.compile_node(&**target);
                if !is_prefix {
                    if is_expr {
                        self.instructions.push(Inst::DUP);
                    }
                }
                self.instructions
                    .push(Inst::PUSH(boxed!(Value::Number(1.0))));
                self.instructions.push(operator_inst);
                if is_prefix {
                    if is_expr {
                        self.instructions.push(Inst::DUP);
                    }
                }
                self.emit_set_var(x.as_str());
            } else if let Node::MemberAccess {
                expr,
                member,
                is_static,
            } = &**target
            {
                self.compile_node(&**expr);
                self.emit_get_prop(member, *is_static);
                if !is_prefix {
                    if is_expr {
                        self.instructions.push(Inst::DUP);
                    }
                }
                self.instructions
                    .push(Inst::PUSH(boxed!(Value::Number(1.0))));
                self.instructions.push(operator_inst);
                if is_prefix {
                    if is_expr {
                        self.instructions.push(Inst::DUP);
                    }
                }
                self.compile_node(&**expr);
                self.emit_set_prop(member, *is_static);
            } else {
                panic!("Cannot set equal a value to `{:?}`", **target);
            }

            return;
        }

        // minus/plus/bang
        self.compile_node(target);

        match op {
            TokenKind::MINUS => {
                if let Inst::PUSH(value) = &self.instructions[self.instructions.len() - 1] {
                    if let Value::Number(x) = **value {
                        self.instructions.pop();
                        self.instructions
                            .push(Inst::PUSH(boxed!(Value::Number(-x))));
                    }
                } else {
                    self.instructions.push(Inst::NEG);
                }
            }
            TokenKind::PLUS => self.instructions.push(Inst::POS),
            TokenKind::BANG => self.instructions.push(Inst::NOT),

            _ => panic!("Tried compiling unknown unary op: {op:?}"),
        }
    }

    pub fn compile_bin_op(&mut self, left: &Box<Node>, right: &Box<Node>, op: &TokenKind) {
        self.compile_node(&**left);
        let and_jump = if matches!(op, TokenKind::AND) {
            Some((patch!(self.instructions), patch!(self.instructions)))
        } else {
            None
        };
        let or_jump = if matches!(op, TokenKind::OR) {
            Some((patch!(self.instructions), patch!(self.instructions)))
        } else {
            None
        };
        self.compile_node(&**right);

        self.instructions.push(match op {
            TokenKind::PLUS => Inst::ADD,
            TokenKind::MINUS => Inst::SUB,
            TokenKind::STAR => Inst::MUL,
            TokenKind::SLASH => Inst::DIV,
            TokenKind::POW => Inst::POW,
            TokenKind::MOD => Inst::MOD,

            TokenKind::GT => Inst::GT,
            TokenKind::LT => Inst::LT,
            TokenKind::GE => Inst::GE,
            TokenKind::LE => Inst::LE,

            TokenKind::EQ => Inst::EQ,
            TokenKind::NEQ => Inst::NEQ,

            TokenKind::AND => Inst::AND,
            TokenKind::OR => Inst::OR,

            TokenKind::IS => Inst::IS_INSTANCE_OF,

            _ => panic!("Cannot compile unknown bin-op: `{op:?}`"),
        });

        if let Some((dup, jump)) = and_jump {
            let end = self.instructions.len();
            patch_execute!(self.instructions, dup, Inst::DUP);
            patch_execute!(self.instructions, jump, Inst::JUMP_IF_FALSE(end as u32));
        }

        if let Some((dup, jump)) = or_jump {
            let end = self.instructions.len();
            patch_execute!(self.instructions, dup, Inst::DUP);
            patch_execute!(self.instructions, jump, Inst::JUMP_IF_TRUE(end as u32));
        }
    }

    pub fn compile_comparison_chain(
        &mut self,
        expressions: &Vec<Node>,
        operators: &Vec<TokenKind>,
    ) {
        self.compile_node(&expressions[0]);

        let n = operators.len();
        for i in 0..n {
            let is_first = i == 0;
            let is_last = i == n - 1;

            self.compile_node(&expressions[i + 1]);

            // Save a copy of the right operand as carry for the next comparison
            if !is_last {
                self.instructions.push(Inst::DUP);
                self.instructions.push(Inst::ROT3);
            }

            self.instructions.push(match operators[i] {
                TokenKind::LT => Inst::LT,
                TokenKind::LE => Inst::LE,
                TokenKind::GT => Inst::GT,
                TokenKind::GE => Inst::GE,
                _ => unreachable!(),
            });

            if !is_last {
                // Re-establish invariant: [accumulated, carry]
                self.instructions.push(Inst::SWAP);
                if !is_first {
                    // Fold in prior accumulated result
                    self.instructions.push(Inst::ROT3);
                    self.instructions.push(Inst::AND);
                    self.instructions.push(Inst::SWAP);
                }
            } else if !is_first {
                self.instructions.push(Inst::AND);
            }
        }
    }

    pub fn compile_null_coalesce(&mut self, left: &Box<Node>, right: &Box<Node>) {
        self.compile_node(&**left);

        self.instructions.push(Inst::DUP);

        let jump_patch = patch!(self.instructions);

        self.instructions.push(Inst::POP);
        self.compile_node(&**right);

        patch_execute!(
            self.instructions,
            jump_patch,
            Inst::JUMP_IF_NOT_NIL(self.instructions.len() as u32)
        );
    }

    pub fn compile_elvis_coalesce(&mut self, left: &Box<Node>, right: &Box<Node>) {
        self.compile_node(&**left);

        self.instructions.push(Inst::DUP);

        let jump_patch = patch!(self.instructions);

        self.instructions.push(Inst::POP);
        self.compile_node(&**right);

        patch_execute!(
            self.instructions,
            jump_patch,
            Inst::JUMP_IF_TRUE(self.instructions.len() as u32)
        );
    }

    pub fn compile_ternary_op(
        &mut self,
        condition: &Box<Node>,
        true_expr: &Box<Node>,
        false_expr: &Box<Node>,
    ) {
        self.compile_node(&**condition);

        let jump_if_false = patch!(self.instructions);

        self.compile_node(&**true_expr);

        let jump_end = patch!(self.instructions);

        patch_execute!(
            self.instructions,
            jump_if_false,
            Inst::JUMP_IF_FALSE(self.instructions.len() as u32)
        );

        self.compile_node(&**false_expr);

        patch_execute!(
            self.instructions,
            jump_end,
            Inst::JUMP(self.instructions.len() as u32)
        );
    }

    pub fn compile_pattern(&mut self, pattern: &Pattern, is_const: bool) {
        match pattern {
            Pattern::Ident(name) => self.emit_store_local(name, is_const),
            Pattern::Wildcard => self.instructions.push(Inst::POP),
            Pattern::Tuple(items) => {
                for (i, item) in items.iter().enumerate() {
                    if matches!(item, Pattern::Wildcard) {
                        continue;
                    }
                    self.instructions.push(Inst::DUP);
                    self.instructions
                        .push(Inst::PUSH(boxed!(Value::Number(i as f64))));
                    self.instructions.push(Inst::GET_PROP(false));
                    self.compile_pattern(item, is_const);
                }
                self.instructions.push(Inst::POP); // drop the tuple itself
            }
        }
    }

    pub fn compile_let(
        &mut self,
        patterns: &[Pattern],
        values: &[Option<Box<Node>>],
        is_const: bool,
    ) {
        for (i, pattern) in patterns.iter().enumerate() {
            match values.get(i).and_then(|v| v.as_deref()) {
                Some(v) => self.compile_node(v),
                None => self.instructions.push(Inst::PUSH(boxed!(Value::NIL))),
            }
            self.compile_pattern(pattern, is_const);
        }

        // result of the let expression
        match patterns.iter().flat_map(Pattern::names).next() {
            Some(name) => self.emit_load_local(&name),
            None => self.instructions.push(Inst::PUSH(boxed!(Value::NIL))),
        }
    }

    pub fn compile_block(&mut self, name: &Option<String>, body: &Vec<Node>, make_scope: bool) {
        let out_text = format!("out:{}", name.clone().unwrap_or("".to_string()));
        let block_start = self.instructions.len();

        let requires_scope = body.iter().any(Node::requires_scope);
        if make_scope && requires_scope {
            self.push_scope();
        }

        if name.is_none()
            && body.len() == 1
            && let Node::OutStatement { block_name, value } = &body[0]
            && block_name.is_none()
        {
            if let Some(value) = value {
                self.compile_node(&**value);
            } else {
                self.instructions.push(Inst::PUSH(boxed!(Value::NIL)))
            }

            if make_scope && requires_scope {
                self.pop_scope();
            }

            return;
        }

        for i in body {
            if let Node::ExprStmt(expr) = i {
                if let Node::OutStatement { block_name, value } = expr.as_ref() {
                    if let Some(v) = value {
                        self.compile_node(&*v);
                    } else {
                        self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
                    }
                    let _ = patch!(
                        self.instructions,
                        format!("out:{}", block_name.clone().unwrap_or("".to_string()))
                    ); // Jump to scope cleanup
                } else {
                    self.compile_node(i);
                }
            } else {
                if let Node::OutStatement { block_name, value } = i {
                    if let Some(v) = value {
                        self.compile_node(&*v);
                    } else {
                        self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
                    }
                    let _ = patch!(
                        self.instructions,
                        format!("out:{}", block_name.clone().unwrap_or("".to_string()))
                    ); // Jump to scope cleanup
                } else {
                    self.compile_node(i);
                }
            }
        }

        self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));

        let block_end = self.instructions.len() as u32;
        patch_execute!(
            self.instructions,
            out_text.as_str(),
            Inst::JUMP(block_end),
            block_start
        );
        patch_execute!(
            self.instructions,
            "out:",
            Inst::JUMP(block_end),
            block_start
        );

        if make_scope && requires_scope {
            self.pop_scope();
        }
    }

    pub fn compile_member_access(&mut self, expr: &Box<Node>, member: &Box<Node>, is_static: bool) {
        self.compile_node(&**expr);
        self.emit_get_prop(member, is_static);
    }

    pub fn compile_function_call(
        &mut self,
        target: &Box<Node>,
        args: &Vec<Node>,
        keep: &bool,
        contains_unpack: &bool,
    ) {
        let argc = if *contains_unpack {
            u16::MAX
        } else {
            args.len() as u16
        };

        if *contains_unpack {
            self.instructions.push(Inst::BEGIN_SPREAD);
        }
        for i in args.iter().rev() {
            self.compile_node(i);
        }

        if let Node::Variable(x) = &**target
            && let Some(f) = NativeFunction::is_native(&x)
            && {
                let mut is_native = true;
                for scope in self.scopes.iter() {
                    if scope.contains(x.as_str()) {
                        is_native = false;
                    }
                }
                is_native
            }
        {
            self.instructions.push(Inst::FAST_CALL(f, argc as u16))
        } else {
            self.compile_node(&**target);
            self.instructions.push(Inst::CALL(argc as u16, *keep));
        }
    }

    pub fn compile_if_statement(
        &mut self,
        requires_scope: bool,
        condition: &Box<Node>,
        block: &Box<Node>,
        elifs: &Vec<(Node, Node)>,
        else_block: &Option<Box<Node>>,
    ) {
        let mut if_end_jumps = vec![];

        self.comment("If statement start:");

        let mut handler = |condition: &Node, block: &Node| {
            self.comment("If statement handler start:");

            if requires_scope {
                self.push_scope()
            }

            self.compile_node(&condition);
            let jump_if_false = patch!(self.instructions);

            if let Node::Block { name, body } = block {
                self.compile_block(name, body, false);
            } else {
                self.compile_node(&block);
            }

            if requires_scope {
                self.pop_scope()
            }

            if_end_jumps.push(patch!(self.instructions));

            self.comment("If branch end");

            patch_execute!(
                self.instructions,
                jump_if_false,
                Inst::JUMP_IF_FALSE(self.instructions.len() as u32)
            );

            if requires_scope {
                // false path needs its own cleanup
                self.instructions.push(Inst::POP_SCOPE);
            }
        };

        handler(&**condition, &**block);

        if elifs.len() > 0 {
            for (condition, block) in elifs {
                handler(&*condition, &*block);
            }
        }

        if let Some(body) = else_block {
            self.compile_node(&**body);
        } else {
            self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
        }

        let if_end = self.instructions.len() as u32;
        for x in if_end_jumps {
            patch_execute!(self.instructions, x, Inst::JUMP(if_end));
        }

        self.comment("If statement end:");
    }

    pub fn compile_set_variable(&mut self, is_expr: bool, target: &Box<Node>, value: &Box<Node>) {
        if let Node::Variable(x) = &**target {
            self.compile_node(&**value);
            if is_expr {
                self.instructions.push(Inst::DUP);
            }
            self.emit_set_var(x.as_str());
        } else if let Node::MemberAccess {
            expr,
            member,
            is_static,
        } = &**target
        {
            self.compile_node(&**value);
            if is_expr {
                self.instructions.push(Inst::DUP);
            }
            self.compile_node(&**expr);
            self.emit_set_prop(member, *is_static);
        } else {
            panic!("Cannot set equal a value to `{:?}`", **target);
        }
    }

    pub fn compile_shorthand_assignment(
        &mut self,
        is_expr: bool,
        target: &Box<Node>,
        value: &Box<Node>,
        token: &TokenKind,
    ) {
        let operator_inst = match token {
            TokenKind::ADD_SH => Inst::ADD,
            TokenKind::SUB_SH => Inst::SUB,
            TokenKind::MUL_SH => Inst::MUL,
            TokenKind::DIV_SH => Inst::DIV,
            TokenKind::POW_SH => Inst::POW,
            TokenKind::MOD_SH => Inst::MOD,

            _ => panic!("Unknown shorthand assignment token: {token:?}"),
        };

        if let Node::Variable(x) = &**target {
            self.compile_node(&**target);
            if is_expr {
                self.instructions.push(Inst::DUP)
            }
            self.compile_node(&**value);
            self.instructions.push(operator_inst);
            if is_expr {
                self.instructions.push(Inst::DUP);
            }
            self.emit_set_var(x.as_str());
        } else if let Node::MemberAccess {
            expr,
            member,
            is_static,
        } = &**target
        {
            self.compile_node(&**expr);
            self.emit_get_prop(member, *is_static); // LOAD expr.member
            self.compile_node(&**value); // LOAD 1
            self.instructions.push(operator_inst); // ADD

            if is_expr {
                self.instructions.push(Inst::DUP)
            }
            self.compile_node(&**expr);
            self.emit_set_prop(member, *is_static); // SET expr.member
        } else {
            panic!("Cannot set equal a value to `{:?}`", **target);
        }
    }

    pub fn compile_return(&mut self, value: &Option<Box<Node>>) {
        if let Some(val) = value {
            self.compile_node(val);
        } else {
            self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
        }
        self.instructions.push(Inst::RETURN(value.is_some()));
    }

    pub fn compile_function_def(
        &mut self,
        requires_scope: bool,
        name: &Option<Rc<String>>,
        _return_type: &Option<Rc<String>>,
        args: &Vec<(Rc<String>, Option<Rc<String>>, Option<Node>)>,
        is_const: bool,
        block: &Box<Node>,
        is_lambda: bool,
    ) {
        let saved_captures = std::mem::take(&mut self.current_captures);

        self.comment(&format!("New function (const: {is_const}):"));
        let func_value = patch!(self.instructions);
        if !is_lambda && let Some(name) = name {
            self.emit_store_local(name.as_str(), is_const);
        }
        let func_jump_to_end = patch!(self.instructions);

        let func_start = self.offset + self.instructions.len();

        self.comment("Function def start:");

        self.scope_base_stack.push(self.scope_base);
        self.scope_base = self.scopes.len(); // <-- reset: depths start fresh here

        if requires_scope {
            self.push_scope();
        }

        for (arg_name, _, default_value) in args.iter() {
            if let Some(def) = default_value {
                self.compile_node(def);
                self.instructions.push(Inst::DEFAULT);
            } else {
                self.instructions.push(Inst::DEFAULT_NIL);
            }

            self.emit_store_local(arg_name.as_str(), false);
        }

        if let Node::Block { name, body } = &**block {
            self.compile_block(name, body, false);
        } else {
            self.compile_node(&**block);
        }

        self.instructions.push(Inst::RETURN(true));
        if requires_scope {
            self.pop_scope();
        }

        self.scope_base = self.scope_base_stack.pop().unwrap(); // <-- restore

        self.comment("Function def end");

        let captures = std::mem::take(&mut self.current_captures)
            .iter()
            .map(|x| *x as u32)
            .collect();
        self.current_captures = saved_captures;

        patch_execute!(
            self.instructions,
            func_value,
            Inst::MAKE_CLOSURE(boxed!(ClosureLayout {
                entry: func_start as u32,
                captures
            }))
        );

        patch_execute!(
            self.instructions,
            func_jump_to_end,
            Inst::JUMP(self.instructions.len() as u32)
        );
    }
    pub fn compile_while_loop(
        &mut self,
        requires_scope: bool,
        condition: &Box<Node>,
        block: &Box<Node>,
        else_block: &Option<Box<Node>>,
    ) {
        if requires_scope {
            self.push_scope();
        }

        let loop_start_index = self.instructions.len(); // after PUSH_SCOPE

        self.compile_node(&*condition);
        let end_loop_jump = patch!(self.instructions);

        if let Node::Block { name, body } = &**block {
            self.compile_block(name, body, false);
        } else {
            self.compile_node(&**block);
        }
        self.instructions.push(Inst::POP);
        self.instructions.push(Inst::JUMP(loop_start_index as u32));

        patch_execute!(
            self.instructions,
            "continue",
            Inst::JUMP(loop_start_index as u32),
            loop_start_index
        );
        patch_execute!(
            self.instructions,
            end_loop_jump,
            Inst::JUMP_IF_FALSE(self.instructions.len() as u32)
        );

        if let Some(block) = else_block {
            self.compile_node(&**block);
        } else {
            self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
        }

        patch_execute!(
            self.instructions,
            "break",
            Inst::JUMP(self.instructions.len() as u32)
        );

        if requires_scope {
            self.pop_scope();
        }
    }

    pub fn compile_for(
        &mut self,
        requires_scope: bool,
        pattern: &Pattern,
        expr: &Box<Node>,
        block: &Box<Node>,
        else_block: &Option<Box<Node>>,
    ) {
        self.comment("For loop start:");

        if requires_scope {
            self.push_scope();
        }

        self.compile_node(&*expr);
        let _ = patch!(self.instructions, "GET_ITER");

        let loop_start_index = self.instructions.len();

        let for_iter = patch!(self.instructions);
        self.compile_pattern(pattern, false);

        if let Node::Block { name, body } = &**block {
            self.compile_block(name, body, false);
        } else {
            self.compile_node(&**block);
        }
        self.instructions.push(Inst::POP); // discard the body's value
        self.instructions.push(Inst::JUMP(loop_start_index as u32));

        let iter_end = self.instructions.len() as u32;
        patch_execute!(self.instructions, for_iter, Inst::FOR_ITER(iter_end));

        // normal exit: loop evaluates to the else block, or nil
        if let Some(block) = else_block {
            self.compile_node(&**block);
        } else {
            self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
        }

        // `break` lands here, with its own value already on the stack
        patch_execute!(
            self.instructions,
            "break",
            Inst::JUMP(self.instructions.len() as u32),
            loop_start_index
        );
        patch_execute!(
            self.instructions,
            "continue",
            Inst::JUMP(loop_start_index as u32),
            loop_start_index
        );
        patch_execute!(
            self.instructions,
            "GET_ITER",
            Inst::GET_ITER(iter_end),
            loop_start_index - 1
        );

        if requires_scope {
            self.pop_scope();
        }
        self.comment("For loop end");
    }

    pub fn compile_loop(&mut self, block: &Box<Node>) {
        let loop_start_index = self.instructions.len();

        self.compile_node(&*block);
        self.instructions.push(Inst::POP);
        self.instructions.push(Inst::JUMP(loop_start_index as u32));

        // only `break` exits, and it carries the loop's value
        patch_execute!(
            self.instructions,
            "break",
            Inst::JUMP(self.instructions.len() as u32),
            loop_start_index
        );
        patch_execute!(
            self.instructions,
            "continue",
            Inst::JUMP(loop_start_index as u32),
            loop_start_index
        );
    }

    pub fn compile_break(&mut self, value: &Option<Box<Node>>) {
        if let Some(val) = value {
            self.compile_node(&*val);
        } else {
            self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));
        }
        let _ = patch!(self.instructions, "break");
    }

    pub fn compile_continue(&mut self) {
        let _ = patch!(self.instructions, "continue");
    }

    pub fn compile_match(&mut self, expr: &Box<Node>, branches: &Vec<(Node, Node)>) {
        self.push_scope();
        self.compile_node(expr);

        let mut end_jumps = Vec::with_capacity(branches.len());

        for (idx, (condition, value)) in branches.iter().enumerate() {
            let is_last = idx + 1 == branches.len();

            if let Node::Variable(var) = condition {
                if var.as_str() == "_" {
                    self.instructions.push(Inst::POP);
                } else {
                    self.emit_store_local(&var, false);
                }
                self.compile_node(value);
                if !is_last {
                    end_jumps.push(patch!(self.instructions));
                }
            } else {
                if !is_last {
                    self.instructions.push(Inst::DUP);
                }
                self.compile_node(condition);
                self.instructions.push(Inst::MATCH);

                let jump_if_false = patch!(self.instructions);

                if !is_last {
                    // If there's only 1 scrutinee on the stack, just POP it;
                    // if there are 2 (carried scrutinee + match result), SWAP then POP.
                    self.instructions.push(Inst::POP);
                }

                self.compile_node(value);
                end_jumps.push(patch!(self.instructions));

                patch_execute!(
                    self.instructions,
                    jump_if_false,
                    Inst::JUMP_IF_FALSE(self.instructions.len() as u32)
                );
            }
        }

        self.instructions.push(Inst::POP);
        self.instructions.push(Inst::PUSH(boxed!(Value::NIL)));

        let match_end = self.instructions.len() as u32;
        for jump in end_jumps {
            patch_execute!(self.instructions, jump, Inst::JUMP(match_end));
        }

        self.pop_scope();
    }

    pub fn compile_using(
        &mut self,
        sequence: &Vec<String>,
        imports: &Vec<(String, Option<String>)>,
        wildcard: bool,
    ) {
        for (index, item) in sequence.iter().enumerate() {
            if index == 0 {
                let id = self.intern(item);
                self.instructions.push(Inst::LOAD(id));
            } else {
                let id = self.intern(item);
                self.instructions.push(Inst::GET_PROP_BY_ID(id, false));
            }
        }

        if wildcard {
            self.instructions.push(Inst::WILDCARD);
            return;
        }

        if imports.len() > 0 {
            for (idx, (item, alias)) in imports.iter().enumerate() {
                if idx < imports.len() - 1 {
                    self.instructions.push(Inst::DUP)
                }

                let id = self.intern(item);
                self.instructions.push(Inst::GET_PROP_BY_ID(id, false));

                if let Some(alias) = alias {
                    self.emit_store_local(alias, false);
                } else {
                    self.emit_store_local(item, false);
                }
            }
        } else {
            self.emit_store_local(&sequence[sequence.len() - 1], false);
        }
    }

    pub fn compile_enum_def(
        &mut self,
        name: &String,
        items: &Vec<(String, Node)>,
        emit: bool,
        is_lambda: bool,
    ) {
        let mut name_vec = vec![];

        for (name, value) in items {
            name_vec.push(Value::string(name));
            self.compile_node(value);
        }
        self.emit_load_const(Value::string(name.as_str()));
        self.instructions.push(Inst::ENUM(boxed!(name_vec)));

        if !is_lambda {
            if emit {
                self.instructions.push(Inst::DUP);
            }
            self.emit_store_local(name, false);
        }
    }

    pub fn compile_struct_def(
        &mut self,
        name: &String,
        fields: &Vec<(String, Node)>,
        emit: bool,
        is_lambda: bool,
    ) {
        let mut field_map = HashMap::new();
        for (k, v) in fields {
            match v {
                Node::StructDef { name: v, fields } => {
                    self.compile_struct_def(v, fields, false, false);

                    field_map.insert(
                        self.intern(k.as_str()),
                        (v.as_str().into(), k.as_str().into()),
                    );
                }

                Node::EnumDef { name: v, items } => {
                    self.compile_enum_def(v, items, false, false);

                    field_map.insert(
                        self.intern(k.as_str()),
                        (v.as_str().into(), k.as_str().into()),
                    );
                }

                Node::Variable(v) => {
                    field_map.insert(
                        self.intern(k.as_str()),
                        (v.as_str().into(), k.as_str().into()),
                    );
                }

                _ => panic!("Unknown node type as struct field definition"),
            }
        }

        self.instructions
            .push(Inst::PUSH(boxed!(Value::StructDef(rc!(TStructDef::new(
                name.as_str().into(),
                rc!(field_map),
            ))))));

        if !is_lambda {
            if emit {
                self.instructions.push(Inst::DUP);
            }
            self.emit_store_local(name, false);
        }
    }

    pub fn compile_struct_init(&mut self, target: &Box<Node>, fields: &Vec<(String, Node)>) {
        let mut field_names = vec![];
        for (name, value) in fields {
            field_names.push(name.clone());
            self.compile_node(value);
        }
        self.compile_node(&**target);

        let field_name_ids = field_names
            .iter()
            .rev()
            .map(|x| self.intern(x.as_str()))
            .collect();
        self.instructions.push(Inst::STRUCT(boxed!(field_name_ids)));
    }

    pub fn compile_class_def(
        &mut self,
        name: &String,
        values: &Vec<Node>,
        functions: &Vec<Node>,
        constructor: &Option<Box<Node>>,
        is_lambda: bool,
    ) {
        if let Some(constructor) = constructor {
            self.compile_node(&**constructor);
        }

        let mut field_names = vec![];

        for node in values {
            if let Node::LetStatement {
                patterns,
                values: field_values,
                is_const,
            } = node
            {
                for (i, pattern) in patterns.iter().enumerate() {
                    let Pattern::Ident(field_name) = pattern else {
                        panic!("Destructuring is not supported in class fields, got `{pattern:?}`");
                    };

                    field_names.push((self.intern(field_name), *is_const));

                    match field_values.get(i).and_then(|v| v.as_deref()) {
                        Some(val) => self.compile_node(val),
                        None => self.instructions.push(Inst::PUSH(boxed!(Value::NIL))),
                    }
                }
            }
        }

        let mut method_names = vec![];

        for node in functions {
            if let Node::FunctionDefinition {
                name: method_name,
                return_type,
                args,
                is_const,
                block,
            } = node
            {
                let method_str = method_name
                    .as_ref()
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                method_names.push(self.intern(&method_str));

                self.compile_function_def(
                    node.requires_scope(),
                    &None,
                    return_type,
                    args,
                    *is_const,
                    block,
                    true,
                );
            }
        }

        self.emit_load_const(Value::string(name));
        self.instructions.push(if constructor.is_some() {
            Inst::MAKE_CLASS_CONSTRUCTOR(boxed!(ClassLayout {
                field_names,
                method_names,
            }))
        } else {
            Inst::MAKE_CLASS(boxed!(ClassLayout {
                field_names,
                method_names,
            }))
        });

        if !is_lambda {
            self.emit_store_local(name, false);
        }
    }

    pub fn compile_class_init(&mut self, target: &Box<Node>, parameters: &Vec<Node>) {
        let spread = parameters.iter().any(|p| matches!(p, Node::Unpack(_)));
        if spread {
            self.instructions.push(Inst::BEGIN_SPREAD);
        }
        for i in parameters.iter().rev() {
            self.compile_node(i);
        }
        self.compile_node(&**target);
        if spread {
            self.instructions.push(Inst::END_SPREAD);
        }
        self.instructions
            .push(Inst::INIT_CLASS(parameters.len() as u16));
    }

    pub fn compile_namespace(&mut self, name: &String, items: &Vec<Node>, is_lambda: bool) {
        let mut fields = vec![];
        self.push_scope();

        // Predeclare scope members so they know about each other
        for i in items {
            let scope = self.scopes.last_mut().unwrap();
            match i {
                Node::LetStatement { patterns, .. } => {
                    for n in patterns.iter().flat_map(Pattern::names) {
                        scope.insert(n.to_string());
                    }
                }
                Node::FunctionDefinition { name, .. } => {
                    scope.insert(name.as_ref().unwrap().to_string());
                }
                Node::EnumDef { name, .. }
                | Node::StructDef { name, .. }
                | Node::ClassDef { name, .. }
                | Node::Namespace { name, .. } => {
                    scope.insert(name.to_string());
                }

                Node::Extern { functions, .. } => {
                    for f in functions {
                        scope.insert(f.alias.as_ref().unwrap_or(&f.name).to_string());
                    }
                }

                _ => {}
            }
        }

        for i in items {
            match i {
                Node::LetStatement {
                    patterns,
                    is_const,
                    values,
                } => {
                    for (idx, pattern) in patterns.iter().enumerate() {
                        match values.get(idx).and_then(|v| v.as_deref()) {
                            Some(v) => self.compile_node(v),
                            None => self.instructions.push(Inst::PUSH(boxed!(Value::NIL))),
                        }
                        self.compile_pattern(pattern, *is_const);

                        for name in pattern.names() {
                            fields.push((hash_u64!(&*name), *is_const));
                            self.emit_load_local(&name);
                        }
                    }
                }

                Node::FunctionDefinition {
                    name,
                    return_type,
                    args,
                    is_const,
                    block,
                } => {
                    let n = name.as_ref().unwrap();
                    fields.push((hash_u64!(n), *is_const));
                    self.compile_function_def(
                        true,
                        name,
                        return_type,
                        args,
                        *is_const,
                        block,
                        true,
                    );
                    self.instructions.push(Inst::DUP);
                    self.emit_store_local(n.as_str(), *is_const);
                }

                Node::ClassDef {
                    name,
                    let_statements,
                    functions,
                    constructor,
                    ..
                } => {
                    fields.push((hash_u64!(name), false));
                    self.compile_class_def(name, let_statements, functions, constructor, true);
                    self.instructions.push(Inst::DUP);
                    self.emit_store_local(name, false);
                }

                Node::Namespace { name, items } => {
                    fields.push((hash_u64!(name), false));
                    self.compile_namespace(name, items, true);
                    self.instructions.push(Inst::DUP);
                    self.emit_store_local(name, false);
                }

                Node::EnumDef { name, items } => {
                    fields.push((hash_u64!(name), false));
                    self.compile_enum_def(name, items, true, true);
                    self.instructions.push(Inst::DUP);
                    self.emit_store_local(name, false);
                }

                Node::StructDef { name, fields: sf } => {
                    fields.push((hash_u64!(name), false));
                    self.compile_struct_def(name, sf, true, true);
                    self.instructions.push(Inst::DUP);
                    self.emit_store_local(name, false);
                }

                Node::Extern { file, functions } => {
                    for f in functions {
                        fields.push((hash_u64!(f.alias.as_ref().unwrap_or(&f.name)), false));
                    }
                    self.compile_extern(file, functions, true);
                }

                other => panic!("Cannot compile namespace item {other:?}"),
            }
        }

        self.instructions.push(Inst::NAMESPACE(NamespaceLayout {
            name: name.into(),
            fields: fields.iter().rev().map(|x| *x).collect(),
        }));

        self.pop_scope();

        if !is_lambda {
            self.emit_store_local(name, false);
        }
    }

    fn compile_extern(&mut self, file: &str, functions: &[ExternFn], is_namespace_item: bool) {
        if functions.is_empty() {
            return;
        }

        let loader_name = format!("__extern_loader_{}", self.instructions.len());
        self.emit_load_local("Std");
        self.emit_get_prop(&Node::Symbol("FFI".to_string()), true);
        self.emit_get_prop(&Node::Symbol("load".to_string()), true);
        self.emit_store_local(&loader_name, true);
        self.instructions.push(Inst::TRY_POP);

        for func in functions {
            let sig = func.build_signature();

            self.emit_load_const(Value::string(&sig));
            self.emit_load_const(Value::string(&func.name));
            self.emit_load_const(Value::string(file));
            self.emit_load_local(&loader_name);

            self.instructions.push(Inst::CALL(3, false));

            if is_namespace_item {
                self.instructions.push(Inst::DUP);
            }
            self.emit_store_local(func.alias.as_ref().unwrap_or(&func.name), func.is_const);
            if !is_namespace_item {
                self.instructions.push(Inst::TRY_POP);
            }
        }
    }
}

#[macro_export]
macro_rules! patch {
    ($instructions:expr, $expr:expr) => {{
        $instructions.push(Inst::PATCH_ME($expr.into()));
        $instructions.len() - 1
    }};

    ($instructions:expr) => {{
        $instructions.push(Inst::PATCH_ME("".into()));
        $instructions.len() - 1
    }};
}

#[macro_export]
macro_rules! patch_execute {
    ($instructions:expr, $expr:literal, $new_expr:expr, $from:expr) => {
        for i in $from..$instructions.len() {
            if $instructions[i] == Inst::PATCH_ME($expr.into()) {
                $instructions[i] = $new_expr;
            }
        }
    };

    ($instructions:expr, $expr:literal, $new_expr:expr) => {
        for i in 0..$instructions.len() {
            if $instructions[i] == Inst::PATCH_ME($expr.into()) {
                $instructions[i] = $new_expr;
            }
        }
    };

    ($instructions:expr, $expr:expr, $new_expr:expr, $block_start:expr) => {
        for i in $block_start..$instructions.len() {
            if $instructions[i] == Inst::PATCH_ME($expr.into()) {
                $instructions[i] = $new_expr;
            }
        }
    };

    ($instructions:expr, $i:expr, $new_expr:expr) => {{
        $instructions[$i] = $new_expr;
    }};
}
