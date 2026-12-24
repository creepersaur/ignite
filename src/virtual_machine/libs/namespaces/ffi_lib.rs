use std::{
    alloc::{Layout, alloc_zeroed},
    ffi::{CStr, CString, c_char},
};

use crate::{
    ffi::ctype::parse_signature, get_args, virtual_machine::{
        libs::{lib::Library, namespaces::classes::foreign_function::foreign_fn::ForeignFnObject}, types::{list::TList, pointer::CPointer, string::TString, structdef::TStructDef}, value::Value, vm::VM,
    },
};

pub struct FFILIB;

impl FFILIB {
    pub fn load(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [lib, func, signature] = get_args!(args, 3);

        let (Value::String(lib), Value::String(func), Value::String(signature)) =
            (&lib, &func, &signature)
        else {
            panic!("FFI::load(lib, func, signature) expects three strings");
        };

        let (arg_types, ret) = parse_signature(&signature.0);

        Value::ClassObject(ForeignFnObject::new_as_classobject(
            &*lib.0, &*func.0, arg_types, ret,
        ))
    }

    pub fn struct_def(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [name_val, fields_val] = get_args!(args, 2);

        let Value::String(name) = name_val else {
            panic!("FFI::struct_def(name, fields) expects a string as first argument");
        };

        let Value::List(fields_list) = fields_val else {
            panic!("FFI::struct_def(name, fields) expects a list as second argument");
        };

        let mut base_map = hashmap!();

        for entry in fields_list.values.borrow().iter() {
            let (field_name, field_type) = match entry {
                Value::String(s) => (s.0.clone(), rc_str!("any")),
                Value::List(pair) | Value::Tuple(pair) => {
                    let borrowed = pair.values.borrow();
                    if borrowed.len() != 2 {
                        panic!("FFI::struct_def field entry must be [name, type]");
                    }
                    let Value::String(fname) = &borrowed[0] else {
                        panic!("FFI::struct_def field name must be a string");
                    };
                    let Value::String(ftype) = &borrowed[1] else {
                        panic!("FFI::struct_def field type must be a string");
                    };
                    (fname.0.clone(), rc_str!(&*ftype.0))
                }
                other => panic!(
                    "FFI::struct_def expected string or [name, type] list, got `{}`",
                    other.get_type()
                ),
            };

            let key = hash_u64!(&field_name);
            base_map.insert(key, (field_type, field_name));
        }

        let def = TStructDef::new(name.0.clone(), rc!(base_map));
        Value::StructDef(rc!(def))
    }

    pub fn alloc_f64(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x)))
        } else {
            panic!("FFI::alloc_f64(value) expects a number");
        }
    }
    pub fn read_f64(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read())
        } else {
            panic!("FFI::read_f64(value) expects a pointer");
        }
    }

    pub fn alloc_f32(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as f32)))
        } else {
            panic!("FFI::alloc_f32(value) expects a number");
        }
    }
    pub fn read_f32(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read::<f32>() as f64)
        } else {
            panic!("FFI::read_f32(value) expects a pointer");
        }
    }

    pub fn alloc_i32(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as i32)))
        } else {
            panic!("FFI::alloc_i32(value) expects a number");
        }
    }
    pub fn read_i32(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read::<i32>() as f64)
        } else {
            panic!("FFI::read_i32(value) expects a pointer");
        }
    }

    pub fn alloc_i64(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as i64)))
        } else {
            panic!("FFI::alloc_i64(value) expects a number");
        }
    }
    pub fn read_i64(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read::<i64>() as f64)
        } else {
            panic!("FFI::read_i64(value) expects a pointer");
        }
    }

    pub fn alloc_u64(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as u64)))
        } else {
            panic!("FFI::alloc_u64(value) expects a number");
        }
    }
    pub fn read_u64(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read::<u64>() as f64)
        } else {
            panic!("FFI::read_u64(value) expects a pointer");
        }
    }

    pub fn alloc_u32(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as u32)))
        } else {
            panic!("FFI::alloc_u32(value) expects a number");
        }
    }
    pub fn read_u32(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read::<u32>() as f64)
        } else {
            panic!("FFI::read_u32(value) expects a pointer");
        }
    }

    pub fn alloc_u8(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Number(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as u8)))
        } else {
            panic!("FFI::alloc_u8(value) expects a number");
        }
    }
    pub fn read_u8(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Number(x.read::<u8>() as f64)
        } else {
            panic!("FFI::read_u8(value) expects a pointer");
        }
    }

    pub fn alloc_bool(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Bool(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x as bool)))
        } else {
            panic!("FFI::alloc_bool(value) expects a bool");
        }
    }
    pub fn read_bool(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Bool(x.read::<bool>() as bool)
        } else {
            panic!("FFI::read_bool(value) expects a pointer");
        }
    }

    pub fn alloc_pointer(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            Value::Pointer(rc!(CPointer::write_new(*x.clone())))
        } else {
            panic!("FFI::alloc_pointer(value) expects a pointer");
        }
    }
    pub fn read_pointer(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(ptr_to_ptr) = value {
            Value::Pointer(rc!(ptr_to_ptr.read::<CPointer>()))
        } else {
            panic!("FFI::read_pointer(value) expects a pointer");
        }
    }

    pub fn alloc_cstr(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::String(s) = value {
            let cstr = CString::new(&*s.0).expect("CString::new failed: interior NUL byte");
            // Hand ownership to C/FFI allocator; free with a dedicated free_cstr helper
            let raw: *mut c_char = cstr.into_raw();
            Value::Pointer(rc!(CPointer::from_raw(raw.cast())))
        } else {
            panic!("FFI::alloc_cstr(value) expects a string");
        }
    }

    pub fn read_cstr(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(ptr) = value {
            if ptr.ptr.is_null() {
                return Value::NIL; // or Value::String(...) if your VM has no null
            }
            let s = unsafe { CStr::from_ptr(ptr.ptr.cast::<c_char>()) }
                .to_str()
                .expect("Could not cast CStr to &str");
            Value::String(TString::from_str(s)) // adjust to your String wrapper
        } else {
            panic!("FFI::read_cstr(value) expects a pointer");
        }
    }

    /// `char**` initialized with a C string pointer (useful for `char** out` or `argv`)
    pub fn alloc_cstr_ptr(_vm: &mut VM, args: Vec<Value>) -> Value {
        let inner = Self::alloc_cstr(_vm, args);
        let Value::Pointer(inner_ptr) = inner else {
            unreachable!();
        };
        Value::Pointer(rc!(CPointer::write_new(*inner_ptr)))
    }

    pub fn read_cstr_ptr(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(ptr_to_ptr) = value {
            let inner = ptr_to_ptr.read::<CPointer>();
            if inner.ptr.is_null() {
                return Value::NIL;
            }
            let s = unsafe { CStr::from_ptr(inner.ptr.cast::<c_char>()) }
                .to_str()
                .expect("Could not cast CStr to &str");
            Value::String(TString::from_str(s))
        } else {
            panic!("FFI::read_cstr_ptr(value) expects a pointer");
        }
    }

    pub fn alloc_struct(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [size, align] = get_args!(args, 2);

        let (Value::Number(size), Value::Number(align)) = (&size, &align) else {
            panic!("FFI::alloc_struct(size, align) expects two numbers");
        };

        let size = *size as usize;
        let align = *align as usize;
        let layout = Layout::from_size_align(size, align).expect("invalid struct layout");

        let ptr = if size == 0 {
            std::ptr::null_mut()
        } else {
            unsafe { alloc_zeroed(layout) }
        };

        Value::Pointer(rc!(CPointer::from_raw(ptr.cast())))
    }
    pub fn read_bytes(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [ptr, len] = get_args!(args, 2);

        let (Value::Pointer(ptr), Value::Number(len)) = (&ptr, &len) else {
            panic!("FFI::read_bytes(ptr, len) expects (pointer, number)");
        };

        let slice = unsafe { std::slice::from_raw_parts(ptr.ptr.cast::<u8>(), *len as usize) };
        // Convert to your VM's byte array / buffer value
        Value::List(TList::from(
            slice
                .iter()
                .map(|x| Value::Number(*x as f64))
                .collect::<Vec<_>>(),
        ))
    }
    pub fn write_bytes(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [ptr, list] = get_args!(args, 2);

        let (Value::Pointer(ptr), Value::List(list)) = (&ptr, &list) else {
            panic!("FFI::write_bytes(ptr, bytes) expects (pointer, list)");
        };

        let values = list.values.borrow();
        let mut buf = Vec::with_capacity(values.len());

        for v in values.iter() {
            let Value::Number(n) = v else {
                panic!("FFI::write_bytes expects a list of numbers");
            };
            if !n.is_finite() || *n < 0.0 || *n > 255.0 {
                panic!("FFI::write_bytes byte out of range: {n}");
            }
            buf.push(*n as u8);
        }

        if !buf.is_empty() {
            if ptr.ptr.is_null() {
                panic!("FFI::write_bytes received a null pointer");
            }
            unsafe {
                std::ptr::copy_nonoverlapping(buf.as_ptr(), ptr.ptr.cast::<u8>(), buf.len());
            }
        }

        Value::NIL
    }

    pub fn free(_vm: &mut VM, args: Vec<Value>) -> Value {
        let value = get_args!(args);

        if let Value::Pointer(x) = value {
            x.free();
            Value::NIL
        } else {
            panic!("FFI::free(value) expects a pointer");
        }
    }
}

// LIBRARY
impl Library for FFILIB {
    fn get_name(&self) -> &str {
        "FFI"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("load") => boxed!(Self::load),
			x if x == hash_u64!("struct_def") => boxed!(Self::struct_def),
            x if x == hash_u64!("free") => boxed!(Self::free),

            x if x == hash_u64!("alloc_f64") => boxed!(Self::alloc_f64),
            x if x == hash_u64!("read_f64") => boxed!(Self::read_f64),
            x if x == hash_u64!("alloc_f32") => boxed!(Self::alloc_f32),
            x if x == hash_u64!("read_f32") => boxed!(Self::read_f32),

            x if x == hash_u64!("alloc_i32") => boxed!(Self::alloc_i32),
            x if x == hash_u64!("read_i32") => boxed!(Self::read_i32),
            x if x == hash_u64!("alloc_i64") => boxed!(Self::alloc_i64),
            x if x == hash_u64!("read_i64") => boxed!(Self::read_i64),

            x if x == hash_u64!("alloc_u64") => boxed!(Self::alloc_u64),
            x if x == hash_u64!("read_u64") => boxed!(Self::read_u64),
            x if x == hash_u64!("alloc_u32") => boxed!(Self::alloc_u32),
            x if x == hash_u64!("read_u32") => boxed!(Self::read_u32),
            x if x == hash_u64!("alloc_u8") => boxed!(Self::alloc_u8),
            x if x == hash_u64!("read_u8") => boxed!(Self::read_u8),

            x if x == hash_u64!("alloc_bool") => boxed!(Self::alloc_bool),
            x if x == hash_u64!("read_bool") => boxed!(Self::read_bool),

            x if x == hash_u64!("alloc_pointer") => boxed!(Self::alloc_pointer),
            x if x == hash_u64!("read_pointer") => boxed!(Self::read_pointer),

            x if x == hash_u64!("alloc_cstr") => boxed!(Self::alloc_cstr),
            x if x == hash_u64!("read_cstr") => boxed!(Self::read_cstr),
            x if x == hash_u64!("alloc_cstr_ptr") => boxed!(Self::alloc_cstr_ptr),
            x if x == hash_u64!("read_cstr_ptr") => boxed!(Self::read_cstr_ptr),

            x if x == hash_u64!("alloc_struct") => boxed!(Self::alloc_struct),
            x if x == hash_u64!("read_bytes") => boxed!(Self::read_bytes),
            x if x == hash_u64!("write_bytes") => boxed!(Self::write_bytes),

            _ => return None,
        })
    }
}
