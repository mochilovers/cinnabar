use std::ffi::c_char;

use crate::context::Context;
use crate::script::Script;
use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Routine {
    pub name: View,
    pub offset: u32,
    pub size: u32,
    pub first: usize,
    pub count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Instruction {
    pub name: View,
    pub operands: *const View,
    pub operand_count: usize,
    pub offset: u32,
    pub size: u32,
    pub line: u32,
    pub col: u32,
    pub opcode: u32,
    pub routine: u32,
}

pub struct Assembly {
    routines: Vec<Routine>,
    instructions: Vec<Instruction>,
    _operands: Vec<View>,
    _text: Vec<u8>,
}

fn kept(blob: &mut Vec<u8>, spans: &mut Vec<(usize, usize)>, text: &str) {
    let start = blob.len();
    blob.extend(cinnabar::bytes_of(text));
    spans.push((start, blob.len() - start));
    blob.push(0);
}

impl Assembly {
    fn new(read: &cinnabar::Assembly) -> Assembly {
        let mut blob = Vec::new();
        let (mut names, mut opcodes, mut operands) = (Vec::new(), Vec::new(), Vec::new());
        for routine in &read.routines {
            kept(&mut blob, &mut names, &routine.name);
            for instruction in &routine.instructions {
                kept(&mut blob, &mut opcodes, instruction.name);
                for operand in &instruction.operands {
                    kept(&mut blob, &mut operands, operand);
                }
            }
        }

        let view = |span: &(usize, usize)| View {
            data: blob[span.0..].as_ptr().cast::<c_char>(),
            size: span.1,
        };

        let operands: Vec<View> = operands.iter().map(view).collect();
        let mut routines = Vec::with_capacity(read.routines.len());
        let mut instructions = Vec::with_capacity(opcodes.len());
        let mut used = 0;
        for (n, routine) in read.routines.iter().enumerate() {
            routines.push(Routine {
                name: view(&names[n]),
                offset: routine.offset,
                size: routine.size,
                first: instructions.len(),
                count: routine.instructions.len(),
            });

            for instruction in &routine.instructions {
                instructions.push(Instruction {
                    name: view(&opcodes[instructions.len()]),
                    operands: operands[used..].as_ptr(),
                    operand_count: instruction.operands.len(),
                    offset: instruction.offset,
                    size: instruction.size,
                    line: instruction.line,
                    col: instruction.col,
                    opcode: instruction.opcode as u32,
                    routine: n as u32,
                });

                used += instruction.operands.len();
            }
        }

        Assembly {
            routines,
            instructions,
            _operands: operands,
            _text: blob,
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_assembly_new(
    context: *const Context,
    script: *const Script,
    assembly: *mut *mut Assembly,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(assembly, fault, || {
            let (context, script) = (held(context, "context")?.now(), held(script, "script")?);

            context
                .assembly(script.made())
                .map(|read| Assembly::new(&read))
                .map_err(Fault::unreadable)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_assembly_free(assembly: *mut Assembly) {
    unsafe { freed(assembly) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_assembly_routines(assembly: *const Assembly, count: *mut usize) -> *const Routine {
    unsafe { list(assembly.as_ref().map(|assembly| assembly.routines.as_slice()), count) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_assembly_instructions(assembly: *const Assembly, count: *mut usize) -> *const Instruction {
    unsafe { list(assembly.as_ref().map(|assembly| assembly.instructions.as_slice()), count) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_assembly_at(assembly: *const Assembly, offset: u32) -> *const Instruction {
    let Some(assembly) = (unsafe { assembly.as_ref() }) else {
        return std::ptr::null();
    };

    let after = assembly.instructions.partition_point(|i| i.offset <= offset);
    let found = after.checked_sub(1).map(|at| &assembly.instructions[at]);

    found
        .filter(|i| offset - i.offset < i.size)
        .map_or(std::ptr::null(), std::ptr::from_ref)
}
