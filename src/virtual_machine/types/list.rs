use crate::{
    misc::to_index::{to_bound_index, to_index},
    virtual_machine::{
        libs::types::{
            list_lib::{LIST_FUNCTION_IDS, LIST_FUNCTIONS},
            tuple_lib::{TUPLE_FUNCTION_IDS, TUPLE_FUNCTIONS},
        },
        traits::member_accessible::IMemberAccessible,
        types::function::TFunction,
        value::Value,
        vm::VM,
    },
};
use bincode::{Decode, Encode};
use std::{cell::RefCell, fmt::Debug, rc::Rc};

#[derive(Encode, Decode, Clone, PartialEq, PartialOrd)]
pub struct TList {
    pub values: Rc<RefCell<Vec<Value>>>,
    pub is_tuple: bool,
}

impl TList {
    pub fn new(values: Rc<RefCell<Vec<Value>>>) -> Self {
        Self {
            values,
            is_tuple: false,
        }
    }
    pub fn new_tuple(values: Rc<RefCell<Vec<Value>>>) -> Self {
        Self {
            values,
            is_tuple: true,
        }
    }
    pub fn empty() -> Self {
        Self {
            values: Rc::new(RefCell::new(vec![])),
            is_tuple: false,
        }
    }
}

impl From<Vec<Value>> for TList {
    fn from(value: Vec<Value>) -> Self {
        Self::new(Rc::new(RefCell::new(value)))
    }
}

impl Debug for TList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("List").unwrap();
        Ok(())
    }
}

// MEMBER ACCESS
impl IMemberAccessible for TList {
    fn get_static_member(_vm: &mut VM, member: &Value) -> Value {
        if let Value::String(name) = member {
            if LIST_FUNCTIONS.contains(&&*name.0) {
                return lib_function!("list", name.0.clone());
            }
        }
        panic!(
            "Cannot get static member `{}` on list",
            member.to_string(true)
        );
    }

    fn get_static_member_id(vm: &mut VM, member: &u64) -> Value {
        if LIST_FUNCTION_IDS.contains(member) {
            return lib_function_id!(hash_u64!("list"), *member);
        }
        panic!(
            "Cannot get static member id `{}` on list",
            vm.lookup_intern(*member)
        );
    }

    fn get_member(&self, _vm: &mut VM, member: &Value) -> Value {
        if let Value::Number(index) = member {
            let len = self.values.borrow().len();
            let target_index = to_index(*index, len);

            return self.values.borrow()[target_index].clone();
        }

        if let Value::Range {
            start,
            end,
            step,
            inclusive,
        } = member
        {
            let values_ref = self.values.borrow();
            let len = values_ref.len();

            let start_i = match start.as_ref() {
                Value::Number(n) => to_bound_index(*n, len),
                _ => 0,
            };

            let end_i = match end.as_ref() {
                Value::Number(n) => {
                    let base = to_bound_index(*n, len);
                    if *inclusive {
                        assert!(
                            base < len,
                            "OutOfBoundsError: Inclusive end index {base} out of bounds for len {len}"
                        );
                        base + 1
                    } else {
                        base
                    }
                }
                _ => len,
            };

            let step_by = match step.as_ref() {
                Value::Number(n) => {
                    let s = *n as usize;
                    assert!(s >= 1, "Range step must be at least 1, got {s}");
                    s
                }
                _ => 1,
            };

            assert!(
                start_i <= end_i,
                "InvalidRange: start index ({start_i}) cannot be greater than end index ({end_i})"
            );

            let sliced: Vec<Value> = values_ref[start_i..end_i]
                .iter()
                .step_by(step_by)
                .cloned()
                .collect();

            return if self.is_tuple {
                Value::Tuple(TList::new_tuple(Rc::new(RefCell::new(sliced))))
            } else {
                Value::List(TList::from(sliced))
            };
        }

        if let Value::String(member) = member {
            match self.is_tuple {
                true => {
                    if TUPLE_FUNCTIONS.contains(&&*member.0) {
                        return lib_function!(self, "tuple", member.0.clone(), Value::Tuple);
                    }
                }
                false => {
                    if LIST_FUNCTIONS.contains(&&*member.0) {
                        return lib_function!(self, "list", member.0.clone(), Value::List);
                    }
                }
            }
        }

        panic!("Cannot get member `{}` on {self:?}", member.to_string(true));
    }

    fn get_member_id(&self, vm: &mut VM, member: &u64) -> Value {
        match self.is_tuple {
            true => {
                if TUPLE_FUNCTION_IDS.contains(member) {
                    return lib_function_id!(self, hash_u64!("tuple"), *member, Value::Tuple);
                }
            }
            false => {
                if LIST_FUNCTION_IDS.contains(member) {
                    return lib_function_id!(self, hash_u64!("list"), *member, Value::List);
                }
            }
        }

        panic!(
            "Cannot get member id `{}` on {self:?}",
            vm.lookup_intern(*member)
        );
    }

    fn set_member(&mut self, member: &Value, value: Value) {
        if let Value::Number(index) = member {
            let len = self.values.borrow().len();
            let target_index = to_index(*index, len);

            self.values.borrow_mut()[target_index] = value;
            return;
        }

        panic!("Cannot set member `{}` on {self:?}", member.to_string(true));
    }

    fn set_member_id(&mut self, vm: &mut VM, member: &u64, _value: Value) {
        panic!(
            "Cannot set member `{}` on {self:?}",
            vm.lookup_intern(*member)
        );
    }
}
