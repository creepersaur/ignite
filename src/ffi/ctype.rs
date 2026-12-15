use std::ffi::{CString, c_char};

use libffi::middle::Type;

use crate::virtual_machine::value::Value;

#[derive(Clone, Copy)]
pub enum CType {
    Void,
    I32,
    U32,
    I64,
    U64,
    U8,
    F32,
    F64,
    Bool,
    Str,
}
impl CType {
    pub fn ffi_type(self) -> Type {
        match self {
            CType::Void => Type::void(),
            CType::I32 => Type::i32(),
            CType::U32 => Type::u32(),
            CType::I64 => Type::i64(),
            CType::U64 => Type::u64(),
            CType::U8 | CType::Bool => Type::u8(),
            CType::F32 => Type::f32(),
            CType::F64 => Type::f64(),
            CType::Str => Type::pointer(),
        }
    }

    pub fn parse(s: &str) -> CType {
        match s.trim() {
            "void" => CType::Void,
            "i32" => CType::I32,
            "u32" => CType::U32,
            "i64" => CType::I64,
            "u64" => CType::U64,
            "u8" => CType::U8,
            "f32" => CType::F32,
            "f64" => CType::F64,
            "bool" => CType::Bool,
            "str" | "string" => CType::Str,
            other => panic!("Unknown C type `{other}` in FFI signature"),
        }
    }
}

pub enum CArg {
    I32(i32),
    U32(u32),
    U64(u64),
    I64(i64),
    U8(u8),
    F32(f32),
    F64(f64),
    Bool(u8),
    Str(#[allow(unused)] CString, *const c_char),
}

pub fn to_carg(v: &Value, t: CType) -> CArg {
    match (t, v) {
        (CType::Bool, Value::Bool(b)) => CArg::Bool(*b as u8),
        (CType::F64, Value::Number(n)) => CArg::F64(*n),
        (CType::F32, Value::Number(n)) => CArg::F32(*n as f32),
        (CType::I32, Value::Number(n)) => {
            if *n < i32::MIN as f64 || *n > i32::MAX as f64 {
                panic!("`{n}` doesn't fit in i32");
            }
            CArg::I32(*n as i32)
        }
        (CType::U32, Value::Number(n)) => {
            if *n < 0.0 || *n > u32::MAX as f64 {
                panic!("`{n}` doesn't fit in u32");
            }
            CArg::U32(*n as u32)
        }
        (CType::I64, Value::Number(n)) => {
            if *n < i64::MIN as f64 || *n > i64::MAX as f64 {
                panic!("`{n}` doesn't fit in i64");
            }
            CArg::I64(*n as i64)
        }
        (CType::U8, Value::Number(n)) => {
            if *n < 0.0 || *n > 255.0 {
                panic!("`{n}` doesn't fit in u8");
            }
            CArg::U8(*n as u8)
        }
        (CType::Str, Value::String(s)) => {
            let c = CString::new(s.0.as_bytes())
                .expect("string passed to FFI contains an interior NUL byte");
            let p = c.as_ptr(); // heap buffer, stays valid when `c` moves
            CArg::Str(c, p)
        }
        (CType::U64, Value::Number(n)) => {
            if *n < 0.0 || *n > u64::MAX as f64 {
                panic!("`{n}` doesn't fit in u64");
            }
            CArg::U64(*n as u64)
        }

        _ => panic!("cannot pass {} as that C type", v.get_type()),
    }
}

pub fn parse_signature(sig: &str) -> (Vec<CType>, CType) {
    let (args, ret) = sig
        .split_once("->")
        .unwrap_or_else(|| panic!("FFI signature `{sig}` must look like `(i32, i32) -> i32`"));

    let args = args.trim();
    let args = args
        .strip_prefix('(')
        .and_then(|a| a.strip_suffix(')'))
        .unwrap_or(args)
        .trim();

    let arg_types = if args.is_empty() {
        vec![]
    } else {
        args.split(',').map(CType::parse).collect()
    };

    (arg_types, CType::parse(ret))
}
