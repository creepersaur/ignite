use bincode::{Decode, Encode};

#[repr(u8)]
#[derive(Debug, Clone, Encode, Decode, Copy, PartialEq)]
pub enum NativeFunction {
    Println,
    Print,
    Assert,

    Typeof,
    Baseof,
}

impl NativeFunction {
    pub fn is_native(name: &str) -> Option<NativeFunction> {
        match name {
            // void
            "println" => Some(NativeFunction::Println),
            "print" => Some(NativeFunction::Print),
            "assert" => Some(NativeFunction::Assert),

            // not void
            "typeof" => Some(NativeFunction::Typeof),
            "baseof" => Some(NativeFunction::Baseof),

            _ => None,
        }
    }

    pub fn is_void(&self) -> bool {
        matches!(
            self,
            NativeFunction::Print | NativeFunction::Println | NativeFunction::Assert
        )
    }
}
