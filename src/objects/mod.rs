mod code;
pub mod gdb;
#[cfg(test)]
pub(crate) mod tests;

use std::fmt::{self, Display as _, Write as _};
use std::rc::Rc;
use std::sync::LazyLock;

use crate::acts::asm::Temps;
use crate::acts::ir::{self, Arg, Call, Function, Name, Script, Text, Vm};
use crate::acts::node::Names;
use crate::acts::opcode::Map;
use crate::acts::write::{self, Plan};
use crate::bytes::Reader;
use crate::encoding;
use crate::jup;
use crate::names::{Heard, Known};
use crate::{Assembly, Compiled, Instruction, Routine};

use code::{Code, Links};

macro_rules! table {
    ($file:literal) => {{
        static MAP: LazyLock<Map> = LazyLock::new(|| Map::parse(include_str!(concat!("../../data/", $file))));
        &*MAP
    }};
}

pub(crate) fn map(rev: u8) -> Option<&'static Map> {
    Some(match rev {
        0x1a => table!("t7_1a_code.txt"),
        0x1b => table!("t7_1b_code.txt"),
        0x1c => table!("t7_1c_code.txt"),
        0x31 => table!("t8_31_code.txt"),
        0x34 => table!("t8_34_code.txt"),
        0x35 => table!("t8_35_code.txt"),
        0x36 => table!("t8_36_code.txt"),
        0x37 => table!("t9_37_code.txt"),
        0x38 => table!("t9_38_code.txt"),
        _ => return None,
    })
}

#[derive(Clone, Copy, Default)]
struct Table {
    at: usize,
    count: usize,
}

struct Layout {
    vm: Vm,
    map: &'static Map,
    op16: bool,
    wide_switch: bool,
    encrypted: bool,
    text_names: bool,
    name: u64,
    checksum: u32,
    size: usize,
    includes: Table,
    exports: Table,
    export_size: usize,
    imports: Table,
    strings: Table,
    dev: Table,
    globals: Table,
    trees: Table,
    cseg: (usize, usize),
    export_flags: fn(u8) -> u8,
    import_flags: fn(u8) -> u8,
    vtable: u8,
}

fn same(flags: u8) -> u8 {
    flags
}

// T7GSCOBJHandler::RemapFlagsImport
fn t7_import(flags: u8) -> u8 {
    let kind = match flags & 0xF {
        0x4 => 0x5,
        0x5 => 0x6,
        k => k,
    };

    kind | (flags & 0x30)
}

// T9GSCOBJHandler::RemapFlagsImport
fn t9_import(flags: u8) -> u8 {
    let kind = match flags & 0xF {
        0x1 => 0x7,
        0x2 => 0x6,
        0x3 => 0x4,
        0x4 => 0x2,
        0x5 => 0x1,
        0x6 => 0x3,
        0x7 => 0x5,
        k => k,
    };

    let mut out = kind;
    if flags & 0x20 != 0 {
        out |= 0x10;
    }

    if flags & 0x10 != 0 {
        out |= 0x20;
    }

    out
}

// T9GSCOBJHandler::RemapFlagsExport
fn t9_export(flags: u8) -> u8 {
    if flags == 0x15 {
        return 0x86;
    }

    let pairs = [
        (0x01, ir::AUTOEXEC),
        (0x02, ir::LINKED),
        (0x04, ir::PRIVATE),
        (0x08, ir::CLASS_MEMBER),
        (0x10, ir::CLASS_DESTRUCTOR),
        (0x20, ir::EVENT),
        (0x40, ir::VE),
        (0x80, ir::CLASS_LINKED),
    ];

    pairs.iter().filter(|(from, _)| flags & from != 0).fold(0, |acc, (_, to)| acc | to)
}

pub fn vm_byte(bytes: &[u8]) -> Option<u8> {
    match bytes.get(..8) {
        Some([0x80, b'G', b'S', b'C', b'\r', b'\n', 0, rev]) => Some(*rev),
        _ => None,
    }
}

fn layout(bytes: &[u8]) -> Result<Layout, String> {
    let rev = vm_byte(bytes).ok_or("not a script object (magic \\x80GSC\\r\\n\\0)")?;
    let map = map(rev).ok_or_else(|| format!("vm {rev:#04x} is not supported"))?;
    let r = Reader { bytes };
    let t = |at: usize, count: usize| Table { at, count };

    Ok(match rev {
        0x1a..=0x1c => Layout {
            vm: Vm::T7,
            map,
            op16: rev != 0x1b,
            wide_switch: false,
            encrypted: false,
            text_names: true,
            name: r.u32(0x34)? as u64,
            checksum: r.u32(0x08)?,
            size: bytes.len(),
            includes: t(r.off(0x0C)?, r.u8(0x44)? as usize),
            exports: t(r.off(0x20)?, r.count(0x3A)?),
            export_size: 20,
            imports: t(r.off(0x24)?, r.count(0x3C)?),
            strings: t(r.off(0x18)?, r.count(0x38)?),
            dev: t(r.off(0x1C)?, r.count(0x42)?),
            globals: Table::default(),
            trees: t(r.off(0x10)?, r.u8(0x45)? as usize),
            cseg: (r.off(0x14)?, r.off(0x30)?),
            export_flags: same,
            import_flags: t7_import,
            vtable: 0x06,
        },
        0x31 => Layout {
            vm: Vm::T8(0x31),
            map,
            op16: true,
            wide_switch: false,
            encrypted: true,
            text_names: true,
            name: r.u32(0x38)? as u64,
            checksum: r.u32(0x08)?,
            size: bytes.len(),
            includes: t(r.off(0x0C)?, r.u8(0x4A)? as usize),
            exports: t(r.off(0x20)?, r.count(0x3E)?),
            export_size: 24,
            imports: t(r.off(0x24)?, r.count(0x40)?),
            strings: t(r.off(0x18)?, r.count(0x3C)?),
            dev: t(r.off(0x1C)?, r.count(0x48)?),
            globals: t(r.off(0x2C)?, r.count(0x44)?),
            trees: t(r.off(0x10)?, r.u8(0x4B)? as usize),
            cseg: (r.off(0x14)?, r.off(0x34)?),
            export_flags: same,
            import_flags: same,
            vtable: 0x06,
        },
        0x34..=0x36 => Layout {
            vm: Vm::T8(rev),
            map,
            op16: true,
            wide_switch: true,
            encrypted: true,
            text_names: false,
            name: r.u64(0x10)?,
            checksum: r.u32(0x08)?,
            size: r.off(0x48)?,
            includes: t(r.off(0x18)?, r.count(0x58)?),
            exports: t(r.off(0x30)?, r.count(0x1E)?),
            export_size: 24,
            imports: t(r.off(0x38)?, r.count(0x28)?),
            strings: t(r.off(0x24)?, r.count(0x1C)?),
            dev: t(r.off(0x2C)?, r.count(0x52)?),
            globals: t(r.off(0x44)?, r.count(0x3C)?),
            trees: Table::default(),
            cseg: (r.off(0x20)?, r.off(0x54)?),
            export_flags: same,
            import_flags: same,
            vtable: 0x86,
        },
        0x37 => Layout {
            vm: Vm::T9(0x37),
            map,
            op16: true,
            wide_switch: true,
            encrypted: true,
            text_names: false,
            name: r.u64(0x10)?,
            checksum: r.u32(0x08)?,
            size: r.off(0x44)?,
            includes: t(r.off(0x18)?, r.count(0x50)?),
            exports: t(r.off(0x30)?, r.count(0x1E)?),
            export_size: 24,
            imports: t(r.off(0x34)?, r.count(0x28)?),
            strings: t(r.off(0x24)?, r.count(0x1C)?),
            dev: t(r.off(0x2C)?, r.count(0x4A)?),
            globals: t(r.off(0x40)?, r.count(0x38)?),
            trees: Table::default(),
            cseg: (r.off(0x20)?, r.off(0x4C)?),
            export_flags: same,
            import_flags: same,
            vtable: 0x86,
        },
        _ => Layout {
            vm: Vm::T9(0x38),
            map,
            op16: true,
            wide_switch: true,
            encrypted: true,
            text_names: false,
            name: r.u64(0x10)?,
            checksum: r.u32(0x08)?,
            size: r.off(0x48)?,
            includes: t(r.off(0x34)?, r.count(0x24)?),
            exports: t(r.off(0x38)?, r.count(0x1A)?),
            export_size: 24,
            imports: t(r.off(0x3C)?, r.count(0x1C)?),
            strings: t(r.off(0x30)?, r.count(0x18)?),
            dev: t(r.off(0x28)?, r.count(0x26)?),
            globals: t(r.off(0x44)?, r.count(0x20)?),
            trees: Table::default(),
            cseg: (r.off(0x2C)?, r.off(0x50)?),
            export_flags: t9_export,
            import_flags: t9_import,
            vtable: 0x15,
        },
    })
}

// GSCOBJHandler::SkipStringHeader
fn headed<'a>(r: Reader<'a>, at: usize, head: &[u8]) -> Option<&'a [u8]> {
    let [0x8B, size] = *head else { return None };
    let text = r.cstr(at + 3).ok()?;

    (text.len() as u8).wrapping_add(1).eq(&size).then_some(text)
}

fn text(r: Reader, at: usize, l: &Layout) -> Result<Text, String> {
    let found = r.cstr(at)?;
    if matches!(l.vm, Vm::T9(_))
        && let Some(text) = headed(r, at, found)
    {
        return Ok(Text::Plain(text.into()));
    }

    let bytes: Rc<[u8]> = found.into();

    Ok(match l.encrypted && encoding::encrypted(&bytes) {
        true => Text::Encrypted(bytes),
        false => Text::Plain(bytes),
    })
}

fn links(r: Reader, l: &Layout, debug: Option<&gdb::Gdb>) -> Result<Links, String> {
    let mut links = Links::default();
    let mut at = l.imports.at;
    for _ in 0..l.imports.count {
        let (name, ns) = (r.u32(at)? as u64, r.u32(at + 4)? as u64);
        let n = r.count(at + 8)?;
        let flags = (l.import_flags)(r.u8(at + 11)?);
        let params = r.u8(at + 10)?;
        let params = (flags & 0xF != 0x1).then_some(params);
        let ns = if flags & 0x20 != 0 { 0 } else { ns };
        for j in 0..n {
            let place = r.off(at + 12 + 4 * j)?;
            links.calls.insert(
                place,
                (
                    Call {
                        name,
                        ns,
                        params,
                        ..Call::default()
                    },
                    flags,
                ),
            );
        }

        at += 12 + 4 * n;
    }

    let mut at = l.strings.at;
    for _ in 0..l.strings.count {
        let s = r.off(at)?;
        let n = r.u8(at + 4)? as usize;
        let t = match s {
            0 => Text::Plain((*b"<invalid>").into()),
            s => text(r, s, l)?,
        };

        for j in 0..n {
            links.strings.insert(r.off(at + 8 + 4 * j)?, t.clone());
        }

        at += 8 + 4 * n;
    }

    let mut at = l.dev.at;
    for i in 0..l.dev.count {
        let s = r.off(at)?;
        let n = r.u8(at + 4)? as usize;
        let t = Text::Dev(match s {
            0 => format!("<dev string:{i}>").into_bytes().into(),
            s => match debug.and_then(|g| g.text(s)) {
                Some(text) => text.into(),
                None => format!("<dev string:x{s:x}>").into_bytes().into(),
            },
        });

        for j in 0..n {
            links.strings.entry(r.off(at + 8 + 4 * j)?).or_insert_with(|| t.clone());
        }

        at += 8 + 4 * n;
    }

    let mut at = l.globals.at;
    for _ in 0..l.globals.count {
        let name = r.u32(at)? as u64;
        let n = r.off(at + 4)?;
        for j in 0..n {
            links.globals.insert(r.off(at + 8 + 4 * j)?, name);
        }

        at += 8 + 4 * n;
    }

    let mut at = l.trees.at;
    for _ in 0..l.trees.count {
        let tree = Text::Plain(r.cstr(r.off(at)?)?.into());
        let (trees, nodes) = (r.count(at + 4)?, r.count(at + 6)?);
        let mut p = at + 8;
        for _ in 0..trees {
            links.trees.insert(r.off(p)?, tree.clone());
            p += 4;
        }

        for _ in 0..nodes {
            let (anim, place) = (r.u64(p)? as usize, r.u64(p + 8)? as usize);
            if anim < r.bytes.len() {
                links.anims.insert(place, (tree.clone(), Text::Plain(r.cstr(anim)?.into())));
            }

            p += 16;
        }

        at += 8 + 4 * (trees + 4 * nodes);
    }

    Ok(links)
}

fn read(bytes: &[u8], debug: Option<&gdb::Gdb>) -> Result<Script, String> {
    let l = layout(bytes)?;
    if let Some(g) = debug
        && l.checksum != 0
        && l.checksum != g.checksum
    {
        return Err(format!(
            "debug file of another build: checksum {:#010x}, the script's {:#010x}",
            g.checksum, l.checksum
        ));
    }

    let r = Reader { bytes };
    let links = links(r, &l, debug)?;
    let mut includes = Vec::new();
    for i in 0..l.includes.count {
        includes.push(match l.text_names {
            true => Name::Text(r.cstr(r.off(l.includes.at + 4 * i)?)?.to_vec()),
            false => Name::Hash(r.u64(l.includes.at + 8 * i)?),
        });
    }

    let mut exports = Vec::new();
    for i in 0..l.exports.count {
        let e = l.exports.at + l.export_size * i;
        let (checksum, address, name, ns) = (r.u32(e)?, r.off(e + 4)?, r.u32(e + 8)?, r.u32(e + 12)?);
        let (file_ns, params, flags) = match l.export_size {
            24 => (r.u32(e + 16)?, r.u8(e + 20)?, r.u8(e + 21)?),
            _ => (0, r.u8(e + 16)?, r.u8(e + 17)?),
        };

        exports.push((checksum, address, name, ns, file_ns, params, flags));
    }

    let cseg_end = l.cseg.0 + l.cseg.1;
    let mut starts: Vec<usize> = exports.iter().map(|e| e.1).collect();
    starts.sort_unstable();
    starts.dedup();

    let code = Code {
        r,
        map: l.map,
        vm: l.vm,
        op16: l.op16,
        wide_switch: l.wide_switch,
        links,
    };

    let mut functions = Vec::new();
    for (checksum, address, name, ns, file_ns, params, flags) in exports {
        let limit = starts
            .iter()
            .copied()
            .find(|&s| s > address)
            .unwrap_or(cseg_end.max(address + 1))
            .min(bytes.len());

        let (insts, end) = code.function(address, limit)?;
        functions.push(Function {
            name: name as u64,
            ns: ns as u64,
            file_ns: file_ns as u64,
            checksum: checksum as u64,
            address,
            params,
            flags: (l.export_flags)(flags),
            raw_flags: flags,
            vtable: flags == l.vtable,
            insts,
            end,
        });
    }

    functions.sort_by_key(|f| f.address);
    let name = match l.text_names {
        true => Name::Text(r.cstr(l.name as usize)?.to_vec()),
        false => Name::Hash(l.name),
    };

    Ok(Script {
        vm: l.vm,
        magic: r.u64(0)?,
        name,
        size: l.size,
        checksum: l.checksum,
        includes,
        functions,
    })
}

fn quoted(text: &[u8]) -> impl fmt::Display {
    fmt::from_fn(|f| write!(f, "\"{}\"", String::from_utf8_lossy(text).escape_debug()))
}

fn shown(text: &Text) -> impl fmt::Display {
    fmt::from_fn(|f| match text {
        Text::Plain(b) | Text::Dev(b) => quoted(b).fmt(f),
        Text::Encrypted(b) => {
            f.write_str("\"")?;
            encoding::write_encstr(f, b)?;

            f.write_str("\"")
        }
    })
}

fn name_shown(name: &Name, names: &Names) -> impl fmt::Display {
    fmt::from_fn(|f| match name {
        Name::Hash(h) => names.shown("script", *h).fmt(f),
        Name::Text(t) => String::from_utf8_lossy(t).fmt(f),
    })
}

fn operands(arg: &Arg, names: &Names) -> Vec<String> {
    let var = |v: u64| names.shown("var", v).to_string();
    let called = |ns: u64, name: u64| format!("{}::{}", names.shown("namespace", ns), names.shown("function", name));

    match arg {
        Arg::None => Vec::new(),
        Arg::Int(v) => vec![v.to_string()],
        Arg::Float(v) => vec![v.to_string()],
        Arg::Vector(v) => vec![format!("({}, {}, {})", v[0], v[1], v[2])],
        Arg::Floats(v) => {
            let parts: Vec<String> = v.iter().map(f32::to_string).collect();

            vec![format!("({})", parts.join(", "))]
        }
        Arg::Hash(h) => vec![format!("{h:#x}")],
        Arg::Var(v) => vec![v.to_string()],
        Arg::Vars(a, b) => vec![a.to_string(), b.to_string()],
        Arg::Vars3(a, b, c) => vec![a.to_string(), b.to_string(), c.to_string()],
        Arg::VarField(v, f) => vec![v.to_string(), var(*f)],
        Arg::GlobalField(g, f) => vec![format!("{}.{}", var(*g), var(*f))],
        Arg::Str(t) => vec![shown(t).to_string()],
        Arg::AnimTree(t) => vec![format!("#animtree {}", shown(t))],
        Arg::Anim(t, a) => vec![format!("%{}::{}", shown(t), shown(a))],
        Arg::Jump(t) => vec![format!("{t:06x}")],
        Arg::Call(c) => c
            .params
            .map(|p| format!("params {p}"))
            .into_iter()
            .chain([called(c.ns, c.name)])
            .collect(),
        Arg::Locals(l) if l.is_empty() => vec![String::new()],
        Arg::Locals(l) => l.iter().map(|v| var(v.name)).collect(),
        Arg::Count(n) => vec![n.to_string()],
        Arg::Switch(cases, end) => vec![format!("{} cases, end {end:06x}", cases.len())],
        Arg::ClassCall(p, m) => vec![format!("params {p}"), names.shown("function", *m).to_string()],
        Arg::Lazy(n, f, s) => vec![format!(
            "@{}<{}>::{}",
            names.shown("namespace", *n),
            names.shown("script", *s),
            names.shown("function", *f)
        )],
    }
}

pub fn listing(bytes: &[u8]) -> Result<String, String> {
    listing_with(bytes, None)
}

pub fn listing_with(bytes: &[u8], debug: Option<&[u8]>) -> Result<String, String> {
    listed(bytes, debug, Heard::default())
}

pub fn listing_known(bytes: &[u8], debug: Option<&[u8]>, known: &Known) -> Result<String, String> {
    listed(bytes, debug, known.into())
}

pub(crate) fn listed(bytes: &[u8], debug: Option<&[u8]>, known: Heard) -> Result<String, String> {
    let debug = debug.map(gdb::read).transpose()?;
    let s = read(bytes, debug.as_ref())?;
    let names = Names::of(s.vm, known);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// {} {}, checksum {:#010x}, {} bytes",
        s.vm.word(),
        name_shown(&s.name, &names),
        s.checksum,
        s.size
    );

    if let Some(g) = &debug {
        let _ = writeln!(
            out,
            "// debug {:#04x}, version {}, lines {}, names {}",
            g.rev,
            g.version,
            g.lines.len(),
            g.names.len()
        );

        for name in &g.names {
            let _ = writeln!(out, "// name {}", quoted(name));
        }
    }

    for inc in &s.includes {
        let _ = writeln!(out, "#using {};", name_shown(inc, &names));
    }

    let function = |f: u64| names.shown("function", f);
    let ns = |n: u64| names.shown("namespace", n);
    for f in &s.functions {
        let _ = write!(
            out,
            "\nsub:{} {} file_{:x} params {} flags {:#04x} crc {:#010x} size {:#x}",
            function(f.name),
            ns(f.ns),
            f.file_ns,
            f.params,
            f.raw_flags,
            f.checksum,
            f.end - f.address
        );

        if let Some((first, last)) = debug.as_ref().and_then(|g| g.span(f.address, f.end)) {
            let _ = write!(out, " lines {first}-{last}");
        }

        out.push('\n');
        for inst in &f.insts {
            let _ = write!(out, "    {:06x} {}", inst.at, inst.op.name());
            for operand in operands(&inst.arg, &names) {
                let _ = write!(out, " {operand}");
            }

            out.push('\n');
        }

        let _ = writeln!(out, "end:{}", function(f.name));
    }

    Ok(out)
}

pub(crate) fn assembly(compiled: &Compiled, known: Heard) -> Result<Assembly, String> {
    let s = read(&compiled.bytecode, None)?;
    let names = Names::of(s.vm, known);
    let places = crate::assembly::places(&compiled.devmap, 0);
    let r = Reader { bytes: &compiled.bytecode };
    let routine = |f: &Function| -> Result<Routine, String> {
        let ends = f.insts.iter().skip(1).map(|inst| inst.at).chain([f.end]);
        let instructions = f.insts.iter().zip(ends).map(|(inst, end)| {
            let (line, col) = places.get(&(inst.at as u32)).copied().unwrap_or_default();

            Ok(Instruction {
                offset: inst.at as u32,
                size: (end - inst.at) as u32,
                opcode: r.u16(inst.at)?,
                name: inst.op.name(),
                line,
                col,
                operands: operands(&inst.arg, &names),
            })
        });

        Ok(Routine {
            name: names.shown("function", f.name).to_string(),
            offset: f.address as u32,
            size: (f.end - f.address) as u32,
            instructions: instructions.collect::<Result<_, String>>()?,
        })
    };

    Ok(Assembly {
        routines: s.functions.iter().map(routine).collect::<Result<_, String>>()?,
    })
}

pub fn decompile(bytes: &[u8]) -> Result<String, String> {
    decompile_with(bytes, None)
}

pub fn decompile_with(bytes: &[u8], debug: Option<&[u8]>) -> Result<String, String> {
    decompiled(bytes, debug, Heard::default())
}

pub fn decompile_known(bytes: &[u8], debug: Option<&[u8]>, known: &Known) -> Result<String, String> {
    decompiled(bytes, debug, known.into())
}

fn decompiled(bytes: &[u8], debug: Option<&[u8]>, known: Heard) -> Result<String, String> {
    written(bytes, debug, known).map(|text| format!("{}{text}", crate::HEADER))
}

pub(crate) fn written(bytes: &[u8], debug: Option<&[u8]>, known: Heard) -> Result<String, String> {
    crate::stack::spread(|| {
        let debug = debug.map(gdb::read).transpose()?;
        let s = read(bytes, debug.as_ref())?;

        let vm = &jup::vm::T9;
        if !matches!(s.vm, Vm::T8(_) | Vm::T9(_)) {
            return write::script(&s, &Temps::default(), &Plan::default(), known);
        }

        let hashes: Option<Vec<u64>> = s
            .includes
            .iter()
            .map(|name| match name {
                Name::Hash(hash) => Some(*hash),
                Name::Text(_) => None,
            })
            .collect();

        let plan = Plan {
            includes: hashes.and_then(|hashes| jup::decompile::includes(s.vm, &hashes, known)),
            ..Plan::default()
        };

        if s.vm == vm.ir && s.checksum == vm.default_checksum {
            return write::script(&s, jup::decompile::cached_temps(vm), &plan, known);
        }

        let temps = Temps {
            known: jup::decompile::known(vm),
            ..Temps::default()
        };

        write::script(&s, &temps, &plan, known)
    })
}

pub fn lines(bytes: &[u8], debug: &[u8]) -> Result<Vec<gdb::Lines>, String> {
    let g = gdb::read(debug)?;
    let s = read(bytes, Some(&g))?;

    Ok(s.functions
        .iter()
        .filter_map(|f| {
            g.span(f.address, f.end).map(|(first, last)| gdb::Lines {
                name: f.name,
                ns: f.ns,
                first,
                last,
            })
        })
        .collect())
}
