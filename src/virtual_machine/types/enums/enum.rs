use std::{collections::HashMap, fmt::Debug, rc::Rc};

use crate::virtual_machine::{
    traits::member_accessible::IMemberAccessible,
    types::{enums::enum_variant::TEnumVariant, function::TFunction},
    value::Value,
    vm::VM,
};
use bincode::{Decode, Encode};

#[derive(Encode, Decode, Clone, PartialEq)]
pub struct TEnum {
    pub name: Rc<str>,
    pub values: Rc<HashMap<u64, (Rc<str>, Value)>>,
}

impl PartialOrd for TEnum {
    fn partial_cmp(&self, _other: &Self) -> Option<std::cmp::Ordering> {
        None
    }
}

impl TEnum {
    pub fn new(name: Rc<str>, values: Rc<HashMap<u64, (Rc<str>, Value)>>) -> Self {
        Self { name, values }
    }
}

impl Debug for TEnum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Enum").unwrap();
        Ok(())
    }
}

// MEMBER ACCESS
impl IMemberAccessible for TEnum {
    fn get_member(&self, _vm: &mut VM, member: &Value) -> Value {
        if let Value::String(s) = member {
            match &*s.0 {
                "get_enum_items" => return lib_function!(self, "enum", s.0.clone(), Value::Enum),
                _ => {}
            }

            if let Some((variant_name, val)) = self.values.get(&hash_u64!(&s.0)) {
                return Value::EnumVariant(TEnumVariant {
                    base: self.clone(),
                    name: variant_name.clone(),
                    data: Box::new(val.clone()),
                });
            }
            panic!("Cannot get member `{}` on {self:?}", member.to_string(true));
        }

        panic!(
            "Can only get string members on enum `{}`. Got {}",
            self.name,
            member.to_string(true)
        )
    }

    fn get_member_id(&self, vm: &mut VM, member: &u64) -> Value {
        if let Some((variant_name, val)) = self.values.get(member) {
            return Value::EnumVariant(TEnumVariant {
                base: self.clone(),
                name: variant_name.clone(),
                data: Box::new(val.clone()),
            });
        }

        if *member == hash_u64!("get_enum_items") {
            return lib_function_id!(self, hash_u64!("enum"), *member, Value::Enum);
        }

        panic!(
            "Cannot get member id `{}` on {self:?}",
            vm.lookup_intern(*member)
        );
    }
}
