use crate::virtual_machine::{
    libs::lib::Library,
    types::{dict::TDict, list::TList, string::TString},
    value::Value,
    vm::VM,
};
use serde_json::{Map, Number, Value as J};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub struct JSONLib;

fn from_json(j: J) -> Value {
    match j {
        J::Null => Value::NIL,
        J::Bool(b) => Value::Bool(b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => Value::String(TString::new(s)),
        J::Array(a) => Value::List(TList::from(
            a.into_iter().map(from_json).collect::<Vec<_>>(),
        )),
        J::Object(o) => {
            let map: HashMap<Value, Value> = o
                .into_iter()
                .map(|(k, v)| (Value::String(TString::new(k)), from_json(v)))
                .collect();
            Value::Dict(TDict::new(Rc::new(RefCell::new(map))))
        }
    }
}

fn to_json(v: &Value) -> J {
    match v {
        Value::NIL => J::Null,
        Value::Bool(b) => J::Bool(*b),
        Value::Number(n) => Number::from_f64(*n).map_or(J::Null, J::Number), // NaN/inf -> null
        Value::Char(c) => J::String(c.to_string()),
        Value::String(s) => J::String(s.0.to_string()),
        Value::List(l) | Value::Tuple(l) => {
            J::Array(l.values.borrow().iter().map(to_json).collect())
        }
        Value::Dict(d) => {
            let mut map = Map::new();
            for (k, v) in d.values.borrow().iter() {
                map.insert(k.to_string(false), to_json(v));
            }
            J::Object(map)
        }
        other => panic!("JSON: cannot serialize {}", other.get_type()),
    }
}

impl JSONLib {
    // JSON.parse(text)
    fn parse(_vm: &mut VM, args: Vec<Value>) -> Value {
        let Some(Value::String(s)) = args.first() else {
            panic!("JSON.parse(text) expects a string");
        };
        match serde_json::from_str::<J>(&s.0) {
            Ok(j) => from_json(j),
            Err(e) => panic!("JSON.parse: {e}"),
        }
    }

    // JSON.stringify(value) / JSON.stringify(value, pretty)
    fn stringify(_vm: &mut VM, args: Vec<Value>) -> Value {
        // args arrive reversed: last script arg first
        let (value, pretty) = match args.len() {
            1 => (&args[0], false),
            2 => (&args[1], args[0].is_truthy()),
            _ => panic!("JSON.stringify(value, pretty?) takes 1 or 2 args"),
        };
        let j = to_json(value);
        let out = if pretty {
            serde_json::to_string_pretty(&j)
        } else {
            serde_json::to_string(&j)
        }
        .unwrap();
        Value::String(TString::new(out))
    }
}

impl Library for JSONLib {
    fn get_name(&self) -> &str {
        "JSON"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            x if x == hash_u64!("parse") => boxed!(Self::parse),
            x if x == hash_u64!("stringify") => boxed!(Self::stringify),
            _ => return None,
        })
    }
}
