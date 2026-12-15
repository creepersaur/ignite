use libffi::middle::{Arg, Cif, CodePtr, arg};
use libloading::Library;
use std::{
    ffi::{c_char, c_void},
    rc::Rc,
};

use crate::{
    ffi::ctype::{CArg, CType, to_carg},
    virtual_machine::{types::string::TString, value::Value},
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
            let sym: libloading::Symbol<*const c_void> = lib
                .get(format!("{name}\0").as_bytes())
                .unwrap_or_else(|_| panic!("symbol `{name}` not found"));
            *sym
        };
        let cif = Cif::new(args.iter().map(|t| t.ffi_type()), ret.ffi_type());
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

        // owns the converted values so arg(&x) stays valid during the call
        let cargs: Vec<CArg> = values
            .iter()
            .zip(&self.args)
            .map(|(v, t)| to_carg(v, *t))
            .collect();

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
            })
            .collect();

        let code = CodePtr::from_ptr(self.ptr as *mut c_void);
        unsafe {
            match self.ret {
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
                        // copy immediately, never keep the foreign pointer
                        let s = std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
                        Value::String(TString::new(s))
                    }
                }
            }
        }
    }
}
