use std::fmt::Write as _;

use crate::encoding::{encrypted, write_encstr};
use crate::fault::{Done, Fault};
use crate::iw::crypt::decrypt_string;
use crate::iw::function::{Func, Inst};
use crate::iw::names::{Dialect, stem};
use crate::iw::opcode::Op;
use crate::iw::printer::write_literal;
use crate::iw::{Engine, Spec};
use crate::number::parse_hex;
use crate::text::{Text, text};
use crate::{Assembly, Compiled, FxMap, Instruction, Routine};

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn avail(&self) -> bool {
        self.at < self.bytes.len()
    }

    fn take(&mut self, n: usize) -> Done<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len());

        match end {
            Some(end) => {
                let out = &self.bytes[self.at..end];
                self.at = end;

                Ok(out)
            }
            None => Err(Fault::bare("disassembler: read past the end")),
        }
    }

    fn array<const N: usize>(&mut self) -> Done<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);

        Ok(out)
    }

    fn u8(&mut self) -> Done<u8> {
        self.array().map(u8::from_le_bytes)
    }

    fn u16(&mut self) -> Done<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Done<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Done<u64> {
        self.array().map(u64::from_le_bytes)
    }

    fn id(&mut self, wide: bool) -> Done<u32> {
        match wide {
            true => self.u32(),
            false => self.u16().map(u32::from),
        }
    }

    fn cstr(&mut self) -> Done<&'a [u8]> {
        let rest = &self.bytes[self.at.min(self.bytes.len())..];
        let Some(end) = rest.iter().position(|b| *b == 0) else {
            return Err(Fault::bare("disassembler: unterminated string"));
        };

        let out = &rest[..end];
        self.at += end + 1;

        Ok(out)
    }
}

const ENCRYPTED_DEFAULT: &[u8] = &[0xBA, 0x4C, 0x02, 0x81];

fn writable(name: &[u8]) -> bool {
    !name.first().is_none_or(u8::is_ascii_digit) && name.iter().all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'/' | b'.'))
}

fn decrypt(bytes: &[u8]) -> Text {
    if encrypted(bytes) {
        let mut out = String::with_capacity(8 + bytes.len() * 2);
        let _ = write_encstr(&mut out, bytes);

        return out.into();
    }

    bytes.into()
}

pub fn float_string(value: f32, toint: bool) -> Text {
    expand(format_g(value as f64), toint)
}

pub fn float_string_short(value: f32, toint: bool) -> Text {
    expand(format_shortest(value), toint)
}

fn expand(text: Text, toint: bool) -> Text {
    let negative = text.starts_with('-');
    let mut integer = true;
    let mut has_exp = false;
    let mut exp_neg = false;
    for c in text.chars().skip(1) {
        match c {
            '-' => exp_neg = true,
            'e' => has_exp = true,
            '.' => integer = false,
            _ => {}
        }
    }

    if !has_exp {
        return match integer && !toint {
            true => text!("{text}.0"),
            false => text,
        };
    }

    let sign = if negative { "-" } else { "" };
    let e = text.find('e').unwrap_or(text.len());
    let dot = text.find('.').unwrap_or(e);
    let (int, dec) = (&text[sign.len()..dot], &text[e.min(dot + 1)..e]);
    let offset: usize = text.get(e + 2..).unwrap_or("").parse().unwrap_or(0);

    match exp_neg {
        true => text!("{sign}0.{}{int}{dec}", "0".repeat(offset.saturating_sub(int.len()))),
        false => text!("{sign}{int}{dec}{}.0", "0".repeat(offset.saturating_sub(dec.len()))),
    }
}

fn format_shortest(value: f32) -> Text {
    let sign = match value.is_sign_negative() {
        true => "-",
        false => "",
    };

    if value.is_nan() {
        return text!("{sign}nan");
    }

    if value.is_infinite() {
        return text!("{sign}inf");
    }

    if value == 0.0 {
        return text!("{sign}0");
    }

    let sci = text!("{:e}", value.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits = mantissa.replace('.', "");
    let count = digits.len() as i32;
    let fixed = match exp {
        e if e >= count - 1 => format!("{digits}{}", "0".repeat((e - count + 1) as usize)),
        e if e >= 0 => format!("{}.{}", &digits[..=e as usize], &digits[e as usize + 1..]),
        e => format!("0.{}{digits}", "0".repeat((-e - 1) as usize)),
    };

    let scientific = format!("{mantissa}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());

    match scientific.len() < fixed.len() {
        true => text!("{sign}{scientific}"),
        false => text!("{sign}{fixed}"),
    }
}

fn format_g(value: f64) -> Text {
    if value == 0.0 {
        return match value.is_sign_negative() {
            true => "-0".into(),
            false => "0".into(),
        };
    }

    if !value.is_finite() {
        return match (value.is_nan(), value < 0.0) {
            (true, _) => "nan".into(),
            (false, true) => "-inf".into(),
            (false, false) => "inf".into(),
        };
    }

    let sci = text!("{value:.5e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| match s.contains('.') {
        true => s.trim_end_matches('0').trim_end_matches('.').len(),
        false => s.len(),
    };

    if (-4..6).contains(&exp) {
        let precision = (5 - exp).max(0) as usize;
        let fixed = text!("{value:.precision$}");

        return fixed[..trim(&fixed)].into();
    }

    let mantissa = &mantissa[..trim(mantissa)];
    let sign = if exp < 0 { '-' } else { '+' };

    text!("{mantissa}e{sign}{:02}", exp.abs())
}

struct Disassembler<'a> {
    spec: Dialect<'a>,
    script: Reader<'a>,
    stack: Reader<'a>,
    source: bool,
}

pub fn disassemble(spec: Dialect, compiled: &Compiled) -> Done<Vec<Func>> {
    read(spec, compiled, false)
}

pub fn functions(spec: Dialect, compiled: &Compiled) -> Done<Vec<Text>> {
    let funcs = disassemble(spec, compiled)?;

    match funcs.is_empty() {
        true => Err(Fault::bare("not a script for this game, the stack names no function")),
        false => Ok(funcs.into_iter().map(|f| f.name).collect()),
    }
}

pub fn assembly(spec: Dialect, compiled: &Compiled) -> Done<Assembly> {
    let places = crate::assembly::places(&compiled.devmap, spec.props.measured as u32);
    let funcs = disassemble(spec, compiled)?;
    let instruction = |inst: Inst, data: &mut [Text]| {
        let (line, col) = places.get(&inst.index).copied().unwrap_or_default();

        Instruction {
            offset: inst.index,
            size: inst.size,
            opcode: compiled.bytecode[inst.index as usize] as u16,
            name: inst.op.name(),
            line,
            col,
            operands: data[inst.operands()].iter_mut().map(|text| std::mem::take(text).into()).collect(),
        }
    };

    let routines = funcs
        .into_iter()
        .map(|mut f| Routine {
            name: f.name.into(),
            offset: f.index,
            size: f.size,
            instructions: f.insts.into_iter().map(|inst| instruction(inst, &mut f.data)).collect(),
        })
        .collect();

    Ok(Assembly { routines })
}

pub fn disassemble_source(spec: Dialect, compiled: &Compiled) -> Done<Vec<Func>> {
    read(spec, compiled, true)
}

fn read(spec: Dialect, compiled: &Compiled, source: bool) -> Done<Vec<Func>> {
    let mut d = Disassembler {
        spec,
        script: Reader {
            bytes: &compiled.bytecode,
            at: 0,
        },
        stack: Reader {
            bytes: &compiled.stack,
            at: 0,
        },
        source,
    };

    if d.script.avail() {
        d.script.take(1)?;
    }

    let mut funcs = Vec::new();
    while d.script.avail() && d.stack.avail() {
        funcs.push(d.function()?);
    }

    resolve_functions(&spec, &mut funcs)?;

    Ok(funcs)
}

impl Disassembler<'_> {
    fn plain(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        match encrypted(bytes) {
            true => decrypt_string(self.spec.tables().crypt()?, bytes),
            false => None,
        }
    }

    // disassembler::decrypt_string
    fn string(&mut self) -> Done<Text> {
        let bytes = self.stack.cstr()?;

        Ok(self.plain(bytes).map_or_else(|| decrypt(bytes), |plain| plain.as_slice().into()))
    }

    fn word(&mut self) -> Done<Text> {
        let bytes = self.stack.cstr()?;
        let plain = self.plain(bytes).filter(|name| writable(name));

        Ok(plain.map_or_else(|| decrypt(bytes), |plain| plain.as_slice().into()))
    }

    fn token_name(&self, id: u32) -> Text {
        let name = self.spec.token_name(id);

        match name.is_empty() && self.source {
            true => text!("_id_{id:04X}"),
            false => name,
        }
    }

    fn token(&mut self, id: u32) -> Done<Text> {
        match id {
            0 => self.word(),
            id => Ok(self.token_name(id)),
        }
    }

    fn function_token(&mut self, id: u32) -> Done<Text> {
        let name = self.token(id)?;

        match self.source && id != 0 && self.spec.has_builtin(&name) {
            true => Ok(text!("_id_{id:04X}")),
            false => Ok(name),
        }
    }

    fn local(&mut self) -> Done<Text> {
        match self.spec.props.hash {
            true => Ok(self.spec.word_name(self.script.u64()?)),
            false => self.script.u8().map(Text::from),
        }
    }

    fn argc(&mut self, given: bool) -> Done<Option<Text>> {
        match given {
            true => Ok(Some(self.script.u8()?.into())),
            false => Ok(None),
        }
    }

    fn float(&mut self, toint: bool) -> Done<Text> {
        let value = f32::from_bits(self.script.u32()?);

        Ok(match self.spec.props.measured {
            true => float_string_short(value, toint),
            false => float_string(value, toint),
        })
    }

    fn function(&mut self) -> Done<Func> {
        let p = self.spec.props;
        let index = self.script.at as u32;
        let size = self.stack.u32()?;
        let id = match p.hash {
            true => 0,
            false => self.stack.id(p.tok4)?,
        };

        let name = match p.hash {
            true => self.spec.function_name(self.stack.u64()?),
            false => self.function_token(id)?,
        };

        let held = (size as usize).min(self.script.bytes.len() - self.script.at);
        let mut func = Func {
            index,
            size,
            id,
            name,
            insts: Vec::with_capacity((held / 2).max(4)),
            data: Vec::with_capacity((held / 4).max(4)),
            labels: FxMap::default(),
        };

        let mut left = size as i64;
        while left > 0 {
            let at = self.script.at as u32;
            let byte = self.script.u8()?;
            let op = self
                .spec
                .tables()
                .opcode(byte)
                .ok_or_else(|| Fault::bare(format!("couldn't resolve opcode enum for '{byte:02X}'")))?;

            let mut inst = Inst {
                index: at,
                size: self.spec.opcode_size(op)?,
                pos: (0, 0),
                op,
                from: func.data.len() as u32,
                count: 0,
            };

            self.instruction(&mut inst, &mut func.data, &mut func.labels)?;
            inst.count = func.data.len() as u32 - inst.from;
            left -= inst.size as i64;

            if left < 0 || inst.index + inst.size != self.script.at as u32 {
                return Err(Fault::bare("disassembler: bad instruction size"));
            }

            func.insts.push(inst);
        }

        Ok(func)
    }

    fn label(&self, labels: &mut FxMap<u32, Text>, addr: i64) -> Text {
        let addr = addr as u32;

        labels.entry(addr).or_insert_with(|| text!("loc_{addr:X}")).clone()
    }

    fn offset(&mut self) -> Done<i32> {
        let p = self.spec.props;
        let b = self.script.take(3)?;
        let raw = i32::from_le_bytes([b[0], b[1], b[2], 0]);
        let shift = match (p.offs8, p.offs9) {
            (true, _) => 8,
            (false, true) => 9,
            _ => 10,
        };

        Ok(raw.wrapping_shl(8) >> shift)
    }

    fn instruction(&mut self, inst: &mut Inst, data: &mut Vec<Text>, labels: &mut FxMap<u32, Text>) -> Done<()> {
        let p = self.spec.props;
        match inst.op {
            Op::GetUnsignedShort | Op::GetNegUnsignedShort => data.push(self.script.u16()?.into()),
            Op::GetUnsignedInt | Op::GetNegUnsignedInt => data.push(self.script.u32()?.into()),
            Op::GetInteger => data.push((self.script.u32()? as i32).into()),
            Op::GetInteger64 => data.push((self.script.u64()? as i64).into()),
            Op::GetFloat => data.push(self.float(false)?),
            Op::GetVector => {
                for _ in 0..3 {
                    data.push(self.float(true)?);
                }
            }
            Op::GetString | Op::GetIString => {
                self.script.take(if p.str4 { 4 } else { 2 })?;
                data.push(self.string()?);
            }
            Op::GetAnimation => {
                self.script.take(if p.str4 { 8 } else { 4 })?;
                data.push(self.string()?);
                data.push(self.word()?);
            }
            Op::GetAnimTree => {
                self.script.take(1)?;
                data.push(self.string()?);
            }
            Op::GetUnkxHash => data.push(text!("{:08X}", self.script.u32()?)),
            Op::GetStatHash | Op::GetEnumHash | Op::GetDvarHash => data.push(text!("{:016X}", self.script.u64()?)),
            Op::GetByte
            | Op::GetNegByte
            | Op::waittillmatch
            | Op::ClearLocalVariableFieldCached
            | Op::SetLocalVariableFieldCached
            | Op::RemoveLocalVariables
            | Op::EvalLocalVariableRefCached
            | Op::EvalLocalArrayRefCached
            | Op::SafeSetVariableFieldCached
            | Op::EvalLocalVariableCached
            | Op::SafeSetWaittillVariableFieldCached
            | Op::EvalLocalVariableObjectCached
            | Op::EvalLocalArrayCached
            | Op::CallBuiltinPointer
            | Op::CallBuiltinMethodPointer
            | Op::ScriptThreadCallPointer
            | Op::ScriptChildThreadCallPointer
            | Op::ScriptMethodThreadCallPointer
            | Op::ScriptMethodChildThreadCallPointer => data.push(self.script.u8()?.into()),
            Op::CreateLocalVariable
            | Op::EvalNewLocalArrayRefCached0
            | Op::SafeCreateVariableFieldCached
            | Op::SetNewLocalVariableFieldCached0 => data.push(self.local()?),
            Op::EvalSelfFieldVariable
            | Op::SetLevelFieldVariableField
            | Op::ClearFieldVariable
            | Op::EvalFieldVariable
            | Op::EvalFieldVariableRef
            | Op::EvalLevelFieldVariable
            | Op::SetAnimFieldVariableField
            | Op::SetSelfFieldVariableField
            | Op::EvalAnimFieldVariableRef
            | Op::EvalLevelFieldVariableRef
            | Op::EvalAnimFieldVariable
            | Op::EvalSelfFieldVariableRef => {
                let name = match p.hash {
                    true => self.spec.word_name(self.script.u64()?),
                    false => {
                        let id = self.script.id(p.tok4)?;

                        match id > self.spec.str_count {
                            true => match self.stack.id(p.tok4)? {
                                0 => self.word()?,
                                n => n.into(),
                            },
                            false => self.token_name(id),
                        }
                    }
                };

                data.push(name);
            }
            Op::GetLocalFunction | Op::ScriptLocalFunctionCall2 | Op::ScriptLocalFunctionCall | Op::ScriptLocalMethodCall => {
                let offs = self.offset()?;
                data.push((inst.index as i64 + 1 + offs as i64).into());
            }
            Op::ScriptLocalThreadCall
            | Op::ScriptLocalChildThreadCall
            | Op::ScriptLocalMethodThreadCall
            | Op::ScriptLocalMethodChildThreadCall => {
                let offs = self.offset()?;
                data.push((inst.index as i64 + 1 + offs as i64).into());
                data.push(self.script.u8()?.into());
            }
            Op::GetFarFunction | Op::ScriptFarFunctionCall2 | Op::ScriptFarFunctionCall | Op::ScriptFarMethodCall => {
                self.far_call(inst, data, false)?
            }
            Op::ScriptFarThreadCall | Op::ScriptFarChildThreadCall | Op::ScriptFarMethodThreadCall | Op::ScriptFarMethodChildThreadCall => {
                self.far_call(inst, data, true)?
            }
            Op::CallBuiltin => self.builtin_call(data, false, true)?,
            Op::CallBuiltinMethod => self.builtin_call(data, true, true)?,
            Op::GetBuiltinFunction
            | Op::CallBuiltin0
            | Op::CallBuiltin1
            | Op::CallBuiltin2
            | Op::CallBuiltin3
            | Op::CallBuiltin4
            | Op::CallBuiltin5 => self.builtin_call(data, false, false)?,
            Op::GetBuiltinMethod
            | Op::CallBuiltinMethod0
            | Op::CallBuiltinMethod1
            | Op::CallBuiltinMethod2
            | Op::CallBuiltinMethod3
            | Op::CallBuiltinMethod4
            | Op::CallBuiltinMethod5 => self.builtin_call(data, true, false)?,
            Op::JumpOnFalse | Op::JumpOnTrue | Op::JumpOnFalseExpr | Op::JumpOnTrueExpr => {
                let addr = inst.index as i64 + 3 + self.script.u16()? as i16 as i64;
                data.push(self.label(labels, addr));
            }
            Op::jumpback => {
                let addr = inst.index as i64 + 3 - self.script.u16()? as i64;
                data.push(self.label(labels, addr));
            }
            Op::jump => {
                let addr = inst.index as i64 + 5 + self.script.u32()? as i32 as i64;
                data.push(self.label(labels, addr));
            }
            Op::switch => {
                let addr = inst.index as i64 + 4 + self.script.u32()? as i32 as i64;
                data.push(self.label(labels, addr));
            }
            Op::endswitch => self.end_switch(inst, data, labels)?,
            Op::FormalParams => {
                let count = self.script.u8()?;
                inst.size += match p.hash {
                    true => count as u32 * 8,
                    false => count as u32,
                };

                data.push(count.into());
                for _ in 0..count {
                    data.push(self.local()?);
                }
            }
            op if self.spec.opcode_size(op)? == 1 => {}
            op => return Err(Fault::bare(format!("unhandled opcode {} at index {:04X}", op.name(), inst.index))),
        }

        Ok(())
    }

    fn builtin_call(&mut self, data: &mut Vec<Text>, method: bool, args: bool) -> Done<()> {
        let argc = self.argc(args)?;
        let name = match self.spec.props.hash {
            true => {
                let text = Text::from(self.stack.cstr()?);
                self.script.take(2)?;

                match text.strip_prefix("#xS").and_then(|h| parse_hex(h, 64)) {
                    Some(id) => self.spec.builtin_name(method, id),
                    None => text,
                }
            }
            false => {
                let id = self.script.u16()?;

                self.spec.builtin_name(method, id as u64)
            }
        };

        data.push(name);
        data.extend(argc);

        Ok(())
    }

    fn far_call(&mut self, inst: &Inst, data: &mut Vec<Text>, thread: bool) -> Done<()> {
        let p = self.spec.props;
        if p.farcall {
            let offs = self.script.u32()?;
            let argc = self.argc(thread)?;
            let file = self.stack.u64()?;
            let name = self.stack.u64()?;
            if file == 0 {
                data.push(Text::new());
                data.push(inst.index.wrapping_add(1).wrapping_add(offs).into());
            } else {
                data.push(self.spec.path_name(file));
                data.push(self.spec.function_name(name));
            }

            data.extend(argc);

            return Ok(());
        }

        self.script.take(3)?;
        let argc = self.argc(thread)?;
        let file_id = self.stack.id(p.tok4)?;
        let mut file = self.token(file_id)?;
        let func_id = self.stack.id(p.tok4)?;
        let func = self.function_token(func_id)?;
        if p.extension {
            file = stem(&file).into();
        }

        data.push(file);
        data.push(func);
        data.extend(argc);

        Ok(())
    }

    fn end_switch(&mut self, inst: &mut Inst, data: &mut Vec<Text>, labels: &mut FxMap<u32, Text>) -> Done<()> {
        let count = self.script.u16()?;
        data.push(count.into());

        let iw9 = self.spec.engine == Engine::Iw9;
        let width = if iw9 { 8 } else { 7 };
        let mut index = inst.index as i64 + 3;
        for _ in 0..count {
            let offs = match iw9 {
                true => self.hashed_case(data)?,
                false => {
                    self.typed_case(data)?;

                    self.offset()?
                }
            };

            data.push(self.label(labels, index + 4 + offs as i64));
            index += width as i64;
            inst.size += width;
        }

        Ok(())
    }

    fn hashed_case(&mut self, data: &mut Vec<Text>) -> Done<i32> {
        let value = self.script.u32()?;
        let packed = self.script.u32()?;
        match packed >> 24 {
            1 if self.source => data.extend(["case".into(), "1".into(), (value as i32).into()]),
            1 => data.extend(["case".into(), "1".into(), value.into()]),
            2 => data.extend(["case".into(), "2".into(), self.stack.cstr()?.into()]),
            _ => data.push("default".into()),
        }

        Ok(match packed & 0xFF0000 {
            0 => (packed as i16).into(),
            _ => ((packed << 8) as i32) >> 8,
        })
    }

    fn case_integer(&self, value: u32) -> Text {
        let bits = value.wrapping_sub(0x800000) & 0xFFFFFF;

        match self.source {
            true => (((bits << 8) as i32) >> 8).into(),
            false => bits.into(),
        }
    }

    fn typed_case(&mut self, data: &mut Vec<Text>) -> Done<()> {
        let value = self.script.u32()?;
        let measured = self.spec.props.measured;
        if value >= if measured { 0x100000 } else { 0x80000 } {
            data.extend(["case".into(), "1".into(), self.case_integer(value)]);

            return Ok(());
        }

        let text = self.stack.cstr()?;
        let named = match measured {
            true => self.spec.engine == Engine::S2 && text != b"\x01",
            false => text != b"\x01" && text != ENCRYPTED_DEFAULT,
        };

        match value == 0 && !named {
            true => data.push("default".into()),
            false => {
                let text = self.plain(text).map_or_else(|| decrypt(text), |plain| plain.as_slice().into());
                data.extend(["case".into(), "2".into(), text]);
            }
        }

        Ok(())
    }
}

fn resolve_functions(spec: &Spec, funcs: &mut [Func]) -> Done<()> {
    let mut at: FxMap<u32, Text> = FxMap::with_capacity_and_hasher(funcs.len(), Default::default());
    for f in funcs.iter() {
        at.insert(f.index, f.name.clone());
    }

    let name = |text: &str| -> Done<Text> {
        text.parse::<u32>()
            .ok()
            .and_then(|i| at.get(&i).cloned())
            .ok_or_else(|| Fault::bare(format!("couldn't resolve function name at index 0x{text}")))
    };

    for func in funcs.iter_mut() {
        for inst in &func.insts {
            let data = &mut func.data[inst.operands()];
            match inst.op {
                Op::GetLocalFunction
                | Op::ScriptLocalFunctionCall
                | Op::ScriptLocalFunctionCall2
                | Op::ScriptLocalMethodCall
                | Op::ScriptLocalThreadCall
                | Op::ScriptLocalChildThreadCall
                | Op::ScriptLocalMethodThreadCall
                | Op::ScriptLocalMethodChildThreadCall => {
                    if let Some(first) = data.first_mut() {
                        *first = name(first)?;
                    }
                }
                Op::GetFarFunction
                | Op::ScriptFarFunctionCall
                | Op::ScriptFarMethodCall
                | Op::ScriptFarThreadCall
                | Op::ScriptFarChildThreadCall
                | Op::ScriptFarMethodThreadCall
                | Op::ScriptFarMethodChildThreadCall
                    if spec.props.farcall && data.len() > 1 && data[0].is_empty() =>
                {
                    data[1] = name(&data[1])?;
                }
                _ => {}
            }
        }
    }

    Ok(())
}

pub fn dump(spec: &Spec, funcs: &[Func]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// {} GSC ASSEMBLY", spec.label);
    let _ = writeln!(out, "// cinnabar, after gsc-tool by xensik");
    let name = |out: &mut String, name: &str| match spec.props.measured {
        true => operand(out, name),
        false => out.push_str(name),
    };

    for func in funcs {
        out.push_str("\nsub:");
        name(&mut out, &func.name);
        out.push('\n');

        for inst in &func.insts {
            if let Some(label) = func.labels.get(&inst.index) {
                let _ = writeln!(out, "\t{label}");
            }

            match spec.props.measured {
                true => dump_main(inst, &func.data[inst.operands()], &mut out),
                false => dump_instruction(inst, &func.data[inst.operands()], &mut out),
            }
        }

        out.push_str("end:");
        name(&mut out, &func.name);
        out.push('\n');
    }

    out
}

fn operand(out: &mut String, text: &str) {
    match text.is_empty() || text.contains([' ', '"', '\n', '\t', '\r']) {
        true => write_literal(out, text),
        false => out.push_str(text),
    }
}

fn dump_main(inst: &Inst, data: &[Text], out: &mut String) {
    let _ = write!(out, "\t\t{}", inst.op.name());
    let d = |i: usize| data.get(i).map_or("", Text::as_str);
    match inst.op {
        Op::GetString | Op::GetIString | Op::GetAnimTree => {
            out.push(' ');
            write_literal(out, d(0));
        }
        Op::GetAnimation => {
            out.push(' ');
            write_literal(out, d(0));
            out.push(' ');
            write_literal(out, d(1));
        }
        Op::endswitch => {
            let count: usize = d(0).parse().unwrap_or(0);
            let mut index = 1;
            let _ = writeln!(out, " {count}");
            for i in 0..count {
                match d(index) {
                    "case" => {
                        out.push_str("\t\t\tcase ");
                        match d(index + 1) {
                            "1" => out.push_str(d(index + 2)),
                            _ => write_literal(out, d(index + 2)),
                        }

                        let _ = write!(out, " {}", d(index + 3));
                        index += 4;
                    }
                    "default" => {
                        let _ = write!(out, "\t\t\tdefault {}", d(index + 1));
                        index += 2;
                    }
                    _ => {}
                }

                if i + 1 != count {
                    out.push('\n');
                }
            }
        }
        _ => {
            for entry in data {
                out.push(' ');
                operand(out, entry);
            }
        }
    }

    out.push('\n');
}

fn dump_instruction(inst: &Inst, data: &[Text], out: &mut String) {
    let _ = write!(out, "\t\t{}", inst.op.name());
    let d = |i: usize| data.get(i).map_or("", Text::as_str);
    match inst.op {
        Op::GetString | Op::GetIString | Op::GetAnimTree => {
            let _ = write!(out, " \"{}\"", d(0));
        }
        Op::GetAnimation => {
            let _ = write!(out, " \"{}\" \"{}\"", d(0), d(1));
        }
        Op::GetLocalFunction | Op::ScriptLocalFunctionCall | Op::ScriptLocalFunctionCall2 | Op::ScriptLocalMethodCall => {
            let _ = write!(out, " {}", d(0));
        }
        Op::ScriptLocalThreadCall
        | Op::ScriptLocalChildThreadCall
        | Op::ScriptLocalMethodThreadCall
        | Op::ScriptLocalMethodChildThreadCall => {
            let _ = writeln!(out, " {} {}", d(0), d(1));
        }
        Op::endswitch => {
            let count: usize = d(0).parse().unwrap_or(0);
            let mut index = 1;
            let _ = writeln!(out, " {count}");
            for i in 0..count {
                match d(index) {
                    "case" => {
                        let _ = match d(index + 1) {
                            "1" => write!(out, "\t\t\tcase {} {}", d(index + 2), d(index + 3)),
                            _ => write!(out, "\t\t\tcase \"{}\" {}", d(index + 2), d(index + 3)),
                        };

                        index += 4;
                    }
                    "default" => {
                        let _ = write!(out, "\t\t\t{} {}", d(index), d(index + 1));
                        index += 2;
                    }
                    _ => {}
                }

                if i + 1 != count {
                    out.push('\n');
                }
            }
        }
        _ => {
            for entry in data {
                let _ = write!(out, " {entry}");
            }
        }
    }

    out.push('\n');
}

pub fn listing(spec: Dialect, compiled: &Compiled) -> String {
    match disassemble(spec, compiled) {
        Ok(funcs) => dump(&spec, &funcs),
        Err(f) => {
            let mut out = format!("// {} GSC ASSEMBLY\n", spec.label);
            let _ = writeln!(out, "// {}", f.said);

            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_read_as_gsc_tool_writes_them() {
        assert_eq!(float_string(1.0, false), "1.0");
        assert_eq!(float_string(1.0, true), "1");
        assert_eq!(float_string(0.5, false), "0.5");
        assert_eq!(float_string(-2.25, false), "-2.25");
        assert_eq!(float_string(1_000_000.0, false), "1000000.0");
        assert_eq!(float_string(0.00001, false), "0.00001");
        assert_eq!(format_g(123456.0), "123456");
        assert_eq!(format_g(0.0001), "0.0001");
    }

    #[test]
    fn floats_read_as_gsc_tool_main_writes_them() {
        assert_eq!(format_shortest(0.461_538_46), "0.46153846");
        assert_eq!(format_shortest(1e10), "1e+10");
        assert_eq!(format_shortest(0.0001), "1e-04");
        assert_eq!(format_shortest(100000.0), "1e+05");
        assert_eq!(format_shortest(123456.0), "123456");
        assert_eq!(format_shortest(-1.5e-7), "-1.5e-07");
        assert_eq!(float_string_short(0.461_538_46, false), "0.46153846");
        assert_eq!(float_string_short(167_772.16, false), "167772.16");
        assert_eq!(float_string_short(100000.0, true), "100000.0");
        assert_eq!(float_string_short(100.0, true), "100");
        assert_eq!(float_string_short(0.0001, false), "0.0001");
        assert_eq!(float_string_short(-1.5e-7, false), "-0.00000015");
        assert_eq!(float_string_short(1.0, false), "1.0");
    }

    #[test]
    fn strings_that_start_odd_list_as_hex() {
        assert_eq!(decrypt(&[0x85, 0x41]), "_encstr_8541");
        assert_eq!(decrypt(b"abc"), "abc");
    }
}

#[cfg(test)]
mod round_trip {
    use super::*;
    use crate::iw::assembler::assemble;
    use crate::iw::compiler::tests::funcs;
    use crate::iw::{IW8, S4};

    const SCRIPT: &str = "main(a, b)\n{\n    level.x = a;\n    foo(1, \"two\");\n    thread foo(3, 4);\n    self endon(\"death\");\n\
        switch (b)\n    {\n    case 1:\n        break;\n    default:\n        x = 2;\n        break;\n    }\n\
        foreach (v in a)\n    {\n        if (!isdefined(v))\n            continue;\n        iprintln(v);\n    }\n\
        while (true)\n    {\n        self waittill(\"x\", y);\n        if (y)\n            break;\n    }\n    return (1, 2, 3);\n}\n\
        foo(c, d)\n{\n    return c + d * 0.5;\n}\n";

    fn resolve(func: &Func, inst: &Inst) -> Vec<String> {
        let at: FxMap<&str, u32> = func.labels.iter().map(|(k, v)| (v.as_str(), *k)).collect();

        func.data[inst.operands()]
            .iter()
            .map(|d| match at.get(d.as_str()) {
                Some(addr) => format!("@{addr}"),
                None => match d.parse::<f32>() {
                    Ok(f) if d.contains('.') => format!("{f}"),
                    _ => d.to_string(),
                },
            })
            .collect()
    }

    #[test]
    fn what_is_assembled_reads_back_the_same() {
        for spec in [&IW8, &S4] {
            let made = funcs(SCRIPT, spec);
            let (bytecode, stack, devmap) = assemble(spec.into(), &made, true, false).unwrap();
            let read = disassemble(spec.into(), &Compiled { bytecode, stack, devmap }).unwrap();
            assert_eq!(made.len(), read.len());

            for (a, b) in made.iter().zip(&read) {
                assert_eq!(a.name, b.name);
                assert_eq!((a.index, a.size), (b.index, b.size));
                assert_eq!(a.insts.len(), b.insts.len(), "{}", a.name);

                for (x, y) in a.insts.iter().zip(&b.insts) {
                    assert_eq!((x.op, x.index, x.size), (y.op, y.index, y.size));
                    assert_eq!(resolve(a, x), resolve(b, y), "{} at {}", x.op.name(), x.index);
                }
            }
        }
    }
}
