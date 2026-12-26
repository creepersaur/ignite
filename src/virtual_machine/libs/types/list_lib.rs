use rand::seq::SliceRandom;

use crate::{
    get_args,
    misc::to_index::to_index,
    virtual_machine::{libs::lib::Library, types::list::TList, value::Value, vm::VM},
};
use std::{cell::RefCell, cmp::Ordering, collections::HashSet};

macro_rules! list_functions {
    ($($name:literal),* $(,)?) => {
        pub const LIST_FUNCTIONS: &[&str] = &[
            $($name),*
        ];

        pub const LIST_FUNCTION_IDS: &[u64] = &[
            $(hash_u64!($name)),*
        ];
    };
}

list_functions![
    "len",
    "push",
    "push_unique",
    "push_n",
    "insert",
    "remove",
    "filter",
    "retain",
    "map",
    "map_enumerate",
    "for_each",
    "pop",
    "clear",
    "append",
	"append_unique",
    "append_left",
    "append_reverse",
    "concat",
    "copy",
    "count",
    "sort",
    "sorted",
    "sort_by",
    "sorted_by",
    "reverse",
    "reversed",
    "fill",
    "rep",
    "shuffle",
    "find",
    "contains",
    "unique",
    "sum",
    "flatten",
    "first",
    "last",
];

pub struct ListLib;

impl ListLib {
    fn len(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            Value::Number(inner.values.borrow().len() as f64)
        } else {
            panic!("Can only use list.len on Lists");
        }
    }

    fn push(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, new_value] = get_args!(args, 2);

        if let Value::List(x) = list {
            x.values.borrow_mut().push(new_value);
        } else {
            panic!("Can only use list.push on Lists")
        }

        Value::NIL
    }

    fn push_unique(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, new_value] = get_args!(args, 2);

        if let Value::List(x) = list {
            if let mut values = x.values.borrow_mut()
                && !values.iter().any(|x| x == &new_value)
            {
                values.push(new_value);
            }
        } else {
            panic!("Can only use list.push_unique on Lists")
        }

        Value::NIL
    }

    fn insert(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, index, new_value] = get_args!(args, 3);

        if let Value::List(x) = list {
            x.values
                .borrow_mut()
                .insert(index.as_number("number key convertion") as usize, new_value);
        } else {
            panic!("Can only use list.insert on Lists");
        }

        Value::NIL
    }

    fn remove(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, index] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::Number(idx) = index {
                let target_index = to_index(idx, inner.values.borrow().len());
                return inner.values.borrow_mut().remove(target_index);
            } else {
                panic!("Expected number as index in list.remove");
            }
        } else {
            panic!("Can only use list.remove on Lists");
        }
    }

    fn pop(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            inner.values.borrow_mut().pop().unwrap_or(Value::NIL)
        } else {
            panic!("Can only use list.pop on Lists");
        }
    }

    fn clear(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            inner.values.borrow_mut().clear();
        } else {
            panic!("Can only use list.clear on Lists");
        }

        Value::NIL
    }

    fn map(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);
        let mut new_array = vec![];

        if let Value::List(inner) = list {
            if let Value::Function(f) = func {
                for i in inner.values.borrow().iter() {
                    vm.state.stack.push(i.clone());
                    vm.call_function(&f, 1);
                    vm.run(false, true);
                    let new_value = vm.pop();
                    new_array.push(new_value);
                }

                return Value::List(TList::new(rc!(RefCell::new(new_array))));
            } else {
                panic!("Expected function in list.map");
            }
        } else {
            panic!("Can only use list.map on Lists");
        }
    }

    fn map_enumerate(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);
        let mut new_array = vec![];

        if let Value::List(inner) = list {
            if let Value::Function(f) = func {
                for (i, v) in inner.values.borrow().iter().enumerate() {
                    vm.state.stack.push(v.clone());
                    vm.state.stack.push(Value::Number(i as f64));
                    vm.call_function(&f, 2);
                    vm.run(false, true);
                    let new_value = vm.pop();
                    new_array.push(new_value);
                }

                return Value::List(TList::new(rc!(RefCell::new(new_array))));
            } else {
                panic!("Expected function in list.map_enumerate");
            }
        } else {
            panic!("Can only use list.map_enumerate on Lists");
        }
    }

    fn for_each(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::Function(f) = func {
                for i in inner.values.borrow().iter() {
                    vm.state.stack.push(i.clone());
                    vm.call_function(&f, 1);
                    vm.run(false, true);
                    vm.pop();
                }

                Value::NIL
            } else {
                panic!("Expected function in list.for_each");
            }
        } else {
            panic!("Can only use list.for_each on Lists");
        }
    }

    fn filter(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);
        let mut new_array = vec![];

        if let Value::List(inner) = list {
            if let Value::Function(f) = func {
                for i in inner.values.borrow().iter() {
                    vm.state.stack.push(i.clone());
                    vm.call_function(&f, 1);
                    vm.run(false, true);
                    let new_value = vm.pop();
                    if new_value.is_truthy() {
                        new_array.push(i.clone());
                    }
                }

                return Value::List(TList::new(rc!(RefCell::new(new_array))));
            } else {
                panic!("Expected function in list.filter");
            }
        } else {
            panic!("Can only use list.filter on Lists");
        }
    }

    fn retain(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::Function(f) = func {
                inner.values.borrow_mut().retain(|i| {
                    vm.state.stack.push(i.clone());
                    vm.call_function(&f, 1);
                    vm.run(false, true);
                    let new_value = vm.pop();
                    new_value.is_truthy()
                });

                return Value::NIL;
            } else {
                panic!("Expected function in list.filter");
            }
        } else {
            panic!("Can only use list.filter on Lists");
        }
    }

    fn append(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, other] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::List(other_inner) = other {
                inner
                    .values
                    .borrow_mut()
                    .extend(other_inner.values.borrow().clone());
            } else {
                panic!("Can only `append` another List/Tuple on a List")
            }
        } else {
            panic!("Can only use list.append on Lists");
        }

        Value::NIL
    }

    fn append_unique(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, other] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::List(other_inner) = other {
                let mut target = inner.values.borrow_mut();
                let source = other_inner.values.borrow();

                let mut seen: HashSet<Value> = target.iter().cloned().collect();
                for item in source.iter() {
                    if seen.insert(item.clone()) {
                        target.push(item.clone());
                    }
                }
            } else {
                panic!("Can only `append_unique` another List/Tuple on a List")
            }
        } else {
            panic!("Can only use list.append_unique on Lists");
        }

        Value::NIL
    }

    fn append_reverse(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, other] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::List(other_inner) = other {
                let reversed: Vec<Value> =
                    other_inner.values.borrow().iter().rev().cloned().collect();
                inner.values.borrow_mut().extend(reversed);
            } else {
                panic!("Can only `append_reverse` another List on a List");
            }
        } else {
            panic!("Can only use list.append_reverse on Lists");
        }

        Value::NIL
    }

    fn append_left(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, other] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::List(other_inner) = other {
                let mut target = inner.values.borrow_mut();
                let source = other_inner.values.borrow();

                target.splice(0..0, source.iter().cloned());
            } else {
                panic!("Can only `append_left` another List/Tuple on a List")
            }
        } else {
            panic!("Can only use list.append_left on Lists");
        }

        Value::NIL
    }

    fn concat(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, other] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::List(other_inner) = other {
                let new_values = [
                    inner.values.borrow().clone(),
                    other_inner.values.borrow().clone(),
                ]
                .concat();

                return Value::List(TList::new(rc!(RefCell::new(new_values))));
            } else {
                panic!("Can only `concat` another List/Tuple with a List")
            }
        } else {
            panic!("Can only use list.concat on Lists");
        }
    }

    fn copy(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            Value::List(TList::from(inner.values.borrow().clone()))
        } else {
            panic!("Can only use list.copy on Lists");
        }
    }

    fn count(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, item] = get_args!(args, 2);

        if let Value::List(inner) = list {
            let count = inner.values.borrow().iter().filter(|x| x == &&item).count();
            Value::Number(count as f64)
        } else {
            panic!("Can only use list.count on Lists");
        }
    }

    fn find(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, item] = get_args!(args, 2);

        if let Value::List(inner) = list {
            match inner.values.borrow().iter().position(|x| x == &item) {
                Some(idx) => Value::Number(idx as f64),
                None => Value::Number(-1.0),
            }
        } else {
            panic!("Can only use list.find on Lists");
        }
    }

    fn contains(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, item] = get_args!(args, 2);

        if let Value::List(inner) = list {
            Value::Bool(inner.values.borrow().iter().any(|x| x == &item))
        } else {
            panic!("Can only use list.contains on Lists");
        }
    }

    fn sort(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            inner
                .values
                .borrow_mut()
                .sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            list.clone()
        } else {
            panic!("Can only use list.sort on Lists");
        }
    }

    fn sorted(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            let mut cloned_values = inner.values.borrow().clone();
            cloned_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            Value::List(TList::new(rc!(RefCell::new(cloned_values))))
        } else {
            panic!("Can only use list.sort on Lists");
        }
    }

    fn sort_by_values(vm: &mut VM, values: &mut Vec<Value>, func: Value, fn_name: &str) {
        if let Value::Function(f) = func {
            let mut sort_error: Option<String> = None;

            values.sort_by(|a, b| {
                if sort_error.is_some() {
                    return Ordering::Equal;
                }

                vm.state.stack.push(a.clone());
                vm.state.stack.push(b.clone());
                vm.call_function(&f, 2);
                vm.run(false, true);
                let result = vm.pop();

                match result {
                    Value::Number(n) => {
                        if n < 0.0 {
                            Ordering::Less
                        } else if n > 0.0 {
                            Ordering::Greater
                        } else {
                            Ordering::Equal
                        }
                    }
                    Value::Bool(is_less) => {
                        if is_less {
                            Ordering::Less
                        } else {
                            Ordering::Greater
                        }
                    }
                    other => {
                        sort_error = Some(format!(
                            "Expected number or bool from comparator in list.{fn_name}, got {:?}",
                            other
                        ));
                        Ordering::Equal
                    }
                }
            });

            if let Some(err) = sort_error {
                panic!("{err}");
            }
        } else {
            panic!("Expected function in list.{fn_name}");
        }
    }

    fn sort_by(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);

        if let Value::List(inner) = &list {
            let mut values = inner.values.borrow_mut();
            Self::sort_by_values(vm, &mut values, func, "sort_by");
            list.clone()
        } else {
            panic!("Can only use list.sort_by on Lists");
        }
    }

    fn sorted_by(vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, func] = get_args!(args, 2);

        if let Value::List(inner) = list {
            let mut cloned_values = inner.values.borrow().clone();
            Self::sort_by_values(vm, &mut cloned_values, func, "sorted_by");
            Value::List(TList::new(rc!(RefCell::new(cloned_values))))
        } else {
            panic!("Can only use list.sorted_by on Lists");
        }
    }

    fn reverse(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            inner.values.borrow_mut().reverse();
            list.clone()
        } else {
            panic!("Can only use list.reverse on Lists");
        }
    }

    fn reversed(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            let mut cloned_values = inner.values.borrow().clone();
            cloned_values.reverse();
            Value::List(TList::new(rc!(RefCell::new(cloned_values))))
        } else {
            panic!("Can only use list.reverse on Lists");
        }
    }

    fn fill(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, value] = get_args!(args, 2);

        if let Value::List(inner) = list {
            inner.values.borrow_mut().fill(value);
        } else {
            panic!("Can only use list.fill on Lists");
        }

        Value::NIL
    }

    fn rep(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, value] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::Number(n) = value {
                return Value::List(TList::new(rc!(RefCell::new(
                    std::iter::repeat(&*inner.values.borrow())
                        .take(n as usize)
                        .flatten()
                        .cloned()
                        .collect()
                ))));
            } else {
                panic!("Can only list.repeat with a number")
            }
        } else {
            panic!("Can only use list.repeat on Lists");
        }
    }

    fn push_n(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [list, value, num] = get_args!(args, 3);

        if let Value::List(inner) = list {
            if let Value::Number(n) = num {
                inner
                    .values
                    .borrow_mut()
                    .extend((0..n as usize).map(|_| value.clone()));
            } else {
                panic!("list.push_n requires a `number` of times as first argument")
            }
        } else {
            panic!("Can only use list.push_n on Lists");
        }

        Value::NIL
    }

    fn shuffle(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            let mut values = inner.values.borrow_mut();
            values.shuffle(&mut rand::rng());
            list.clone()
        } else {
            panic!("Can only use list.shuffle on Lists");
        }
    }

    fn unique(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            let mut seen = HashSet::new();

            Value::List(TList::from(
                inner
                    .values
                    .borrow()
                    .iter()
                    .filter_map(|c| seen.insert(c).then_some(c.clone()))
                    .collect::<Vec<_>>(),
            ))
        } else {
            panic!("Can only use list.unique on strings");
        }
    }

    fn sum(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            let mut total = 0.0;
            for item in inner.values.borrow().iter() {
                if let Value::Number(n) = item {
                    total += *n;
                } else {
                    panic!(
                        "Can only use list.sum on lists of numbers, got `{}`",
                        item.get_type()
                    );
                }
            }
            Value::Number(total)
        } else {
            panic!("Can only use list.sum on Lists");
        }
    }

    fn flatten_into(values: &[Value], depth: isize, out: &mut Vec<Value>) {
        for item in values {
            match item {
                Value::List(inner) if depth != 0 => {
                    let next_depth = if depth > 0 { depth - 1 } else { -1 };
                    Self::flatten_into(&inner.values.borrow(), next_depth, out);
                }
                Value::Tuple(inner) if depth != 0 => {
                    let next_depth = if depth > 0 { depth - 1 } else { -1 };
                    Self::flatten_into(&inner.values.borrow(), next_depth, out); // or inner.as_slice() / borrow()
                }
                other => out.push(other.clone()),
            }
        }
    }

    fn flatten(_vm: &mut VM, args: Vec<Value>) -> Value {
        let (list, depth) = match args.len() {
            1 => {
                let [list] = get_args!(args, 1);
                (list, 1_isize)
            }
            2 => {
                let [list, depth_val] = get_args!(args, 2);
                let depth = match depth_val {
                    Value::Number(n) => n as isize,
                    other => panic!(
                        "Expected number as depth in list.flatten, got `{}`",
                        other.get_type()
                    ),
                };
                (list, depth)
            }
            _ => panic!("list.flatten expects 1 or 2 arguments"),
        };

        if let Value::List(inner) = list {
            let mut flattened = Vec::new();
            Self::flatten_into(&inner.values.borrow(), depth, &mut flattened);
            Value::List(TList::new(rc!(RefCell::new(flattened))))
        } else {
            panic!("Can only use list.flatten on Lists");
        }
    }

    fn first(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            inner.values.borrow().first().cloned().unwrap_or(Value::NIL)
        } else {
            panic!("Can only use list.first on Lists");
        }
    }

    fn last(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::List(inner) = list {
            inner.values.borrow().last().cloned().unwrap_or(Value::NIL)
        } else {
            panic!("Can only use list.last on Lists");
        }
    }
}

// LIBRARY
impl Library for ListLib {
    fn get_name(&self) -> &str {
        "list"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("len") => boxed!(Self::len),
            x if x == hash_u64!("push") => boxed!(Self::push),
            x if x == hash_u64!("push_n") => boxed!(Self::push_n),
            x if x == hash_u64!("push_unique") => boxed!(Self::push_unique),
            x if x == hash_u64!("insert") => boxed!(Self::insert),
            x if x == hash_u64!("remove") => boxed!(Self::remove),
            x if x == hash_u64!("filter") => boxed!(Self::filter),
            x if x == hash_u64!("retain") => boxed!(Self::retain),
            x if x == hash_u64!("map") => boxed!(Self::map),
            x if x == hash_u64!("map_enumerate") => boxed!(Self::map_enumerate),
            x if x == hash_u64!("for_each") => boxed!(Self::for_each),
            x if x == hash_u64!("pop") => boxed!(Self::pop),
            x if x == hash_u64!("clear") => boxed!(Self::clear),
            x if x == hash_u64!("append") => boxed!(Self::append),
            x if x == hash_u64!("append_unique") => boxed!(Self::append_unique),
            x if x == hash_u64!("append_left") => boxed!(Self::append_left),
            x if x == hash_u64!("append_reverse") => boxed!(Self::append_reverse),
            x if x == hash_u64!("concat") => boxed!(Self::concat),
            x if x == hash_u64!("copy") => boxed!(Self::copy),
            x if x == hash_u64!("count") => boxed!(Self::count),
            x if x == hash_u64!("find") => boxed!(Self::find),
            x if x == hash_u64!("contains") => boxed!(Self::contains),
            x if x == hash_u64!("sort") => boxed!(Self::sort),
            x if x == hash_u64!("sorted") => boxed!(Self::sorted),
            x if x == hash_u64!("sort_by") => boxed!(Self::sort_by),
            x if x == hash_u64!("sorted_by") => boxed!(Self::sorted_by),
            x if x == hash_u64!("reverse") => boxed!(Self::reverse),
            x if x == hash_u64!("reversed") => boxed!(Self::reversed),
            x if x == hash_u64!("fill") => boxed!(Self::fill),
            x if x == hash_u64!("rep") => boxed!(Self::rep),
            x if x == hash_u64!("shuffle") => boxed!(Self::shuffle),
            x if x == hash_u64!("unique") => boxed!(Self::unique),
            x if x == hash_u64!("sum") => boxed!(Self::sum),
            x if x == hash_u64!("flatten") => boxed!(Self::flatten),
            x if x == hash_u64!("first") => boxed!(Self::first),
            x if x == hash_u64!("last") => boxed!(Self::last),

            _ => return None,
        })
    }
}
