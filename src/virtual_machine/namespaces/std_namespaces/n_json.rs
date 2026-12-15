use crate::{
    namespace_lib_function,
    virtual_machine::{
        namespaces::namespace::TNamespace, types::function::TFunction, value::Value,
    },
};
use std::cell::RefCell;

pub fn std_json() -> Value {
    let mut namespace = TNamespace::new("JSON", true);

    namespace_lib_function!(namespace, "parse");
    namespace_lib_function!(namespace, "stringify");

    Value::Namespace(rc!(RefCell::new(namespace)))
}
