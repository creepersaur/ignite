use crate::{
    compiler::native_functions::NativeFunction,
    virtual_machine::{
        chunk::Chunk,
        inst::{ClosureLayout, Inst, NamespaceLayout},
        libs::{
            lib::Library,
            namespaces::{
                classes::{
                    directory::directory_lib::DirectoryLib, file::file_lib::FileLib,
                    foreign_function::foreign_fn_lib::ForeignFnLib,
                },
                ffi_lib::FFILIB,
                fs_lib::FSLib,
                io_lib::IOLib,
                json_lib::JSONLib,
                math_lib::MathLib,
                random_lib::RandomLib,
            },
            type_lib::TypeLib,
            types::{
                dict_lib::DictLib, enum_lib::EnumLib, list_lib::ListLib, string_lib::StringLib,
                tuple_lib::TupleLib, type_lib::TypeValue,
            },
        },
        modules::Module,
        namespaces::{namespace::TNamespace, standard_namespace::load_standard_namespace},
        types::{
            classes::{class::TClass, class_object::TClassObject},
            dict::TDict,
            enums::r#enum::TEnum,
            function::TFunction,
            list::TList,
            string::TString,
            r#struct::TStruct,
        },
        value::Value,
    },
};
use core::panic;
use lz4_flex::frame::{FrameDecoder, FrameEncoder};
use simply_colored::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    io::{BufRead, Read, Write},
    rc::Rc,
    sync::Arc,
};

const ORANGE: &str = "\x1b[38;2;255;150;60m";
const BLUE: &str = "\x1b[38;2;115;165;255m"; // #73a5ff
const PURPLE: &str = "\x1b[38;2;197;156;249m"; // #c59cf9
const GREEN: &str = "\x1b[38;2;62;198;140m"; // #3ec68c

pub struct CallFrame {
    scope_base: usize,
    return_addr: usize,
    stack_len: usize,
    args_count: usize,
    iter_base: usize,
    args_left: usize,
    upvalues: Vec<Rc<RefCell<HashMap<u64, (Value, bool)>>>>,
    module: Rc<RefCell<Module>>,
}

pub struct IteratorFrame {
    value: Value,
    idx: usize,
    end: usize,
}

pub struct ExecState {
    pub pos: usize,
    pub stack: Vec<Value>,
    pub call_stack: Vec<CallFrame>,
    pub locals: Vec<Rc<RefCell<HashMap<u64, (Value, bool)>>>>,
    pub iterators: Vec<IteratorFrame>,
    pub unpack_spreads: Vec<usize>,
}

impl ExecState {
    pub fn new(module: Rc<RefCell<Module>>) -> Self {
        Self {
            pos: 0,
            stack: Vec::with_capacity(600),
            call_stack: vec![CallFrame {
                scope_base: 0,
                return_addr: 0,
                stack_len: 0,
                args_count: 0,
                iter_base: 0,
                args_left: 0,
                upvalues: Vec::with_capacity(20),
                module,
            }],
            locals: vec![rc!(RefCell::new(HashMap::new()))],
            iterators: Vec::with_capacity(30),
            unpack_spreads: Vec::with_capacity(30),
        }
    }
}

pub struct VM {
    pub state: ExecState, // the running one, so hot-loop code stays `self.state.stack`
    pub parked: Vec<ExecState>, // suspended threads

    pub modules: HashMap<Rc<str>, Rc<RefCell<Module>>>,
    pub instructions: Arc<[Inst]>,

    pub constants: Vec<Value>,
    pub globals: Rc<RefCell<HashMap<u64, (Value, bool)>>>,
    pub libraries: HashMap<u64, Box<dyn Library>>,

    pub intern_table: HashMap<u64, Rc<str>>,
    pub expose_interns: bool,
    pub step_debug: bool,
    pub step_breakpoints: Vec<usize>,
}

// DEBUG
impl VM {
    pub fn format_inst(&self, idx: usize, inst: &Inst, depth: i32) -> String {
        let display = match inst {
            Inst::PUSH_SCOPE => Some(format!("PUSH_SCOPE  +(depth: ({depth}))")),
            Inst::POP_SCOPE => Some(format!("POP_SCOPE   -(depth: ({depth}))")),
            Inst::EXPORT(id) => Some(format!("EXPORT({})", self.lookup_intern(*id))),
            Inst::LOAD(id) => Some(format!("LOAD({})", self.lookup_intern(*id))),
            Inst::SET(id) => Some(format!("SET({})", self.lookup_intern(*id))),
            Inst::LOAD_LOCAL { id, depth } => Some(format!(
                "LOAD_LOCAL({}, depth: {})",
                self.lookup_intern(*id),
                depth
            )),
            Inst::LOAD_GLOBAL(id) => Some(format!("LOAD_GLOBAL({})", self.lookup_intern(*id))),
            Inst::STORE_LOCAL { id, depth } => Some(format!(
                "STORE_LOCAL({}, depth: {})",
                self.lookup_intern(*id),
                depth
            )),
            Inst::STORE_LOCAL_CONST { id, depth } => Some(format!(
                "STORE_LOCAL_CONST({}, depth: {})",
                self.lookup_intern(*id),
                depth
            )),
            Inst::STORE_GLOBAL(id) => Some(format!("STORE_GLOBAL({})", self.lookup_intern(*id))),
            Inst::STORE_GLOBAL_CONST(id) => {
                Some(format!("STORE_GLOBAL_CONST({})", self.lookup_intern(*id)))
            }
            Inst::SET_GLOBAL(id) => Some(format!("SET_GLOBAL({})", self.lookup_intern(*id))),
            Inst::SET_LOCAL { id, scope_idx } => Some(format!(
                "SET_LOCAL({}, depth: {scope_idx})",
                self.lookup_intern(*id)
            )),
            Inst::SET_UPVALUE { id, scope_idx } => Some(format!(
                "SET_UPVALUE({}, depth: {scope_idx})",
                self.lookup_intern(*id)
            )),
            Inst::LOAD_UPVALUE { id, scope_idx } => Some(format!(
                "LOAD_UPVALUE({}, depth: {})",
                self.lookup_intern(*id),
                scope_idx
            )),
            Inst::MAKE_CLOSURE(layout) => {
                let ClosureLayout { entry, captures } = &**layout;
                Some(format!(
                    "MAKE_CLOSURE(entry: {}, captures: {:?})",
                    entry, captures
                ))
            }
            Inst::GET_PROP_BY_ID(id, is_static) => Some(format!(
                "GET_PROP_BY_ID({}, static: {is_static})",
                self.lookup_intern(*id)
            )),
            Inst::SET_PROP_BY_ID(id, is_static) => Some(format!(
                "SET_PROP_BY_ID({}, static: {is_static})",
                self.lookup_intern(*id)
            )),
            Inst::STRUCT(fields) => Some(format!(
                "STRUCT({:?})",
                fields
                    .iter()
                    .map(|x| self.lookup_intern(*x))
                    .collect::<Vec<_>>()
            )),
            Inst::MAKE_CLASS { .. } => Some("MAKE_CLASS".into()),
            Inst::MAKE_CLASS_CONSTRUCTOR { .. } => Some("MAKE_CLASS".into()),
            _ => None,
        };

        let s = display.unwrap_or_else(|| format!("{inst:?}"));
        let mut parts = s.splitn(2, '(');
        let opcode = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");

        let color = if matches!(inst, Inst::EXIT | Inst::RETURN(..)) {
            RED
        } else if matches!(
            inst,
            Inst::LIST(_)
                | Inst::TUPLE(..)
                | Inst::DICT(..)
                | Inst::ENUM(..)
                | Inst::STRUCT(..)
                | Inst::RANGE_EXCLUSIVE
                | Inst::RANGE_INCLUSIVE
                | Inst::MAKE_CLASS { .. }
                | Inst::MAKE_CLASS_CONSTRUCTOR { .. }
                | Inst::MAKE_CLOSURE { .. }
        ) {
            GREEN
        } else if matches!(inst, Inst::IMPORT { .. } | Inst::EXPORT(..)) {
            MAGENTA
        } else if matches!(inst, Inst::NOP) {
            BLACK
        } else {
            BLUE
        };

        let border = if depth < 0 { RED } else { BLACK };
        let mut out = format!("{ORANGE}{idx:>3}{border} │ {color}{opcode}{RESET}");

        if !rest.is_empty() {
            let inner = rest.strip_suffix(')').unwrap_or(rest);
            out.push_str(&format!("{BLACK} │ {PURPLE}{inner}{RESET}"));
        }

        if let Inst::LOAD_CONST(x) = inst {
            if let Some(val) = self.constants.get(*x as usize) {
                out.push_str(&format!(" {BLACK}{val:?}{RESET}"));
            }
        }

        out
    }

    pub fn print_instructions(&self) {
        let mut depth: i32 = 0;

        let mut display_func = move |v: &Inst| {
            let display = match v {
                Inst::PUSH_SCOPE => {
                    depth += 1;
                    Some(format!("PUSH_SCOPE  +(depth: ({depth}))"))
                }
                Inst::POP_SCOPE => {
                    depth -= 1;
                    Some(format!("POP_SCOPE   -(depth: ({depth}))"))
                }

                Inst::EXPORT(id) => Some(format!("EXPORT({})", self.lookup_intern(*id))),

                Inst::LOAD(id) => Some(format!("LOAD({})", self.lookup_intern(*id))),
                Inst::SET(id) => Some(format!("SET({})", self.lookup_intern(*id))),
                Inst::LOAD_LOCAL { id, depth } => Some(format!(
                    "LOAD_LOCAL({}, depth: {})",
                    self.lookup_intern(*id),
                    depth
                )),
                Inst::LOAD_GLOBAL(id) => Some(format!("LOAD_GLOBAL({})", self.lookup_intern(*id))),
                Inst::STORE_LOCAL { id, depth } => Some(format!(
                    "STORE_LOCAL({}, depth: {})",
                    self.lookup_intern(*id),
                    depth
                )),
                Inst::STORE_LOCAL_CONST { id, depth } => Some(format!(
                    "STORE_LOCAL_CONST({}, depth: {})",
                    self.lookup_intern(*id),
                    depth
                )),
                Inst::STORE_GLOBAL(id) => {
                    Some(format!("STORE_GLOBAL({})", self.lookup_intern(*id)))
                }
                Inst::STORE_GLOBAL_CONST(id) => {
                    Some(format!("STORE_GLOBAL_CONST({})", self.lookup_intern(*id)))
                }
                Inst::SET_GLOBAL(id) => Some(format!("SET_GLOBAL({})", self.lookup_intern(*id))),
                Inst::SET_LOCAL { id, scope_idx } => Some(format!(
                    "SET_LOCAL({}, depth: {scope_idx})",
                    self.lookup_intern(*id)
                )),
                Inst::SET_UPVALUE { id, scope_idx } => Some(format!(
                    "SET_UPVALUE({}, depth: {scope_idx})",
                    self.lookup_intern(*id)
                )),
                Inst::LOAD_UPVALUE { id, scope_idx } => Some(format!(
                    "LOAD_UPVALUE({}, depth: {scope_idx})",
                    self.lookup_intern(*id),
                )),
                Inst::MAKE_CLOSURE(layout) => {
                    let ClosureLayout { entry, captures } = &**layout;
                    Some(format!(
                        "MAKE_CLOSURE(entry: {}, captures: {:?})",
                        entry, captures
                    ))
                }
                Inst::GET_PROP_BY_ID(id, is_static) => Some(format!(
                    "GET_PROP_BY_ID({}, static: {is_static})",
                    self.lookup_intern(*id)
                )),
                Inst::SET_PROP_BY_ID(id, is_static) => Some(format!(
                    "SET_PROP_BY_ID({}, static: {is_static})",
                    self.lookup_intern(*id)
                )),
                Inst::STRUCT(fields) => Some(format!(
                    "STRUCT({:?})",
                    fields
                        .iter()
                        .map(|x| self.lookup_intern(*x))
                        .collect::<Vec<_>>()
                )),
                Inst::MAKE_CLASS { .. } => Some(format!("MAKE_CLASS")),
                Inst::MAKE_CLASS_CONSTRUCTOR { .. } => Some(format!("MAKE_CLASS")),
                _ => None,
            };

            display
        };

        let (max_opcode_width, max_operand_width) = self
            .instructions
            .iter()
            .map(|v| {
                let display = display_func(v).unwrap_or(format!("{v:?}"));
                let mut parts = display.splitn(2, '(');

                let opcode_width = parts.next().unwrap().len();
                let operand_width = parts.next().map(|r| r.len().saturating_sub(1)).unwrap_or(0);

                (opcode_width, operand_width)
            })
            .fold((0, 0), |(max_op, max_arg), (op, arg)| {
                (max_op.max(op), max_arg.max(arg))
            });

        depth = 0;
        for (i, v) in self.instructions.iter().enumerate() {
            if let Inst::PUSH_SCOPE = v {
                depth += 1;
            } else if let Inst::POP_SCOPE = v {
                depth -= 1;
            }

            if let Inst::COMMENT(x) = v {
                println!("{BLACK}\t   --- {x} ---{RESET}",);
                continue;
            }

            let display = display_func(v);
            let s = match &display {
                Some(d) => d.clone(),
                None => format!("{:?}", v),
            };

            let mut parts = s.splitn(2, '(');

            let (opcode_width, operand_width) = (max_opcode_width, max_operand_width);
            let opcode = parts.next().unwrap();
            let opcode = format!("{opcode:<opcode_width$}");
            let opcode = opcode
                .replace("+", &format!("{GREEN}+{BLUE}"))
                .replace("-", &format!("{RED}-{BLUE}"));

            let rest = parts.next().map_or("", |r| r);

            let color = if matches!(v, Inst::EXIT | Inst::RETURN(..)) {
                RED
            } else if matches!(
                v,
                Inst::LIST(_)
                    | Inst::TUPLE(..)
                    | Inst::DICT(..)
                    | Inst::ENUM(..)
                    | Inst::STRUCT(..)
                    | Inst::RANGE_EXCLUSIVE
                    | Inst::RANGE_INCLUSIVE
                    | Inst::MAKE_CLASS { .. }
                    | Inst::MAKE_CLASS_CONSTRUCTOR { .. }
                    | Inst::MAKE_CLOSURE { .. }
            ) {
                GREEN
            } else if matches!(v, Inst::IMPORT { .. } | Inst::EXPORT(..)) {
                MAGENTA
            } else if matches!(v, Inst::NOP) {
                BLACK
            } else {
                BLUE
            };

            if depth < 0 {
                print!("{ORANGE}{i:>3}{RED} │ ");
            } else {
                print!("{ORANGE}{i:>3}{BLACK} │ ");
            }

            if rest.is_empty() {
                print!(
                    "{color}{opcode:<opcode_width$}{BLACK} │ {:<operand_width$} │ {RESET}",
                    ""
                );
            } else {
                let s = &rest[0..rest.len() - 1];

                if let Some((typename, rest)) = s.split_once('(') {
                    let contents = &rest[..rest.len() - 1];

                    print!("{color}{opcode:<opcode_width$}{BLACK} │ ",);

                    let plain_len = typename.len() + contents.len() + 2;
                    let padding = operand_width.saturating_sub(plain_len);

                    print!(
                        "{DIM_BLACK}{typename}{RESET}({GREEN}{contents}{RESET}){}{BLACK} │ {RESET}",
                        " ".repeat(padding)
                    );
                } else if let Some((typename, rest)) = s.split_once('[') {
                    let contents = &rest[..rest.len() - 1];

                    print!("{color}{opcode:<opcode_width$}{BLACK} │ ",);

                    let plain_len = typename.len() + contents.len() + 2;
                    let padding = operand_width.saturating_sub(plain_len);

                    print!(
                        "{DIM_BLACK}{typename}{RESET}[{GREEN}{contents}{RESET}]{}{BLACK} │ {RESET}",
                        " ".repeat(padding)
                    );
                } else {
                    print!(
                        "{color}{opcode:<opcode_width$}{BLACK} │ {PURPLE}{:<operand_width$}{BLACK} │ {RESET}",
                        &rest[0..rest.len() - 1]
                    );
                }
            }

            if let Inst::LOAD_CONST(x) = v {
                print!("{BLACK}{:?}{RESET}", self.constants[*x as usize]);
            }
            println!();
        }
    }
}

#[allow(unused)]
impl VM {
    pub fn new(first_module: Rc<RefCell<Module>>, step_debug: bool) -> Self {
        Self {
            state: ExecState::new(first_module.clone()),
            parked: Vec::new(),

            modules: HashMap::new(),
            instructions: Arc::from(vec![]),
            constants: Vec::with_capacity(150),
            globals: first_module.borrow().globals.clone(),
            libraries: Self::initialize_libs(),

            intern_table: HashMap::new(),
            expose_interns: true,
            step_breakpoints: vec![],
            step_debug,
        }
    }

    pub fn initialize_globals() -> HashMap<u64, (Value, bool)> {
        let mut globals = HashMap::new();
        globals.insert(hash_u64!("Std"), (load_standard_namespace(), true));

        // Global Builtins
        globals.insert(
            hash_u64!("println"),
            (lib_function!("IO", "write_line"), false),
        );
        globals.insert(hash_u64!("print"), (lib_function!("IO", "write"), false));
        globals.insert(
            hash_u64!("typeof"),
            (lib_function!("type", "typeof"), false),
        );
        globals.insert(
            hash_u64!("baseof"),
            (lib_function!("type", "baseof"), false),
        );
        globals.insert(
            hash_u64!("assert"),
            (lib_function!("type", "assert"), false),
        );

        return globals;
    }

    pub fn initialize_libs() -> HashMap<u64, Box<dyn Library>> {
        let mut libs: HashMap<_, Box<dyn Library>> = HashMap::new();

        // primitive types
        libs.insert(hash_u64!("type"), boxed!(TypeLib));
        libs.insert(hash_u64!("string"), boxed!(StringLib));
        libs.insert(hash_u64!("list"), boxed!(ListLib));
        libs.insert(hash_u64!("tuple"), boxed!(TupleLib));
        libs.insert(hash_u64!("dict"), boxed!(DictLib));
        libs.insert(hash_u64!("enum"), boxed!(EnumLib));

        // Other types
        libs.insert(hash_u64!("File"), boxed!(FileLib));
        libs.insert(hash_u64!("Directory"), boxed!(DirectoryLib));
        libs.insert(hash_u64!("ForeignFn"), boxed!(ForeignFnLib));

        // namespaces
        libs.insert(hash_u64!("Math"), boxed!(MathLib));
        libs.insert(hash_u64!("IO"), boxed!(IOLib));
        libs.insert(hash_u64!("FS"), boxed!(FSLib));
        libs.insert(hash_u64!("Random"), boxed!(RandomLib));
        libs.insert(hash_u64!("FFI"), boxed!(FFILIB));
        libs.insert(hash_u64!("JSON"), boxed!(JSONLib));

        libs
    }

    pub fn advance(&mut self) {
        self.state.pos += 1;
    }

    // pub fn push_inst(&mut self, instruction: Inst) {
    //     self.instructions.push(instruction);
    // }

    #[inline]
    pub fn pop(&mut self) -> Value {
        self.state.stack.pop().unwrap_or_else(|| {
            panic!(
                "VM stack underflow: stack_len={}, frame_depth={}, pos={}",
                self.state.stack.len(),
                self.state.call_stack.len(), // or your frame stack field
                self.state.pos,
            );
        })
    }

    #[inline]
    pub fn pop_or_nil(&mut self) -> Value {
        return self.state.stack.pop().unwrap_or(Value::NIL);
    }

    #[inline]
    pub fn pop_two(&mut self) -> (Value, Value) {
        let right = self
            .state
            .stack
            .pop()
            .expect("Stack underflow: missing right operand");
        let left = self
            .state
            .stack
            .pop()
            .expect("Stack underflow: missing left operand");

        (left, right)
    }

    #[allow(unused)]
    pub fn push_constants(&mut self, constants: Vec<Value>) {
        self.constants.extend(constants);
    }

    fn argc(&mut self, n: u16) -> u16 {
        if n != u16::MAX {
            return n;
        }
        let start = self
            .state
            .unpack_spreads
            .pop()
            .expect("missing BEGIN_SPREAD");
        (self.state.stack.len() - start) as u16
    }

    pub fn call_function(&mut self, f: &Box<TFunction>, mut args_count: u16) {
        let stack_len = self.state.stack.len();

        let stack_start = stack_len - args_count as usize;
        if let Some(ref target) = f.target {
            self.state.stack.push(target.as_ref().clone());
            args_count += 1;
        }

        if let Some((library, method)) = f.handler {
            if let Some(ref this) = f.this {
                self.state.stack.push(*this.clone());
                args_count += 1;
            }
            let stack_start = self.state.stack.len() - args_count as usize;
            let mut args = self.state.stack.split_off(stack_start);
            args.reverse();

            if let Some(lib) = self.libraries.get(&library) {
                if let Some(func) = lib.get_function(method) {
                    let value = func(self, args);
                    self.state.stack.push(value);
                } else {
                    panic!(
                        "Unknown function `{}` on lib `{}`",
                        self.lookup_intern(method),
                        lib.get_name()
                    )
                }
            } else {
                panic!(
                    "Library not found for handler key: {} (method: {})",
                    library,
                    self.lookup_intern(method)
                );
            }
        } else {
            let module = f.module.as_ref().unwrap();
            self.instructions = module.borrow().instructions.clone();
            self.globals = module.borrow().globals.clone();

            self.state.call_stack.push(CallFrame {
                scope_base: self.state.locals.len(),
                return_addr: self.state.pos,
                stack_len: self.state.stack.len(),
                iter_base: self.state.iterators.len(),
                args_count: args_count as usize,
                args_left: args_count as usize,
                upvalues: f.upvalues.clone(),
                module: module.clone(),
            });
            self.state.pos = f.entry;
        }
    }

    pub fn fast_call(&mut self, func: NativeFunction, args_count: u16) -> Value {
        let stack_len = self.state.stack.len();
        let stack_start = stack_len - args_count as usize;
        let args = &mut self.state.stack[stack_start..];

        // Stuff that needs `__tostring__` go in here ;-;
        'requires_tostring: {
            if args.iter().any(|x| {
                if let Value::ClassObject(obj) = x
                    && obj
                        .base
                        .borrow()
                        .functions
                        .borrow()
                        .contains_key(&hash_u64!("__tostring__"))
                {
                    true
                } else {
                    false
                }
            }) {
                let value = match func {
                    NativeFunction::Print => {
                        let args = args.into();
                        IOLib::write(self, args)
                    }
                    NativeFunction::Println => {
                        let args = args.into();
                        IOLib::write_line(self, args)
                    }

                    _ => {
                        break 'requires_tostring;
                    }
                };

                self.state.stack.truncate(stack_len - args_count as usize);

                return value;
            }
        }

        let value = match func {
            NativeFunction::Print => IOLib::write_fast(args),
            NativeFunction::Println => IOLib::write_line_fast(args),
            NativeFunction::Typeof => TypeLib::typeof_fast(args),
            NativeFunction::Baseof => TypeLib::baseof_fast(args),
            NativeFunction::Assert => TypeLib::assert_fast(args),

            _ => panic!("Unknown fast_call function: {func:?}"),
        };

        self.state.stack.truncate(stack_len - args_count as usize);

        value
    }

    pub fn handle_operator_overload(
        &mut self,
        handled: &mut bool,
        a: &Value,
        b: &Value,
        function: u64,
        reflected_function: u64,
    ) {
        if let Value::ClassObject(obj) = a {
            if let Some(Value::Function(func)) =
                obj.base.borrow().functions.borrow().get(&function).cloned()
            {
                *handled = true;
                self.state.stack.push(b.clone());
                self.state.stack.push(a.clone());

                self.call_function(&func, 2);
                self.run(false, true);
            }
        }

        if !*handled && let Value::ClassObject(obj) = b {
            if let Some(Value::Function(func)) = obj
                .base
                .borrow()
                .functions
                .borrow()
                .get(&reflected_function)
                .cloned()
            {
                *handled = true;
                self.state.stack.push(a.clone());
                self.state.stack.push(b.clone());

                self.call_function(&func, 2);
                self.run(false, true);
            }
        }
    }

    pub fn lookup_intern(&self, id: u64) -> Rc<str> {
        if !self.expose_interns {
            return rc_str!("<unknown>");
        }
        self.intern_table
            .get(&id)
            .unwrap_or(&rc_str!("<unknown>"))
            .clone()
    }
}

// BYTECODE
const MAGIC: &[u8; 4] = b"MYVM";

impl VM {
    pub fn read_bytecode_file(&mut self, path: &str) {
        let file = std::fs::read(path).unwrap();

        assert!(&file[0..4] == b"MYVM");

        let _version = file[4];
        let compressed = file[5] != 0;

        let payload = &file[6..];

        let decoded_bytes = if compressed {
            let mut decoder = FrameDecoder::new(payload);
            let mut out = vec![];
            decoder
                .read_to_end(&mut out)
                .expect("Could not decode compressed bytecode");
            out
        } else {
            payload.to_vec()
        };

        let config = bincode::config::standard().with_variable_int_encoding();
        let decoded: (Chunk, _) = bincode::decode_from_slice(&decoded_bytes, config).unwrap();

        self.constants = decoded.0.constants;
        self.instructions = Arc::from(decoded.0.instructions);
    }

    pub fn write_bytecode_file(&mut self, path: &str, force_compress: bool) {
        let chunk = Chunk::new(self.constants.clone(), self.instructions.clone());
        let config = bincode::config::standard().with_variable_int_encoding();
        let encoded = bincode::encode_to_vec(chunk, config).unwrap();
        let compressed = FrameEncoder::new(encoded.clone()).finish().unwrap();

        let use_compression = compressed.len() < encoded.len() || force_compress;
        let data = if use_compression { compressed } else { encoded };

        let mut file = vec![];
        file.extend_from_slice(MAGIC);
        file.push(1);
        file.push(use_compression as u8);
        file.extend(data);

        std::fs::write(path, file).unwrap();
    }
}

// MULTITHREADING
impl VM {
    pub fn spawn(&mut self, module: Rc<RefCell<Module>>) -> usize {
        self.parked.push(ExecState::new(module));
        self.parked.len() - 1
    }

    pub fn switch_to(&mut self, id: usize, code: &mut Arc<[Inst]>) {
        std::mem::swap(&mut self.state, &mut self.parked[id]);

        let module = self.state.call_stack.last().unwrap().module.clone();
        self.instructions = module.borrow().instructions.clone();
        self.globals = module.borrow().globals.clone();

        *code = self.instructions.clone();
    }
}

// RUNNING
impl VM {
    pub fn pre_run_pass(&mut self) {
        self.fold_constants();
    }

    pub fn fold_constants(&mut self) {
        let folded: Vec<Inst> = self
            .instructions
            .iter()
            .map(|i| match i {
                Inst::LOAD_CONST(idx) => Inst::PUSH(boxed!(self.constants[*idx as usize].clone())),
                other => other.clone(),
            })
            .collect();
        self.instructions = Arc::from(folded);
    }

    #[inline(always)]
    pub fn reset(&mut self, hard: bool) {
        self.state.stack.clear();
        self.state.iterators.clear();
        self.state.call_stack.truncate(1);
        self.state.locals.truncate(1);
        self.state.locals[0].borrow_mut().clear();
        if hard {
            *self.globals.borrow_mut() = Self::initialize_globals();
        }

        self.state.pos = 0;
    }

    pub fn current_frame_mut(&mut self) -> &mut CallFrame {
        self.state
            .call_stack
            .last_mut()
            .expect("No CallFrames in call stack")
    }

    pub fn run(&mut self, debug: bool, stop_at_return: bool) {
        let entry_depth = self.state.call_stack.len();
        let mut code = self.instructions.clone();

        while self.state.pos < code.len() {
            if debug {
                println!("{BLACK}{} ...{RESET}", self.state.pos);
            }
            let current = &code[self.state.pos];

            if debug {
                println!("{BLACK}{} ...{RESET}", self.state.pos);
            }

            if (self.step_debug || !self.step_breakpoints.is_empty())
                && !matches!(current, Inst::COMMENT(_))
            {
                let depth = (self.state.locals.len() as i32) - 1;
                println!("{}", self.format_inst(self.state.pos, &current, depth));
            }

            match current {
                Inst::EXIT => return,
                Inst::NOP => {}
                Inst::COMMENT(_) => {}
                Inst::TO_STRING => {
                    let mut s = self.pop();
                    let method = if let Value::ClassObject(obj) = &s {
                        obj.base
                            .borrow()
                            .functions
                            .borrow()
                            .get(&hash_u64!("__tostring__"))
                            .cloned()
                    } else {
                        None
                    };

                    if let Some(Value::Function(f)) = method {
                        self.state.stack.push(s);
                        self.call_function(&f, 1);
                        if f.handler.is_none() {
                            self.run(false, true);
                        }
                        s = self.pop();
                    }

                    self.state.stack.push(Value::string(s));
                }
                Inst::POP => {
                    self.pop();
                }
                Inst::TRY_POP => {
                    self.state.stack.pop();
                }
                Inst::DEFAULT => {
                    let default_value = self.pop();
                    let frame = self.current_frame_mut();

                    let given_value = if frame.args_left > 0 {
                        frame.args_left -= 1;
                        self.pop()
                    } else {
                        Value::NIL
                    };

                    self.state.stack.push(if let Value::NIL = given_value {
                        default_value
                    } else {
                        given_value
                    });
                }
                Inst::DEFAULT_NIL => {
                    let frame = self.current_frame_mut();

                    let value = if frame.args_left > 0 {
                        frame.args_left -= 1;
                        self.pop()
                    } else {
                        Value::NIL
                    };

                    self.state.stack.push(value);
                }

                Inst::PUSH(value) => self.state.stack.push(value.as_ref().clone()),
                Inst::PUSH_TYPE(t) => self.state.stack.push(Value::Type(*t)),
                Inst::PUSH_NIL => self.state.stack.push(Value::NIL),
                Inst::PUSH_TRUE => self.state.stack.push(Value::Bool(true)),
                Inst::PUSH_FALSE => self.state.stack.push(Value::Bool(false)),
                Inst::PUSH_0 => self.state.stack.push(Value::Number(0.0)),
                Inst::PUSH_1 => self.state.stack.push(Value::Number(1.0)),

                Inst::DUP => self.state.stack.push(
                    self.state
                        .stack
                        .last()
                        .expect("Cannot DUP, stack underflow.")
                        .clone(),
                ),
                Inst::DUP_N(n) => {
                    let value = self.pop();
                    self.state.stack.push(value.clone());

                    self.state.stack.reserve(*n as usize);
                    for _ in 0..*n {
                        self.state.stack.push(value.clone());
                    }
                }
                Inst::SWAP => {
                    let n = self.state.stack.len();
                    if n < 2 {
                        panic!(
                            "Cannot SWAP: stack has fewer than 2 elements (len={n}) at pos {}",
                            self.state.pos
                        );
                    }
                    self.state.stack.swap(n - 1, n - 2);
                }
                Inst::ROT3 => {
                    let n = self.state.stack.len();
                    self.state.stack.swap(n - 2, n - 1);
                    self.state.stack.swap(n - 3, n - 2);
                }

                // Collections
                Inst::LIST(length) => {
                    let values = (0..*length).map(|_| self.pop()).collect();
                    self.state
                        .stack
                        .push(Value::List(TList::new(rc!(RefCell::new(values)))));
                }
                Inst::TUPLE(length) => {
                    let values = (0..*length).map(|_| self.pop()).collect();
                    self.state
                        .stack
                        .push(Value::Tuple(TList::new_tuple(rc!(RefCell::new(values)))));
                }
                Inst::DICT(length) => {
                    let values = (0..*length).map(|_| self.pop_two()).collect();
                    self.state
                        .stack
                        .push(Value::Dict(TDict::new(rc!(RefCell::new(values)))));
                }
                Inst::ENUM(name_vec) => {
                    let name = self.pop();
                    let map = name_vec
                        .iter()
                        .rev()
                        .map(|x| {
                            (
                                hash_u64!(x.as_str(&mut [0; 4])),
                                (rc_str!(x.as_str(&mut [0; 4])), self.pop()),
                            )
                        })
                        .collect::<HashMap<_, _>>();

                    self.state.stack.push(Value::Enum(TEnum::new(
                        rc_str!(name.as_str(&mut [0; 4])),
                        rc!(map),
                    )));
                }
                Inst::STRUCT(field_names) => {
                    let base_value = self.pop();
                    let base = if let Value::StructDef(base) = base_value {
                        base
                    } else {
                        panic!("Can only intialize struct definitions")
                    };

                    let values = rc!(RefCell::new(
                        field_names
                            .iter()
                            .map(|x| (*x, self.pop()))
                            .collect::<HashMap<_, _>>()
                    ));

                    for (name, value) in values.borrow().iter() {
                        if let Some((v_type, _)) = base.fields.get(name) {
                            if !value.type_matches(v_type) {
                                panic!(
                                    "Field '{}' expects type `{v_type}`, got `{}`.",
                                    self.lookup_intern(*name),
                                    value.get_type()
                                )
                            }
                        } else {
                            panic!(
                                "Tried setting unknown field `{}` on struct of base {}",
                                self.lookup_intern(*name),
                                base.name
                            );
                        }
                    }

                    self.state
                        .stack
                        .push(Value::Struct(TStruct::new(base, values)));
                }
                Inst::MAKE_CLASS(layout) => {
                    let name = self.pop();
                    let mut functions_map = HashMap::new();
                    for method_name in layout.method_names.iter().rev() {
                        let closure = self.pop();
                        functions_map.insert(*method_name, closure);
                    }

                    let mut values_map = HashMap::new();
                    for (field_name, is_const) in layout.field_names.iter().rev() {
                        let default_val = self.pop();
                        values_map.insert(*field_name, (default_val, *is_const));
                    }

                    self.state
                        .stack
                        .push(Value::Class(rc!(RefCell::new(TClass::new(
                            Rc::from(name.as_str(&mut [0; 4])),
                            rc!(RefCell::new(values_map)),
                            rc!(RefCell::new(functions_map)),
                            None,
                        )))));
                }
                Inst::MAKE_CLASS_CONSTRUCTOR(layout) => {
                    let name = self.pop();
                    let mut functions_map = HashMap::new();
                    for method_name in layout.method_names.iter().rev() {
                        let closure = self.pop();
                        functions_map.insert(*method_name, closure);
                    }

                    let mut values_map = HashMap::new();
                    for (field_name, is_const) in layout.field_names.iter().rev() {
                        let default_val = self.pop();
                        values_map.insert(*field_name, (default_val, *is_const));
                    }

                    let constructor = Some(boxed!(self.pop()));

                    self.state
                        .stack
                        .push(Value::Class(rc!(RefCell::new(TClass::new(
                            rc_str!(name.as_str(&mut [0; 4])),
                            rc!(RefCell::new(values_map)),
                            rc!(RefCell::new(functions_map)),
                            constructor,
                        )))));
                }
                Inst::INIT_CLASS(args) => {
                    let target = self.pop();

                    if let Value::Class(c) = target {
                        let obj = Value::ClassObject(TClassObject::new(c.clone()));

                        if let Some(constructor) = &c.borrow().constructor {
                            if let Value::Function(f) = constructor.as_ref().clone() {
                                self.state.stack.push(obj.clone());
                                self.call_function(&f, args + 1);
                                self.run(false, true);
                                self.pop();
                            }
                        }

                        self.state.stack.push(obj);
                    } else if let Value::StructDef(_) = target {
                        panic!(
                            "`new ...()` can only be used to construct classes.
Use braces `new ...{{}}` to initialize a struct. Got {}",
                            target.get_type()
                        )
                    } else {
                        panic!(
                            "`new ...()` can only be used to construct classes. Got {}",
                            target.get_type()
                        )
                    }
                }

                Inst::RANGE_INCLUSIVE => {
                    let step = self.pop();
                    let end = self.pop();
                    let start = self.pop();

                    self.state.stack.push(Value::Range {
                        start: boxed!(start),
                        end: boxed!(end),
                        step: boxed!(step),
                        inclusive: true,
                    });
                }
                Inst::RANGE_EXCLUSIVE => {
                    let step = self.pop();
                    let end = self.pop();
                    let start = self.pop();

                    self.state.stack.push(Value::Range {
                        start: boxed!(start),
                        end: boxed!(end),
                        step: boxed!(step),
                        inclusive: false,
                    });
                }

                Inst::ADD => {
                    let (a, b) = &self.pop_two();
                    let mut handled = false;

                    self.handle_operator_overload(
                        &mut handled,
                        a,
                        b,
                        hash_u64!("__add__"),
                        hash_u64!("__radd__"),
                    );

                    if !handled {
                        match (a, b) {
                            (Value::Number(a), Value::Number(b)) => {
                                self.state.stack.push(Value::Number(a + b))
                            }
                            (Value::Number(a), Value::Bool(b)) => {
                                self.state.stack.push(Value::Number(*a + *b as i32 as f64))
                            }
                            (Value::Bool(b), Value::Number(a)) => {
                                self.state.stack.push(Value::Number(*a + *b as i32 as f64))
                            }
                            (Value::String(a), Value::String(b)) => {
                                self.state.stack.push(Value::String(TString::new(format!(
                                    "{}{}",
                                    a.to_string(),
                                    b.to_string()
                                ))))
                            }
                            (Value::String(a), Value::Char(b)) => self.state.stack.push(
                                Value::String(TString::new(format!("{}{}", a.to_string(), b))),
                            ),
                            (Value::Char(a), Value::String(b)) => self.state.stack.push(
                                Value::String(TString::new(format!("{}{}", a, b.to_string()))),
                            ),

                            (a, b) => panic!("Cannot add {} and {}", a.get_type(), b.get_type()),
                        }
                    }
                }
                Inst::SUB => {
                    let (a, b) = &self.pop_two();
                    let mut handled = false;

                    self.handle_operator_overload(
                        &mut handled,
                        a,
                        b,
                        hash_u64!("__sub__"),
                        hash_u64!("__rsub__"),
                    );

                    if !handled {
                        if let (Value::Number(a), Value::Number(b)) = (a, b) {
                            self.state.stack.push(Value::Number(a - b));
                        } else {
                            panic!("Cannot subtract {} by {}", a.get_type(), b.get_type());
                        }
                    }
                }
                Inst::MUL => {
                    let (a, b) = &self.pop_two();
                    let mut handled = false;

                    self.handle_operator_overload(
                        &mut handled,
                        a,
                        b,
                        hash_u64!("__mul__"),
                        hash_u64!("__rmul__"),
                    );

                    if !handled {
                        if let (Value::Number(a), Value::Number(b)) = (a, b) {
                            self.state.stack.push(Value::Number(a * b));
                        } else if let (Value::String(a), Value::Number(b)) = (a, b) {
                            self.state
                                .stack
                                .push(Value::String(TString::new(a.0.repeat(*b as usize))));
                        } else if let (Value::Number(a), Value::String(b)) = (a, b) {
                            self.state
                                .stack
                                .push(Value::String(TString::new(b.0.repeat(*a as usize))));
                        } else if let (Value::List(list), Value::Number(count)) = (a, b) {
                            let values = list.values.borrow();
                            let repeated: Vec<_> = values
                                .iter()
                                .cycle()
                                .take(values.len() * (*count as usize))
                                .cloned()
                                .collect();
                            self.state.stack.push(Value::List(repeated.into()));
                        } else if let (Value::Number(count), Value::List(list)) = (a, b) {
                            let values = list.values.borrow();
                            let repeated: Vec<_> = values
                                .iter()
                                .cycle()
                                .take(values.len() * (*count as usize))
                                .cloned()
                                .collect();
                            self.state.stack.push(Value::List(repeated.into()));
                        } else {
                            panic!("Cannot multiply `{}` with `{}`", a.get_type(), b.get_type());
                        }
                    }
                }
                Inst::DIV => {
                    let (a, b) = &self.pop_two();
                    let mut handled = false;

                    self.handle_operator_overload(
                        &mut handled,
                        a,
                        b,
                        hash_u64!("__div__"),
                        hash_u64!("__rdiv__"),
                    );

                    if !handled {
                        if let (Value::Number(a), Value::Number(b)) = (a, b) {
                            if *b == 0.0 {
                                panic!("Cannot divide by Zero");
                            } else {
                                self.state.stack.push(Value::Number(a / b));
                            }
                        } else {
                            panic!("Cannot divide `{}` by `{}`", a.get_type(), b.get_type());
                        }
                    }
                }
                Inst::POW => {
                    let (a, b) = &self.pop_two();
                    let mut handled = false;

                    self.handle_operator_overload(
                        &mut handled,
                        a,
                        b,
                        hash_u64!("__pow__"),
                        hash_u64!("__rpow__"),
                    );

                    if !handled {
                        if let (Value::Number(a), Value::Number(b)) = (a, b) {
                            self.state.stack.push(Value::Number(a.powf(*b)));
                        } else {
                            panic!("Cannot POW `{}` and `{}`", a.get_type(), b.get_type());
                        }
                    }
                }
                Inst::MOD => {
                    let (a, b) = &self.pop_two();
                    let mut handled = false;

                    self.handle_operator_overload(
                        &mut handled,
                        a,
                        b,
                        hash_u64!("__mod__"),
                        hash_u64!("__rmod__"),
                    );

                    if !handled {
                        if let (Value::Number(a), Value::Number(b)) = (a, b) {
                            self.state.stack.push(Value::Number(a.rem_euclid(*b)));
                        } else {
                            panic!("Cannot MOD `{}` and `{}`", a.get_type(), b.get_type());
                        }
                    }
                }

                Inst::NEG => {
                    let num = self.pop().as_number("arithmetic (negation)");
                    self.state.stack.push(Value::Number(-num));
                }
                Inst::POS => {
                    let num = self.pop().as_number("arithmetic (positation)");
                    self.state.stack.push(Value::Number(num));
                }

                Inst::EQ => {
                    let result = match self.pop_two() {
                        (Value::NIL, Value::NIL) => true,
                        (Value::Number(x), Value::Number(y)) => x == y,
                        (Value::Bool(x), Value::Bool(y)) => x == y,
                        (Value::Char(x), Value::Char(y)) => x == y,

                        (Value::String(x), Value::String(y)) => {
                            Rc::ptr_eq(&x.0, &y.0) || *x.0 == *y.0
                        }

                        (Value::Char(x), Value::String(y)) => x.to_string() == *y.0,
                        (Value::String(y), Value::Char(x)) => x.to_string() == *y.0,

                        (a, b) => a == b,
                    };

                    self.state.stack.push(Value::Bool(result));
                }
                Inst::NEQ => {
                    let result = match self.pop_two() {
                        (Value::NIL, Value::NIL) => false,
                        (Value::Number(x), Value::Number(y)) => x != y,
                        (Value::Bool(x), Value::Bool(y)) => x != y,
                        (Value::Char(x), Value::Char(y)) => x != y,

                        (Value::String(x), Value::String(y)) => *x.0 != *y.0,

                        (Value::Char(x), Value::String(y)) => x.to_string() != *y.0,
                        (Value::String(y), Value::Char(x)) => x.to_string() != *y.0,

                        (a, b) => a != b,
                    };

                    self.state.stack.push(Value::Bool(result));
                }
                Inst::GT => {
                    if let (Value::Number(a), Value::Number(b)) = self.pop_two() {
                        self.state.stack.push(Value::Bool(a > b));
                    } else {
                        panic!("GT expects numbers");
                    }
                }
                Inst::LT => {
                    let (a, b) = self.pop_two();
                    if let (Value::Number(a), Value::Number(b)) = (&a, &b) {
                        self.state.stack.push(Value::Bool(a < b));
                    } else {
                        panic!("LT expects numbers, got {a:?} and {b:?}");
                    }
                }
                Inst::GE => {
                    if let (Value::Number(a), Value::Number(b)) = self.pop_two() {
                        self.state.stack.push(Value::Bool(a >= b));
                    } else {
                        panic!("GE expects numbers");
                    }
                }
                Inst::LE => {
                    if let (Value::Number(a), Value::Number(b)) = self.pop_two() {
                        self.state.stack.push(Value::Bool(a <= b));
                    } else {
                        panic!("LE expects numbers");
                    }
                }
                Inst::AND => {
                    let (a, b) = self.pop_two();

                    self.state
                        .stack
                        .push(Value::Bool(a.is_truthy() && b.is_truthy()));
                }
                Inst::OR => {
                    let (a, b) = self.pop_two();

                    self.state
                        .stack
                        .push(Value::Bool(a.is_truthy() || b.is_truthy()));
                }
                Inst::NOT => {
                    let res = self.pop().is_truthy();
                    self.state.stack.push(Value::Bool(!res));
                }
                Inst::IS_INSTANCE_OF => {
                    let result = match self.pop_two() {
                        (Value::NIL, Value::NIL) => true,
                        (Value::Number(_), Value::Type(TypeValue::Number)) => true,

                        (Value::Class(x), Value::Class(y)) => x == y,
                        (Value::ClassObject(x), Value::Class(y)) => x.base == y,

                        (Value::StructDef(x), Value::StructDef(y)) => x == y,
                        (Value::Struct(x), Value::StructDef(y)) => x.base == y,

                        _ => false,
                    };

                    self.state.stack.push(Value::Bool(result));
                }

                Inst::LOAD_CONST(id) => self.state.stack.push(self.constants[*id as usize].clone()),
                Inst::STORE_GLOBAL(id) => {
                    let id = id;
                    let value = self.pop();
                    self.globals.borrow_mut().insert(*id, (value, false));
                }
                Inst::STORE_GLOBAL_CONST(id) => {
                    let id = id;
                    let value = self.pop();
                    self.globals.borrow_mut().insert(*id, (value, true));
                }
                Inst::LOAD_GLOBAL(id) => {
                    let found = self.globals.borrow().get(id).map(|(v, _)| v.clone());

                    let found = found.or_else(|| {
                        let base = self.state.call_stack.last().map_or(0, |f| f.scope_base);
                        self.state.locals[base..]
                            .iter()
                            .rev()
                            .find_map(|s| s.borrow().get(id).map(|(v, _)| v.clone()))
                    });

                    match found {
                        Some(v) => self.state.stack.push(v),
                        None => panic!("Global `{}` doesn't exist.", self.lookup_intern(*id)),
                    }
                }

                Inst::PUSH_SCOPE => self.state.locals.push(rc!(RefCell::new(HashMap::new()))),
                Inst::POP_SCOPE => {
                    self.state.locals.pop();
                }
                Inst::STORE_LOCAL { id, depth } => {
                    if let Some(current_frame) = self.state.call_stack.last() {
                        let id = id;
                        let depth = current_frame.scope_base + *depth as usize;
                        let value = self.pop();
                        self.state.locals[depth]
                            .borrow_mut()
                            .insert(*id, (value, false));
                    } else {
                        panic!("Too little CallFrames in call_stack (STORE_LOCAL)")
                    }
                }
                Inst::LOAD_LOCAL { id, depth } => {
                    if let Some(current_frame) = self.state.call_stack.last() {
                        if let Some((val, _)) = self.state.locals
                            [current_frame.scope_base + *depth as usize]
                            .borrow()
                            .get(&id)
                        {
                            self.state.stack.push(val.clone());
                        } else {
                            panic!(
                                "Unknown local variable at depth {}: {}",
                                current_frame.scope_base + *depth as usize,
                                self.lookup_intern(*id)
                            );
                        }
                    } else {
                        panic!("Too little CallFrames in call_stack (LOAD_LOCAL)")
                    }
                }
                Inst::STORE_LOCAL_CONST { id, depth } => {
                    if let Some(current_frame) = self.state.call_stack.last() {
                        let id = id;
                        let depth = current_frame.scope_base + *depth as usize;
                        let value = self.pop();
                        self.state.locals[depth]
                            .borrow_mut()
                            .insert(*id, (value, true));
                    } else {
                        panic!("Too little CallFrames in call_stack (LOAD_LOCAL)")
                    }
                }

                Inst::LOAD(name) => {
                    let mut found = None;

                    for scope in self.state.locals.iter().rev() {
                        if let Some(val) = scope.borrow().get(&name) {
                            found = Some(val.clone());
                            break;
                        }
                    }

                    if let Some((val, _)) = found {
                        self.state.stack.push(val);
                    } else if let Some((val, _)) = self.globals.borrow_mut().get(&name) {
                        self.state.stack.push(val.clone());
                    } else {
                        panic!(
                            "Unknown local/global variable: {}",
                            self.lookup_intern(*name)
                        );
                    }
                }
                Inst::SET(id) => {
                    let new_value = self.pop();

                    'set: {
                        for scope in self.state.locals.iter().rev() {
                            if let Some((value, is_const)) = scope.borrow_mut().get_mut(id) {
                                if *is_const {
                                    panic!("Cannot set constant `{}`", self.lookup_intern(*id));
                                }
                                *value = new_value;
                                break 'set;
                            }
                        }

                        if let Some((value, is_const)) = self.globals.borrow_mut().get_mut(id) {
                            if *is_const {
                                panic!("Cannot set constant global `{}`", self.lookup_intern(*id));
                            }
                            *value = new_value;
                            break 'set;
                        }

                        panic!(
                            "Tried setting unknown variable `{}`",
                            self.lookup_intern(*id)
                        );
                    }
                }
                Inst::SET_GLOBAL(id) => {
                    let new_value = self.pop();

                    if let Some((value, is_const)) = self.globals.borrow_mut().get_mut(&id) {
                        if *is_const {
                            panic!("Cannot set constant global `{}`", self.lookup_intern(*id))
                        }

                        *value = new_value;
                    } else {
                        panic!("Tried setting unknown global `{}`", self.lookup_intern(*id))
                    }
                }
                Inst::SET_LOCAL { id, scope_idx } => {
                    if let Some(current_frame) = self.state.call_stack.last() {
                        let depth = current_frame.scope_base + *scope_idx as usize;
                        let new_value = self.pop();

                        if let Some((value, is_const)) =
                            self.state.locals[depth].borrow_mut().get_mut(&id)
                        {
                            if *is_const {
                                panic!("Cannot set constant local `{}`", self.lookup_intern(*id))
                            }

                            *value = new_value;
                        } else {
                            panic!(
                                "Tried setting unknown local variable `{}`",
                                self.lookup_intern(*id)
                            )
                        }
                    } else {
                        panic!("Too little CallFrames in call_stack (SET_LOCAL)")
                    }
                }
                Inst::SET_UPVALUE { id, scope_idx } => {
                    let new_value = self.pop();

                    if let Some(current_frame) = self.state.call_stack.last() {
                        if let Some((value, is_const)) = current_frame.upvalues[*scope_idx as usize]
                            .borrow_mut()
                            .get_mut(&id)
                        {
                            if *is_const {
                                panic!("Cannot set constant upvalue `{}`", self.lookup_intern(*id))
                            }

                            *value = new_value;
                        } else {
                            panic!(
                                "Tried setting unknown upvalue variable `{}`",
                                self.lookup_intern(*id)
                            )
                        }
                    } else {
                        panic!("Too little CallFrames in call_stack (SET_UPVALUE)")
                    }
                }

                Inst::MAKE_CLOSURE(layout) => {
                    let frame_base = self.state.call_stack.last().unwrap().scope_base;

                    let upvalues = layout
                        .captures
                        .iter()
                        .map(|&i| Rc::clone(&self.state.locals[frame_base + i as usize]))
                        .collect();

                    self.state.stack.push(Value::Function(boxed!(TFunction {
                        entry: layout.entry as usize,
                        upvalues,
                        handler: None,
                        this: None,
                        target: None,
                        module: Some(self.state.call_stack.last().unwrap().module.clone()),
                    })));
                }
                Inst::LOAD_UPVALUE { scope_idx, id } => {
                    if let Some(frame) = self.state.call_stack.last() {
                        let scope = &frame.upvalues[*scope_idx as usize];
                        if let Some((val, _)) = scope.borrow().get(&id) {
                            self.state.stack.push(val.clone());
                        } else {
                            panic!("Unknown upvalue: {}", self.lookup_intern(*id));
                        }
                    }
                }

                Inst::JUMP(idx) => {
                    let target = *idx as usize;
                    let base = self.state.call_stack.last().map_or(0, |f| f.iter_base);

                    while self.state.iterators.len() > base
                        && self
                            .state
                            .iterators
                            .last()
                            .is_some_and(|it| target >= it.end)
                    {
                        self.state.iterators.pop();
                    }

                    self.state.pos = target;
                    continue;
                }
                Inst::JUMP_IF_FALSE(idx) => {
                    let idx = idx;
                    if !self.pop().is_truthy() {
                        self.state.pos = *idx as usize;
                        continue;
                    }
                }
                Inst::JUMP_IF_TRUE(idx) => {
                    let idx = idx;
                    if self.pop().is_truthy() {
                        self.state.pos = *idx as usize;
                        continue;
                    }
                }
                Inst::JUMP_IF_NOT_NIL(idx) => {
                    let idx = idx;
                    if self.pop() != Value::NIL {
                        self.state.pos = *idx as usize;
                        continue;
                    }
                }

                Inst::CALL(argc, keep) => {
                    let func = self.pop();
                    let argc = self.argc(*argc);

                    if let Value::ClassObject(obj) = &func {
                        let method = obj
                            .base
                            .borrow()
                            .functions
                            .borrow()
                            .get(&hash_u64!("__call__"))
                            .cloned();

                        if let Some(Value::Function(mut f)) = method {
                            f.target = None;

                            let is_script_fn = f.handler.is_none();

                            self.state.stack.push(func.clone());
                            self.call_function(&f, argc + 1);

                            if is_script_fn {
                                code = self.instructions.clone();
                                continue;
                            }
                            // native handler already pushed its result, fall through to advance()
                        } else {
                            panic!(
                                "Object `{}` has no `__call__` method",
                                obj.base.borrow().name
                            );
                        }
                    } else if let Value::Function(f) = &func {
                        let should_skip = f.handler.is_none();

                        self.call_function(f, argc);

                        if should_skip {
                            code = self.instructions.clone();
                            continue;
                        }
                    } else {
                        let args = (0..argc).map(|_| self.pop()).collect::<Vec<_>>();

                        match func {
                            Value::Type(TypeValue::Number) => {
                                let value = &args[0];

                                match value {
                                    Value::Number(x) => self.state.stack.push(Value::Number(*x)),

                                    Value::Bool(x) => self.state.stack.push(Value::Number(if *x {
                                        1.0
                                    } else {
                                        0.0
                                    })),

                                    Value::Char(x) => {
                                        self.state.stack.push(Value::Number(*x as u32 as f64))
                                    }

                                    Value::String(x) => self.state.stack.push(Value::Number(
                                        x.0.parse::<f64>().expect(&format!(
                                            "Could not convert `{}` to number",
                                            x.0
                                        )),
                                    )),

                                    _ => panic!("Cannot cast {value:?} to number"),
                                }
                            }

                            Value::Type(TypeValue::Char) => {
                                let value = &args[0];
                                match value {
                                    Value::Number(x) => self.state.stack.push(Value::Char(
                                        char::from_u32(*x as u32)
                                            .expect(&format!("Could not convert `{x}` to char")),
                                    )),

                                    Value::String(x) => self
                                        .state
                                        .stack
                                        .push(Value::Char(x.0.chars().next().unwrap())),

                                    Value::Char(x) => self.state.stack.push(Value::Char(*x)),

                                    _ => panic!("Cannot cast {value:?} to char"),
                                }
                            }

                            Value::Type(TypeValue::Bool) => {
                                let value = &args[0];
                                if let Value::Number(x) = value {
                                    if *x == 0.0 {
                                        self.state.stack.push(Value::Bool(false))
                                    }
                                }
                                self.state.stack.push(Value::Bool(value.is_truthy()))
                            }

                            Value::Type(TypeValue::String) => {
                                if let Value::ClassObject(obj) = &args[0]
                                    && let Some(Value::Function(func)) = obj
                                        .base
                                        .borrow()
                                        .functions
                                        .borrow()
                                        .get(&hash_u64!("__tostring__"))
                                {
                                    self.state.stack.push(args[0].clone());
                                    self.call_function(&func, 1);
                                    self.run(false, true);
                                } else {
                                    self.state.stack.push(Value::string(&args[0]));
                                }
                            }

                            Value::Type(TypeValue::List) => {
                                if args.len() == 0 {
                                    self.state.stack.push(Value::List(TList::empty()));
                                } else {
                                    let mut new_list = None;
                                    let value = &args[0];

                                    if args.len() == 2 {
                                        if let Value::Number(n) = &args[1] {
                                            new_list =
                                                Some(TList::from(vec![value.clone(); *n as usize]));
                                        } else {
                                            panic!(
                                                "Unexpected second argument `{}` in list(), expected number",
                                                &args[1].to_string(true)
                                            );
                                        }
                                    } else if let Value::String(s) = value {
                                        new_list = Some(TList::from(
                                            s.0.chars().map(|x| Value::Char(x)).collect::<Vec<_>>(),
                                        ));
                                    }

                                    if let Some(new_list) = new_list {
                                        self.state.stack.push(Value::List(new_list));
                                    } else {
                                        panic!(
                                            "Cannot convert to list. Improper arguments received."
                                        )
                                    }
                                }
                            }

                            _ => {
                                panic!("({}) Tried calling non-function: {func:?}", self.state.pos)
                            }
                        }
                    }

                    if *keep {
                        self.state.stack.push(func);
                    }
                }
                Inst::FAST_CALL(func, args) => {
                    let n = self.argc(*args);
                    let value = self.fast_call(*func, n);
                    self.state.stack.push(value);
                }
                Inst::FAST_CALL_VOID(func, args) => {
                    let n = self.argc(*args);
                    self.fast_call(*func, n);
                }
                Inst::RETURN(has_value) => {
                    let result = if *has_value { self.pop() } else { Value::NIL };

                    if let Some(frame) = self.state.call_stack.last() {
                        self.state.pos = *&frame.return_addr;
                        self.state.locals.truncate(frame.scope_base);

                        self.state
                            .stack
                            .truncate(frame.stack_len - frame.args_count as usize);
                        self.state.stack.push(result);

                        self.state.iterators.truncate(frame.iter_base);
                        self.state.call_stack.pop();

                        if let Some(frame) = self.state.call_stack.last() {
                            let module = frame.module.clone();
                            self.instructions = module.borrow().instructions.clone();
                            code = self.instructions.clone();
                            self.globals = module.borrow().globals.clone();
                        } else {
                            break;
                        }
                    } else {
                        self.state.stack.push(result);
                        self.state.locals.pop();
                        break;
                    }

                    if stop_at_return && self.state.call_stack.len() < entry_depth {
                        break;
                    }
                }

                Inst::GET_PROP(is_static) => {
                    let member = self.pop();
                    let target = self.pop();

                    let value = target.get_member(self, &member, *is_static);
                    self.state.stack.push(value);
                }
                Inst::SET_PROP(is_static) => {
                    let member = self.pop();
                    let mut target = self.pop();
                    let value = self.pop();

                    target.set_member(&member, value, *is_static);
                }
                Inst::GET_PROP_BY_ID(id, is_static) => {
                    let target = self.pop();

                    let value = target.get_member_id(self, &id, *is_static);
                    self.state.stack.push(value);
                }
                Inst::SET_PROP_BY_ID(id, is_static) => {
                    let mut target = self.pop();
                    let value = self.pop();

                    target.set_member_id(self, &id, value, *is_static);
                }

                Inst::GET_ITER(end) => {
                    let value = self.pop();

                    if let Value::String(s) = &value {
                        let chars: Vec<Value> = s.0.chars().map(|c| Value::Char(c)).collect();
                        self.state.iterators.push(IteratorFrame {
                            value: Value::List(TList::new_tuple(rc!(RefCell::new(chars)))),
                            idx: 0,
                            end: *end as usize,
                        }); // or a dedicated variant
                    } else {
                        self.state.iterators.push(IteratorFrame {
                            value,
                            idx: 0,
                            end: *end as usize,
                        });
                    }
                }
                Inst::FOR_ITER(jump_end) => {
                    let target_idx = self.state.iterators.len() - 1;
                    let IteratorFrame { value, idx, .. } = &mut self.state.iterators[target_idx];

                    if let Value::List(list) = value {
                        if *idx < list.values.borrow().len() {
                            self.state.stack.push(list.values.borrow()[*idx].clone());
                            *idx += 1;
                        } else {
                            self.state.iterators.pop();
                            self.state.pos = *jump_end as usize;
                            continue;
                        }
                    } else if let Value::Tuple(list) = value {
                        if *idx < list.values.borrow().len() {
                            self.state.stack.push(list.values.borrow()[*idx].clone());
                            *idx += 1;
                        } else {
                            self.state.iterators.pop();
                            self.state.pos = *jump_end as usize;
                            continue;
                        }
                    } else if let Value::Range {
                        start,
                        end,
                        step,
                        inclusive,
                    } = value
                    {
                        let s = start.as_number("number convertion (start)");
                        let e = end.as_number("number convertion (end)");
                        let step_val = step.as_number("number convertion (step)");

                        let current_value = s + (*idx as f64 * step_val);

                        let is_within_bounds = if *inclusive {
                            if step_val >= 0.0 {
                                current_value <= e
                            } else {
                                current_value >= e
                            }
                        } else {
                            if step_val >= 0.0 {
                                current_value < e
                            } else {
                                current_value > e
                            }
                        };

                        if is_within_bounds {
                            self.state.stack.push(Value::Number(current_value));
                            *idx += 1;
                        } else {
                            // Range exhausted
                            self.state.iterators.pop();
                            self.state.pos = *jump_end as usize;
                            continue;
                        }
                    } else {
                        panic!("Cannot iterate over {value:?}");
                    }
                }

                Inst::BEGIN_SPREAD => self.state.unpack_spreads.push(self.state.stack.len()),
                Inst::END_SPREAD => {
                    self.state.unpack_spreads.pop();
                }
                Inst::UNPACK => {
                    let mut value = self.pop();

                    let method = if let Value::ClassObject(obj) = &value {
                        obj.base
                            .borrow()
                            .functions
                            .borrow()
                            .get(&hash_u64!("__unpack__"))
                            .cloned()
                    } else {
                        None
                    };

                    if let Some(Value::Function(f)) = method {
                        self.state.stack.push(value);
                        self.call_function(&f, 1);
                        if f.handler.is_none() {
                            self.run(false, true);
                        }
                        value = self.pop();
                    }

                    match value {
                        Value::List(list) | Value::Tuple(list) => {
                            let values = list.values.borrow();
                            self.state.stack.extend(values.iter().rev().cloned());
                        }
                        _ => panic!("Cannot unpack {value:?}"),
                    }
                }

                Inst::MATCH => {
                    let result = match self.pop_two() {
                        (Value::NIL, Value::NIL) => true,
                        (Value::Number(x), Value::Number(y)) => x == y,
                        (Value::Bool(x), Value::Bool(y)) => x == y,
                        (Value::Char(x), Value::Char(y)) => x == y,

                        (Value::String(x), Value::String(y)) => {
                            Rc::ptr_eq(&x.0, &y.0) || *x.0 == *y.0
                        }

                        (Value::Char(x), Value::String(y)) => x.to_string() == *y.0,
                        (Value::String(y), Value::Char(x)) => x.to_string() == *y.0,

                        (a, b) => a == b,
                    };

                    self.state.stack.push(Value::Bool(result));
                }

                Inst::CONCAT_STR(n) => {
                    let values = (0..*n)
                        .map(|_| self.pop().to_string(false))
                        .collect::<String>();
                    self.state.stack.push(Value::String(TString::new(values)))
                }

                // MODULES
                Inst::NAMESPACE(layout) => {
                    let NamespaceLayout { name, fields } = layout;
                    let mut namespace = TNamespace::new(&*name, false);

                    for (id, is_const) in fields {
                        if *is_const {
                            namespace.set_const_id(*id, self.pop())
                        } else {
                            namespace.set_id(*id, self.pop())
                        }
                    }

                    self.state
                        .stack
                        .push(Value::Namespace(rc!(RefCell::new(namespace))));
                }
                Inst::EXPORT(id) => {
                    let call_frame = self.state.call_stack.last().unwrap();
                    let module = call_frame.module.clone();

                    module.borrow_mut().exports.insert(*id);
                }
                Inst::IMPORT(path) => {
                    let module = self.modules.get(path).cloned();

                    if let Some(module) = module {
                        if !module.borrow().cached {
                            module.borrow_mut().cached = true;

                            let buf = self.instructions.clone();
                            let globals_buf = self.globals.clone();
                            self.globals = module.borrow().globals.clone();

                            let old_pos = self.state.pos;
                            let scope_base = self.state.locals.len();

                            self.state.call_stack.push(CallFrame {
                                scope_base: self.state.locals.len(),
                                return_addr: old_pos,
                                stack_len: self.state.stack.len(),
                                iter_base: self.state.iterators.len(),
                                args_count: 0,
                                args_left: 0,
                                upvalues: Vec::new(),
                                module: module.clone(),
                            });

                            self.state.locals.push(rc!(RefCell::new(HashMap::new())));

                            let mod_cloned = module.clone();
                            let mod_instructions = {
                                let module = mod_cloned.borrow();
                                module.instructions.clone()
                            };
                            self.instructions = mod_instructions;
                            self.state.pos = 0;

                            self.run(false, false);

                            self.state.call_stack.pop();
                            self.state.locals.truncate(scope_base);
                            self.state.pos = old_pos;
                            self.globals = globals_buf;
                            self.instructions = buf;
                            code = self.instructions.clone();
                        }

                        self.state.stack.push(Value::Module(module.clone()))
                    } else {
                        panic!("Tried loading unknown module");
                    }
                }
                Inst::WILDCARD => {
                    let target = self.pop();

                    let env = match &target {
                        Value::Namespace(ns) => ns.borrow().env.clone(),
                        Value::Module(m) => {
                            let m = m.borrow();
                            m.globals
                                .borrow()
                                .iter()
                                .filter(|(id, _)| m.exports.contains(id))
                                .map(|(id, v)| (*id, v.clone()))
                                .collect::<HashMap<u64, (Value, bool)>>()
                        }

                        _ => panic!("Cannot use wildcard import on `{}`", target.get_type()),
                    };

                    self.state
                        .locals
                        .last()
                        .expect("no local scope")
                        .borrow_mut()
                        .extend(env);
                }

                // Multi-threading
                Inst::YIELD => {
                    // Takes a thread object and switches to that thread and runs it
                    todo!("Inst::YIELD hasn't been added yet")
                }
                Inst::SPAWN => {
                    // takes a function from the stack, creates a new ExecState, and adds it to parked
                    todo!("Inst::SPAWN hasn't been added yet")
                }

                _ => panic!(
                    "Unimplemented instruction ({}): {current:?}",
                    self.state.pos
                ),
            }

            if self.step_debug || self.step_breakpoints.contains(&self.state.pos) {
                // Note: if you want to inspect AFTER execution, pause right here
                // (after the match) instead of before.
                let preview_start = self.state.stack.len().saturating_sub(5);
                println!(
                    "{BLACK}    └stack[{}..{}]: {:?}{RESET}",
                    preview_start,
                    self.state.stack.len(),
                    &self.state.stack[preview_start..]
                );
                print!("{BLACK}[enter/c/b/q] > {RESET}");
                let _ = std::io::stdout().flush();

                let mut line = String::new();
                let _ = std::io::stdin().lock().read_line(&mut line);
                match line.trim() {
                    "c" | "cont" => self.step_debug = false,
                    "q" | "quit" => return,
                    cmd if cmd.starts_with("b ") => {
                        if let Ok(bp) = cmd[2..].trim().parse::<usize>() {
                            self.step_breakpoints.push(bp);
                            self.step_debug = false;
                        }
                    }
                    _ => self.step_debug = true,
                }
            }

            self.advance();
        }
    }
}
