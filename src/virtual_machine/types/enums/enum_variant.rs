use crate::virtual_machine::{
    traits::member_accessible::IMemberAccessible, types::enums::r#enum::TEnum, value::Value, vm::VM,
};
use bincode::{Decode, Encode};
use std::{fmt::Debug, rc::Rc};
#[derive(Encode, Decode, Clone)]
pub struct TEnumVariant {
    pub base: TEnum,
    pub name: Rc<str>,
    pub data: Box<Value>,
}

impl PartialEq for TEnumVariant {
    fn eq(&self, other: &Self) -> bool {
        // Same enum and same variant, OR equal underlying value if compared across types
        (self.base.name == other.base.name && self.name == other.name) || self.data == other.data
    }
}

impl PartialOrd for TEnumVariant {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.data.partial_cmp(&other.data)
    }
}

impl Debug for TEnumVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}::{}", self.base.name, self.name)
    }
}

// Allow accessing `.value` or `.name` on an enum variant if needed!
impl IMemberAccessible for TEnumVariant {
    fn get_member(&self, _vm: &mut VM, member: &Value) -> Value {
        if let Value::String(member) = member {
            match &*member.0 {
                "value" => return (*self.data).clone(),
                "name" => return Value::string(&self.name),
                _ => {}
            }
        }
        panic!("Cannot get member `{}` on {self:?}", member.to_string(true));
    }

    fn get_member_id(&self, vm: &mut VM, member: &u64) -> Value {
        match &*vm.lookup_intern(*member) {
            "value" => (*self.data).clone(),
            "name" => Value::string(&self.name),
            name => panic!("Cannot get member id `{}` on {self:?}", name),
        }
    }
}
