use crate::{
    get_args,
    misc::to_index::to_index,
    virtual_machine::{
        libs::lib::Library,
        types::{list::TList, string::TString},
        value::Value,
        vm::VM,
    },
};
use rand::seq::{IteratorRandom, SliceRandom};
use std::cell::RefCell;
use std::collections::HashSet;

macro_rules! string_functions {
    ($($name:literal),* $(,)?) => {
        pub const STRING_FUNCTIONS: &[&str] = &[
            $($name),*
        ];

        pub const STRING_FUNCTION_IDS: &[u64] = &[
            $(hash_u64!($name)),*
        ];
    };
}

string_functions![
    "len",
    "concat",
    "copy",
    "count",
    "reverse",
    "rep",
    "chars",
    "random",
    "lines",
    "bytes",
    "split",
    "split_terminator",
    "upper",
    "lower",
    "remove_whitespace",
    "trim",
    "ltrim",
    "rtrim",
    "trim_by",
    "ltrim_by",
    "rtrim_by",
    "split_trim",
    "split_whitespace",
    "strip_prefix",
    "strip_suffix",
    "unique",
    "shuffled",
    "replace",
    "replace_char",
    "starts_with",
    "ends_with",
    "find",
    "contains",
    "title",
    "capitalize",
    "center",
    "ljust",
    "rjust",
    "is_upper",
    "is_lower",
    "is_numeric",
    "is_alphanumeric",
    "is_alpha",
    "is_ascii",
    "is_empty",
    "is_whitespace",
    "join",
    "get",
    "first",
    "last",
];

pub struct StringLib;

impl StringLib {
    fn len(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Number(inner.0.len() as f64)
        } else {
            panic!("Can only use string.len on strings");
        }
    }

    fn join(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, list] = get_args!(args, 2);

        if let Value::List(inner) = list {
            if let Value::String(t) = string {
                Value::String(TString::new(
                    inner
                        .values
                        .borrow()
                        .iter()
                        .map(|x| x.to_string(false))
                        .collect::<Vec<_>>()
                        .join(&t.0),
                ))
            } else {
                panic!("Expected string for separator");
            }
        } else {
            panic!("Can only use string.concat on a list");
        }
    }

    fn concat(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, other] = get_args!(args, 2);

        if let Value::String(inner) = string {
            return Value::String(TString::new(format!(
                "{}{}",
                inner.0,
                other.to_string(false)
            )));
        } else {
            panic!("Can only use string.concat on strings");
        }
    }

    fn copy(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString(std::rc::Rc::from(&*inner.0)))
        } else {
            panic!("Can only use string.copy on strings");
        }
    }

    fn count(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, item] = get_args!(args, 2);

        if let Value::String(inner) = string {
            let count = inner.0.matches(&*item.to_string(false)).count();
            Value::Number(count as f64)
        } else {
            panic!("Can only use string.count on strings");
        }
    }

    fn reverse(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(inner.0.chars().rev().collect::<String>()))
        } else {
            panic!("Can only use string.reverse on strings");
        }
    }

    fn rep(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, value] = get_args!(args, 2);

        if let Value::String(inner) = string {
            if let Value::Number(n) = value {
                return Value::String(TString::new(inner.0.repeat(n as usize)));
            } else {
                panic!("Can only string.repeat with a number")
            }
        } else {
            panic!("Can only use string.repeat on strings");
        }
    }

    fn bytes(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            return Value::List(TList::new(rc!(RefCell::new(
                inner
                    .0
                    .bytes()
                    .map(|x| Value::Number(x as f64))
                    .collect::<Vec<_>>()
            ))));
        } else {
            panic!("Can only use string.bytes on strings");
        }
    }

    fn chars(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            return Value::List(TList::new(rc!(RefCell::new(
                inner.0.chars().map(|x| Value::Char(x)).collect::<Vec<_>>()
            ))));
        } else {
            panic!("Can only use string.chars on strings");
        }
    }

    fn random(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            if let Some(c) = inner.0.chars().choose(&mut rand::rng()) {
                Value::Char(c)
            } else {
                Value::NIL
            }
        } else {
            panic!("Can only use string.random on strings");
        }
    }

    fn lines(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            return Value::List(TList::new(rc!(RefCell::new(
                inner
                    .0
                    .lines()
                    .map(|x| Value::string(x))
                    .collect::<Vec<_>>()
            ))));
        } else {
            panic!("Can only use string.chars on strings");
        }
    }

    fn split(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);
        let new_value = args.get(1).unwrap_or(&Value::NIL);

        if let Value::String(inner) = string {
            if let Value::String(value) = new_value {
                Value::List(TList::new(rc!(RefCell::new(
                    inner
                        .0
                        .split(&*value.0)
                        .map(|x: &str| Value::String(TString::from_str(x)))
                        .collect::<Vec<_>>()
                ))))
            } else if let Value::Char(c) = new_value {
                Value::List(TList::new(rc!(RefCell::new(
                    inner
                        .0
                        .split(*c)
                        .map(|x: &str| Value::String(TString::from_str(x)))
                        .collect::<Vec<_>>()
                ))))
            } else if Value::NIL == *new_value {
                Value::List(TList::new(rc!(RefCell::new(
                    inner
                        .0
                        .split(" ")
                        .map(|x: &str| Value::String(TString::from_str(x)))
                        .collect::<Vec<_>>()
                ))))
            } else {
                panic!("Can only split() a string value with a string separator")
            }
        } else {
            panic!("Can only use string.split on strings")
        }
    }

    fn split_terminator(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, terminator] = get_args!(args, 2);

        if let Value::String(inner) = string {
            if let Value::String(value) = terminator {
                Value::List(TList::new(rc!(RefCell::new(
                    inner
                        .0
                        .split_terminator(&*value.0)
                        .map(|x: &str| Value::String(TString::from_str(x)))
                        .collect::<Vec<_>>()
                ))))
            } else if let Value::Char(c) = terminator {
                Value::List(TList::new(rc!(RefCell::new(
                    inner
                        .0
                        .split_terminator(c)
                        .map(|x: &str| Value::String(TString::from_str(x)))
                        .collect::<Vec<_>>()
                ))))
            } else if let Value::List(list) = terminator {
                let borrowed = list.values.borrow();
                let mut bufs = Vec::with_capacity(borrowed.len());
                let mut pats = Vec::with_capacity(borrowed.len());

                for val in borrowed.iter() {
                    let mut buf = [0; 4];
                    let s = val.as_str(&mut buf).to_owned();
                    bufs.push(s);
                }
                for s in &bufs {
                    pats.push(s.as_str());
                }

                let mut pieces = vec![&*inner.0];
                for pat in pats {
                    pieces = pieces
                        .into_iter()
                        .flat_map(|piece| piece.split_terminator(pat))
                        .collect();
                }

                Value::List(TList::new(rc!(RefCell::new(
                    pieces
                        .into_iter()
                        .map(|x| Value::String(TString::from_str(x)))
                        .collect::<Vec<_>>()
                ))))
            } else {
                panic!(
                    "Can only split_terminator() a string value with a string, char, or list separator"
                )
            }
        } else {
            panic!("Can only use string.split_terminator on strings")
        }
    }

    fn upper(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(inner.0.to_uppercase()))
        } else {
            panic!("Can only use string.upper on strings");
        }
    }

    fn lower(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(inner.0.to_lowercase()))
        } else {
            panic!("Can only use string.lower on strings");
        }
    }

    fn get(vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, index] = get_args!(args, 2);

        if let Value::String(_) = string {
            string.get_member(vm, &index, false)
        } else {
            panic!("Can only use string.get on strings");
        }
    }

    fn first(vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(_) = string {
            string.get_member(vm, &Value::Number(0.0), false)
        } else {
            panic!("Can only use string.first on strings");
        }
    }

    fn last(vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(_) = string {
            string.get_member(vm, &Value::Number(-1.0), false)
        } else {
            panic!("Can only use string.last on strings");
        }
    }

    // --- Trim ---

    /// remove_whitespace() -> string  (strips all whitespace, including \r and \n)
    fn remove_whitespace(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(
                inner
                    .0
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>(),
            ))
        } else {
            panic!("Can only use string.remove_whitespace on strings");
        }
    }

    fn trim(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(inner.0.trim().to_string()))
        } else {
            panic!("Can only use string.trim on strings");
        }
    }

    fn ltrim(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(inner.0.trim_start().to_string()))
        } else {
            panic!("Can only use string.ltrim on strings");
        }
    }

    fn rtrim(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::String(TString::new(inner.0.trim_end().to_string()))
        } else {
            panic!("Can only use string.rtrim on strings");
        }
    }

    fn trim_by(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, chars] = get_args!(args, 2);

        if let Value::String(inner) = string {
            match chars {
                Value::String(chars) => Value::String(TString::new(
                    inner.0.trim_matches(|c| chars.0.contains(c)).to_string(),
                )),
                Value::Char(c) => Value::String(TString::new(inner.0.trim_matches(c).to_string())),
                _ => panic!("string.trim_by: expected a string or char"),
            }
        } else {
            panic!("Can only use string.trim_by on strings");
        }
    }

    fn ltrim_by(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, chars] = get_args!(args, 2);

        if let Value::String(inner) = string {
            match chars {
                Value::String(chars) => Value::String(TString::new(
                    inner
                        .0
                        .trim_start_matches(|c| chars.0.contains(c))
                        .to_string(),
                )),
                Value::Char(c) => {
                    Value::String(TString::new(inner.0.trim_start_matches(c).to_string()))
                }
                _ => panic!("string.ltrim_by: expected a string or char"),
            }
        } else {
            panic!("Can only use string.ltrim_by on strings");
        }
    }

    fn rtrim_by(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, chars] = get_args!(args, 2);

        if let Value::String(inner) = string {
            match chars {
                Value::String(chars) => Value::String(TString::new(
                    inner
                        .0
                        .trim_end_matches(|c| chars.0.contains(c))
                        .to_string(),
                )),
                Value::Char(c) => {
                    Value::String(TString::new(inner.0.trim_end_matches(c).to_string()))
                }
                _ => panic!("string.rtrim_by: expected a string or char"),
            }
        } else {
            panic!("Can only use string.rtrim_by on strings");
        }
    }

    fn unique(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            let mut seen = HashSet::new();

            Value::String(TString::new(
                inner
                    .0
                    .chars()
                    .filter(|c| seen.insert(*c))
                    .collect::<String>(),
            ))
        } else {
            panic!("Can only use string.unique on strings");
        }
    }

    fn shuffled(_vm: &mut VM, args: Vec<Value>) -> Value {
        let list = get_args!(args);

        if let Value::String(inner) = list {
            fn shuffle_random(s: &str) -> String {
                let mut chars: Vec<char> = s.chars().collect();
                chars.shuffle(&mut rand::rng());
                chars.into_iter().collect()
            }

            Value::String(TString::new(shuffle_random(&inner.0)))
        } else {
            panic!("Can only use string.shuffled on Lists");
        }
    }

    // --- Search & Replace ---

    /// replace(old, new) -> string
    fn replace(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, old_val, new_val] = get_args!(args, 3);

        if let Value::String(inner) = string {
            let old = old_val.to_string(false);
            let new = new_val.to_string(false);
            Value::String(TString::new(inner.0.replace(&*old, &new)))
        } else {
            panic!("Can only use string.replace on strings");
        }
    }

    /// replace_char(pos, new) -> string
    fn replace_char(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, pos, new_char] = get_args!(args, 3);

        if let Value::String(inner) = string {
            let index = match pos {
                Value::Number(n) => n,
                _ => panic!("Can only use string.replace_char with a number index"),
            };

            let replacement = match new_char {
                Value::Char(c) => c,
                Value::String(s) => {
                    let mut chars = s.0.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => c,
                        _ => panic!(
                            "string.replace_char: replacement string must be a single character"
                        ),
                    }
                }
                _ => panic!("Can only use string.replace_char with a char or single-char string"),
            };

            let mut chars: Vec<char> = inner.0.chars().collect();
            let target_index = to_index(index, chars.len());
            chars[target_index] = replacement;

            Value::String(TString::new(chars.into_iter().collect()))
        } else {
            panic!("Can only use string.replace_char on strings");
        }
    }

    /// find(sub) -> number (index) or nil if not found
    fn find(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, sub] = get_args!(args, 2);

        if let Value::String(inner) = string {
            let needle = sub.to_string(false);
            match inner.0.find(&*needle) {
                Some(idx) => Value::Number(idx as f64),
                None => Value::NIL,
            }
        } else {
            panic!("Can only use string.find on strings");
        }
    }

    /// contains(sub) -> true or false if not found
    fn contains(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, sub] = get_args!(args, 2);

        if let Value::String(inner) = string {
            match &sub {
                Value::Char(c) => Value::Bool(inner.0.contains(*c)),
                _ => Value::Bool(inner.0.contains(&*sub.to_string(false))),
            }
        } else {
            panic!("Can only use string.contains on strings");
        }
    }

    /// starts_with(prefix) -> bool
    fn starts_with(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, prefix] = get_args!(args, 2);

        if let Value::String(inner) = string {
            let p = prefix.to_string(false);
            Value::Bool(inner.0.starts_with(&*p))
        } else {
            panic!("Can only use string.starts_with on strings");
        }
    }

    /// ends_with(suffix) -> bool
    fn ends_with(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, suffix] = get_args!(args, 2);

        if let Value::String(inner) = string {
            let s = suffix.to_string(false);
            Value::Bool(inner.0.ends_with(&*s))
        } else {
            panic!("Can only use string.ends_with on strings");
        }
    }

    // --- Case Conversion ---

    /// title() -> string  (Title Case Every Word)
    fn title(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            let titled = inner
                .0
                .split_whitespace()
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        None => String::new(),
                        Some(first) => {
                            first.to_uppercase().collect::<String>()
                                + &chars.as_str().to_lowercase()
                        }
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            Value::String(TString::new(titled))
        } else {
            panic!("Can only use string.title on strings");
        }
    }

    // --- Padding / Alignment ---

    /// center(width) or center(width, fill_char) -> string
    fn center(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, fill_val, width_val] = get_args!(args, 3);

        if let Value::String(inner) = string {
            let width = if let Value::Number(n) = width_val {
                n as usize
            } else {
                panic!("string.center: width must be a number");
            };

            let fill = match fill_val {
                Value::Char(c) => c,
                Value::NIL => ' ',
                _ => panic!("string.center: fill must be a char or nil"),
            };

            let len = inner.0.chars().count();
            if len >= width {
                return Value::String(inner.clone());
            }
            let total_pad = width - len;
            let left_pad = total_pad / 2;
            let right_pad = total_pad - left_pad;
            let result = format!(
                "{}{}{}",
                fill.to_string().repeat(left_pad),
                inner.0,
                fill.to_string().repeat(right_pad)
            );
            Value::String(TString::new(result))
        } else {
            panic!("Can only use string.center on strings");
        }
    }

    /// ljust(width) or ljust(width, fill_char) -> string
    fn ljust(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, fill_val, width_val] = get_args!(args, 3);

        if let Value::String(inner) = string {
            let width = if let Value::Number(n) = width_val {
                n as usize
            } else {
                panic!("string.ljust: width must be a number");
            };

            let fill = match fill_val {
                Value::Char(c) => c,
                Value::NIL => ' ',
                _ => panic!("string.ljust: fill must be a char or nil"),
            };

            let len = inner.0.chars().count();
            if len >= width {
                return Value::String(inner.clone());
            }
            let result = format!("{}{}", inner.0, fill.to_string().repeat(width - len));
            Value::String(TString::new(result))
        } else {
            panic!("Can only use string.ljust on strings");
        }
    }

    /// rjust(width) or rjust(width, fill_char) -> string
    fn rjust(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, fill_val, width_val] = get_args!(args, 3);

        if let Value::String(inner) = string {
            let width = if let Value::Number(n) = width_val {
                n as usize
            } else {
                panic!("string.rjust: width must be a number");
            };

            let fill = match fill_val {
                Value::Char(c) => c,
                Value::NIL => ' ',
                _ => panic!("string.rjust: fill must be a char or nil"),
            };

            let len = inner.0.chars().count();
            if len >= width {
                return Value::String(inner.clone());
            }
            let result = format!("{}{}", fill.to_string().repeat(width - len), inner.0);
            Value::String(TString::new(result))
        } else {
            panic!("Can only use string.rjust on strings");
        }
    }

    // --- Predicate / is_* ---

    /// is_upper() -> bool  (non-empty and all cased chars are uppercase)
    fn is_upper(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            let has_cased = inner.0.chars().any(|c| c.is_alphabetic());
            Value::Bool(has_cased && inner.0.chars().all(|c| !c.is_lowercase()))
        } else {
            panic!("Can only use string.is_upper on strings");
        }
    }

    /// is_lower() -> bool  (non-empty and all cased chars are lowercase)
    fn is_lower(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            let has_cased = inner.0.chars().any(|c| c.is_alphabetic());
            Value::Bool(has_cased && inner.0.chars().all(|c| !c.is_uppercase()))
        } else {
            panic!("Can only use string.is_lower on strings");
        }
    }

    /// is_numeric() -> bool  (all chars are numeric / digit)
    fn is_numeric(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Bool(!inner.0.is_empty() && inner.0.chars().all(|c| c.is_numeric()))
        } else {
            panic!("Can only use string.is_numeric on strings");
        }
    }

    /// is_alphanumeric() -> bool
    fn is_alphanumeric(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Bool(!inner.0.is_empty() && inner.0.chars().all(|c| c.is_alphanumeric()))
        } else {
            panic!("Can only use string.is_alphanumeric on strings");
        }
    }

    /// is_alpha() -> bool  (all chars are alphabetic)
    fn is_alpha(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Bool(!inner.0.is_empty() && inner.0.chars().all(|c| c.is_alphabetic()))
        } else {
            panic!("Can only use string.is_alpha on strings");
        }
    }

    /// is_ascii() -> bool  (all chars are ASCII)
    fn is_ascii(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Bool(inner.0.is_ascii())
        } else {
            panic!("Can only use string.is_ascii on strings");
        }
    }

    /// is_empty() -> bool
    fn is_empty(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Bool(inner.0.is_empty())
        } else {
            panic!("Can only use string.is_empty on strings");
        }
    }

    /// is_whitespace() -> bool  (non-empty and all chars are whitespace)
    fn is_whitespace(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::Bool(!inner.0.is_empty() && inner.0.chars().all(|c| c.is_whitespace()))
        } else {
            panic!("Can only use string.is_whitespace on strings");
        }
    }

    /// split_trim(sep?) -> list  (splits, then trims each piece; sep defaults to ",")
    fn split_trim(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);
        let sep = args.get(1).unwrap_or(&Value::NIL);

        if let Value::String(inner) = string {
            let pieces: Vec<&str> = match sep {
                Value::String(v) => inner.0.split(&*v.0).collect(),
                Value::Char(c) => inner.0.split(*c).collect(),
                Value::NIL => inner.0.split(',').collect(),
                _ => panic!("Can only split_trim() a string with a string or char separator"),
            };

            Value::List(TList::new(rc!(RefCell::new(
                pieces
                    .into_iter()
                    .map(|x| Value::String(TString::from_str(x.trim())))
                    .collect::<Vec<_>>()
            ))))
        } else {
            panic!("Can only use string.split_trim on strings");
        }
    }

    /// split_whitespace() -> list  (splits on any whitespace run, no empty pieces)
    fn split_whitespace(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            Value::List(TList::new(rc!(RefCell::new(
                inner
                    .0
                    .split_whitespace()
                    .map(|x| Value::String(TString::from_str(x)))
                    .collect::<Vec<_>>()
            ))))
        } else {
            panic!("Can only use string.split_whitespace on strings");
        }
    }

    /// strip_prefix(prefix) -> (string, bool)  (unchanged if prefix is absent, bool says if stripped)
    fn strip_prefix(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, prefix] = get_args!(args, 2);

        if let Value::String(inner) = string {
            let p = prefix.to_string(false);
            let s = &inner.0;
			let stripped = s.strip_prefix(&*p);

            Value::Tuple(TList::new_tuple(rc!(RefCell::new(vec![
				Value::String(TString::new(stripped.unwrap_or(s).to_string())),
				Value::Bool(stripped.is_some())
			]))))
        } else {
            panic!("Can only use string.strip_prefix on strings");
        }
    }

    /// strip_suffix(suffix) -> (string, bool)  (unchanged if suffix is absent, bool says if stripped)
    fn strip_suffix(_vm: &mut VM, args: Vec<Value>) -> Value {
        let [string, suffix] = get_args!(args, 2);

        if let Value::String(inner) = string {
            let p = suffix.to_string(false);
            let s: &str = &inner.0;
            let stripped = s.strip_suffix(&*p);

            Value::Tuple(TList::new_tuple(rc!(RefCell::new(vec![
				Value::String(TString::new(stripped.unwrap_or(s).to_string())),
				Value::Bool(stripped.is_some())
			]))))
        } else {
            panic!("Can only use string.strip_suffix on strings");
        }
    }

    /// capitalize() -> string  (first char upper, rest lower)
    fn capitalize(_vm: &mut VM, args: Vec<Value>) -> Value {
        let string = get_args!(args);

        if let Value::String(inner) = string {
            let mut chars = inner.0.chars();
            let out = match chars.next() {
                None => String::new(),
                Some(f) => f.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
            };
            Value::String(TString::new(out))
        } else {
            panic!("Can only use string.capitalize on strings");
        }
    }
}

// LIBRARY
impl Library for StringLib {
    fn get_name(&self) -> &str {
        "string"
    }

    fn get_function(&self, name: u64) -> Option<Box<dyn Fn(&mut VM, Vec<Value>) -> Value>> {
        Some(match name {
            // Original
            x if x == hash_u64!("len") => boxed!(Self::len),
            x if x == hash_u64!("concat") => boxed!(Self::concat),
            x if x == hash_u64!("copy") => boxed!(Self::copy),
            x if x == hash_u64!("count") => boxed!(Self::count),
            x if x == hash_u64!("reverse") => boxed!(Self::reverse),
            x if x == hash_u64!("rep") => boxed!(Self::rep),
            x if x == hash_u64!("bytes") => boxed!(Self::bytes),
            x if x == hash_u64!("chars") => boxed!(Self::chars),
            x if x == hash_u64!("random") => boxed!(Self::random),
            x if x == hash_u64!("lines") => boxed!(Self::lines),
            x if x == hash_u64!("split") => boxed!(Self::split),
            x if x == hash_u64!("split_terminator") => boxed!(Self::split_terminator),
            x if x == hash_u64!("upper") => boxed!(Self::upper),
            x if x == hash_u64!("lower") => boxed!(Self::lower),
            x if x == hash_u64!("unique") => boxed!(Self::unique),
            x if x == hash_u64!("shuffled") => boxed!(Self::shuffled),
            x if x == hash_u64!("get") => boxed!(Self::get),
            x if x == hash_u64!("first") => boxed!(Self::first),
            x if x == hash_u64!("last") => boxed!(Self::last),
            // Trim
            x if x == hash_u64!("remove_whitespace") => boxed!(Self::remove_whitespace),
            x if x == hash_u64!("trim") => boxed!(Self::trim),
            x if x == hash_u64!("ltrim") => boxed!(Self::ltrim),
            x if x == hash_u64!("rtrim") => boxed!(Self::rtrim),
            x if x == hash_u64!("trim_by") => boxed!(Self::trim_by),
            x if x == hash_u64!("ltrim_by") => boxed!(Self::ltrim_by),
            x if x == hash_u64!("rtrim_by") => boxed!(Self::rtrim_by),
            // Search & Replace
            x if x == hash_u64!("replace") => boxed!(Self::replace),
            x if x == hash_u64!("replace_char") => boxed!(Self::replace_char),
            x if x == hash_u64!("find") => boxed!(Self::find),
            x if x == hash_u64!("contains") => boxed!(Self::contains),
            x if x == hash_u64!("starts_with") => boxed!(Self::starts_with),
            x if x == hash_u64!("ends_with") => boxed!(Self::ends_with),
            x if x == hash_u64!("join") => boxed!(Self::join),
            // Case
            x if x == hash_u64!("title") => boxed!(Self::title),
            // Padding
            x if x == hash_u64!("center") => boxed!(Self::center),
            x if x == hash_u64!("ljust") => boxed!(Self::ljust),
            x if x == hash_u64!("rjust") => boxed!(Self::rjust),
            // Predicates
            x if x == hash_u64!("is_upper") => boxed!(Self::is_upper),
            x if x == hash_u64!("is_lower") => boxed!(Self::is_lower),
            x if x == hash_u64!("is_numeric") => boxed!(Self::is_numeric),
            x if x == hash_u64!("is_alphanumeric") => boxed!(Self::is_alphanumeric),
            x if x == hash_u64!("is_alpha") => boxed!(Self::is_alpha),
            x if x == hash_u64!("is_ascii") => boxed!(Self::is_ascii),
            x if x == hash_u64!("is_empty") => boxed!(Self::is_empty),
            x if x == hash_u64!("is_whitespace") => boxed!(Self::is_whitespace),
            x if x == hash_u64!("split_trim") => boxed!(Self::split_trim),
            x if x == hash_u64!("split_whitespace") => boxed!(Self::split_whitespace),
            x if x == hash_u64!("strip_prefix") => boxed!(Self::strip_prefix),
            x if x == hash_u64!("strip_suffix") => boxed!(Self::strip_suffix),
            x if x == hash_u64!("capitalize") => boxed!(Self::capitalize),

            _ => return None,
        })
    }
}
