use crate::{
    ffi::library_loader::ForeignFn,
    virtual_machine::{libs::lib::Library, value::Value, vm::VM},
};
use std::rc::Rc;

pub struct ForeignFnLib;

impl ForeignFnLib {
    fn as_data(file: &Value, panic_message: &str) -> Rc<ForeignFn> {
        if let Value::ClassObject(file) = file
            && let Some(data) = file.native_data.as_ref()
            && let Some(file_data) = data.as_any().downcast_ref::<Rc<ForeignFn>>().cloned()
        {
            file_data
        } else {
            panic!("{panic_message}")
        }
    }

    fn call(_vm: &mut VM, args: Vec<Value>) -> Value {
        let (this, rest) = args
            .split_first()
            .expect("ForeignFn.call() can only be used on ForeignFn objects");

        let func = Self::as_data(
            this,
            "ForeignFn.call() can only be used on ForeignFn objects",
        );

        // rest arrives reversed relative to the script's argument order
        let rest: Vec<Value> = rest.iter().cloned().collect();

        func.call(&rest)
    }
}

// Library
impl Library for ForeignFnLib {
    fn get_name(&self) -> &str {
        "ForeignFn"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("call") => boxed!(Self::call),

            _ => return None,
        })
    }
}
