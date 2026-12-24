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
    namespace_lib_function!(namespace, "struct_def");
    namespace_lib_function!(namespace, "free");

    // Numbers & bool
    namespace_lib_function!(namespace, "alloc_f64");
    namespace_lib_function!(namespace, "read_f64");
    namespace_lib_function!(namespace, "alloc_f32");
    namespace_lib_function!(namespace, "read_f32");
    namespace_lib_function!(namespace, "alloc_i32");
    namespace_lib_function!(namespace, "read_i32");
    namespace_lib_function!(namespace, "alloc_i64");
    namespace_lib_function!(namespace, "read_i64");
    namespace_lib_function!(namespace, "alloc_u64");
    namespace_lib_function!(namespace, "read_u64");
    namespace_lib_function!(namespace, "alloc_u32");
    namespace_lib_function!(namespace, "read_u32");
    namespace_lib_function!(namespace, "alloc_u8");
    namespace_lib_function!(namespace, "read_u8");
    namespace_lib_function!(namespace, "alloc_bool");
    namespace_lib_function!(namespace, "read_bool");

    // Pointers & pointer-to-pointer
    namespace_lib_function!(namespace, "alloc_pointer");
    namespace_lib_function!(namespace, "read_pointer");

    // C strings
    namespace_lib_function!(namespace, "alloc_cstr");
    namespace_lib_function!(namespace, "read_cstr");
    namespace_lib_function!(namespace, "alloc_cstr_ptr");
    namespace_lib_function!(namespace, "read_cstr_ptr");

    // Structs & raw bytes
    namespace_lib_function!(namespace, "alloc_struct");
    namespace_lib_function!(namespace, "read_bytes");
    namespace_lib_function!(namespace, "write_bytes");

    Value::Namespace(rc!(RefCell::new(namespace)))
}
