pub mod ast;
pub mod compiler;
pub mod decompile;
pub mod disassembler;
pub mod hash;
pub mod lexer;
pub mod object;
pub mod opcode;
pub mod order;
pub mod parser;
#[cfg(test)]
mod tests;
pub mod vm;

use crate::{Backend, Build, Compiled, Mistake, Read};
use lexer::{Preprocessor, Said};

pub struct Jup
{
    vm: &'static vm::Vm,
}

pub static JUP: Jup = Jup { vm: &vm::MWIII };
pub static BO6: Jup = Jup { vm: &vm::BO6 };
pub static BO6_V1: Jup = Jup { vm: &vm::BO6_V1 };
pub static BO7: Jup = Jup { vm: &vm::BO7 };

fn mistake(s: Said) -> Mistake
{
    Mistake {
        line: (s.pos.line as usize).max(1),
        col: (s.pos.col as usize).max(1),
        said: s.said,
    }
}

#[cfg(test)]
pub fn build_for(vm: &'static vm::Vm, source: &str, name: &str, dev: bool, read: Read, lenient: bool) -> Result<Vec<u8>, Said>
{
    build_defined(vm, source, name, dev, &[], read, lenient)
}

pub fn build_defined(
    vm: &'static vm::Vm,
    source: &str,
    name: &str,
    dev: bool,
    defines: &[crate::Define],
    read: Read,
    lenient: bool,
) -> Result<Vec<u8>, Said>
{
    // StringContainer::AppendFile
    let mut data = format!("{source}\n").into_bytes();
    let mut printed = Vec::new();
    let mut pre = Preprocessor::new(vm.defines, read, lenient, !dev);
    for (define, text) in defines
    {
        if !vm.defines.contains(&define.as_str())
        {
            pre.defines.insert(define.as_bytes().to_vec(), text.as_bytes().to_vec());
        }
    }
    if !pre.run(&mut data, &mut printed)
    {
        return Err(first(printed, "error when applying preprocessor on data"));
    }
    let text = match String::from_utf8(data)
    {
        Ok(text) => text,
        Err(_) => return Err(lexer::said(1, 1, "utf-8 string contains an illegal byte sequence")),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let lexed = lexer::lex(text);
    printed.extend(lexed.errors);
    let program = match parser::parse(&lexed.tokens)
    {
        Ok(program) => program,
        Err(e) =>
        {
            printed.push(e);
            return Err(first(printed, "syntax error"));
        }
    };
    let mut unit = compiler::Unit::new(vm, &lexed.tokens);
    let ok = unit.program(&program);
    if !ok || unit.crashed
    {
        printed.append(&mut unit.errors);
        return Err(first(printed, "error when parsing the object"));
    }
    match object::write(&mut unit, name)
    {
        Ok(bytes) => Ok(bytes),
        Err(e) =>
        {
            printed.append(&mut unit.errors);
            printed.push(e);
            Err(first(printed, "error when compiling the object"))
        }
    }
}

fn first(printed: Vec<Said>, otherwise: &str) -> Said
{
    printed.into_iter().next().unwrap_or_else(|| lexer::said(1, 1, otherwise))
}

impl Backend for Jup
{
    fn build(
        &self,
        source: &str,
        name: &str,
        build: Build,
        defines: &[crate::Define],
        includes: Read,
        lenient: bool,
    ) -> Result<Compiled, Mistake>
    {
        let bytecode = build_defined(self.vm, source, name, build == Build::Dev, defines, includes, lenient).map_err(mistake)?;
        Ok(Compiled {
            bytecode,
            stack: Vec::new(),
            devmap: Vec::new(),
        })
    }

    fn listing(&self, compiled: &Compiled) -> String
    {
        disassembler::listing(&compiled.bytecode)
    }

    fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)>
    {
        vec![(".gscc", compiled.bytecode.clone())]
    }

    fn decompile(&self, compiled: &Compiled) -> Result<String, String>
    {
        decompile::decompile(&compiled.bytecode)
    }
}
