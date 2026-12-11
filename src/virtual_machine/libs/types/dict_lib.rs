use crate::{
    get_args,
    virtual_machine::{
        libs::lib::Library,
        types::{dict::TDict, list::TList},
        value::Value,
        vm::VM,
    },
};
use std::{cell::RefCell, collections::HashMap};

macro_rules! dict_functions {
    ($($name:literal),* $(,)?) => {
        pub const DICT_FUNCTION_IDS: &[u64] = &[
            $(hash_u64!($name)),*
        ];
    };
}

dict_functions![
    "len",
    "items",
    "keys",
    "values",
    "get",
    "insert",
    "remove",
    "clear",
    "append",
    "concat",
    "count",
    "map",
    "contains",
    "contains_key",
];

pub struct DictLib;

impl DictLib {
    fn len(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);

        if let Value::Dict(inner) = dict {
            Value::Number(inner.values.borrow().len() as f64)
        } else {
            panic!("Can only use dict.len on Dicts");
        }
    }

    fn items(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);

        if let Value::Dict(inner) = dict {
            let new_values = inner.values.borrow();

            return Value::List(TList::new(rc!(RefCell::new(
                new_values
                    .iter()
                    .map(
                        |(k, v)| Value::Tuple(TList::new_tuple(rc!(RefCell::new(vec![
                            k.clone(),
                            v.clone()
                        ]))))
                    )
                    .collect::<Vec<_>>()
            ))));
        } else {
            panic!("Can only use dict.items on Dicts")
        }
    }

    fn keys(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);

        if let Value::Dict(inner) = dict {
            let new_values = inner.values.borrow();

            return Value::List(TList::new(rc!(RefCell::new(
                new_values.keys().map(|x| x.clone()).collect::<Vec<_>>()
            ))));
        } else {
            panic!("Can only use dict.keys on Dicts")
        }
    }

    fn values(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);

        if let Value::Dict(inner) = dict {
            let new_values = inner.values.borrow();

            return Value::List(TList::new(rc!(RefCell::new(
                new_values.values().map(|x| x.clone()).collect::<Vec<_>>()
            ))));
        } else {
            panic!("Can only use dict.values on Dicts")
        }
    }

    fn get(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);
        let key = &args[1];

        if let Value::Dict(inner) = dict {
            return inner
                .values
                .borrow()
                .get(&key)
                .unwrap_or(&Value::NIL)
                .clone();
        } else {
            panic!("Can only use dict.len on Dicts");
        }
    }

    fn insert(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [dict, new_value, key] = get_args!(args, 3);

        if let Value::Dict(x) = dict {
            let values = x.values;
            values.borrow_mut().insert(key, new_value);
        } else {
            panic!("Can only use dict.insert on dicts");
        }

        Value::NIL
    }

    fn remove(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [dict, key] = get_args!(args, 2);

        if let Value::Dict(inner) = dict {
            return inner.values.borrow_mut().remove(&key).unwrap_or(Value::NIL);
        } else {
            panic!("Can only use dict.remove on Dicts");
        }
    }

    fn clear(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);

        if let Value::Dict(inner) = dict {
            inner.values.borrow_mut().clear();
            return Value::NIL;
        } else {
            panic!("Can only use dict.clear on Dicts");
        }
    }

    fn map(vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);
        let func = &args[1];
        let mut new_map = HashMap::new();

        if let Value::Dict(inner) = dict {
            if let Value::Function(f) = func {
                for (key, value) in inner.values.borrow().iter() {
                    vm.state.stack.push(value.clone());
                    vm.state.stack.push(key.clone());
                    vm.call_function(*f.clone(), 2);
                    vm.run(false, true);
                    let new_value = vm.pop();
                    new_map.insert(key.clone(), new_value);
                }

                return Value::Dict(TDict::new(rc!(RefCell::new(new_map))));
            } else {
                panic!("Expected function in dict.map");
            }
        } else {
            panic!("Can only use dict.map on Dicts");
        }
    }

    fn append(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);
        let other = &args[1];

        if let Value::Dict(inner) = dict {
            if let Value::Dict(other_inner) = other {
                inner
                    .values
                    .borrow_mut()
                    .extend(other_inner.values.borrow().clone());
            } else {
                panic!("Can only `append` another Dict on a Dict")
            }
        } else {
            panic!("Can only use dict.append on Dict");
        }

        Value::NIL
    }

    fn concat(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);
        let other = &args[1];

        if let Value::Dict(inner) = dict {
            if let Value::Dict(other_inner) = other {
                let new_values = inner
                    .values
                    .borrow()
                    .clone()
                    .into_iter()
                    .chain(other_inner.values.borrow().clone())
                    .collect::<HashMap<_, _>>();

                return Value::Dict(TDict::new(rc!(RefCell::new(new_values))));
            } else {
                panic!("Can only `concat` another with a Dict")
            }
        } else {
            panic!("Can only use dict.concat on Dict");
        }
    }

    fn copy(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);

        if let Value::Dict(inner) = dict {
            Value::Dict(inner.clone())
        } else {
            panic!("Can only use dict.copy on Dicts");
        }
    }

    fn count(_vm: &mut VM, args: Vec<Value>) -> Value {
        let dict = get_args!(args);
        let item = &args[1];

        if let Value::Dict(inner) = dict {
            let count = inner
                .values
                .borrow()
                .iter()
                .filter(|(_, x)| *x == item)
                .count();
            Value::Number(count as f64)
        } else {
            panic!("Can only use dict.count on Dicts");
        }
    }

    fn contains(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [dict, item] = get_args!(args, 2);

        if let Value::Dict(inner) = dict {
            Value::Bool(inner.values.borrow().values().any(|x| x == &item))
        } else {
            panic!("Can only use dict.contains on Dicts");
        }
    }

    fn contains_key(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [dict, key] = get_args!(args, 2);

        if let Value::Dict(inner) = dict {
            Value::Bool(inner.values.borrow().contains_key(&key))
        } else {
            panic!("Can only use dict.contains_key on Dicts");
        }
    }
}

// LIBRARY
impl Library for DictLib {
    fn get_name(&self) -> &str {
        "dict"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("len") => boxed!(Self::len),
            x if x == hash_u64!("items") => boxed!(Self::items),
            x if x == hash_u64!("keys") => boxed!(Self::keys),
            x if x == hash_u64!("values") => boxed!(Self::values),
            x if x == hash_u64!("get") => boxed!(Self::get),
            x if x == hash_u64!("insert") => boxed!(Self::insert),
            x if x == hash_u64!("remove") => boxed!(Self::remove),
            x if x == hash_u64!("map") => boxed!(Self::map),
            x if x == hash_u64!("clear") => boxed!(Self::clear),
            x if x == hash_u64!("append") => boxed!(Self::append),
            x if x == hash_u64!("concat") => boxed!(Self::concat),
            x if x == hash_u64!("copy") => boxed!(Self::copy),
            x if x == hash_u64!("count") => boxed!(Self::count),
            x if x == hash_u64!("contains") => boxed!(Self::contains),
            x if x == hash_u64!("contains_key") => boxed!(Self::contains_key),

            _ => return None,
        })
    }
}
