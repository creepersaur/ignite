use std::{
    ffi::{CString, c_char, c_void},
    rc::Rc,
};

use libffi::middle::Type;

use crate::{ffi::struct_handler::encode_struct_fields, virtual_machine::value::Value};

#[derive(Clone)]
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
    Struct(Vec<(Rc<str>, CType)>),
    Pointer,
}
impl CType {
    pub fn ffi_type(&self) -> Type {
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
            CType::Struct(fields) => {
                Type::structure(fields.iter().map(|x| x.1.ffi_type()).collect::<Vec<_>>())
            }
            CType::Pointer => Type::pointer(),
        }
    }

    pub fn parse(s: &str) -> CType {
        match s.trim() {
            "void" => CType::Void,
            "i32" | "int" => CType::I32,
            "u32" | "uint" => CType::U32,
            "i64" | "long" => CType::I64,
            "u64" | "ulong" => CType::U64,
            "u8" => CType::U8,
            "f32" | "float" => CType::F32,
            "f64" | "double" => CType::F64,
            "bool" => CType::Bool,
            "str" | "string" => CType::Str,
            other => {
                if other.starts_with('*') {
                    return CType::Pointer;
                } else if let Some(fields) = other.strip_prefix("struct") {
                    let fields_str = fields
                        .trim()
                        .strip_circumfix("{", "}")
                        .expect("Expected '{ ... }' after `struct`");
                    let split = fields_str.split(",").map(|x| x.trim().split_whitespace());

                    return CType::Struct(
                        split
                            .map(|mut split| {
                                let f_type = Self::parse(
                                    split.next().expect("Expected type of struct field"),
                                );
                                let name =
                                    rc_str!(split.next().expect("Expected name of struct field"));
                                (name, f_type)
                            })
                            .collect::<Vec<_>>(),
                    );
                }

                panic!("Unknown C type `{other}` in FFI signature")
            }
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
    Pointer(*mut c_void),
    OwnedPtr {
        _keepalive: Box<dyn std::any::Any>,
        ptr: *mut c_void,
    },
    Struct(Vec<u8>),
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
        (CType::Struct(fields), Value::Struct(s)) => {
            let borrowed = s.values.borrow();
            CArg::Struct(encode_struct_fields(&borrowed, &fields))
        }
        (CType::Pointer, Value::Pointer(p)) => CArg::Pointer(p.ptr),
        (CType::Pointer, Value::List(list) | Value::Tuple(list)) => {
            let borrowed = list.values.borrow();
            if borrowed.is_empty() {
                return CArg::Pointer(std::ptr::null_mut());
            }

            // Example: infer from first element; extend arms for Struct/Dict/etc.
            match &borrowed[0] {
                Value::Number(_) => {
                    let mut buf: Vec<f32> = borrowed
                        .iter()
                        .map(|v| v.clone().as_number("pointer element") as f32)
                        .collect();
                    let ptr = buf.as_mut_ptr().cast::<c_void>();
                    CArg::OwnedPtr {
                        _keepalive: Box::new(buf),
                        ptr,
                    }
                }
                Value::Bool(_) => {
                    let mut buf: Vec<u8> = borrowed
                        .iter()
                        .map(|v| match v {
                            Value::Bool(b) => u8::from(*b),
                            other => panic!("expected bool in bool list, got {}", other.get_type()),
                        })
                        .collect();
                    let ptr = buf.as_mut_ptr().cast::<c_void>();
                    CArg::OwnedPtr {
                        _keepalive: Box::new(buf),
                        ptr,
                    }
                }
                Value::Pointer(_) => {
                    let mut buf: Vec<*mut c_void> = borrowed
                        .iter()
                        .map(|v| match v {
                            Value::Pointer(p) => p.ptr,
                            other => {
                                panic!("expected pointer in pointer list, got {}", other.get_type())
                            }
                        })
                        .collect();
                    let ptr = buf.as_mut_ptr().cast::<c_void>();
                    CArg::OwnedPtr {
                        _keepalive: Box::new(buf),
                        ptr,
                    }
                }
                Value::String(_) => {
                    let cstrs: Vec<CString> = borrowed
                        .iter()
                        .map(|v| match v {
                            Value::String(s) => CString::new(s.0.as_bytes())
                                .expect("string passed to FFI contains an interior NUL byte"),
                            other => {
                                panic!("expected string in string list, got {}", other.get_type())
                            }
                        })
                        .collect();
                    let mut ptrs: Vec<*const c_char> = cstrs.iter().map(|c| c.as_ptr()).collect();
                    let ptr = ptrs.as_mut_ptr().cast::<c_void>();
                    CArg::OwnedPtr {
                        _keepalive: Box::new((cstrs, ptrs)),
                        ptr,
                    }
                }
                other => {
                    // Fallback: keep `Vec<Value>` alive so pointers into it (if any) stay valid,
                    // or reject if C cannot consume raw `Value`s directly.
                    let buf: Vec<Value> = borrowed.clone();
                    let ptr = buf.as_ptr() as *mut c_void;
                    let _ = other;
                    CArg::OwnedPtr {
                        _keepalive: Box::new(buf),
                        ptr,
                    }
                }
            }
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
        split_top_level_args(args)
            .into_iter()
            .map(CType::parse)
            .collect()
    };

    (arg_types, CType::parse(ret))
}

pub fn split_top_level_args(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth: usize = 0;
    let mut start: usize = 0;

    for (idx, ch) in s.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&s[start..idx]);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }

    if start < s.len() {
        parts.push(&s[start..]);
    }
    parts
}
