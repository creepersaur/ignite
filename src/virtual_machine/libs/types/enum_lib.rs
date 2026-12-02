use crate::{get_args, virtual_machine::{
    libs::lib::Library,
    types::{enums::enum_variant::TEnumVariant, list::TList},
    value::Value,
    vm::VM,
}};

pub struct EnumLib;

impl EnumLib {
    pub fn get_enum_items(_vm: &mut VM, args: Vec<Value>) -> Value {
        let enum_obj = get_args!(args);

        if let Value::Enum(e) = enum_obj {
            let items: Vec<Value> = e
                .values
                .values()
                .map(|(variant_name, val)| {
                    Value::EnumVariant(TEnumVariant {
                        base: e.clone(),
                        name: variant_name.clone(),
                        data: Box::new(val.clone()),
                    })
                })
                .collect();

            return Value::List(TList::from(items)); // Adjust to your TList constructor
        }

        panic!("Expected enum target, got {}", enum_obj.to_string(true));
    }
}

// LIBRARY
impl Library for EnumLib {
    fn get_name(&self) -> &str {
        "enum"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("get_enum_items") => boxed!(Self::get_enum_items),

            _ => return None,
        })
    }
}
