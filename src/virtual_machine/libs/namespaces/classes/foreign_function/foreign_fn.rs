use libloading::Library;

use crate::{
    ffi::{ctype::CType, library_loader::ForeignFn},
    virtual_machine::{
        types::{
            classes::{class::TClass, class_object::TClassObject},
            function::TFunction,
        },
        value::Value,
    },
};
use std::{cell::RefCell, collections::HashMap, path::Path, rc::Rc};

thread_local! {
    static FOREIGN_FUNCTION_CLASS: Rc<RefCell<TClass>> = Rc::new(RefCell::new(TClass {
        name: "ForeignFn".into(),
        values: rc!(RefCell::new(HashMap::new())),
        functions: rc!(RefCell::new({
            let mut map = HashMap::new();

            map.insert(hash_u64!("__call__"), lib_function_id!("ForeignFn", "call"));
            map.insert(hash_u64!("call"), lib_function_id!("ForeignFn", "call"));

            map
        })),
        constructor: None,
    }));
}

#[derive(Clone)]
pub struct ForeignFnObject {
    pub class_object: TClassObject,
}

impl ForeignFnObject {
    pub fn new(libpath: impl AsRef<Path>, func_name: &str, args: Vec<CType>, ret: CType) -> Self {
        let path = std::env::current_dir().unwrap().join(libpath);
        let lib = Rc::new(unsafe { Library::new(&path) }.expect("could not load library"));

        Self {
            class_object: TClassObject::with_native(
                FOREIGN_FUNCTION_CLASS.with(Rc::clone),
                Rc::new(ForeignFn::new(lib, func_name, args, ret)),
            ),
        }
    }

    #[allow(unused)]
    pub fn new_as_classobject(
        path: impl AsRef<Path>,
        func_name: &str,
        args: Vec<CType>,
        ret: CType,
    ) -> TClassObject {
        Self::new(path, func_name, args, ret).class_object
    }
}
