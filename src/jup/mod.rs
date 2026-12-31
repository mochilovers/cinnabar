pub mod ast;
pub mod compiler;
pub mod decompile;
pub mod disassembler;
pub mod hash;
pub mod lexer;
pub mod names;
pub mod object;
pub mod opcode;
pub mod order;
pub mod parser;
pub mod preprocessor;
pub mod search;
pub mod t9;
#[cfg(test)]
mod tests;
pub mod vm;

use crate::fault::Pos;
use crate::names::{Heard, Kind, Own, Refused};
use crate::{Assembly, Backend, Compiled, Job, Mistake, objects};
use lexer::Said;
use preprocessor::Preprocessor;

pub struct Jup {
    vm: &'static vm::Vm,
}

pub static JUP: Jup = Jup { vm: &vm::MWIII };
pub static JUP_SP: Jup = Jup { vm: &vm::MWIII_SP };
pub static BO6: Jup = Jup { vm: &vm::BO6 };
pub static BO6_V1: Jup = Jup { vm: &vm::BO6_V1 };
pub static BO7: Jup = Jup { vm: &vm::BO7 };
pub static T9: Jup = Jup { vm: &vm::T9 };
pub static MW4: Jup = Jup { vm: &vm::MW4 };
pub static MW4_1B: Jup = Jup { vm: &vm::MW4_1B };
pub static MW4_1A: Jup = Jup { vm: &vm::MW4_1A };

fn mistake(s: Said) -> Mistake {
    Mistake {
        line: (s.pos.line as usize).max(1),
        col: (s.pos.col as usize).max(1),
        said: s.said,
    }
}

#[cfg(test)]
pub fn build_for(
    vm: &'static vm::Vm,
    source: &str,
    name: &str,
    dev: bool,
    read: &dyn Fn(&str) -> Option<String>,
    lenient: bool,
) -> Result<Vec<u8>, Said> {
    let options = crate::Options {
        build: match dev {
            true => crate::Build::Dev,
            false => crate::Build::Prod,
        },
        lenient,
        ..Default::default()
    };

    let job = Job {
        source,
        name,
        options: &options,
        own: None,
        includes: &|name| read(name).into(),
    };

    build(vm, &job).map(|compiled| compiled.bytecode)
}

fn text(vm: &'static vm::Vm, job: &Job, printed: &mut Vec<Said>) -> Result<String, Said> {
    // StringContainer::AppendFile
    let mut data = format!("{}\n", job.source).into_bytes();
    let mut defines = vm.defines.to_vec();
    if let Some(end) = defines
        .iter_mut()
        .find(|define| job.options.client && vm.client && **define == "_GSC")
    {
        *end = "_CSC";
    }

    let mut pre = Preprocessor::new(&defines, job.includes, job.options.lenient, !job.dev());
    for (define, text) in &job.options.defines {
        if !defines.contains(&define.as_str()) {
            pre.defines.insert(define.as_bytes().to_vec(), text.as_bytes().to_vec());
        }
    }

    if !pre.run(&mut data, printed) {
        return Err(first(printed, "error when applying preprocessor on data"));
    }

    String::from_utf8(data).map_err(|_| lexer::said(1, 1, "utf-8 string contains an illegal byte sequence"))
}

fn tokens<'a>(text: &'a str, printed: &mut Vec<Said>) -> Vec<lexer::Token<'a>> {
    let lexed = lexer::lex(text.strip_prefix('\u{feff}').unwrap_or(text));
    printed.extend(lexed.errors);

    lexed.tokens
}

fn read<'a>(tokens: &'a [lexer::Token<'a>], printed: &mut Vec<Said>) -> Result<ast::Program<'a>, Said> {
    parser::parse(tokens).map_err(|e| {
        printed.push(e);

        first(printed, "syntax error")
    })
}

fn file_namespace(vm: &vm::Vm, known: Heard, name: &str) -> u64 {
    let path = match hash::pattern(name.as_bytes()) {
        _ if !vm.file_namespace => None,
        Some(hash) => known
            .find(vm.ir.path_way(), hash)
            .filter(|path| names::stem(path).len() < path.len()),
        None => Some(name),
    };

    path.map_or(0, |path| vm.field(names::stem(path)))
}

pub fn build(vm: &'static vm::Vm, job: &Job) -> Result<Compiled, Said> {
    let mut printed = Vec::new();
    let text = text(vm, job, &mut printed)?;
    let tokens = tokens(&text, &mut printed);
    let program = read(&tokens, &mut printed)?;
    let mut unit = compiler::Unit::new(vm, &tokens);
    unit.heard = job.own.map_or_default(Heard::of);
    unit.file_ns = file_namespace(vm, unit.heard, job.name);
    if job.options.client {
        unit.ends = ".csc";
    }

    if job.options.devmap == Some(true) {
        unit.places = Some(Vec::new());
    }

    let ok = unit.program(&program);
    if !ok || unit.crashed {
        printed.append(&mut unit.errors);

        return Err(first(&mut printed, "error when parsing the object"));
    }

    let write = match vm.aligned() {
        true => t9::write,
        false => object::write,
    };

    match write(&mut unit, job.name) {
        Ok(bytecode) => Ok(Compiled {
            bytecode,
            stack: Vec::new(),
            devmap: unit.places.take().map_or_default(devmap),
        }),
        Err(e) => {
            printed.append(&mut unit.errors);
            printed.push(e);

            Err(first(&mut printed, "error when compiling the object"))
        }
    }
}

fn devmap(places: Vec<(u32, Pos)>) -> Vec<u8> {
    let short = |v: u32| v.min(u16::MAX as u32) as u16;
    let mut out = (places.len() as u32).to_le_bytes().to_vec();
    for (at, pos) in places {
        out.extend(at.to_le_bytes());
        out.extend(short(pos.line).to_le_bytes());
        out.extend(short(pos.col).to_le_bytes());
    }

    out
}

fn first(printed: &mut Vec<Said>, otherwise: &str) -> Said {
    match printed.is_empty() {
        true => lexer::said(1, 1, otherwise),
        false => printed.swap_remove(0),
    }
}

impl Backend for Jup {
    fn build(&self, job: &Job) -> Result<Compiled, Mistake> {
        build(self.vm, job).map_err(mistake)
    }

    fn functions(&self, job: &Job) -> Result<Vec<String>, Mistake> {
        let mut printed = Vec::new();
        let text = text(self.vm, job, &mut printed).map_err(mistake)?;
        let tokens = tokens(&text, &mut printed);
        let program = read(&tokens, &mut printed).map_err(mistake)?;

        Ok(program
            .items
            .into_iter()
            .filter_map(|item| match item {
                ast::Item::Function(f) => f.name.map(|(name, _)| name.to_string()),
                _ => None,
            })
            .collect())
    }

    fn listing(&self, compiled: &Compiled, own: Option<&Own>) -> String {
        if self.vm.aligned() {
            return objects::listed(&compiled.bytecode, None, own.map_or_default(Heard::of))
                .unwrap_or_else(|why| format!("// couldn't read the script: {why}\n"));
        }

        disassembler::listing(&compiled.bytecode, own.map_or_default(Heard::of))
    }

    fn assembly(&self, compiled: &Compiled, own: Option<&Own>) -> Result<Assembly, String> {
        if self.vm.aligned() {
            return objects::assembly(compiled, own.map_or_default(Heard::of));
        }

        disassembler::assembly(compiled, own.map_or_default(Heard::of))
    }

    fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)> {
        vec![(".gscc", compiled.bytecode.clone())]
    }

    fn decompile(&self, compiled: &Compiled, own: Option<&Own>) -> Result<String, String> {
        if self.vm.aligned() {
            return objects::written(&compiled.bytecode, None, own.map_or_default(Heard::of));
        }

        crate::stack::spread(|| decompile::decompile(&compiled.bytecode, own.map_or_default(Heard::of)))
    }

    fn id(&self, _: &Own, kind: Kind, name: &str) -> Option<u64> {
        names::id(self.vm, kind, name)
    }

    fn name<'a>(&'a self, own: &'a Own, kind: Kind, id: u64) -> Option<&'a str> {
        names::name(self.vm, Heard::of(own), kind, id)
    }

    fn shown(&self, own: &Own, kind: Kind, id: u64) -> Option<String> {
        names::shown(self.vm, Heard::of(own), kind, id)
    }

    fn names(&self, own: &Own, kind: Kind) -> Vec<(String, u64)> {
        names::names(self.vm, Heard::of(own), kind)
    }

    fn add(&self, own: &mut Own, kind: Kind, name: &str, id: Option<u64>) -> Result<u64, Refused> {
        names::add(self.vm, own, kind, name, id)
    }

    fn remove(&self, own: &mut Own, kind: Kind, name: &str) -> Option<u64> {
        names::remove(self.vm, own, kind, name)
    }

    fn learns(&self) -> bool {
        true
    }
}
