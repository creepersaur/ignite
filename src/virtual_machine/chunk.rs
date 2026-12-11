use std::sync::Arc;

use crate::virtual_machine::{inst::Inst, value::Value};
use bincode::{Decode, Encode};

#[derive(Encode, Decode)]
pub struct Chunk {
    pub constants: Vec<Value>,
    pub instructions: Arc<[Inst]>,
}

impl Chunk {
    pub fn new(constants: Vec<Value>, instructions: Arc<[Inst]>) -> Self {
        Self {
            constants,
            instructions,
        }
    }
}
