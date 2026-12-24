use crate::{
    ffi::{
        ctype::{CArg, CType, to_carg},
        struct_handler::{decode_struct_fields, struct_layout},
    },
    virtual_machine::{
        types::{string::TString, r#struct::TStruct, structdef::TStructDef},
        value::Value,
    },
};
use libffi::{
    middle::{Arg, Cif, CodePtr, arg},
    raw,
};
use libloading::Library;
use std::{
    alloc::{Layout, alloc, dealloc},
    cell::RefCell,
    mem::MaybeUninit,
    ptr::null_mut,
};
use std::{
    ffi::{c_char, c_void},
    rc::Rc,
};

pub struct ForeignFn {
    _lib: Rc<Library>, // keeps the library loaded
    ptr: *const c_void,
    cif: Cif,
    args: Vec<CType>,
    ret: CType,
}

impl ForeignFn {
    pub fn new(lib: Rc<Library>, name: &str, args: Vec<CType>, ret: CType) -> Self {
        let ptr: *const c_void = unsafe {
            let sym: libloading::Symbol<unsafe extern "C" fn()> = lib
                .get(format!("{name}\0").as_bytes())
                .unwrap_or_else(|_| panic!("symbol `{name}` not found"));
            *sym as *const c_void
        };
        let cif = Cif::new(
            args.iter().map(|t| t.clone().ffi_type()),
            ret.clone().ffi_type(),
        );
        Self {
            _lib: lib,
            ptr,
            cif,
            args,
            ret,
        }
    }
    pub fn call(&self, values: &[Value]) -> Value {
        if values.len() != self.args.len() {
            panic!("expected {} args, got {}", self.args.len(), values.len());
        }

        let mut cargs: Vec<CArg> = values
            .iter()
            .zip(&self.args)
            .map(|(v, t)| to_carg(v, t.clone()))
            .collect();

        let code = CodePtr::from_ptr(self.ptr as *mut c_void);
        let needs_raw = matches!(self.ret, CType::Struct(_))
            || cargs.iter().any(|a| matches!(a, CArg::Struct(_)));

        unsafe {
            if needs_raw {
                let mut arg_ptrs: Vec<*mut c_void> = cargs
                    .iter_mut()
                    .map(|a| match a {
                        CArg::I32(x) => (x as *mut i32).cast(),
                        CArg::U32(x) => (x as *mut u32).cast(),
                        CArg::I64(x) => (x as *mut i64).cast(),
                        CArg::U64(x) => (x as *mut u64).cast(),
                        CArg::U8(x) => (x as *mut u8).cast(),
                        CArg::F32(x) => (x as *mut f32).cast(),
                        CArg::F64(x) => (x as *mut f64).cast(),
                        CArg::Bool(x) => (x as *mut u8).cast(),
                        CArg::Str(_, p) => (p as *mut *const c_char).cast(),
                        CArg::Struct(buf) => buf.as_mut_ptr().cast(),
                        CArg::Pointer(p) => (p as *mut *mut c_void).cast(),
                        CArg::OwnedPtr { ptr, .. } => (ptr as *mut *mut c_void).cast(),
                    })
                    .collect();

                match &self.ret {
                    CType::Void => {
                        raw::ffi_call(
                            self.cif.as_raw_ptr(),
                            Some(*code.as_safe_fun()),
                            null_mut(),
                            arg_ptrs.as_mut_ptr(),
                        );
                        Value::NIL
                    }
                    CType::I32 => {
                        let mut out = MaybeUninit::<i32>::uninit();
                        raw::ffi_call(
                            self.cif.as_raw_ptr(),
                            Some(*code.as_safe_fun()),
                            out.as_mut_ptr().cast(),
                            arg_ptrs.as_mut_ptr(),
                        );
                        Value::Number(out.assume_init() as f64)
                    }
                    CType::F32 => {
                        let mut out = MaybeUninit::<f32>::uninit();
                        raw::ffi_call(
                            self.cif.as_raw_ptr(),
                            Some(*code.as_safe_fun()),
                            out.as_mut_ptr().cast(),
                            arg_ptrs.as_mut_ptr(),
                        );
                        Value::Number(out.assume_init() as f64)
                    }
                    CType::F64 => {
                        let mut out = MaybeUninit::<f64>::uninit();
                        raw::ffi_call(
                            self.cif.as_raw_ptr(),
                            Some(*code.as_safe_fun()),
                            out.as_mut_ptr().cast(),
                            arg_ptrs.as_mut_ptr(),
                        );
                        Value::Number(out.assume_init())
                    }
                    CType::Bool => {
                        let mut out = MaybeUninit::<u8>::uninit();
                        raw::ffi_call(
                            self.cif.as_raw_ptr(),
                            Some(*code.as_safe_fun()),
                            out.as_mut_ptr().cast(),
                            arg_ptrs.as_mut_ptr(),
                        );
                        Value::Bool(out.assume_init() != 0)
                    }
                    CType::Struct(fields) => {
                        let (size, align) = struct_layout(fields);
                        let layout =
                            Layout::from_size_align(size, align).expect("invalid struct layout");
                        let ret_buf = alloc(layout);

                        raw::ffi_call(
                            self.cif.as_raw_ptr(),
                            Some(*code.as_safe_fun()),
                            ret_buf.cast(),
                            arg_ptrs.as_mut_ptr(),
                        );

                        let struct_values = decode_struct_fields(ret_buf, fields);
                        dealloc(ret_buf, layout);

                        let mut map = hashmap!();
                        let mut base_map = hashmap!();
                        for (i, val) in struct_values.into_iter().enumerate() {
                            let key = hash_u64!(&fields[i].0);
                            map.insert(key, val);
                            base_map.insert(key, (rc_str!("any"), fields[i].0.clone()));
                        }

                        Value::Struct(TStruct::new(
                            rc!(TStructDef::new("ExternStruct".into(), rc!(base_map))),
                            rc!(RefCell::new(map)),
                        ))
                    }
                    _ => todo!("add remaining scalar/Str arms"),
                }
            } else {
                let ffi_args: Vec<Arg> = cargs
                    .iter()
                    .map(|a| match a {
                        CArg::I32(x) => arg(x),
                        CArg::U32(x) => arg(x),
                        CArg::I64(x) => arg(x),
                        CArg::U64(x) => arg(x),
                        CArg::U8(x) => arg(x),
                        CArg::F32(x) => arg(x),
                        CArg::F64(x) => arg(x),
                        CArg::Bool(x) => arg(x),
                        CArg::Str(_, p) => arg(p),
                        CArg::Struct(_) => unreachable!(),
                        CArg::Pointer(p) => arg(p),
						CArg::OwnedPtr { ptr, .. } => arg(ptr),
                    })
                    .collect();

                match &self.ret {
                    CType::Void => {
                        self.cif.call::<()>(code, &ffi_args);
                        Value::NIL
                    }
                    CType::I32 => Value::Number(self.cif.call::<i32>(code, &ffi_args) as f64),
                    CType::U32 => Value::Number(self.cif.call::<u32>(code, &ffi_args) as f64),
                    CType::I64 => Value::Number(self.cif.call::<i64>(code, &ffi_args) as f64),
                    CType::U64 => Value::Number(self.cif.call::<u64>(code, &ffi_args) as f64),
                    CType::U8 => Value::Number(self.cif.call::<u8>(code, &ffi_args) as f64),
                    CType::F32 => Value::Number(self.cif.call::<f32>(code, &ffi_args) as f64),
                    CType::F64 => Value::Number(self.cif.call::<f64>(code, &ffi_args)),
                    CType::Bool => Value::Bool(self.cif.call::<u8>(code, &ffi_args) != 0),
                    CType::Str => {
                        let p = self.cif.call::<*const c_char>(code, &ffi_args);
                        if p.is_null() {
                            Value::NIL
                        } else {
                            let s = std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
                            Value::String(TString::new(s))
                        }
                    }
                    CType::Pointer => {
                        let p = self.cif.call::<*const c_void>(code, &ffi_args);
                        if p.is_null() {
                            Value::NIL
                        } else {
                            Value::Pointer(rc!(p.into()))
                        }
                    }
                    CType::Struct(_) => unreachable!(),
                }
            }
        }
    }
}
