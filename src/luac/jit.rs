use std::fmt::Write;

use super::{Cursor, DEEPEST, real, words};

const BE: u32 = 0x01;
const STRIP: u32 = 0x02;
const FFI: u32 = 0x04;
const FR2: u32 = 0x08;
const BITOP: u32 = 0x10;

pub(super) struct Chunk<'a>
{
    version: u8,
    flags: u32,
    name: Option<&'a [u8]>,
    protos: Vec<Proto<'a>>,
    pub size: usize,
}

struct Proto<'a>
{
    at: usize,
    flags: u8,
    params: u8,
    frame: u8,
    upvalues: Vec<u16>,
    gc: Vec<Gc<'a>>,
    nums: Vec<Number>,
    code: Vec<u32>,
    debug: Option<Debug<'a>>,
    name: String,
}

enum Gc<'a>
{
    Child(usize),
    Table(Table<'a>),
    I64(u64),
    U64(u64),
    Complex(f64, f64),
    Str(&'a [u8]),
}

struct Table<'a>
{
    array: Vec<Key<'a>>,
    hash: Vec<(Key<'a>, Key<'a>)>,
}

enum Key<'a>
{
    Nil,
    False,
    True,
    Int(i32),
    Num(f64),
    Str(&'a [u8]),
}

enum Number
{
    Int(i32),
    Real(f64),
}

struct Debug<'a>
{
    first: u32,
    lines: u32,
    upvalues: Vec<&'a [u8]>,
    params: Vec<&'a [u8]>,
}

const VARNAMES: [&str; 6] = [
    "(for index)",
    "(for limit)",
    "(for step)",
    "(for generator)",
    "(for state)",
    "(for control)",
];

pub(super) fn read(bytes: &[u8]) -> Result<Chunk<'_>, String>
{
    let mut at = Cursor::new(bytes);
    let head = at.take(4)?;
    if head[..3] != *b"\x1bLJ"
    {
        return Err("not luajit bytecode: no \\x1bLJ at its start".into());
    }
    let version = head[3];
    match version
    {
        2 => {}
        0x80.. => {}
        1 => return Err("luajit 2.0's bytecode (version 1): only 2.1's is read".into()),
        v => return Err(format!("luajit bytecode version {v}, where 2.1's is 2")),
    }
    let flags = uleb(&mut at)?;
    at.big = flags & BE != 0;
    let name = match flags & STRIP
    {
        0 =>
        {
            let len = uleb(&mut at)?;
            Some(at.array(u64::from(len), 1, "name bytes")?)
        }
        _ => None,
    };
    let mut protos = Vec::new();
    let mut unclaimed = Vec::new();
    loop
    {
        let start = at.at;
        if at.left() == 0
        {
            return Err(format!("no end mark at {start:#x}: cut short"));
        }
        let len = uleb(&mut at)?;
        if len == 0
        {
            break;
        }
        let mut body = at.sub(len as usize)?;
        let proto = proto(&mut body, flags, &mut unclaimed, start)?;
        if body.left() != 0
        {
            return Err(format!(
                "prototype at {start:#x} says {len} bytes and holds {}",
                len as usize - body.left()
            ));
        }
        unclaimed.push(protos.len());
        protos.push(proto);
    }
    let main = match unclaimed[..]
    {
        [main] => main,
        [] => return Err("no prototype".into()),
        _ => return Err(format!("{} prototypes no function claims", unclaimed.len() - 1)),
    };
    name_tree(&mut protos, main)?;
    Ok(Chunk {
        version,
        flags,
        name,
        protos,
        size: at.at,
    })
}

fn proto<'a>(p: &mut Cursor<'a>, flags: u32, unclaimed: &mut Vec<usize>, at: usize) -> Result<Proto<'a>, String>
{
    let pflags = p.byte()?;
    let params = p.byte()?;
    let frame = p.byte()?;
    let nuv = p.byte()?;
    let ngc = uleb(p)?;
    let nnum = uleb(p)?;
    let nbc = uleb(p)?;
    let (mut size, mut first, mut lines) = (0, 0, 0);
    if flags & STRIP == 0
    {
        size = uleb(p)?;
        if size != 0
        {
            first = uleb(p)?;
            lines = uleb(p)?;
        }
    }
    let big = p.big;
    let code = words(p.array(u64::from(nbc), 4, "instructions")?, big);
    let half = |h: &[u8]| match big
    {
        true => u16::from_be_bytes([h[0], h[1]]),
        false => u16::from_le_bytes([h[0], h[1]]),
    };
    let upvalues = p.array(u64::from(nuv), 2, "upvalues")?.chunks_exact(2).map(half).collect();
    let mut gc = Vec::new();
    for _ in 0..ngc
    {
        gc.push(kgc(p, unclaimed)?);
    }
    let mut nums = Vec::new();
    for _ in 0..nnum
    {
        nums.push(knum(p)?);
    }
    let debug = match size
    {
        0 => None,
        size => Some(debug(&mut p.sub(size as usize)?, nbc, nuv, params, first, lines)?),
    };
    Ok(Proto {
        at,
        flags: pflags,
        params,
        frame,
        upvalues,
        gc,
        nums,
        code,
        debug,
        name: String::new(),
    })
}

fn kgc<'a>(p: &mut Cursor<'a>, unclaimed: &mut Vec<usize>) -> Result<Gc<'a>, String>
{
    let at = p.at;
    Ok(match uleb(p)?
    {
        0 => Gc::Child(
            unclaimed
                .pop()
                .ok_or_else(|| format!("child function at {at:#x} with none read before it"))?,
        ),
        1 => Gc::Table(ktab(p)?),
        2 => Gc::I64(pair(p)?),
        3 => Gc::U64(pair(p)?),
        4 => Gc::Complex(f64::from_bits(pair(p)?), f64::from_bits(pair(p)?)),
        kind => Gc::Str(p.array(u64::from(kind - 5), 1, "string bytes")?),
    })
}

fn ktab<'a>(p: &mut Cursor<'a>) -> Result<Table<'a>, String>
{
    let narray = uleb(p)?;
    let nhash = uleb(p)?;
    let mut array = Vec::new();
    for _ in 0..narray
    {
        array.push(ktabk(p)?);
    }
    let mut hash = Vec::new();
    for _ in 0..nhash
    {
        let key = ktabk(p)?;
        hash.push((key, ktabk(p)?));
    }
    Ok(Table { array, hash })
}

fn ktabk<'a>(p: &mut Cursor<'a>) -> Result<Key<'a>, String>
{
    Ok(match uleb(p)?
    {
        0 => Key::Nil,
        1 => Key::False,
        2 => Key::True,
        3 => Key::Int(uleb(p)? as i32),
        4 => Key::Num(f64::from_bits(pair(p)?)),
        kind => Key::Str(p.array(u64::from(kind - 5), 1, "string bytes")?),
    })
}

fn pair(p: &mut Cursor) -> Result<u64, String>
{
    let lo = uleb(p)?;
    Ok(u64::from(uleb(p)?) << 32 | u64::from(lo))
}

fn knum(p: &mut Cursor) -> Result<Number, String>
{
    let double = p.peek()? & 1 == 1;
    let lo = uleb33(p)?;
    Ok(match double
    {
        true => Number::Real(f64::from_bits(u64::from(uleb(p)?) << 32 | u64::from(lo))),
        false => Number::Int(lo as i32),
    })
}

fn uleb(p: &mut Cursor) -> Result<u32, String>
{
    let at = p.at;
    let mut v = 0u64;
    for shift in [0, 7, 14, 21, 28]
    {
        let b = p.byte()?;
        v |= u64::from(b & 0x7f) << shift;
        if b < 0x80
        {
            return Ok(v as u32);
        }
    }
    Err(format!("number at {at:#x} runs past five bytes"))
}

fn uleb33(p: &mut Cursor) -> Result<u32, String>
{
    let at = p.at;
    let b = p.byte()?;
    let mut v = u64::from(b >> 1) & 0x3f;
    if b < 0x80
    {
        return Ok(v as u32);
    }
    for shift in [6, 13, 20, 27]
    {
        let b = p.byte()?;
        v |= u64::from(b & 0x7f) << shift;
        if b < 0x80
        {
            return Ok(v as u32);
        }
    }
    Err(format!("number at {at:#x} runs past five bytes"))
}

fn debug<'a>(d: &mut Cursor<'a>, nbc: u32, nuv: u8, params: u8, first: u32, lines: u32) -> Result<Debug<'a>, String>
{
    let width = match lines
    {
        0..256 => 1,
        256..65536 => 2,
        _ => 4,
    };
    d.array(u64::from(nbc), width, "line numbers")?;
    let mut upvalues = Vec::new();
    for _ in 0..nuv
    {
        upvalues.push(d.text()?);
    }
    let mut names = Vec::new();
    loop
    {
        let name = match d.peek()?
        {
            0 => break,
            n @ 1..=6 =>
            {
                d.byte()?;
                VARNAMES[usize::from(n) - 1].as_bytes()
            }
            _ => d.text()?,
        };
        uleb(d)?;
        uleb(d)?;
        names.push(name);
    }
    names.truncate(usize::from(params));
    Ok(Debug {
        first,
        lines,
        upvalues,
        params: names,
    })
}

fn name_tree(protos: &mut [Proto], main: usize) -> Result<(), String>
{
    protos[main].name = "main".into();
    let mut todo = vec![(main, 0)];
    while let Some((at, depth)) = todo.pop()
    {
        if depth > DEEPEST
        {
            return Err(format!("functions nested past {DEEPEST}"));
        }
        let children: Vec<usize> = protos[at]
            .gc
            .iter()
            .rev()
            .filter_map(|k| match k
            {
                Gc::Child(child) => Some(*child),
                _ => None,
            })
            .collect();
        for (n, child) in children.into_iter().enumerate()
        {
            protos[child].name = format!("{}.{n}", protos[at].name);
            todo.push((child, depth + 1));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum M
{
    No,
    Dst,
    Base,
    Var,
    Rbase,
    Uv,
    Lit,
    Lits,
    Pri,
    Num,
    Str,
    Tab,
    Func,
    Jump,
    Cdata,
}

use M::*;

const OPS: [(&str, M, M, M); 104] = [
    ("ISLT", Var, No, Var),
    ("ISGE", Var, No, Var),
    ("ISLE", Var, No, Var),
    ("ISGT", Var, No, Var),
    ("ISEQV", Var, No, Var),
    ("ISNEV", Var, No, Var),
    ("ISEQS", Var, No, Str),
    ("ISNES", Var, No, Str),
    ("ISEQN", Var, No, Num),
    ("ISNEN", Var, No, Num),
    ("ISEQP", Var, No, Pri),
    ("ISNEP", Var, No, Pri),
    ("ISTC", Dst, No, Var),
    ("ISFC", Dst, No, Var),
    ("IST", No, No, Var),
    ("ISF", No, No, Var),
    ("ISTYPE", Var, No, Lit),
    ("ISNUM", Var, No, Lit),
    ("MOV", Dst, No, Var),
    ("NOT", Dst, No, Var),
    ("UNM", Dst, No, Var),
    ("LEN", Dst, No, Var),
    ("ADDVN", Dst, Var, Num),
    ("SUBVN", Dst, Var, Num),
    ("MULVN", Dst, Var, Num),
    ("DIVVN", Dst, Var, Num),
    ("MODVN", Dst, Var, Num),
    ("ADDNV", Dst, Var, Num),
    ("SUBNV", Dst, Var, Num),
    ("MULNV", Dst, Var, Num),
    ("DIVNV", Dst, Var, Num),
    ("MODNV", Dst, Var, Num),
    ("ADDVV", Dst, Var, Var),
    ("SUBVV", Dst, Var, Var),
    ("MULVV", Dst, Var, Var),
    ("DIVVV", Dst, Var, Var),
    ("MODVV", Dst, Var, Var),
    ("POW", Dst, Var, Var),
    ("CAT", Dst, Rbase, Rbase),
    ("KSTR", Dst, No, Str),
    ("KCDATA", Dst, No, Cdata),
    ("KSHORT", Dst, No, Lits),
    ("KNUM", Dst, No, Num),
    ("KPRI", Dst, No, Pri),
    ("KNIL", Base, No, Base),
    ("UGET", Dst, No, Uv),
    ("USETV", Uv, No, Var),
    ("USETS", Uv, No, Str),
    ("USETN", Uv, No, Num),
    ("USETP", Uv, No, Pri),
    ("UCLO", Rbase, No, Jump),
    ("FNEW", Dst, No, Func),
    ("TNEW", Dst, No, Lit),
    ("TDUP", Dst, No, Tab),
    ("GGET", Dst, No, Str),
    ("GSET", Var, No, Str),
    ("TGETV", Dst, Var, Var),
    ("TGETS", Dst, Var, Str),
    ("TGETB", Dst, Var, Lit),
    ("TGETR", Dst, Var, Var),
    ("TSETV", Var, Var, Var),
    ("TSETS", Var, Var, Str),
    ("TSETB", Var, Var, Lit),
    ("TSETM", Base, No, Num),
    ("TSETR", Var, Var, Var),
    ("CALLM", Base, Lit, Lit),
    ("CALL", Base, Lit, Lit),
    ("CALLMT", Base, No, Lit),
    ("CALLT", Base, No, Lit),
    ("ITERC", Base, Lit, Lit),
    ("ITERN", Base, Lit, Lit),
    ("VARG", Base, Lit, Lit),
    ("ISNEXT", Base, No, Jump),
    ("RETM", Base, No, Lit),
    ("RET", Rbase, No, Lit),
    ("RET0", Rbase, No, Lit),
    ("RET1", Rbase, No, Lit),
    ("FORI", Base, No, Jump),
    ("JFORI", Base, No, Jump),
    ("FORL", Base, No, Jump),
    ("IFORL", Base, No, Jump),
    ("JFORL", Base, No, Lit),
    ("ITERL", Base, No, Jump),
    ("IITERL", Base, No, Jump),
    ("JITERL", Base, No, Lit),
    ("LOOP", Rbase, No, Jump),
    ("ILOOP", Rbase, No, Jump),
    ("JLOOP", Rbase, No, Lit),
    ("JMP", Rbase, No, Jump),
    ("BNOT", Dst, No, Var),
    ("BAND", Dst, Var, Var),
    ("BOR", Dst, Var, Var),
    ("BXOR", Dst, Var, Var),
    ("BSHL", Dst, Var, Var),
    ("BSHR", Dst, Var, Var),
    ("BSAR", Dst, Var, Var),
    ("FUNCF", Rbase, No, No),
    ("IFUNCF", Rbase, No, No),
    ("JFUNCF", Rbase, No, Lit),
    ("FUNCV", Rbase, No, No),
    ("IFUNCV", Rbase, No, No),
    ("JFUNCV", Rbase, No, Lit),
    ("FUNCC", Rbase, No, No),
    ("FUNCCW", Rbase, No, No),
];

pub(super) fn listing(chunk: &Chunk, total: usize) -> String
{
    let mut out = String::new();
    let mut facts = vec![match chunk.version {
        2 => "luajit 2.1, bytecode version 2".to_string(),
        v => format!("luajit, private bytecode version {v:#x}, read as 2.1's"),
    }];
    facts.push(
        match chunk.flags & BE
        {
            0 => "little endian",
            _ => "big endian",
        }
        .into(),
    );
    for (bit, word) in [(STRIP, "stripped"), (FFI, "ffi"), (FR2, "fr2"), (BITOP, "bitop")]
    {
        if chunk.flags & bit != 0
        {
            facts.push(word.into());
        }
    }
    let unknown = chunk.flags & !(BE | STRIP | FFI | FR2 | BITOP);
    if unknown != 0
    {
        facts.push(format!("unknown flags {unknown:#x}"));
    }
    facts.push(format!("{} bytes", chunk.size));
    let _ = writeln!(out, "-- {}", facts.join(", "));
    if let Some(name) = chunk.name
    {
        let _ = writeln!(out, "-- chunk {}", quoted(name));
    }
    if total > chunk.size
    {
        let _ = writeln!(out, "-- {} bytes after it, not read", total - chunk.size);
    }
    for proto in &chunk.protos
    {
        function_listing(&mut out, proto, &chunk.protos);
    }
    out
}

fn function_listing(out: &mut String, p: &Proto, protos: &[Proto])
{
    let mut facts = Vec::new();
    let mut params = format!("params {}", p.params);
    if let Some(debug) = &p.debug
    {
        facts.push(format!("lines {}-{}", debug.first, u64::from(debug.first) + u64::from(debug.lines)));
        if !debug.params.is_empty()
        {
            let names: Vec<_> = debug.params.iter().map(|name| String::from_utf8_lossy(name)).collect();
            let _ = write!(params, " ({})", names.join(", "));
        }
    }
    facts.push(params);
    for (bit, word) in [(0x02, "vararg"), (0x04, "ffi"), (0x80, "bitop")]
    {
        if p.flags & bit != 0
        {
            facts.push(word.into());
        }
    }
    facts.push(format!("framesize {}", p.frame));
    facts.push(format!("upvalues {}", p.upvalues.len()));
    facts.push(format!("at {:#x}", p.at));
    let _ = writeln!(out, "\nfunction {}: {}", p.name, facts.join(", "));
    for (i, uv) in p.upvalues.iter().enumerate()
    {
        let from = match uv & 0x8000
        {
            0 => format!("upvalue {}", uv & 0x3fff),
            _ => format!("local {}", uv & 0x3fff),
        };
        let fixed = if uv & 0x4000 != 0 { ", immutable" } else { "" };
        let name = upvalue_name(p, i).map(|name| format!(" {name}")).unwrap_or_default();
        let _ = writeln!(out, "  u{i}{name}: {from}{fixed}");
    }
    for d in 0..p.gc.len()
    {
        let _ = writeln!(out, "  k{d} {}", shown(&p.gc[p.gc.len() - 1 - d], protos));
    }
    for (i, n) in p.nums.iter().enumerate()
    {
        let _ = writeln!(out, "  n{i} {}", real(number(n), false));
    }
    let mut targets = vec![false; p.code.len() + 1];
    for (i, word) in p.code.iter().enumerate()
    {
        if let Some((_, _, _, Jump)) = OPS.get((word & 0xff) as usize)
        {
            let to = i as i64 + 1 + i64::from(word >> 16) - 0x7fff;
            if let Some(mark) = usize::try_from(to).ok().and_then(|to| targets.get_mut(to))
            {
                *mark = true;
            }
        }
    }
    for (i, word) in p.code.iter().enumerate()
    {
        out.push_str(&line(p, i + 1, *word, targets[i + 1], protos));
    }
}

fn line(p: &Proto, pc: usize, word: u32, target: bool, protos: &[Proto]) -> String
{
    let mark = if target { "=>" } else { "  " };
    let Some(&(name, ma, mb, mc)) = OPS.get((word & 0xff) as usize)
    else
    {
        return format!("{pc:04} {mark} UNDEFINED {word:#010x}\n");
    };
    let a = (word >> 8) & 0xff;
    let shown_a = if ma == No { String::new() } else { a.to_string() };
    let head = format!("{pc:04} {mark} {name:<6} {shown_a:>3} ");
    let mut d = word >> 16;
    if mc == Jump
    {
        return format!("{head}=> {:04}\n", pc as i64 + i64::from(d) - 0x7fff);
    }
    match (mb, mc)
    {
        (No, No) => return format!("{head}\n"),
        (No, _) => {}
        _ => d &= 0xff,
    }
    let mut said = match mc
    {
        Str => Some(constant(p, d).map_or_else(
            || format!("no k{d}"),
            |k| match k
            {
                Gc::Str(text) => cut(text),
                other => shown(other, protos),
            },
        )),
        Num => Some(p.nums.get(d as usize).map_or_else(
            || format!("no n{d}"),
            |n| match name
            {
                "TSETM" => real(number(n) - 2f64.powi(52), false),
                _ => real(number(n), false),
            },
        )),
        Func => Some(constant(p, d).map_or_else(
            || format!("no k{d}"),
            |k| match k
            {
                Gc::Child(child) => protos[*child].name.clone(),
                other => shown(other, protos),
            },
        )),
        Uv => Some(upvalue(p, d)),
        _ => None,
    };
    if ma == Uv
    {
        let ka = upvalue(p, a);
        said = Some(match said
        {
            Some(kc) => format!("{ka} ; {kc}"),
            None => ka,
        });
    }
    match (mb, said)
    {
        (No, Some(kc)) => format!("{head}{d:3}      ; {kc}\n"),
        (No, None) =>
        {
            let d = if mc == Lits && d > 32767
            {
                i64::from(d) - 65536
            }
            else
            {
                i64::from(d)
            };
            format!("{head}{d:3}\n")
        }
        (_, Some(kc)) => format!("{head}{:3} {d:3}  ; {kc}\n", word >> 24),
        (_, None) => format!("{head}{:3} {d:3}\n", word >> 24),
    }
}

fn constant<'p, 'a>(p: &'p Proto<'a>, d: u32) -> Option<&'p Gc<'a>>
{
    p.gc.len()
        .checked_sub(1)
        .and_then(|last| last.checked_sub(d as usize))
        .map(|i| &p.gc[i])
}

fn upvalue_name(p: &Proto, i: usize) -> Option<String>
{
    p.debug
        .as_ref()
        .and_then(|debug| debug.upvalues.get(i))
        .map(|name| String::from_utf8_lossy(name).into())
}

fn upvalue(p: &Proto, i: u32) -> String
{
    upvalue_name(p, i as usize).unwrap_or_else(|| format!("u{i}"))
}

fn number(n: &Number) -> f64
{
    match n
    {
        Number::Int(i) => f64::from(*i),
        Number::Real(r) => *r,
    }
}

fn shown(k: &Gc, protos: &[Proto]) -> String
{
    match k
    {
        Gc::Child(child) => format!("function {}", protos[*child].name),
        Gc::Table(table) =>
        {
            let mut parts = Vec::new();
            for (i, value) in table.array.iter().enumerate()
            {
                match (i, value)
                {
                    (0, Key::Nil) => {}
                    (0, value) => parts.push(format!("[0] = {}", key(value))),
                    (_, value) => parts.push(key(value)),
                }
            }
            for (k, value) in &table.hash
            {
                parts.push(match k
                {
                    Key::Str(name) if is_name(name) => format!("{} = {}", String::from_utf8_lossy(name), key(value)),
                    k => format!("[{}] = {}", key(k), key(value)),
                });
            }
            format!("{{{}}}", parts.join(", "))
        }
        Gc::I64(n) => format!("{}LL", *n as i64),
        Gc::U64(n) => format!("{n}ULL"),
        Gc::Complex(re, im) =>
        {
            let sign = if im.is_sign_negative() && !im.is_nan() { "" } else { "+" };
            let text = format!("{}{sign}{}", real(*re, false), real(*im, false));
            let unit = if text.ends_with(|c: char| c.is_ascii_alphabetic())
            {
                'I'
            }
            else
            {
                'i'
            };
            format!("{text}{unit}")
        }
        Gc::Str(text) => quoted(text),
    }
}

fn key(k: &Key) -> String
{
    match k
    {
        Key::Nil => "nil".into(),
        Key::False => "false".into(),
        Key::True => "true".into(),
        Key::Int(n) => n.to_string(),
        Key::Num(n) => real(*n, false),
        Key::Str(text) => quoted(text),
    }
}

fn is_name(text: &[u8]) -> bool
{
    matches!(text.first(), Some(c) if c.is_ascii_alphabetic() || *c == b'_') && text.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

fn escaped(text: &[u8]) -> Vec<u8>
{
    let mut out = Vec::with_capacity(text.len());
    for &c in text
    {
        match c
        {
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0..=31 | 127 => out.extend_from_slice(format!("\\{c:03}").as_bytes()),
            _ => out.push(c),
        }
    }
    out
}

fn quoted(text: &[u8]) -> String
{
    format!("\"{}\"", String::from_utf8_lossy(&escaped(text)))
}

fn cut(text: &[u8]) -> String
{
    let esc = escaped(text);
    match text.len() > 40
    {
        true => format!("\"{}\"~", String::from_utf8_lossy(&esc[..esc.len().min(40)])),
        false => format!("\"{}\"", String::from_utf8_lossy(&esc)),
    }
}

#[cfg(test)]
mod tests
{
    use super::super::{listing, size};

    const FIXTURES: [(&str, &[u8], &str); 4] = [
        (
            "demo.luac",
            include_bytes!("../../tests/luac/demo.luac"),
            include_str!("../../tests/luac/demo.list"),
        ),
        (
            "demo_g.luac",
            include_bytes!("../../tests/luac/demo_g.luac"),
            include_str!("../../tests/luac/demo_g.list"),
        ),
        (
            "kinds.luac",
            include_bytes!("../../tests/luac/kinds.luac"),
            include_str!("../../tests/luac/kinds.list"),
        ),
        (
            "kinds_g.luac",
            include_bytes!("../../tests/luac/kinds_g.luac"),
            include_str!("../../tests/luac/kinds_g.list"),
        ),
    ];

    fn functions<'a>(listing: &'a str, starts: &str) -> Vec<(&'a str, Vec<&'a str>)>
    {
        let mut out: Vec<(&str, Vec<&str>)> = Vec::new();
        for line in listing.lines()
        {
            match line.as_bytes()
            {
                _ if line.starts_with(starts) => out.push((line, Vec::new())),
                [a, b, c, d, b' ', ..] if [a, b, c, d].iter().all(|x| x.is_ascii_digit()) => out.last_mut().unwrap().1.push(line),
                _ => {}
            }
        }
        out
    }

    fn unnamed(line: &str) -> String
    {
        let mut out = String::new();
        let mut rest = line;
        while let Some(i) = rest.find("; u")
        {
            out.push_str(&rest[..i + 2]);
            let after = &rest[i + 3..];
            let digits = after.chars().take_while(char::is_ascii_digit).count();
            if digits == 0
            {
                out.push('u');
            }
            rest = &after[digits..];
        }
        out.push_str(rest);
        out
    }

    fn lines(header: &str) -> Option<&str>
    {
        match header.strip_prefix("-- BYTECODE -- ")
        {
            Some(theirs) => theirs.rsplit(':').next(),
            None => header.split("lines ").nth(1).and_then(|rest| rest.split(',').next()),
        }
    }

    #[test]
    fn luac_lists_each_luajit_instruction_as_luajit_does()
    {
        for (file, bytes, theirs) in FIXTURES
        {
            let mine = listing(bytes).unwrap_or_else(|e| panic!("{file}: {e}"));
            let stripped = !file.ends_with("_g.luac");
            let (mine, theirs) = (functions(&mine, "function "), functions(theirs, "-- BYTECODE --"));
            assert_eq!(mine.len(), theirs.len(), "{file}: functions");
            let first_lines: Vec<(String, Option<&str>)> = mine
                .iter()
                .map(|(header, _)| (header.split(':').next().unwrap()["function ".len()..].to_string(), lines(header)))
                .collect();
            for ((my_header, my_code), (their_header, their_code)) in mine.iter().zip(&theirs)
            {
                assert_eq!(my_code.len(), their_code.len(), "{file}: {my_header}");
                if !stripped
                {
                    assert_eq!(lines(my_header), lines(their_header), "{file}: {my_header}");
                }
                for (m, t) in my_code.iter().zip(their_code)
                {
                    match t.contains(" FNEW ")
                    {
                        true =>
                        {
                            assert_eq!(m.split(';').next(), t.split(';').next(), "{file}");
                            let child = m.rsplit("; ").next().unwrap();
                            let (_, range) = first_lines
                                .iter()
                                .find(|(name, _)| name == child)
                                .unwrap_or_else(|| panic!("{file}: no {child}"));
                            if !stripped
                            {
                                let their_first = t.rsplit(':').next().unwrap();
                                assert_eq!(range.unwrap().split('-').next(), Some(their_first), "{file}: {m}");
                            }
                        }
                        false if stripped => assert_eq!(unnamed(m), *t, "{file}"),
                        false => assert_eq!(m, t, "{file}"),
                    }
                }
            }
        }
    }

    #[test]
    fn luac_names_luajit_functions_params_and_upvalues()
    {
        let demo = listing(FIXTURES[1].1).unwrap();
        for said in [
            "-- luajit 2.1, bytecode version 2, little endian, fr2, 465 bytes",
            "-- chunk \"@demo.lua\"",
            "function main.0: lines 5-7, params 2 (a, b), framesize 4, upvalues 1, at 0xf",
            "  u0 count: local 1, immutable",
            "function main.1.0: lines 14-14, params 1 (x), framesize 2, upvalues 1, at 0x3f",
            "  u0 big: upvalue 2",
            "function main.1: lines 9-16, params 1 (name), vararg, framesize 12, upvalues 4, at 0x64",
            "  k0 {1, 2, 3, [10] = true}",
            "  k3 function main.1.0",
            "function main: lines 0-19, params 0, vararg, framesize 8, upvalues 0, at 0x141",
            "  n1 1e+100",
            "0014 => FNEW     2   3      ; main.1.0",
            "0005    FNEW     4   1      ; main.0",
            "0006    FNEW     5   2      ; main.1",
        ]
        {
            assert!(demo.lines().any(|line| line == said), "{said}\n{demo}");
        }
        let stripped = listing(FIXTURES[0].1).unwrap();
        assert!(stripped.starts_with(
            "-- luajit 2.1, bytecode version 2, little endian, stripped, fr2, 281 bytes\n\nfunction main.0: params 2, framesize 4"
        ));
        assert!(stripped.contains("\n  u0: local 1, immutable\n") && stripped.contains("0002    UGET     3   0      ; u0\n"));
    }

    #[test]
    fn luac_shows_every_kind_of_luajit_constant()
    {
        let kinds = listing(FIXTURES[3].1).unwrap();
        for said in [
            "-- luajit 2.1, bytecode version 2, little endian, ffi, fr2, 944 bytes",
            "function main: lines 0-38, params 0, vararg, ffi, framesize 20, upvalues 0, at 0x21b",
            "  k0 -5LL",
            "  k1 1311768467294899695ULL",
            "  k2 0+12i",
            "  k3 {0, -1, 70000, -70000, 4294967296, 0.25, -2.5e-07, inf}",
            "  k4 {\"a\", false, true, 3, 1.5, [2.5] = \"half\", key = \"value\", [\"tab\\tbed\"] = 1}",
            "  k5 \"line\\nbreak \"quoted\" \\000 zero and a long tail past forty characters\"",
            "  u0 counter: local 7",
            "  n0 4.5035996273705e+15",
            "0003    TSETM    2   0      ; 1",
            "0006    KSTR     5   5      ; \"line\\nbreak \"quoted\" \\000 zero and a lon\"~",
            "0007    USETS    0   0      ; counter ; \"now a string\"",
        ]
        {
            assert!(kinds.lines().any(|line| line == said), "{said}\n{kinds}");
        }
    }

    fn uleb(bytes: &[u8]) -> (usize, usize)
    {
        let n = bytes.iter().position(|b| *b < 0x80).unwrap() + 1;
        (bytes[..n].iter().rev().fold(0, |v, b| v << 7 | usize::from(b & 0x7f)), n)
    }

    fn big_endian(dump: &[u8]) -> Vec<u8>
    {
        let mut out = dump[..4].to_vec();
        out.push(dump[4] | 0x01);
        let mut at = 5;
        loop
        {
            let (len, n) = uleb(&dump[at..]);
            out.extend_from_slice(&dump[at..at + n]);
            at += n;
            if len == 0
            {
                return out;
            }
            let mut body = dump[at..at + len].to_vec();
            let mut p = 4;
            let mut counts = [0; 3];
            for count in &mut counts
            {
                let (v, n) = uleb(&body[p..]);
                (*count, p) = (v, p + n);
            }
            let uv = p + counts[2] * 4;
            body[p..uv].chunks_exact_mut(4).for_each(<[u8]>::reverse);
            let nuv = usize::from(body[3]);
            body[uv..uv + nuv * 2].chunks_exact_mut(2).for_each(<[u8]>::reverse);
            out.extend_from_slice(&body);
            at += len;
        }
    }

    #[test]
    fn luac_reads_luajit_in_either_byte_order()
    {
        for (file, bytes, _) in [FIXTURES[0], FIXTURES[2]]
        {
            let little = listing(bytes).unwrap();
            let big = listing(&big_endian(bytes)).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert_eq!(little.replacen("little endian", "big endian", 1), big, "{file}");
        }
    }

    #[test]
    fn luac_refuses_a_luajit_chunk_cut_short_or_counting_past_its_end()
    {
        for (file, bytes, _) in FIXTURES
        {
            assert_eq!(size(bytes), Ok(bytes.len()), "{file}");
            for cut in 0..bytes.len()
            {
                assert!(listing(&bytes[..cut]).is_err(), "{file} cut at {cut}");
            }
            let next = b"\x1bLJ\x02 the next chunk";
            let more = [bytes, next].concat();
            assert_eq!(size(&more), Ok(bytes.len()));
            assert!(
                listing(&more)
                    .unwrap()
                    .contains(&format!("\n-- {} bytes after it, not read\n", next.len()))
            );
            for at in 0..bytes.len()
            {
                for value in [0x00, 0x7f, 0x80, 0xff]
                {
                    let mut broken = bytes.to_vec();
                    broken[at] = value;
                    let _ = listing(&broken);
                }
            }
        }
        let demo = FIXTURES[0].1;
        let mut long = demo.to_vec();
        long[5] = 0x7f;
        assert!(listing(&long).unwrap_err().starts_with("prototype at 0x5 says 127 bytes and holds"));
        let mut many = demo.to_vec();
        many.splice(12..13, [0xff, 0xff, 0xff, 0xff, 0x0f]);
        many[5] += 4;
        assert!(
            listing(&many)
                .unwrap_err()
                .contains("4294967295 instructions at 0x11 run past the end"),
            "{:?}",
            listing(&many)
        );
        let orphan = b"\x1bLJ\x02\x02\x08\x01\x00\x01\x00\x01\x00\x00\x00\x00";
        assert_eq!(listing(orphan), Err("child function at 0xd with none read before it".into()));
        let unclaimed = b"\x1bLJ\x02\x02\x07\x00\x00\x01\x00\x00\x00\x00\x07\x00\x00\x01\x00\x00\x00\x00\x00";
        assert_eq!(listing(unclaimed), Err("1 prototypes no function claims".into()));
        assert!(listing(b"\x1bLJ\x01\x02\x00").unwrap_err().contains("2.0"));
        let mut odd = demo.to_vec();
        odd[13] = 0xfe;
        assert!(listing(&odd).unwrap().contains("\n0001    UNDEFINED 0x000102fe\n"));
    }
}
