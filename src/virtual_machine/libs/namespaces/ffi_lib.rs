use crate::{
    ffi::ctype::parse_signature, get_args, virtual_machine::{
        libs::{lib::Library, namespaces::classes::foreign_function::foreign_fn::ForeignFnObject},
        value::Value,
        vm::VM,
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
}

// LIBRARY
impl Library for FFILIB {
    fn get_name(&self) -> &str {
        "FFI"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("load") => boxed!(Self::load),

            _ => return None,
        })
    }
}
