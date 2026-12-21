use crate::virtual_machine::{
    libs::types::type_lib::TypeValue,
    modules::Module,
    namespaces::namespace::TNamespace,
    traits::member_accessible::IMemberAccessible,
    types::{
        classes::{r#class::TClass, class_object::TClassObject},
        dict::TDict,
        enums::{r#enum::TEnum, enum_variant::TEnumVariant},
        function::TFunction,
        list::TList,
        pointer::CPointer,
        string::TString,
        r#struct::TStruct,
        structdef::TStructDef,
    },
    vm::VM,
};
use bincode::{Decode, Encode};
use std::{
    cell::RefCell,
    fmt::Debug,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

#[allow(unused)]
#[derive(Encode, Decode, Debug, Clone, PartialEq, PartialOrd)]
pub enum Value {
    NIL,
    Type(TypeValue),

    Number(f64),
    Bool(bool),
    Char(char),
    String(TString),
    Pointer(Rc<CPointer>),

    Function(Box<TFunction>),

    // Collections
    List(TList),
    Tuple(TList),
    Dict(TDict),

    StructDef(Rc<TStructDef>),
    Struct(TStruct),

    Class(Rc<RefCell<TClass>>),
    ClassObject(TClassObject),

    // Namespaces
    Namespace(Rc<RefCell<TNamespace>>),
    Enum(TEnum),
    EnumVariant(TEnumVariant),

    Range {
        start: Box<Value>,
        end: Box<Value>,
        step: Box<Value>,
        inclusive: bool,
    },

    // Modules
    Module(Rc<RefCell<Module>>),
}

impl ToString for Value {
    fn to_string(&self) -> String {
        self.to_string(false)
    }
}

impl ToString for &Value {
    fn to_string(&self) -> String {
        (*self).to_string(false)
    }
}

impl Value {
    pub fn string(x: impl ToString) -> Value {
        Value::String(TString::new(x.to_string()))
    }

    pub fn get_type(&self) -> String {
        let t = match self {
            Value::NIL => "nil",
            Value::Type(_) => "type",
            Value::Number(_) => "number",
            Value::Bool(_) => "bool",
            Value::Char(_) => "char",
            Value::String(_) => "string",
            Value::Pointer(_) => "pointer",
            Value::Function(_) => "function",
            Value::Range { .. } => "range",

            Value::List(_) => "list",
            Value::Tuple(_) => "tuple",
            Value::Dict(_) => "dict",

            Value::Class(data) => &*data.borrow().name,
            Value::ClassObject(data) => &data.base.borrow().name,

            Value::Enum(_) => "enum",
            Value::EnumVariant(v) => &v.base.name,

            Value::StructDef(..) => "structdef",
            Value::Struct(data) => &data.base.name,

            Value::Namespace(_) => "namespace",
            Value::Module(_) => "module",
        };
        t.to_owned()
    }

    pub fn to_string(&self, debug: bool) -> String {
        match self {
            Self::NIL => "nil".to_string(),
            Self::Type(x) => format!("{x:?}"),
            Self::Pointer(x) => x.to_string(),
            Self::Number(x) => x.to_string(),
            Self::Bool(x) => x.to_string(),
            Self::Char(x) => {
                if debug {
                    format!("'{}'", x.to_string())
                } else {
                    x.to_string()
                }
            }
            Self::String(x) => {
                if debug {
                    format!("\"{}\"", x.0.replace("\r", ""))
                } else {
                    x.0.to_string().replace("\r", "")
                }
            }

            Self::Function(f) => {
                let id = match f.handler {
                    Some((lib, method)) => lib ^ method,
                    None => {
                        let mut hasher = std::collections::hash_map::DefaultHasher::new();
                        use std::hash::Hash;
                        f.entry.hash(&mut hasher);
                        std::hash::Hasher::finish(&hasher)
                    }
                };
                format!("<function: 0x{:x}>", id)
            }

            Self::List(list) => format!(
                "[{}]",
                list.values
                    .borrow()
                    .iter()
                    .map(|x| if let Value::List(v) = x {
                        if list.values.as_ptr() == v.values.as_ptr() {
                            String::from("[...]")
                        } else {
                            x.to_string(true)
                        }
                    } else {
                        x.to_string(true)
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Tuple(list) => format!(
                "({})",
                list.values
                    .borrow()
                    .iter()
                    .map(|x| if let Value::List(v) = x {
                        if list.values.as_ptr() == v.values.as_ptr() {
                            String::from("(...)")
                        } else {
                            x.to_string(true)
                        }
                    } else {
                        x.to_string(true)
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Dict(dict) => format!(
                "{{{}}}",
                dict.values
                    .borrow()
                    .iter()
                    .map(|(k, v)| {
                        let key = if let Value::Dict(key) = k {
                            if dict.values.as_ptr() == key.values.as_ptr() {
                                String::from("{...}")
                            } else {
                                k.to_string(true)
                            }
                        } else {
                            k.to_string(true)
                        };

                        let value = if let Value::Dict(val) = v {
                            if dict.values.as_ptr() == val.values.as_ptr() {
                                String::from("{...}")
                            } else {
                                v.to_string(true)
                            }
                        } else {
                            v.to_string(true)
                        };

                        format!("{key}: {value}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),

            Self::Namespace(space) => format!("namespace:{}", space.borrow().name),

            Self::Enum(e) => format!("enum:{}", e.name),
            Self::EnumVariant(v) => format!("{}::{}", v.base.name, v.name),

            Self::Range {
                start,
                end,
                step,
                inclusive,
            } => format!(
                "Range<{}..{}{}..{}>",
                start.to_string(true),
                if *inclusive { "=" } else { "" },
                end.to_string(true),
                step.to_string(true),
            ),

            Value::StructDef(def) => format!("structdef:{}", def.name),
            Value::Struct(data) => format!(
                "{} {{ {} }}",
                data.base.name,
                data.values
                    .borrow()
                    .iter()
                    .map(|(k, v)| {
                        let value = if let Value::Struct(val) = v {
                            if data.values.as_ptr() == val.values.as_ptr() {
                                String::from("{...}")
                            } else {
                                v.to_string(true)
                            }
                        } else {
                            v.to_string(true)
                        };

                        let (_, name) = data.base.fields.get(&k).unwrap();
                        format!("{name}: {value}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),

            Value::Class(def) => format!("class:{}", def.borrow().name),
            Value::ClassObject(data) => format!("object:{}", data.base.borrow().name),

            Value::Module(module) => format!("module(\"{}\")", module.borrow().name),
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Self::NIL => false,
            Self::Bool(x) => *x,
            Self::Number(x) => *x != 0.0,
            _ => true,
        }
    }

    pub fn as_number(&self, perform_task: &str) -> f64 {
        if let Value::Number(x) = self {
            *x
        } else {
            panic!("Attempt to perform {perform_task} on `{self:?}`.")
        }
    }

    pub fn as_str<'a>(&'a self, buf: &'a mut [u8]) -> &'a str {
        match self {
            Value::NIL => "nil",
            Value::String(x) => &x.0,
            Value::Char(c) => c.encode_utf8(buf),
            Value::Number(n) => {
                let mut buffer = ryu::Buffer::new();
                let s = buffer.format(*n);
                buf[..s.len()].copy_from_slice(s.as_bytes());
                core::str::from_utf8(&buf[..s.len()]).unwrap()
            }
            Value::Bool(b) => {
                if *b {
                    "true"
                } else {
                    "false"
                }
            }

            _ => panic!("Cannot convert `{self:?}` to string"),
        }
    }

    pub fn as_char(&self) -> char {
        if let Value::Char(x) = self {
            *x
        } else {
            panic!("Cannot convert `{self:?}` to string")
        }
    }

    pub fn type_matches(&self, type_hint: &str) -> bool {
        match type_hint {
            "number" => matches!(self, Value::Number(_)),
            "string" => matches!(self, Value::String(_)),
            "bool" => matches!(self, Value::Bool(_)),
            "char" => matches!(self, Value::Char(_)),
            "list" => matches!(self, Value::List(_)),
            "dict" => matches!(self, Value::Dict(_)),
            "any" => true,

            _ => match self {
                Value::Class(def) => &*def.borrow().name == type_hint,
                Value::ClassObject(data) => &*data.base.borrow().name == type_hint,

                Value::StructDef(def) => &*def.name == type_hint,
                Value::Struct(data) => &*data.base.name == type_hint,

                Value::EnumVariant(def) => &*def.base.name == type_hint,

                _ => false,
            },
        }
    }

    pub fn assert_static(&self, is_static: bool) {
        // `::` is only valid on things that have a static surface
        if is_static
            && !matches!(
                self,
                Value::Type(_)
                    | Value::Class(_)
                    | Value::Enum(_)
                    | Value::Namespace(_)
                    | Value::Module(_)
            )
        {
            panic!("Cannot use `::` on `{}`; use `.` instead", self.get_type());
        }

        // and `.` on a bare type is an error: `string.rep` should be `string::rep`
        if !is_static && matches!(self, Value::Type(_)) {
            panic!(
                "Cannot use `.` on type `{}`; use `::` instead",
                self.get_type()
            );
        }
    }

    pub fn get_member(&self, vm: &mut VM, member: &Value, is_static: bool) -> Value {
        self.assert_static(is_static);

        match self {
            Value::String(x) => x.get_member(vm, &member),
            Value::List(x) => x.get_member(vm, &member),
            Value::Tuple(x) => x.get_member(vm, &member),
            Value::Dict(x) => x.get_member(vm, &member),
            Value::Namespace(x) => x.borrow().get_member(vm, &member),
            Value::Enum(x) => x.get_member(vm, &member),
            Value::EnumVariant(x) => x.get_member(vm, &member),
            Value::Struct(x) => x.get_member(vm, &member),
            Value::Class(x) => x.borrow().get_member(vm, &member),
            Value::ClassObject(x) => x.get_member(vm, &member),
            Value::Module(x) => x.borrow().get_member(vm, &member),
            Value::Type(x) => x.get_member(vm, &member),

            _ => panic!("Cannot get property `{member:?}` on `{self:?}`"),
        }
    }

    pub fn set_member(&mut self, member: &Value, value: Value, is_static: bool) {
        self.assert_static(is_static);

        match self {
            Value::String(x) => x.set_member(&member, value),
            Value::List(x) => x.set_member(&member, value),
            Value::Tuple(x) => x.set_member(&member, value),
            Value::Dict(x) => x.set_member(&member, value),
            Value::Namespace(x) => x.borrow_mut().set_member(&member, value),
            Value::Enum(x) => x.set_member(&member, value),
            Value::Struct(x) => x.set_member(&member, value),
            Value::Class(x) => x.borrow_mut().set_member(&member, value),
            Value::ClassObject(x) => x.set_member(&member, value),
            Value::Module(x) => x.borrow_mut().set_member(&member, value),

            _ => panic!("Cannot set property `{member:?}`  on `{self:?}`"),
        }
    }

    pub fn get_member_id(&self, vm: &mut VM, member: &u64, is_static: bool) -> Value {
        self.assert_static(is_static);

        match self {
            Value::String(x) => x.get_member_id(vm, &member),
            Value::List(x) => x.get_member_id(vm, &member),
            Value::Tuple(x) => x.get_member_id(vm, &member),
            Value::Dict(x) => x.get_member_id(vm, &member),
            Value::Namespace(x) => x.borrow().get_member_id(vm, &member),
            Value::Enum(x) => x.get_member_id(vm, &member),
            Value::EnumVariant(x) => x.get_member_id(vm, &member),
            Value::Struct(x) => x.get_member_id(vm, &member),
            Value::Class(x) => x.borrow().get_member_id(vm, &member),
            Value::ClassObject(x) => x.get_member_id(vm, &member),
            Value::Module(x) => x.borrow().get_member_id(vm, &member),
            Value::Type(x) => x.get_member_id(vm, &member),

            _ => panic!(
                "Cannot get property id `{:?}` on `{self:?}`",
                vm.lookup_intern(*member)
            ),
        }
    }

    pub fn set_member_id(&mut self, vm: &mut VM, member: &u64, value: Value, is_static: bool) {
        self.assert_static(is_static);

        match self {
            Value::String(x) => x.set_member_id(vm, &member, value),
            Value::List(x) => x.set_member_id(vm, &member, value),
            Value::Tuple(x) => x.set_member_id(vm, &member, value),
            Value::Dict(x) => x.set_member_id(vm, &member, value),
            Value::Namespace(x) => x.borrow_mut().set_member_id(vm, &member, value),
            Value::Enum(x) => x.set_member_id(vm, &member, value),
            Value::Struct(x) => x.set_member_id(vm, &member, value),
            Value::Class(x) => x.borrow_mut().set_member_id(vm, &member, value),
            Value::ClassObject(x) => x.set_member_id(vm, &member, value),

            _ => panic!(
                "Cannot set property id `{:?}` on `{self:?}`",
                vm.lookup_intern(*member)
            ),
        }
    }

    #[allow(unused)]
    pub fn hashed(&self) -> u64 {
        let mut state = DefaultHasher::new();
        self.hash(&mut state);
        state.finish()
    }
}

impl Eq for Value {}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);

        match self {
            Self::NIL => (),
            Self::Type(x) => x.hash(state),
            Self::Pointer(x) => x.hash(state),
            Self::Number(n) => {
                // We convert to bits to provide a consistent hash.
                n.to_bits().hash(state);
            }
            Self::Bool(b) => b.hash(state),
            Self::Char(b) => b.hash(state),
            Self::String(s) => s.0.hash(state),
            Self::Function(f) => f.hash(state),

            // For Rc/RefCell types, you usually hash the pointer address
            Self::List(l) => {
                std::ptr::hash(l.values.as_ptr(), state);
            }
            Self::Tuple(l) => {
                std::ptr::hash(l.values.as_ptr(), state);
            }
            Self::Dict(d) => {
                std::ptr::hash(d.values.as_ptr(), state);
            }

            Self::Namespace(space) => space.borrow().hash(state),

            Self::Enum(e) => std::ptr::hash(e.values.as_ref(), state),
            Self::EnumVariant(e) => {
                e.base.name.hash(state);
                e.name.hash(state);
            }

            Self::Range {
                start,
                end,
                step,
                inclusive,
            } => {
                start.hash(state);
                end.hash(state);
                step.hash(state);
                inclusive.hash(state);
            }

            Self::StructDef(def) => {
                def.name.hash(state);
                std::ptr::hash(Rc::as_ptr(&def.fields), state);
            }
            Self::Struct(data) => {
                data.base.name.hash(state);
                data.values.as_ptr().hash(state);
            }

            Self::Class(def) => {
                def.borrow().name.hash(state);
                std::ptr::hash(Rc::as_ptr(&def.borrow().values), state);
                std::ptr::hash(Rc::as_ptr(&def.borrow().functions), state);
            }
            Self::ClassObject(data) => {
                data.base.borrow().name.hash(state);
                data.values.as_ptr().hash(state);
            }
            Self::Module(module) => {
                module.borrow().path.hash(state);
            }
        }
    }
}
