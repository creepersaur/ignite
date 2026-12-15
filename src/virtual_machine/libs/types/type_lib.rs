use crate::virtual_machine::{
    traits::member_accessible::IMemberAccessible,
    types::{dict::TDict, list::TList, string::TString},
    value::Value,
    vm::VM,
};
use bincode::{Decode, Encode};

#[derive(Encode, Decode, Debug, Clone, Copy, PartialEq, PartialOrd, Hash)]
pub enum TypeValue {
    Number,
    String, // ✅
    Bool,
    Char,
    List, // ✅
    Dict, // ✅
    Tuple,
    Function,
}

impl TypeValue {
	pub fn to_string(&self) -> String {
		String::from(match self {
			TypeValue::Number => "number",
			TypeValue::String => "string",
			TypeValue::Bool => "bool",
			TypeValue::Char => "char",
			TypeValue::List => "list",
			TypeValue::Dict => "dict",
			TypeValue::Tuple => "tuple",
			TypeValue::Function => "function",
		})
	}
}

// MEMBER ACCESS
impl IMemberAccessible for TypeValue {
    fn get_member(&self, vm: &mut VM, member: &Value) -> Value {
        match self {
            TypeValue::String => TString::get_static_member(vm, member),
            TypeValue::List => TList::get_static_member(vm, member),
            TypeValue::Dict => TDict::get_static_member(vm, member),

            _ => panic!("Cannot get member `{}` on {self:?}", member.to_string(true)),
        }
    }

    fn get_member_id(&self, vm: &mut VM, member: &u64) -> Value {
        match self {
            TypeValue::String => TString::get_static_member_id(vm, member),
            TypeValue::List => TList::get_static_member_id(vm, member),
            TypeValue::Dict => TDict::get_static_member_id(vm, member),

            _ => panic!(
                "Cannot get member id `{}` on {self:?}",
                vm.lookup_intern(*member)
            ),
        }
    }
}
