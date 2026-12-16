use std::{ptr, rc::Rc};

use crate::{ffi::ctype::CType, virtual_machine::value::Value};

// Suppose `raw_buf` is a properly aligned byte buffer (or `#[repr(C)]` struct)
// populated by the `libffi` call for `fields: &[CType]`.
pub fn decode_struct_fields(buf: *const u8, fields: &[(Rc<str>, CType)]) -> Vec<Value> {
    let mut offset: usize = 0;
    let mut struct_values = vec![];

    for (_, field) in fields {
        let (size, align) = match field {
            CType::I32 | CType::U32 | CType::F32 => (4, 4),
            CType::I64 | CType::U64 | CType::F64 => (8, 8),
            CType::U8 | CType::Bool => (1, 1),
            // handle nested structs / pointers as needed
            _ => panic!("unsupported struct field type"),
        };

        offset = (offset + align - 1) & !(align - 1);
        let field_ptr = unsafe { buf.add(offset) };

        let val = unsafe {
            match field {
                CType::I32 => Value::Number(ptr::read_unaligned(field_ptr as *const i32) as f64),
                CType::U32 => Value::Number(ptr::read_unaligned(field_ptr as *const u32) as f64),
                CType::I64 => Value::Number(ptr::read_unaligned(field_ptr as *const i64) as f64),
                CType::U64 => Value::Number(ptr::read_unaligned(field_ptr as *const u64) as f64),
                CType::F32 => Value::Number(ptr::read_unaligned(field_ptr as *const f32) as f64),
                CType::F64 => Value::Number(ptr::read_unaligned(field_ptr as *const f64)),
                CType::U8 => Value::Number(ptr::read_unaligned(field_ptr as *const u8) as f64),
                CType::Bool => Value::Bool(ptr::read_unaligned(field_ptr as *const u8) != 0),
                _ => unreachable!(),
            }
        };

        struct_values.push(val);
        offset += size;
    }

    struct_values
}

pub fn struct_layout(fields: &[(Rc<str>, CType)]) -> (usize, usize) {
    let mut offset: usize = 0;
    let mut max_align: usize = 1;

    for (_, field) in fields {
        let (size, align) = match field {
            CType::I32 | CType::U32 | CType::F32 => (4, 4),
            CType::I64 | CType::U64 | CType::F64 => (8, 8),
            CType::U8 | CType::Bool => (1, 1),
            _ => panic!("unsupported struct field type"),
        };
        max_align = max_align.max(align);
        offset = (offset + align - 1) & !(align - 1);
        offset += size;
    }

    let total_size = (offset + max_align - 1) & !(max_align - 1);
    (total_size.max(1), max_align)
}
pub fn encode_struct_fields(
    values: &std::collections::HashMap<u64, Value>,
    fields: &[(std::rc::Rc<str>, CType)],
) -> Vec<u8> {
    let (total_size, _) = struct_layout(fields);
    let mut buf = vec![0u8; total_size];
    let mut offset: usize = 0;

    for (name, field) in fields {
        let (size, align) = match field {
            CType::I32 | CType::U32 | CType::F32 => (4, 4),
            CType::I64 | CType::U64 | CType::F64 => (8, 8),
            CType::U8 | CType::Bool => (1, 1),
            _ => panic!("unsupported struct field type"),
        };

        offset = (offset + align - 1) & !(align - 1);
        let key = hash_u64!(name);
        let val = values
            .get(&key)
            .unwrap_or_else(|| panic!("missing struct field `{name}`"));

        unsafe {
            let dst = buf.as_mut_ptr().add(offset);
            match field {
                CType::I32 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut i32, *n as i32);
                }
                CType::U32 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut u32, *n as u32);
                }
                CType::I64 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut i64, *n as i64);
                }
                CType::U64 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut u64, *n as u64);
                }
                CType::F32 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut f32, *n as f32);
                }
                CType::F64 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut f64, *n);
                }
                CType::U8 => {
                    let Value::Number(n) = val else {
                        panic!("expected number for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut u8, *n as u8);
                }
                CType::Bool => {
                    let Value::Bool(b) = val else {
                        panic!("expected bool for `{name}`")
                    };
                    ptr::write_unaligned(dst as *mut u8, if *b { 1 } else { 0 });
                }
                _ => unreachable!(),
            }
        }

        offset += size;
    }

    buf
}
