use crate::{
    namespace_lib_function,
    virtual_machine::{
        namespaces::namespace::TNamespace, types::function::TFunction, value::Value,
    },
};
use std::cell::RefCell;

pub fn std_ffi() -> Value {
    let mut namespace = TNamespace::new("FFI", true);

    namespace_lib_function!(namespace, "load");

    Value::Namespace(rc!(RefCell::new(namespace)))
}
