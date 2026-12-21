use crate::{
    compiler::compiler::Compiler,
    language::{ast::AST, lexer::Lexer, parser::Parser},
    virtual_machine::vm::VM,
};
#[allow(unused)]
use std::{error::Error, fs, rc::Rc};
use std::{
    io::Write,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

mod compiler;
mod language;
mod macros;
mod misc;
mod ffi;
mod virtual_machine;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();

    let text = fs::read_to_string("sigma.ign")?;
    let mut lex = Lexer::new(&text);
    let tokens = lex.get_tokens();

    if args.contains(&"tokens".to_string()) {
        println!("Lexed Tokens:");
        println!("───────────────────────────");
        println!("{:#?}", tokens);
    }

    /////////////////////
    // NODES
    /////////////////////

    let mut parser = Parser::new(text, tokens);
	parser.keep_comments = args.contains(&"fmt".to_string());

    let mut nodes = vec![];

    parser.skip_new_lines_and_semi();
    while parser.current().is_ok() {
        nodes.push(parser.parse()?);
        parser.skip_new_lines_and_semi();
    }

    let mut ast = AST::new(nodes);
    if args.contains(&"opt".to_string()) {
        ast.optimize();
        ast.optimize();
    }

    if args.contains(&"print".to_string()) {
        println!("Printed from AST:\n{}", ast.print_from_ast());
    }

    if args.contains(&"fmt".to_string()) {
        parser.keep_comments = true; // formatter only
        fs::write("sigma.ign", ast.print_from_ast())?;
    }

    let nodes = ast.nodes;

    if args.contains(&"nodes".to_string()) {
        println!("Generated Nodes:");
        println!("───────────────────────────");
        println!("{nodes:#?}");
    }

    /////////////////////
    // COMPILER
    /////////////////////

    let (mut compiler, entry_module) = Compiler::new("sigma.ign".into());
    let mut vm = VM::new(entry_module, args.contains(&"step".to_string()));
    if args.contains(&"no_expose".to_string()) {
        vm.expose_interns = false;
    }

    if args.contains(&"bc".to_string()) {
        vm.read_bytecode_file("bytecode.igb");
    } else if args.contains(&"bc2".to_string()) {
        vm.read_bytecode_file("bytecode2.igb");
    } else {
        for i in nodes.iter() {
            compiler.compile_node(i);
        }

        if args.contains(&"opt".to_string()) || args.contains(&"no_debug".to_string()) {
            vm.constants = compiler.constants.clone();
            vm.instructions = Arc::from(compiler.instructions.clone());
            vm.intern_table = compiler.intern_table.clone();

            if args.contains(&"inst".to_string()) && !args.contains(&"no_pre".to_string()) {
                println!("\n[Pre-optimization] Compiled instructions:");
                println!("───────────────────────────────────────────");

                vm.print_instructions();
            }

            if args.contains(&"no_debug".to_string()) {
                compiler.no_debug();
            }

            if args.contains(&"opt".to_string()) {
                compiler.optimize();
                compiler.optimize();
            }
        }

        if args.contains(&"no_debug".to_string()) {
            compiler.no_debug();
            compiler.finalize_bytecode();
        }

        compiler.cache_entry_instructions();

        vm.modules = compiler.modules;
        vm.constants = compiler.constants;
        vm.instructions = Arc::from(compiler.instructions);
        vm.intern_table = compiler.intern_table;
    }

    if args.contains(&"pre_run".to_string()) {
        vm.pre_run_pass();
    }

    if args.contains(&"inst".to_string()) {
        println!("\nCompiled instructions:");
        println!("───────────────────────────────────────────");

        vm.print_instructions();
    }

    if args.contains(&"bytecode".to_string()) {
        vm.write_bytecode_file("bytecode.igb", args.contains(&"compress".to_string()));
    } else if args.contains(&"bytecode2".to_string()) {
        vm.write_bytecode_file("bytecode2.igb", args.contains(&"compress".to_string()));
    } else if !args.contains(&"no_run".to_string()) {
        println!("\nRunning:");
        println!("───────────────────────────");
        let instructions_clone = vm.instructions.clone();

        if args.contains(&"bench".to_string()) {
            bench(&mut vm, false, 10_000);
        } else if args.contains(&"bench_cold".to_string()) {
            bench(&mut vm, true, 10_000);
        } else if args.contains(&"bench_single".to_string()) {
            bench(&mut vm, false, 1);
        } else {
            let _ = catch_unwind(AssertUnwindSafe(|| vm.run(false, false)));
        }

        if args.contains(&"trace".to_string()) {
            if vm.state.pos < instructions_clone.len() {
                println!(
                    "\nLast Instruction ({}): {:?}",
                    vm.state.pos, instructions_clone[vm.state.pos]
                );
            } else {
                println!("\nCompleted all instructions")
            }
        }

        if args.contains(&"stack".to_string()) {
            println!("\nStack: {:?}", vm.state.stack);
        }

        if args.contains(&"env".to_string()) {
            println!("\nStack: {:?}", vm.state.locals);
        }

        if args.contains(&"globals".to_string()) {
            println!("\nStack: {:?}", vm.globals);
        }
    }

    Ok(())
}

fn bench(vm: &mut VM, coldstart: bool, runs: i32) {
    let show_iterations = std::env::args().any(|arg| arg == "iter");
    println!("warmup...");
    std::io::stdout().flush().unwrap();

    //Warmup
    for _ in 0..10 {
        vm.reset(coldstart);
        vm.run(false, false);
    }

    println!("completed");
    std::io::stdout().flush().unwrap();

    let mut total = 0u128;
    let full_start = std::time::Instant::now();

    for i in 1..runs + 1 {
        if show_iterations {
            print!("{i}.");
        }
        vm.reset(coldstart);

        let start = std::time::Instant::now();
        vm.run(false, false);
        total += start.elapsed().as_nanos();
    }

    println!("iterations: {runs}");
    println!(
        "\n(run + reset) total: {:.5}s",
        full_start.elapsed().as_secs_f64()
    );
    println!("(run) total: {:.5}s", total as f64 / 1e9);
    println!(
        "per run: \x1b[33m{:.2} ns\x1b[0m",
        total as f64 / runs as f64
    );
}
