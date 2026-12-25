use std::fmt::Write;

use super::{Cursor, DEEPEST, real, words};

pub(super) struct Chunk<'a>
{
    head: Head,
    types: Vec<Type<'a>>,
    main: Proto<'a>,
    structs: Option<Vec<Struct<'a>>>,
    pub size: usize,
}

struct Head
{
    format: u8,
    big: bool,
    int: usize,
    size: usize,
    number: usize,
    integral: bool,
    build: u8,
    shared: u8,
}

const BUILD: [&str; 5] = ["memoization", "structures", "self", "doubles", "native int"];

const STRUCTURES: u8 = 1 << 1;

struct Type<'a>
{
    id: i64,
    name: &'a [u8],
}

struct Proto<'a>
{
    at: usize,
    upvalues: i64,
    params: i64,
    vararg: u8,
    registers: i64,
    code_at: usize,
    code: Vec<u32>,
    constants: Vec<Constant<'a>>,
    hash: Option<u32>,
    children: Vec<Proto<'a>>,
}

enum Constant<'a>
{
    Nil,
    Bool(bool),
    Light(u64),
    Number(f64),
    Int(i64),
    Str(Option<&'a [u8]>),
    Ui64(u64),
    Hash(u64),
}

struct Struct<'a>
{
    name: &'a [u8],
    id: u64,
    meta: i64,
    proxy: i64,
    slots: Vec<Slot<'a>>,
}

struct Slot<'a>
{
    name: Option<&'a [u8]>,
    structure: u64,
    kind: i64,
    position: u64,
}

pub(super) fn read(bytes: &[u8]) -> Result<Chunk<'_>, String>
{
    let mut at = Cursor::new(bytes);
    let raw = at.take(14)?;
    if raw[..4] != *b"\x1bLua"
    {
        return Err("not havok script, it doesn't start with \\x1bLua".into());
    }
    if raw[4] != 0x51
    {
        return Err(format!("lua version {:#x}, where havok script is 5.1's", raw[4]));
    }
    if raw[5] == 0
    {
        return Err("plain lua 5.1 (format 0), not havok script".into());
    }
    let head = Head {
        format: raw[5],
        big: raw[6] == 0,
        int: raw[7] as usize,
        size: raw[8] as usize,
        number: raw[10] as usize,
        integral: raw[11] != 0,
        build: raw[12],
        shared: raw[13],
    };
    if !matches!(head.int, 1 | 2 | 4 | 8) || !matches!(head.size, 2 | 4 | 8) || !matches!(head.number, 4 | 8)
    {
        return Err(format!(
            "int of {} bytes, size_t of {}, number of {}: no havok script build has these",
            head.int, head.size, head.number
        ));
    }
    if raw[9] != 4
    {
        return Err(format!("instructions of {} bytes, where havok script's are 4", raw[9]));
    }
    at.big = head.big;
    let types = types(&mut at, &head)?;
    let main = function(&mut at, &head, &types, 0)?;
    let structs = match head.build & STRUCTURES
    {
        0 => None,
        _ => Some(structures(&mut at, &head)?),
    };
    Ok(Chunk {
        size: at.at,
        head,
        types,
        main,
        structs,
    })
}

fn types<'a>(at: &mut Cursor<'a>, head: &Head) -> Result<Vec<Type<'a>>, String>
{
    let start = at.at;
    let count = at.int(head.int)?;
    if !(0..=256).contains(&count)
    {
        return Err(format!("{count} types at {start:#x}"));
    }
    let mut types = Vec::new();
    for _ in 0..count
    {
        let id = at.int(head.int)?;
        let place = at.at;
        let len = at.int(head.int)?;
        if !(1..=32).contains(&len)
        {
            return Err(format!("type name at {place:#x} of {len} bytes"));
        }
        match at.take(len as usize)?.split_last()
        {
            Some((0, name)) => types.push(Type { id, name }),
            _ => return Err(format!("type name at {place:#x} unended")),
        }
    }
    Ok(types)
}

fn function<'a>(at: &mut Cursor<'a>, head: &Head, types: &[Type<'a>], depth: usize) -> Result<Proto<'a>, String>
{
    let start = at.at;
    if depth > DEEPEST
    {
        return Err(format!("functions nested past {DEEPEST} at {start:#x}"));
    }
    let upvalues = count(at, head, "upvalues")?;
    let params = count(at, head, "parameters")?;
    let vararg = at.byte()?;
    let registers = count(at, head, "registers")?;
    let n = at.uint(head.size)?;
    at.take((4 - at.at % 4) % 4)?;
    let code_at = at.at;
    let code = words(at.array(n, 4, "instructions")?, head.big);
    let mut constants = Vec::new();
    for _ in 0..count(at, head, "constants")?
    {
        constants.push(constant(at, head, types)?);
    }
    let place = at.at;
    let hash = match at.int(head.int)?
    {
        0 => None,
        1 => Some(at.uint(4)? as u32),
        n => return Err(format!("debug word {n} at {place:#x}, where 0 or 1 is known")),
    };
    let mut children = Vec::new();
    for _ in 0..count(at, head, "functions")?
    {
        children.push(function(at, head, types, depth + 1)?);
    }
    Ok(Proto {
        at: start,
        upvalues,
        params,
        vararg,
        registers,
        code_at,
        code,
        constants,
        hash,
        children,
    })
}

fn count(at: &mut Cursor, head: &Head, what: &str) -> Result<i64, String>
{
    let place = at.at;
    match at.int(head.int)?
    {
        n if n < 0 => Err(format!("{n} {what} at {place:#x}")),
        n => Ok(n),
    }
}

fn constant<'a>(at: &mut Cursor<'a>, head: &Head, types: &[Type<'a>]) -> Result<Constant<'a>, String>
{
    let start = at.at;
    let id = at.byte()?;
    let Some(kind) = types.iter().find(|t| t.id == i64::from(id))
    else
    {
        return Err(format!("constant at {start:#x} of type {id}, which the header never declares"));
    };
    Ok(match kind.name
    {
        b"TNIL" => Constant::Nil,
        b"TBOOLEAN" => Constant::Bool(at.byte()? != 0),
        b"TLIGHTUSERDATA" => Constant::Light(at.uint(head.size)?),
        b"TNUMBER" if head.integral => Constant::Int(at.int(head.number)?),
        b"TNUMBER" if head.number == 4 => Constant::Number(f64::from(f32::from_bits(at.uint(4)? as u32))),
        b"TNUMBER" => Constant::Number(f64::from_bits(at.uint(8)?)),
        b"TSTRING" => Constant::Str(string(at, head)?),
        b"TUI64" => Constant::Ui64(at.uint(8)?),
        b"TXHASH" => Constant::Hash(at.uint(8)?),
        other =>
        {
            return Err(format!(
                "constant at {start:#x} of type {}, which no chunk holds",
                String::from_utf8_lossy(other)
            ));
        }
    })
}

fn string<'a>(at: &mut Cursor<'a>, head: &Head) -> Result<Option<&'a [u8]>, String>
{
    match at.uint(head.size)?
    {
        0 => Ok(None),
        size => Ok(at.array(size, 1, "string bytes")?.split_last().map(|(_, text)| text)),
    }
}

fn structures<'a>(at: &mut Cursor<'a>, head: &Head) -> Result<Vec<Struct<'a>>, String>
{
    let start = at.at;
    match at.int(head.int)?
    {
        1 => {}
        n => return Err(format!("structures at {start:#x} begin with {n}, not 1")),
    }
    let mut out = Vec::new();
    while let Some(name) = string(at, head)?
    {
        let id = at.uint(head.size)?;
        let meta = at.int(head.int)?;
        let proxy = at.int(head.int)?;
        let mut slots = Vec::new();
        for _ in 0..at.uint(head.size)?
        {
            let name = string(at, head)?;
            let structure = at.uint(head.size)?;
            let kind = at.int(head.int)?;
            let _reserved = at.int(head.int)?;
            let position = at.uint(head.size)?;
            slots.push(Slot {
                name,
                structure,
                kind,
                position,
            });
        }
        out.push(Struct {
            name,
            id,
            meta,
            proxy,
            slots,
        });
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode
{
    Abc,
    Abx,
    Asbx,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Arg
{
    N,
    U,
    Uk,
    R,
    K,
    Rk,
}

use Arg::*;
use Mode::*;

const OPS: [(&str, Mode, Arg, Arg, Arg); 100] = [
    ("GETFIELD", Abc, R, R, K),
    ("TEST", Abc, R, N, U),
    ("CALL_I", Abc, R, U, U),
    ("CALL_C", Abc, R, U, U),
    ("EQ", Abc, U, Rk, Rk),
    ("EQ_BK", Abc, U, Rk, Rk),
    ("GETGLOBAL", Abx, R, K, N),
    ("MOVE", Abc, R, R, N),
    ("SELF", Abc, R, R, Rk),
    ("RETURN", Abc, R, U, N),
    ("GETTABLE_S", Abc, R, R, Rk),
    ("GETTABLE_N", Abc, R, R, Rk),
    ("GETTABLE", Abc, R, R, Rk),
    ("LOADBOOL", Abc, R, U, U),
    ("TFORLOOP", Abc, R, N, U),
    ("SETFIELD", Abc, R, K, Rk),
    ("SETTABLE_S", Abc, R, Rk, Rk),
    ("SETTABLE_S_BK", Abc, R, Rk, Rk),
    ("SETTABLE_N", Abc, R, Rk, Rk),
    ("SETTABLE_N_BK", Abc, R, Rk, Rk),
    ("SETTABLE", Abc, R, Rk, Rk),
    ("SETTABLE_BK", Abc, R, Rk, Rk),
    ("TAILCALL_I", Abc, R, U, U),
    ("TAILCALL_C", Abc, R, U, U),
    ("TAILCALL_M", Abc, R, U, U),
    ("LOADK", Abx, R, K, N),
    ("LOADNIL", Abc, R, R, N),
    ("SETGLOBAL", Abx, R, K, N),
    ("JMP", Asbx, N, Uk, N),
    ("CALL_M", Abc, R, U, U),
    ("CALL", Abc, R, U, U),
    ("INTRINSIC_INDEX", Abc, R, U, U),
    ("INTRINSIC_NEWINDEX", Abc, R, U, U),
    ("INTRINSIC_SELF", Abc, R, U, U),
    ("INTRINSIC_INDEX_LITERAL", Abc, R, U, U),
    ("INTRINSIC_NEWINDEX_LITERAL", Abc, R, U, U),
    ("INTRINSIC_SELF_LITERAL", Abc, R, U, U),
    ("TAILCALL", Abc, R, U, U),
    ("GETUPVAL", Abc, R, U, N),
    ("SETUPVAL", Abc, R, U, N),
    ("ADD", Abc, R, Rk, Rk),
    ("ADD_BK", Abc, R, Rk, Rk),
    ("SUB", Abc, R, Rk, Rk),
    ("SUB_BK", Abc, R, Rk, Rk),
    ("MUL", Abc, R, Rk, Rk),
    ("MUL_BK", Abc, R, Rk, Rk),
    ("DIV", Abc, R, Rk, Rk),
    ("DIV_BK", Abc, R, Rk, Rk),
    ("MOD", Abc, R, Rk, Rk),
    ("MOD_BK", Abc, R, Rk, Rk),
    ("POW", Abc, R, Rk, Rk),
    ("POW_BK", Abc, R, Rk, Rk),
    ("NEWTABLE", Abc, R, U, U),
    ("UNM", Abc, R, R, N),
    ("NOT", Abc, R, R, N),
    ("LEN", Abc, R, R, N),
    ("LT", Abc, U, Rk, Rk),
    ("LT_BK", Abc, U, Rk, Rk),
    ("LE", Abc, U, Rk, Rk),
    ("LE_BK", Abc, U, Rk, Rk),
    ("SHIFT_LEFT", Abc, R, Rk, Rk),
    ("SHIFT_LEFT_BK", Abc, R, Rk, Rk),
    ("SHIFT_RIGHT", Abc, R, Rk, Rk),
    ("SHIFT_RIGHT_BK", Abc, R, Rk, Rk),
    ("BITWISE_AND", Abc, R, Rk, Rk),
    ("BITWISE_AND_BK", Abc, R, Rk, Rk),
    ("BITWISE_OR", Abc, R, Rk, Rk),
    ("BITWISE_OR_BK", Abc, R, Rk, Rk),
    ("CONCAT", Abc, R, U, U),
    ("TESTSET", Abc, R, R, U),
    ("FORPREP", Asbx, R, Uk, N),
    ("FORLOOP", Asbx, R, Uk, N),
    ("SETLIST", Abc, R, U, Uk),
    ("CLOSE", Abc, R, N, N),
    ("CLOSURE", Abx, R, U, N),
    ("VARARG", Abc, R, U, N),
    ("TAILCALL_I_R1", Abc, R, U, U),
    ("CALL_I_R1", Abc, R, U, U),
    ("SETUPVAL_R1", Abc, R, U, N),
    ("TEST_R1", Abc, R, N, U),
    ("NOT_R1", Abc, R, R, N),
    ("GETFIELD_R1", Abc, R, R, K),
    ("SETFIELD_R1", Abc, R, K, Rk),
    ("NEWSTRUCT", Abc, R, U, U),
    ("DATA", Abx, R, Uk, N),
    ("SETSLOTN", Abc, R, N, U),
    ("SETSLOTI", Abc, R, U, Rk),
    ("SETSLOT", Abc, R, U, Rk),
    ("SETSLOTS", Abc, R, U, R),
    ("SETSLOTMT", Abc, R, U, Rk),
    ("CHECKTYPE", Abx, R, U, N),
    ("CHECKTYPES", Abx, R, U, N),
    ("GETSLOT", Abc, R, R, U),
    ("GETSLOTMT", Abc, R, R, U),
    ("SELFSLOT", Abc, R, R, U),
    ("SELFSLOTMT", Abc, R, R, U),
    ("GETFIELD_MM", Abc, R, R, K),
    ("CHECKTYPE_D", Abx, R, U, N),
    ("GETSLOT_D", Abc, R, R, U),
    ("GETGLOBAL_MEM", Abx, R, K, N),
];

fn op(format: u8, code: u32) -> Option<&'static (&'static str, Mode, Arg, Arg, Arg)>
{
    let code = match (format, code)
    {
        (13, 60..) => code + 8,
        _ => code,
    };
    OPS.get(code as usize)
}

pub(super) fn listing(chunk: &Chunk, total: usize) -> String
{
    let head = &chunk.head;
    let mut out = String::new();
    let format = match head.format
    {
        14 => "format 14 (black ops 3, 4)".to_string(),
        13 => "format 13 (black ops ii)".to_string(),
        n => format!("format {n}"),
    };
    let order = match head.big
    {
        true => "big endian",
        false => "little endian",
    };
    let _ = writeln!(out, "-- havok script 5.1, {format}, {order}, {} bytes", chunk.size);
    let build: Vec<&str> = BUILD
        .iter()
        .enumerate()
        .filter(|(bit, _)| head.build >> bit & 1 == 1)
        .map(|(_, word)| *word)
        .collect();
    let build = match build.is_empty()
    {
        true => format!("{:#04x}", head.build),
        false => format!("{:#04x} ({})", head.build, build.join(", ")),
    };
    let integral = if head.integral { " integral" } else { "" };
    let _ = writeln!(
        out,
        "-- int {}, size_t {}, instruction 4, number {}{integral}, build {build}, shared {}",
        head.int, head.size, head.number, head.shared
    );
    let types: Vec<String> = chunk
        .types
        .iter()
        .map(|t| format!("{} {}", String::from_utf8_lossy(t.name), t.id))
        .collect();
    let _ = writeln!(out, "-- types {}", types.join(", "));
    if total > chunk.size
    {
        let _ = writeln!(out, "-- {} bytes after it, not read", total - chunk.size);
    }
    function_listing(&mut out, &chunk.main, "main", head);
    for s in chunk.structs.iter().flatten()
    {
        let _ = writeln!(
            out,
            "\nstruct {}: id {}, meta {}, proxy {}",
            String::from_utf8_lossy(s.name),
            s.id,
            s.meta,
            s.proxy
        );
        for slot in &s.slots
        {
            let name = slot.name.map_or_else(|| "?".into(), String::from_utf8_lossy);
            let kind = chunk
                .types
                .iter()
                .find(|t| t.id == slot.kind)
                .map_or_else(|| slot.kind.to_string(), |t| String::from_utf8_lossy(t.name).into());
            let _ = writeln!(
                out,
                "  slot {name}: type {kind}, struct {}, position {}",
                slot.structure, slot.position
            );
        }
    }
    out
}

fn function_listing(out: &mut String, proto: &Proto, name: &str, head: &Head)
{
    let mut facts = vec![format!("params {}", proto.params)];
    if proto.vararg != 0
    {
        facts.push(format!("vararg {:#04x}", proto.vararg));
    }
    facts.push(format!("upvalues {}", proto.upvalues));
    facts.push(format!("registers {}", proto.registers));
    if let Some(hash) = proto.hash
    {
        facts.push(format!("hash {hash:#010x}"));
    }
    facts.push(format!("at {:#x}", proto.at));
    let _ = writeln!(out, "\nfunction {name}: {}", facts.join(", "));
    for (i, k) in proto.constants.iter().enumerate()
    {
        let _ = writeln!(out, "  k{i} {}", shown(k, head));
    }
    let _ = writeln!(out, "  code at {:#x}, instructions {}", proto.code_at, proto.code.len());
    let mut pc = 0;
    while pc < proto.code.len()
    {
        pc += line(out, proto, name, pc, head);
    }
    for (i, child) in proto.children.iter().enumerate()
    {
        function_listing(out, child, &format!("{name}.{i}"), head);
    }
}

fn line(out: &mut String, proto: &Proto, name: &str, pc: usize, head: &Head) -> usize
{
    let word = proto.code[pc];
    let code = word >> 25;
    let Some(&(op, mode, ma, mb, mc)) = op(head.format, code)
    else
    {
        let _ = writeln!(out, "{pc:04} {word:08x} UNDEFINED      {code}");
        return 1;
    };
    let wide = mode == Abc && matches!(mb, Uk | Rk);
    let a = word & 0xff;
    let b = (word >> 17) & if wide { 0x1ff } else { 0xff };
    let c = (word >> 8) & 0x1ff;
    let bx = (word >> 8) & 0x1ffff;
    let mut args = Vec::new();
    let mut named = Vec::new();
    match ma
    {
        R => args.push(format!("r{a}")),
        U => args.push(a.to_string()),
        _ => {}
    }
    let mut say = |i: u32, args: &mut Vec<String>| {
        args.push(format!("k{i}"));
        named.push(
            proto
                .constants
                .get(i as usize)
                .map_or_else(|| format!("no k{i}"), |k| shown(k, head)),
        );
    };
    match mode
    {
        Abc =>
        {
            for (arg, v) in [(mb, b), (mc, c)]
            {
                match arg
                {
                    N => {}
                    U | Uk => args.push(v.to_string()),
                    R => args.push(format!("r{v}")),
                    Rk if v & 0x100 == 0 => args.push(format!("r{v}")),
                    K | Rk => say(v & 0xff, &mut args),
                }
            }
        }
        Abx => match mb
        {
            K => say(bx, &mut args),
            _ => args.push(bx.to_string()),
        },
        Asbx => args.push(format!("=> {:04}", pc as i64 + 1 + i64::from(bx) - 0xffff)),
    }
    if op == "CLOSURE"
    {
        named.push(match proto.children.get(bx as usize)
        {
            Some(_) => format!("{name}.{bx}"),
            None => format!("no function {bx}"),
        });
    }
    let batch = match (op, c)
    {
        ("SETLIST", 0) => proto.code.get(pc + 1),
        _ => None,
    };
    if let Some(batch) = batch
    {
        named.push(format!("batch {batch}"));
    }
    let text = format!("{pc:04} {word:08x} {op:<14} {}", args.join(" "));
    let _ = match named.is_empty()
    {
        true => writeln!(out, "{}", text.trim_end()),
        false => writeln!(out, "{text:<45} ; {}", named.join(" ")),
    };
    match batch
    {
        Some(batch) =>
        {
            let _ = writeln!(out, "{:04} {batch:08x} (batch)", pc + 1);
            2
        }
        None => 1,
    }
}

fn shown(k: &Constant, head: &Head) -> String
{
    match k
    {
        Constant::Nil => "nil".into(),
        Constant::Bool(b) => b.to_string(),
        Constant::Light(p) => format!("0x{p:x}hi"),
        Constant::Number(n) => real(*n, head.number == 4),
        Constant::Int(n) => n.to_string(),
        Constant::Str(Some(text)) => quoted(text),
        Constant::Str(None) => "no string".into(),
        Constant::Ui64(n) => format!("0x{n:x}hl"),
        Constant::Hash(n) => format!("@\"hash_{n:x}\""),
    }
}

fn quoted(text: &[u8]) -> String
{
    let mut out = String::from("\"");
    for &c in text
    {
        match c
        {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x07 => out.push_str("\\a"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x0b => out.push_str("\\v"),
            0x20..=0x7e => out.push(c as char),
            _ =>
            {
                let _ = write!(out, "\\{c:03}");
            }
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests
{
    use super::super::{listing, size};

    const TYPES: [&str; 14] = [
        "TNIL",
        "TBOOLEAN",
        "TLIGHTUSERDATA",
        "TNUMBER",
        "TSTRING",
        "TTABLE",
        "TFUNCTION",
        "TUSERDATA",
        "TTHREAD",
        "TIFUNCTION",
        "TCFUNCTION",
        "TUI64",
        "TSTRUCT",
        "TXHASH",
    ];

    enum K
    {
        Nil,
        Bool(bool),
        Number(f32),
        Str(&'static [u8]),
        Ui64(u64),
        Hash(u64),
    }

    struct F
    {
        params: i32,
        registers: i32,
        code: Vec<u32>,
        constants: Vec<K>,
        hash: u32,
        children: Vec<F>,
    }

    struct Dump
    {
        out: Vec<u8>,
        big: bool,
    }

    impl Dump
    {
        fn chunk(format: u8, build: u8, big: bool, main: &F) -> Vec<u8>
        {
            let mut dump = Dump {
                out: b"\x1bLua\x51".to_vec(),
                big,
            };
            dump.out.extend([format, u8::from(!big), 4, 8, 4, 4, 0, build, 0]);
            dump.int(TYPES.len() as i32);
            for (id, name) in TYPES.iter().enumerate()
            {
                dump.int(id as i32);
                dump.int(name.len() as i32 + 1);
                dump.text(name.as_bytes());
            }
            dump.function(main);
            dump.out
        }

        fn int(&mut self, n: i32)
        {
            self.word(n as u32);
        }

        fn word(&mut self, n: u32)
        {
            self.out.extend(if self.big { n.to_be_bytes() } else { n.to_le_bytes() });
        }

        fn size(&mut self, n: u64)
        {
            self.out.extend(if self.big { n.to_be_bytes() } else { n.to_le_bytes() });
        }

        fn text(&mut self, text: &[u8])
        {
            self.out.extend_from_slice(text);
            self.out.push(0);
        }

        fn string(&mut self, text: &[u8])
        {
            self.size(text.len() as u64 + 1);
            self.text(text);
        }

        fn function(&mut self, f: &F)
        {
            self.int(0);
            self.int(f.params);
            self.out.push(0);
            self.int(f.registers);
            self.size(f.code.len() as u64);
            while !self.out.len().is_multiple_of(4)
            {
                self.out.push(b'_');
            }
            for word in &f.code
            {
                self.word(*word);
            }
            self.int(f.constants.len() as i32);
            for k in &f.constants
            {
                match k
                {
                    K::Nil => self.out.push(0),
                    K::Bool(b) => self.out.extend([1, u8::from(*b)]),
                    K::Number(n) =>
                    {
                        self.out.push(3);
                        self.word(n.to_bits());
                    }
                    K::Str(text) =>
                    {
                        self.out.push(4);
                        self.string(text);
                    }
                    K::Ui64(n) =>
                    {
                        self.out.push(11);
                        self.size(*n);
                    }
                    K::Hash(n) =>
                    {
                        self.out.push(13);
                        self.size(*n);
                    }
                }
            }
            self.int(1);
            self.word(f.hash);
            self.int(f.children.len() as i32);
            for child in &f.children
            {
                self.function(child);
            }
        }
    }

    fn abc(op: u32, a: u32, b: u32, c: u32) -> u32
    {
        op << 25 | (b & 0xff) << 17 | c << 8 | a
    }

    fn abx(op: u32, a: u32, bx: u32) -> u32
    {
        op << 25 | bx << 8 | a
    }

    fn asbx(op: u32, a: u32, sbx: i32) -> u32
    {
        abx(op, a, (sbx + 0xffff) as u32)
    }

    fn leaf(code: Vec<u32>, hash: u32) -> F
    {
        F {
            params: 0,
            registers: 1,
            code,
            constants: Vec::new(),
            hash,
            children: Vec::new(),
        }
    }

    fn main() -> F
    {
        let code = vec![
            abx(6, 0, 0),
            abx(25, 1, 1),
            abx(25, 2, 2),
            abc(30, 0, 3, 1),
            abc(52, 0, 0, 0),
            abx(6, 1, 3),
            abc(41, 1, 4, 1),
            abc(15, 0, 5, 1),
            abc(0, 2, 0, 0x105),
            abc(4, 1, 2, 0x106),
            asbx(28, 0, 1),
            abc(13, 3, 1, 0),
            abx(74, 3, 0),
            abc(72, 0, 1, 0),
            1,
            abc(60, 1, 1, 0x104),
            abc(9, 0, 1, 0),
        ];
        let constants = vec![
            K::Str(b"print"),
            K::Str(b"hello"),
            K::Number(0.5),
            K::Str(b"y"),
            K::Number(3.0),
            K::Str(b"x"),
            K::Hash(0x1234_5678_9abc_def0),
            K::Bool(true),
            K::Nil,
            K::Ui64(42),
        ];
        let inner = F {
            params: 1,
            registers: 2,
            code: vec![abx(25, 1, 0), abc(68, 1, 0, 1), abc(9, 1, 2, 0)],
            constants: vec![K::Str(b"!\n\"q\"\x01")],
            hash: 0xbeef,
            children: vec![leaf(vec![abc(9, 0, 1, 0)], 7)],
        };
        F {
            params: 0,
            registers: 4,
            code,
            constants,
            hash: 0x6d2f_1c3a,
            children: vec![inner],
        }
    }

    fn said(listing: &str) -> Vec<String>
    {
        listing
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    }

    #[test]
    fn luac_lists_havok_script_functions_instructions_and_constants()
    {
        let bytes = Dump::chunk(14, 0, false, &main());
        let lines = said(&listing(&bytes).unwrap());
        let header = format!(
            "-- havok script 5.1, format 14 (black ops 3, 4), little endian, {} bytes",
            bytes.len()
        );
        let wanted = [
            header.as_str(),
            "-- int 4, size_t 8, instruction 4, number 4, build 0x00, shared 0",
            "-- types TNIL 0, TBOOLEAN 1, TLIGHTUSERDATA 2, TNUMBER 3, TSTRING 4, TTABLE 5, TFUNCTION 6, TUSERDATA 7, TTHREAD 8, TIFUNCTION 9, TCFUNCTION 10, TUI64 11, TSTRUCT 12, TXHASH 13",
            "function main: params 0, upvalues 0, registers 4, hash 0x6d2f1c3a, at 0xfd",
            "k2 0.5",
            "k6 @\"hash_123456789abcdef0\"",
            "k7 true",
            "k8 nil",
            "k9 0x2ahl",
            "code at 0x114, instructions 17",
            "0000 0c000000 GETGLOBAL r0 k0 ; \"print\"",
            "0001 32000101 LOADK r1 k1 ; \"hello\"",
            "0002 32000202 LOADK r2 k2 ; 0.5",
            "0003 3c060100 CALL r0 3 1",
            "0004 68000000 NEWTABLE r0 0 0",
            "0005 0c000301 GETGLOBAL r1 k3 ; \"y\"",
            "0006 52080101 ADD_BK r1 k4 r1 ; 3",
            "0007 1e0a0100 SETFIELD r0 k5 r1 ; \"x\"",
            "0008 00010502 GETFIELD r2 r0 k5 ; \"x\"",
            "0009 08050601 EQ 1 r2 k6 ; @\"hash_123456789abcdef0\"",
            "0010 39000000 JMP => 0012",
            "0011 1a020003 LOADBOOL r3 1 0",
            "0012 94000003 CLOSURE r3 0 ; main.0",
            "0013 90020000 SETLIST r0 1 0 ; batch 1",
            "0014 00000001 (batch)",
            "0015 78030401 SHIFT_LEFT r1 r1 k4 ; 3",
            "0016 12020000 RETURN r0 1",
            "k0 \"!\\n\\\"q\\\"\\001\"",
            "0000 32000001 LOADK r1 k0 ; \"!\\n\\\"q\\\"\\001\"",
            "0001 88000101 CONCAT r1 0 1",
            "0002 12040001 RETURN r1 2",
            "0000 12020000 RETURN r0 1",
        ];
        for want in wanted
        {
            assert!(lines.iter().any(|line| line == want), "{want}\n{lines:#?}");
        }
        let functions: Vec<&String> = lines.iter().filter(|line| line.starts_with("function ")).collect();
        assert_eq!(functions.len(), 3);
        assert!(functions[1].starts_with("function main.0: params 1, upvalues 0, registers 2, hash 0x0000beef"));
        assert!(functions[2].starts_with("function main.0.0: params 0, upvalues 0, registers 1, hash 0x00000007"));
    }

    #[test]
    fn luac_havok_fixture_is_the_chunk_these_tests_build()
    {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/luac/havok.luac");
        let bytes = Dump::chunk(14, 0, false, &main());
        if std::env::var_os("CINNABAR_BLESS_LUAC").is_some()
        {
            std::fs::write(path, &bytes).unwrap();
        }
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn luac_reads_havok_script_in_either_byte_order()
    {
        let little = listing(&Dump::chunk(14, 0, false, &main())).unwrap();
        let big = listing(&Dump::chunk(14, 0, true, &main())).unwrap();
        assert_ne!(little, big);
        assert_eq!(little.replacen("little endian", "big endian", 1), big);
    }

    #[test]
    fn luac_numbers_black_ops_ii_ops_without_the_shifts()
    {
        let bytes = Dump::chunk(13, 0, false, &main());
        let lines = said(&listing(&bytes).unwrap());
        assert!(lines[0].starts_with("-- havok script 5.1, format 13 (black ops ii), little endian"));
        assert!(lines.iter().any(|line| line == "0015 78030401 CONCAT r1 1 260"), "{lines:#?}");
        assert!(lines.iter().any(|line| line == "0006 52080101 ADD_BK r1 k4 r1 ; 3"));
    }

    #[test]
    fn luac_reads_havok_script_structures_after_the_main_function()
    {
        let mut bytes = Dump::chunk(14, 0x02, false, &main());
        let mut dump = Dump {
            out: Vec::new(),
            big: false,
        };
        dump.int(1);
        dump.string(b"point");
        dump.size(1);
        dump.int(0);
        dump.int(0);
        dump.size(2);
        for (name, structure, kind, position) in [(&b"x"[..], 0, 3, 1), (b"next", 1, 12, 2)]
        {
            dump.string(name);
            dump.size(structure);
            dump.int(kind);
            dump.int(0);
            dump.size(position);
        }
        dump.size(0);
        bytes.extend_from_slice(&dump.out);
        assert_eq!(size(&bytes), Ok(bytes.len()));
        let lines = said(&listing(&bytes).unwrap());
        for want in [
            "-- int 4, size_t 8, instruction 4, number 4, build 0x02 (structures), shared 0",
            "struct point: id 1, meta 0, proxy 0",
            "slot x: type TNUMBER, struct 0, position 1",
            "slot next: type TSTRUCT, struct 1, position 2",
        ]
        {
            assert!(lines.iter().any(|line| line == want), "{want}\n{lines:#?}");
        }
        let bare = Dump::chunk(14, 0x02, false, &main());
        assert!(listing(&bare).unwrap_err().starts_with("cut short at"));
    }

    #[test]
    fn luac_refuses_a_havok_script_chunk_cut_short_or_counting_past_its_end()
    {
        let bytes = Dump::chunk(14, 0, false, &main());
        assert_eq!(size(&bytes), Ok(bytes.len()));
        for cut in 0..bytes.len()
        {
            assert!(listing(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let next = b"\x1bLua\x51 next";
        let more = [&bytes[..], next].concat();
        assert_eq!(size(&more), Ok(bytes.len()));
        assert!(
            listing(&more)
                .unwrap()
                .contains(&format!("\n-- {} bytes after it, not read\n", next.len()))
        );
        for at in 0..bytes.len()
        {
            for value in [0x00, 0x01, 0x7f, 0x80, 0xff]
            {
                let mut broken = bytes.clone();
                broken[at] = value;
                let _ = listing(&broken);
            }
        }
        let with = |at: usize, value: &[u8]| -> Result<String, String> {
            let mut broken = bytes.clone();
            broken[at..at + value.len()].copy_from_slice(value);
            listing(&broken)
        };
        assert_eq!(
            with(0x10a, &u64::MAX.to_le_bytes()),
            Err("18446744073709551615 instructions at 0x114 run past the end".into())
        );
        assert_eq!(with(0x158, &(-1i32).to_le_bytes()), Err("-1 constants at 0x158".into()));
        assert!(with(0x158, &i32::MAX.to_le_bytes()).is_err());
        assert_eq!(
            with(0x1af, &2i32.to_le_bytes()),
            Err("debug word 2 at 0x1af, where 0 or 1 is known".into())
        );
        assert_eq!(
            with(0x15c, &[5]),
            Err("constant at 0x15c of type TTABLE, which no chunk holds".into())
        );
        assert_eq!(
            with(0x15c, &[99]),
            Err("constant at 0x15c of type 99, which the header never declares".into())
        );
        let mut deep = leaf(vec![abc(9, 0, 1, 0)], 0);
        for _ in 0..300
        {
            deep = F {
                children: vec![deep],
                ..leaf(vec![abc(9, 0, 1, 0)], 0)
            };
        }
        assert!(
            listing(&Dump::chunk(14, 0, false, &deep))
                .unwrap_err()
                .starts_with("functions nested past 250")
        );
        let odd = listing(&Dump::chunk(14, 0, false, &leaf(vec![abc(120, 0, 0, 0)], 0))).unwrap();
        assert!(said(&odd).iter().any(|line| line == "0000 f0000000 UNDEFINED 120"), "{odd}");
        assert!(listing(b"\x1bLua\x51\x0e\x00\x04\x08\x04\x08 a chunk of hks").is_err());
        assert_eq!(
            listing(b"\x1bLua\x51\x00\x01\x04\x08\x04\x08\x00\x00\x00\x00\x00"),
            Err("plain lua 5.1 (format 0), not havok script".into())
        );
    }
}
