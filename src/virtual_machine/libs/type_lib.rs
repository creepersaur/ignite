use crate::{
    get_args,
    virtual_machine::{
        libs::{lib::Library, types::type_lib::TypeValue},
        types::string::TString,
        value::Value,
        vm::VM,
    },
};

pub struct TypeLib;

impl TypeLib {
    pub fn r#typeof(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        Value::String(TString::new(value.get_type()))
    }

    pub fn typeof_fast(args: &[Value]) -> Value {
        let value = get_args!(args);

        Value::String(TString::new(value.get_type()))
    }

    pub fn baseof(_vm: &mut VM, args: Vec<Value>) -> Value {
        Self::baseof_fast(&args)
    }

    pub fn assert(_vm: &mut VM, args: Vec<Value>) -> Value {
        Self::assert_fast(&args)
    }

    pub fn baseof_fast(args: &[Value]) -> Value {
        let value = get_args!(args);

        match value {
            Value::Number(_) => Value::Type(TypeValue::Number),
            Value::Bool(_) => Value::Type(TypeValue::Bool),
            Value::Char(_) => Value::Type(TypeValue::Char),
            Value::String(_) => Value::Type(TypeValue::String),
            Value::List(_) => Value::Type(TypeValue::List),
            Value::Dict(_) => Value::Type(TypeValue::Dict),
            Value::Tuple(_) => Value::Type(TypeValue::Tuple),
            Value::Function(_) => Value::Type(TypeValue::Function),

            Value::ClassObject(x) => Value::Class(x.base.clone()),
            Value::Struct(x) => Value::StructDef(x.base.clone()),
            Value::EnumVariant(x) => Value::Enum(x.base.clone()),

            Value::Type(x) => Value::Type(*x),
            _ => panic!("Could not get baseof type {value:?}"),
        }
    }

    pub fn assert_fast(args: &[Value]) -> Value {
        #[inline]
        fn get_arg(args: &[Value], index: usize) -> Option<&Value> {
            args.len().checked_sub(1 + index).and_then(|i| args.get(i))
        }

        let Some(value) = get_arg(args, 0) else {
            panic!("Error (Assert): bad argument #1 to 'assert' (value expected)");
        };

        if !value.is_truthy() {
            let mut buf = [0u8; 24];
            let msg = match get_arg(args, 1) {
                Some(m) if !matches!(m, Value::NIL) => m.as_str(&mut buf),
                _ => "assertion failed!",
            };
            panic!("Error (Assert): {msg}");
        }

        value.clone()
    }

    // TYPES

    pub fn string(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if matches!(value, Value::String(_)) {
            value.clone()
        } else {
            Value::string(value)
        }
    }

    pub fn number(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::String(x) = value {
            Value::Number(
                x.0.parse::<f64>()
                    .expect("Failed to convert string to number"),
            )
        } else if let Value::Char(x) = value {
            Value::Number(*x as u64 as f64)
        } else if let Value::Bool(x) = value {
            Value::Number(*x as u64 as f64)
        } else if let Value::NIL = value {
            Value::Number(0.0)
        } else {
            Value::Number(value.as_number("convertion"))
        }
    }

    pub fn bool(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value
            && *x == 0.0
        {
            Value::Bool(false)
        } else {
            Value::Bool(value.is_truthy())
        }
    }

    pub fn char(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Char(char::from_u32(*x as u32).unwrap())
        } else if matches!(value, Value::Char(_)) {
            value.clone()
        } else if let Value::String(v) = value {
            Value::Char(v.0.chars().nth(0).unwrap())
        } else {
            panic!("Cannot convert {value:?} to char");
        }
    }
}

impl Library for TypeLib {
    fn get_name(&self) -> &str {
        "type"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            name if hash_u64!("typeof") == name => boxed!(Self::r#typeof),
            name if hash_u64!("baseof") == name => boxed!(Self::baseof),
            name if hash_u64!("assert") == name => boxed!(Self::assert),

            name if hash_u64!("string") == name => boxed!(Self::r#string),
            name if hash_u64!("number") == name => boxed!(Self::r#number),
            name if hash_u64!("bool") == name => boxed!(Self::r#bool),
            name if hash_u64!("char") == name => boxed!(Self::r#char),

            _ => panic!("Unknown type lib function"),
        })
    }
}
