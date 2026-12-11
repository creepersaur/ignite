use std::collections::HashSet;

use crate::{
    boxed,
    compiler::compiler::Compiler,
    virtual_machine::{
        inst::{ClosureLayout, Inst},
        types::function::TFunction,
        value::Value,
    },
};

impl Compiler {
    // -------------------------------------------------------------------------
    // Main optimization passes
    // -------------------------------------------------------------------------

    pub fn optimize(&mut self) {
        self.replace_tostring();
        self.remove_load_pops();
        self.remove_dup_pops();

        self.compress_multiple_pushes();
        self.compress_multiple_load_consts();

        // Primitive constants.
        self.replace(Inst::PUSH(boxed!(Value::NIL)), Inst::PUSH_NIL);
        self.replace(Inst::PUSH(boxed!(Value::Bool(true))), Inst::PUSH_TRUE);
        self.replace(Inst::PUSH(boxed!(Value::Bool(false))), Inst::PUSH_FALSE);

        self.replace_with(|_, inst| {
            if let Inst::PUSH(value) = inst
                && let Value::Number(n) = &**value
            {
                if n.to_bits() == 0.0f64.to_bits() {
                    Some(Inst::PUSH_0)
                } else if n.to_bits() == 1.0f64.to_bits() {
                    Some(Inst::PUSH_1)
                } else {
                    None
                }
            } else {
                None
            }
        });

        // Types.
        self.replace_with(|_, inst| {
            if let Inst::PUSH(value) = inst
                && let Value::Type(t) = &**value
            {
                Some(Inst::PUSH_TYPE(*t))
            } else {
                None
            }
        });

        // Characters.
        self.replace_with(|_, inst| {
            if let Inst::PUSH(value) = inst
                && let Value::Char(c) = &**value
            {
                Some(Inst::PUSH_CHAR(*c))
            } else {
                None
            }
        });

        // FAST_CALL followed by discarding its result.
        self.replace_pattern_2_with(|_, a, b| {
            if let Inst::FAST_CALL(func, args) = a
                && matches!(b, Inst::TRY_POP)
            {
                Some(Inst::FAST_CALL_VOID(*func, *args))
            } else {
                None
            }
        });

        // DUP; SET/STORE; POP can be reduced to SET/STORE.
        self.replace_pattern_3_with(|_, a, b, c| {
            if *a == Inst::DUP
                && matches!(
                    b,
                    Inst::SET_GLOBAL(_)
                        | Inst::SET_LOCAL { .. }
                        | Inst::SET_UPVALUE { .. }
                        | Inst::STORE_GLOBAL(..)
                        | Inst::STORE_LOCAL { .. }
                )
                && matches!(c, Inst::TRY_POP | Inst::POP)
            {
                Some(b.clone())
            } else {
                None
            }
        });
    }

    pub fn no_debug(&mut self) {
        for inst in &mut self.instructions {
            if matches!(inst, Inst::COMMENT(_)) {
                *inst = Inst::NOP;
            }
        }
    }

    pub fn finalize_bytecode(&mut self) {
        self.remove_forward_jumps();
        self.thread_jumps();

        self.remove_dead_code();
        self.remove_forward_jumps();
        self.remove_nops();

        // Run peephole optimizations after NOP removal.
        self.remove_load_pops();
        self.remove_dup_pops();
        self.remove_store_load_pairs();

        // Compact instructions introduced by the peephole passes.
        self.remove_forward_jumps();
        self.remove_nops();
    }

    // -------------------------------------------------------------------------
    // String optimizations
    // -------------------------------------------------------------------------

    pub fn replace_tostring(&mut self) {
        // A single-item concatenation is just a string conversion.
        self.replace(Inst::CONCAT_STR(1), Inst::TO_STRING);

        // Fold conversions whose result is known at compile time.
        self.replace_pattern_2_with(|_, a, b| {
            if *b != Inst::TO_STRING {
                return None;
            }

            let Inst::PUSH(value) = a else {
                return None;
            };

            match &**value {
                Value::NIL => Some(Inst::PUSH(boxed!(Value::string("nil")))),
                Value::Bool(x) => Some(Inst::PUSH(boxed!(Value::string(x)))),
                Value::Number(x) => Some(Inst::PUSH(boxed!(Value::string(x)))),
                Value::Char(x) => Some(Inst::PUSH(boxed!(Value::string(x)))),
                Value::String(x) => Some(Inst::PUSH(boxed!(Value::String(x.clone())))),
                _ => None,
            }
        });
    }

    // -------------------------------------------------------------------------
    // Basic replacement helpers
    // -------------------------------------------------------------------------

    pub fn replace(&mut self, old: Inst, new_value: Inst) {
        for inst in &mut self.instructions {
            if *inst == old {
                *inst = new_value.clone();
            }
        }
    }

    pub fn replace_with(&mut self, mut replacer: impl FnMut(usize, &Inst) -> Option<Inst>) {
        for (i, inst) in self.instructions.iter_mut().enumerate() {
            if let Some(replacement) = replacer(i, inst) {
                *inst = replacement;
            }
        }
    }

    fn replace_pattern_2_with(
        &mut self,
        mut replacer: impl FnMut(usize, &Inst, &Inst) -> Option<Inst>,
    ) {
        let jump_targets = self.jump_targets();
        let mut replacements = Vec::new();
        let mut i = 0;

        while i + 1 < self.instructions.len() {
            // Do not remove an instruction that can be entered directly.
            if jump_targets.contains(&(i + 1)) {
                i += 1;
                continue;
            }

            if let Some(replacement) = replacer(i, &self.instructions[i], &self.instructions[i + 1])
            {
                replacements.push((i, replacement));
                i += 2;
            } else {
                i += 1;
            }
        }

        for (i, replacement) in replacements {
            self.instructions[i] = replacement;
            self.instructions[i + 1] = Inst::NOP;
        }
    }

    fn replace_pattern_3_with(
        &mut self,
        mut replacer: impl FnMut(usize, &Inst, &Inst, &Inst) -> Option<Inst>,
    ) {
        let jump_targets = self.jump_targets();
        let mut replacements = Vec::new();
        let mut i = 0;

        while i + 2 < self.instructions.len() {
            // Neither instruction being removed may be a jump target.
            if jump_targets.contains(&(i + 1)) || jump_targets.contains(&(i + 2)) {
                i += 1;
                continue;
            }

            if let Some(replacement) = replacer(
                i,
                &self.instructions[i],
                &self.instructions[i + 1],
                &self.instructions[i + 2],
            ) {
                replacements.push((i, replacement));
                i += 3;
            } else {
                i += 1;
            }
        }

        for (i, replacement) in replacements {
            self.instructions[i] = replacement;
            self.instructions[i + 1] = Inst::NOP;
            self.instructions[i + 2] = Inst::NOP;
        }
    }

    // -------------------------------------------------------------------------
    // Repeated-value compression
    // -------------------------------------------------------------------------

    fn values_equal_for_dup(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::NIL, Value::NIL) => true,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            (Value::Number(x), Value::Number(y)) => x.to_bits() == y.to_bits(),
            (Value::Char(x), Value::Char(y)) => x == y,
            (Value::String(x), Value::String(y)) => x == y,
            (Value::Type(x), Value::Type(y)) => x == y,

            // Do not merge arbitrary objects. Two equal lists or dictionaries
            // may still be distinct mutable objects.
            _ => false,
        }
    }

    pub fn compress_multiple_pushes(&mut self) {
        self.compress_repeated(|a, b| {
            matches!(
                (a, b),
                (Inst::PUSH(x), Inst::PUSH(y))
                    if Self::values_equal_for_dup(&**x, &**y)
            )
        });
    }

    pub fn compress_multiple_load_consts(&mut self) {
        self.compress_repeated(|a, b| {
            matches!(
                (a, b),
                (Inst::LOAD_CONST(x), Inst::LOAD_CONST(y)) if x == y
            )
        });
    }

    fn compress_repeated(&mut self, is_match: impl Fn(&Inst, &Inst) -> bool) {
        const MIN_RUN: usize = 3;
        const MAX_DUP_COUNT: usize = u16::MAX as usize + 1;

        let jump_targets = self.jump_targets();
        let mut i = 0;

        while i < self.instructions.len() {
            let start = i;

            if !matches!(
                self.instructions[start],
                Inst::PUSH(_) | Inst::LOAD_CONST(_)
            ) {
                i += 1;
                continue;
            }

            // Find the end of this run. Never cross a control-flow entry.
            let mut end = start + 1;

            while end < self.instructions.len()
                && !jump_targets.contains(&end)
                && is_match(&self.instructions[start], &self.instructions[end])
            {
                end += 1;
            }

            // Split very long runs into multiple DUP_N operations.
            let mut chunk_start = start;

            while end - chunk_start >= MIN_RUN {
                let count = (end - chunk_start).min(MAX_DUP_COUNT);

                self.instructions[chunk_start + 1] = Inst::DUP_N((count - 1) as u16);

                for index in chunk_start + 2..chunk_start + count {
                    self.instructions[index] = Inst::NOP;
                }

                chunk_start += count;
            }

            i = end;
        }
    }

    // -------------------------------------------------------------------------
    // Stack optimizations
    // -------------------------------------------------------------------------

    fn is_discardable_load(inst: &Inst) -> bool {
        matches!(
            inst,
            Inst::LOAD(_)
                | Inst::LOAD_CONST(_)
                | Inst::LOAD_LOCAL { .. }
                | Inst::LOAD_GLOBAL(_)
                | Inst::LOAD_UPVALUE { .. }
                | Inst::PUSH(_)
                | Inst::PUSH_NIL
                | Inst::PUSH_TRUE
                | Inst::PUSH_FALSE
                | Inst::PUSH_0
                | Inst::PUSH_1
                | Inst::PUSH_CHAR(_)
                | Inst::PUSH_TYPE(_)
        )
    }

    pub fn remove_load_pops(&mut self) {
        let jump_targets = self.jump_targets();
        let mut i = 0;

        while i + 1 < self.instructions.len() {
            // Preserve the second instruction if control flow can enter it.
            if jump_targets.contains(&(i + 1)) {
                i += 1;
                continue;
            }

            let can_remove = Self::is_discardable_load(&self.instructions[i])
                && matches!(self.instructions[i + 1], Inst::POP | Inst::TRY_POP);

            if can_remove {
                self.instructions[i] = Inst::NOP;
                self.instructions[i + 1] = Inst::NOP;
                i += 2;
            } else {
                i += 1;
            }
        }
    }

    fn remove_dup_pops(&mut self) {
        self.replace_pattern_2_with(|_, a, b| {
            if *a == Inst::DUP && matches!(b, Inst::POP | Inst::TRY_POP) {
                Some(Inst::NOP)
            } else {
                None
            }
        });
    }

    pub fn remove_store_load_pairs(&mut self) {
        let jump_targets = self.jump_targets();
        let mut i = 0;

        while i + 1 < self.instructions.len() {
            // Both instructions must execute as a pair.
            if jump_targets.contains(&i) || jump_targets.contains(&(i + 1)) {
                i += 1;
                continue;
            }

            let store = self.instructions[i].clone();

            let is_redundant = match (&self.instructions[i], &self.instructions[i + 1]) {
                (
                    Inst::STORE_LOCAL {
                        id: id_a,
                        depth: depth_a,
                    },
                    Inst::LOAD_LOCAL {
                        id: id_b,
                        depth: depth_b,
                    },
                ) => id_a == id_b && depth_a == depth_b,

                (Inst::STORE_GLOBAL(id_a), Inst::LOAD_GLOBAL(id_b)) => id_a == id_b,

                (Inst::SET_GLOBAL(id_a), Inst::LOAD_GLOBAL(id_b)) => id_a == id_b,

                (Inst::SET_UPVALUE { id: id_a, .. }, Inst::LOAD_UPVALUE { id: id_b, .. }) => {
                    id_a == id_b
                }

                (
                    Inst::SET_LOCAL {
                        id: id_a,
                        scope_idx: depth_a,
                    },
                    Inst::LOAD_LOCAL {
                        id: id_b,
                        depth: depth_b,
                    },
                ) => id_a == id_b && depth_a == depth_b,

                _ => false,
            };

            if is_redundant {
                // STORE; LOAD becomes DUP; STORE.
                self.instructions[i] = Inst::DUP;
                self.instructions[i + 1] = store;
                i += 2;
            } else {
                i += 1;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Control-flow optimizations
    // -------------------------------------------------------------------------

    fn remove_forward_jumps(&mut self) {
        for (i, inst) in self.instructions.iter_mut().enumerate() {
            if matches!(inst, Inst::JUMP(target) if *target == i as u32 + 1) {
                *inst = Inst::NOP;
            }
        }
    }

    fn resolve_jump_chain(&self, start: usize) -> usize {
        let mut target = start;
        let mut visited = HashSet::new();

        loop {
            if target >= self.instructions.len() || !visited.insert(target) {
                break;
            }

            match self.instructions[target] {
                Inst::JUMP(next) => target = next as usize,
                _ => break,
            }
        }

        target
    }

    fn thread_jumps(&mut self) {
        for i in 0..self.instructions.len() {
            let target = match self.instructions[i] {
                Inst::JUMP(target)
                | Inst::JUMP_IF_FALSE(target)
                | Inst::JUMP_IF_TRUE(target)
                | Inst::JUMP_IF_NOT_NIL(target)
                | Inst::GET_ITER(target)
                | Inst::FOR_ITER(target) => Some(target as usize),
                _ => None,
            };

            let Some(target) = target else {
                continue;
            };

            let resolved = self.resolve_jump_chain(target);

            if let Ok(resolved) = u32::try_from(resolved) {
                match &mut self.instructions[i] {
                    Inst::JUMP(target)
                    | Inst::JUMP_IF_FALSE(target)
                    | Inst::JUMP_IF_TRUE(target)
                    | Inst::JUMP_IF_NOT_NIL(target)
                    | Inst::GET_ITER(target)
                    | Inst::FOR_ITER(target) => {
                        *target = resolved;
                    }
                    _ => {}
                }
            }
        }
    }

    fn reachable(&self) -> Vec<bool> {
        let mut reachable = vec![false; self.instructions.len()];
        let mut worklist = vec![0usize];

        while let Some(ip) = worklist.pop() {
            if ip >= self.instructions.len() || reachable[ip] {
                continue;
            }

            reachable[ip] = true;

            match &self.instructions[ip] {
                Inst::RETURN(_) | Inst::EXIT => {}

                Inst::JUMP(target) => {
                    worklist.push(*target as usize);
                }

                Inst::MAKE_CLOSURE(layout) => {
                    // Creating the closure continues execution, while the
                    // function body is a separate entry point.
                    worklist.push(ip + 1);
                    worklist.push(layout.entry as usize);
                }

                Inst::PUSH(value) => {
                    if let Value::Function(function) = &**value {
                        worklist.push(function.entry);
                    }

                    worklist.push(ip + 1);
                }

                Inst::JUMP_IF_FALSE(target)
                | Inst::JUMP_IF_TRUE(target)
                | Inst::JUMP_IF_NOT_NIL(target)
                | Inst::GET_ITER(target)
                | Inst::FOR_ITER(target) => {
                    worklist.push(*target as usize);
                    worklist.push(ip + 1);
                }

                _ => {
                    worklist.push(ip + 1);
                }
            }
        }

        reachable
    }

    pub fn remove_dead_code(&mut self) {
        let reachable = self.reachable();

        for (i, inst) in self.instructions.iter_mut().enumerate() {
            if !reachable[i] {
                *inst = Inst::NOP;
            }
        }

        self.remove_nops();
    }

    fn jump_targets(&self) -> HashSet<usize> {
        let mut targets = HashSet::new();

        for inst in &self.instructions {
            match inst {
                Inst::JUMP(target)
                | Inst::JUMP_IF_FALSE(target)
                | Inst::JUMP_IF_TRUE(target)
                | Inst::JUMP_IF_NOT_NIL(target)
                | Inst::GET_ITER(target)
                | Inst::FOR_ITER(target) => {
                    targets.insert(*target as usize);
                }

                Inst::MAKE_CLOSURE(layout) => {
                    targets.insert(layout.entry as usize);
                }

                Inst::PUSH(value) => {
                    if let Value::Function(function) = &**value {
                        targets.insert(function.entry);
                    }
                }

                _ => {}
            }
        }

        targets
    }

    // -------------------------------------------------------------------------
    // Instruction compaction
    // -------------------------------------------------------------------------

    fn remap_u32_target(old_to_new: &[usize], target: &mut u32) {
        let old_index = *target as usize;

        if let Some(&new_index) = old_to_new.get(old_index)
            && let Ok(new_target) = u32::try_from(new_index)
        {
            *target = new_target;
        }
    }

    fn remap_usize_entry(old_to_new: &[usize], entry: usize) -> usize {
        old_to_new.get(entry).copied().unwrap_or(entry)
    }

    pub fn remove_nops(&mut self) {
        // Map every old instruction offset to its new offset.
        // The final entry also maps the old end-of-bytecode offset.
        let mut old_to_new = Vec::with_capacity(self.instructions.len() + 1);
        let mut new_index = 0usize;

        for inst in &self.instructions {
            old_to_new.push(new_index);

            if !matches!(inst, Inst::NOP | Inst::COMMENT(..)) {
                new_index += 1;
            }
        }

        old_to_new.push(new_index);

        // Remap every known bytecode offset before removing instructions.
        for inst in &mut self.instructions {
            match inst {
                Inst::JUMP(target)
                | Inst::JUMP_IF_FALSE(target)
                | Inst::JUMP_IF_TRUE(target)
                | Inst::JUMP_IF_NOT_NIL(target)
                | Inst::GET_ITER(target)
                | Inst::FOR_ITER(target) => {
                    Self::remap_u32_target(&old_to_new, target);
                }

                Inst::PUSH(value) => {
                    if let Value::Function(function) = &mut **value {
                        *function = boxed!(TFunction {
                            entry: Self::remap_usize_entry(&old_to_new, function.entry,),

                            // This is preserved because its type/meaning is
                            // not available in this optimizer.
                            handler: function.handler,

                            this: function.this.clone(),
                            target: function.target.clone(),
                            upvalues: function.upvalues.clone(),
                            module: function.module.clone(),
                        });
                    }
                }

                Inst::MAKE_CLOSURE(layout) => {
                    let ClosureLayout { entry, .. } = &mut **layout;
                    Self::remap_u32_target(&old_to_new, entry);
                }

                _ => {}
            }
        }

        self.instructions
            .retain(|inst| !matches!(inst, Inst::NOP | Inst::COMMENT(..)));
    }
}
