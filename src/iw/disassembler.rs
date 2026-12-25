use std::fmt::Write as _;

use crate::fault::{Done, Fault};
use crate::iw::compiler::{Func, Inst};
use crate::iw::opcode::Op;
use crate::iw::{Engine, Spec, tables};
use crate::{Compiled, FxMap};

struct Reader<'a>
{
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a>
{
    fn avail(&self) -> bool
    {
        self.at < self.bytes.len()
    }

    fn take(&mut self, n: usize) -> Done<&'a [u8]>
    {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len());
        match end
        {
            Some(end) =>
            {
                let out = &self.bytes[self.at..end];
                self.at = end;
                Ok(out)
            }
            None => Err(Fault::bare("disassembler: read past the end")),
        }
    }

    fn u8(&mut self) -> Done<u8>
    {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Done<u16>
    {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Done<u32>
    {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Done<u64>
    {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    fn cstr(&mut self) -> Done<&'a [u8]>
    {
        let rest = &self.bytes[self.at.min(self.bytes.len())..];
        let Some(end) = rest.iter().position(|b| *b == 0)
        else
        {
            return Err(Fault::bare("disassembler: unterminated string"));
        };
        let out = &rest[..end];
        self.at += end + 1;
        Ok(out)
    }
}

fn decrypt(bytes: &[u8]) -> String
{
    if bytes.first().is_some_and(|b| b & 0xC0 == 0x80)
    {
        let mut out = String::with_capacity(8 + bytes.len() * 2);
        out.push_str("_encstr_");
        for b in bytes
        {
            let _ = write!(out, "{b:02X}");
        }
        return out;
    }
    crate::text_of(bytes)
}

pub fn float_string(value: f32, toint: bool) -> String
{
    expand(format_g(value as f64), toint)
}

pub fn float_string_short(value: f32, toint: bool) -> String
{
    expand(format_shortest(value), toint)
}

fn expand(text: String, toint: bool) -> String
{
    let negative = text.starts_with('-');
    let mut integer = true;
    let mut has_exp = false;
    let mut exp_neg = false;
    for c in text.chars().skip(1)
    {
        match c
        {
            '-' => exp_neg = true,
            'e' => has_exp = true,
            '.' => integer = false,
            _ => {}
        }
    }
    if !has_exp
    {
        return match integer && !toint
        {
            true => format!("{text}.0"),
            false => text,
        };
    }
    let start = negative as usize;
    let chars: Vec<char> = text.chars().collect();
    let sign = if negative { "-" } else { "" };
    let e = chars.iter().position(|c| *c == 'e').unwrap_or(chars.len());
    let p_exp: String = chars.get(e + 2..).unwrap_or(&[]).iter().collect();
    let offset: usize = p_exp.parse().unwrap_or(0);
    if integer
    {
        let mut p_int: String = chars[start..e].iter().collect();
        let offset = match exp_neg
        {
            true => offset.saturating_sub(p_int.len()),
            false => offset,
        };
        for _ in 0..offset
        {
            match exp_neg
            {
                true => p_int.insert(0, '0'),
                false => p_int.push('0'),
            }
        }
        return match exp_neg
        {
            true => format!("{sign}0.{p_int}"),
            false => format!("{sign}{p_int}.0"),
        };
    }
    let dot = chars.iter().position(|c| *c == '.').unwrap_or(e);
    let mut p_int: String = chars[start..dot].iter().collect();
    let mut p_dec: String = chars[(dot + 1).min(e)..e].iter().collect();
    let offset = match exp_neg
    {
        true => offset.saturating_sub(p_int.len()),
        false => offset.saturating_sub(p_dec.len()),
    };
    for _ in 0..offset
    {
        match exp_neg
        {
            true => p_int.insert(0, '0'),
            false => p_dec.push('0'),
        }
    }
    match exp_neg
    {
        true => format!("{sign}0.{p_int}{p_dec}"),
        false => format!("{sign}{p_int}{p_dec}.0"),
    }
}

fn format_shortest(value: f32) -> String
{
    let sign = match value.is_sign_negative()
    {
        true => "-",
        false => "",
    };
    if value.is_nan()
    {
        return format!("{sign}nan");
    }
    if value.is_infinite()
    {
        return format!("{sign}inf");
    }
    if value == 0.0
    {
        return format!("{sign}0");
    }
    let sci = format!("{:e}", value.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits = mantissa.replace('.', "");
    let count = digits.len() as i32;
    let fixed = match exp
    {
        e if e >= count - 1 => format!("{digits}{}", "0".repeat((e - count + 1) as usize)),
        e if e >= 0 => format!("{}.{}", &digits[..=e as usize], &digits[e as usize + 1..]),
        e => format!("0.{}{digits}", "0".repeat((-e - 1) as usize)),
    };
    let scientific = format!("{mantissa}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    match scientific.len() < fixed.len()
    {
        true => format!("{sign}{scientific}"),
        false => format!("{sign}{fixed}"),
    }
}

fn format_g(value: f64) -> String
{
    if value == 0.0
    {
        return match value.is_sign_negative()
        {
            true => "-0".to_string(),
            false => "0".to_string(),
        };
    }
    if !value.is_finite()
    {
        return match (value.is_nan(), value < 0.0)
        {
            (true, _) => "nan".to_string(),
            (false, true) => "-inf".to_string(),
            (false, false) => "inf".to_string(),
        };
    }
    let sci = format!("{value:.5e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: String| -> String {
        match s.contains('.')
        {
            true => s.trim_end_matches('0').trim_end_matches('.').to_string(),
            false => s,
        }
    };
    if (-4..6).contains(&exp)
    {
        let precision = (5 - exp).max(0) as usize;
        return trim(format!("{value:.precision$}"));
    }
    let mantissa = trim(mantissa.to_string());
    let sign = if exp < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exp.abs())
}

struct Disassembler<'a>
{
    spec: &'a Spec,
    script: Reader<'a>,
    stack: Reader<'a>,
    source: bool,
}

pub fn disassemble(spec: &Spec, compiled: &Compiled) -> Done<Vec<Func>>
{
    read(spec, compiled, false)
}

pub fn disassemble_source(spec: &Spec, compiled: &Compiled) -> Done<Vec<Func>>
{
    read(spec, compiled, true)
}

fn read(spec: &Spec, compiled: &Compiled, source: bool) -> Done<Vec<Func>>
{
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
    if d.script.avail()
    {
        d.script.take(1)?;
    }
    let mut funcs = Vec::new();
    while d.script.avail() && d.stack.avail()
    {
        funcs.push(d.function()?);
    }
    resolve_functions(spec, &mut funcs)?;
    Ok(funcs)
}

fn hash_name(hash: u64) -> String
{
    format!("_id_{hash:016X}")
}

impl Disassembler<'_>
{
    fn token_name(&self, id: u32) -> String
    {
        let name = self.spec.tables().token_name(id);
        match name.is_empty() && self.source
        {
            true => format!("_id_{id:04X}"),
            false => name,
        }
    }

    fn float(&mut self, toint: bool) -> Done<String>
    {
        let value = f32::from_bits(self.script.u32()?);
        Ok(match self.spec.props.measured
        {
            true => float_string_short(value, toint),
            false => float_string(value, toint),
        })
    }

    fn function(&mut self) -> Done<Func>
    {
        let p = self.spec.props;
        let index = self.script.at as u32;
        let size = self.stack.u32()?;
        let id = match (p.hash, p.tok4)
        {
            (true, _) => 0,
            (false, true) => self.stack.u32()?,
            (false, false) => self.stack.u16()? as u32,
        };
        let name = match (p.hash, id)
        {
            (true, _) => hash_name(self.stack.u64()?),
            (false, 0) => decrypt(self.stack.cstr()?),
            (false, id) => self.token_name(id),
        };
        let held = (size as usize).min(self.script.bytes.len() - self.script.at);
        let mut func = Func {
            index,
            size,
            id,
            name,
            insts: Vec::with_capacity((held / 2).max(4)),
            labels: FxMap::default(),
        };
        let mut left = size as i64;
        while left > 0
        {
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
                data: Vec::new(),
            };
            self.instruction(&mut inst, &mut func.labels)?;
            left -= inst.size as i64;
            if left < 0 || inst.index + inst.size != self.script.at as u32
            {
                return Err(Fault::bare("disassembler: bad instruction size"));
            }
            func.insts.push(inst);
        }
        Ok(func)
    }

    fn label(&self, labels: &mut FxMap<u32, String>, addr: i64) -> String
    {
        let addr = addr as u32;
        if let Some(existing) = labels.get(&addr)
        {
            return existing.clone();
        }
        let mut buf = [0u8; 12];
        buf[0..4].copy_from_slice(b"loc_");
        let hex = b"0123456789ABCDEF";
        let mut n = addr;
        let mut tmp = [0u8; 8];
        let mut k = 0;
        loop
        {
            tmp[k] = hex[(n & 0xF) as usize];
            k += 1;
            n >>= 4;
            if n == 0
            {
                break;
            }
        }
        for i in 0..k
        {
            buf[4 + i] = tmp[k - 1 - i];
        }
        let name = std::str::from_utf8(&buf[..4 + k]).unwrap().to_owned();
        labels.insert(addr, name.clone());
        name
    }

    fn offset(&mut self) -> Done<i32>
    {
        let p = self.spec.props;
        let b = self.script.take(3)?;
        let raw = i32::from_le_bytes([b[0], b[1], b[2], 0]);
        let shift = match (p.offs8, p.offs9)
        {
            (true, _) => 8,
            (false, true) => 9,
            _ => 10,
        };
        Ok(raw.wrapping_shl(8) >> shift)
    }

    fn instruction(&mut self, inst: &mut Inst, labels: &mut FxMap<u32, String>) -> Done<()>
    {
        let p = self.spec.props;
        match inst.op
        {
            Op::GetByte | Op::GetNegByte | Op::waittillmatch => inst.data.push(self.script.u8()?.to_string()),
            Op::GetUnsignedShort | Op::GetNegUnsignedShort => inst.data.push(self.script.u16()?.to_string()),
            Op::GetUnsignedInt | Op::GetNegUnsignedInt => inst.data.push(self.script.u32()?.to_string()),
            Op::GetInteger => inst.data.push((self.script.u32()? as i32).to_string()),
            Op::GetInteger64 => inst.data.push((self.script.u64()? as i64).to_string()),
            Op::GetFloat => inst.data.push(self.float(false)?),
            Op::GetVector =>
            {
                for _ in 0..3
                {
                    inst.data.push(self.float(true)?);
                }
            }
            Op::GetString | Op::GetIString =>
            {
                self.script.take(if p.str4 { 4 } else { 2 })?;
                inst.data.push(decrypt(self.stack.cstr()?));
            }
            Op::GetAnimation =>
            {
                self.script.take(if p.str4 { 8 } else { 4 })?;
                inst.data.push(decrypt(self.stack.cstr()?));
                inst.data.push(decrypt(self.stack.cstr()?));
            }
            Op::GetAnimTree =>
            {
                self.script.take(1)?;
                inst.data.push(decrypt(self.stack.cstr()?));
            }
            Op::GetUnkxHash => inst.data.push(format!("{:08X}", self.script.u32()?)),
            Op::GetStatHash | Op::GetEnumHash | Op::GetDvarHash => inst.data.push(format!("{:016X}", self.script.u64()?)),
            Op::ClearLocalVariableFieldCached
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
            | Op::ScriptMethodChildThreadCallPointer => inst.data.push(self.script.u8()?.to_string()),
            Op::CreateLocalVariable
            | Op::EvalNewLocalArrayRefCached0
            | Op::SafeCreateVariableFieldCached
            | Op::SetNewLocalVariableFieldCached0 =>
            {
                let v = match p.hash
                {
                    true => hash_name(self.script.u64()?),
                    false => self.script.u8()?.to_string(),
                };
                inst.data.push(v);
            }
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
            | Op::EvalSelfFieldVariableRef =>
            {
                let name = match p.hash
                {
                    true => hash_name(self.script.u64()?),
                    false =>
                    {
                        let id = match p.tok4
                        {
                            true => self.script.u32()?,
                            false => self.script.u16()? as u32,
                        };
                        match id > self.spec.str_count
                        {
                            true =>
                            {
                                let temp = match p.tok4
                                {
                                    true => self.stack.u32()?,
                                    false => self.stack.u16()? as u32,
                                };
                                match temp
                                {
                                    0 => decrypt(self.stack.cstr()?),
                                    n => n.to_string(),
                                }
                            }
                            false => self.token_name(id),
                        }
                    }
                };
                inst.data.push(name);
            }
            Op::GetLocalFunction | Op::ScriptLocalFunctionCall2 | Op::ScriptLocalFunctionCall | Op::ScriptLocalMethodCall =>
            {
                let offs = self.offset()?;
                inst.data.push((inst.index as i64 + 1 + offs as i64).to_string());
            }
            Op::ScriptLocalThreadCall
            | Op::ScriptLocalChildThreadCall
            | Op::ScriptLocalMethodThreadCall
            | Op::ScriptLocalMethodChildThreadCall =>
            {
                let offs = self.offset()?;
                inst.data.push((inst.index as i64 + 1 + offs as i64).to_string());
                inst.data.push(self.script.u8()?.to_string());
            }
            Op::GetFarFunction | Op::ScriptFarFunctionCall2 | Op::ScriptFarFunctionCall | Op::ScriptFarMethodCall =>
            {
                self.far_call(inst, false)?
            }
            Op::ScriptFarThreadCall | Op::ScriptFarChildThreadCall | Op::ScriptFarMethodThreadCall | Op::ScriptFarMethodChildThreadCall =>
            {
                self.far_call(inst, true)?
            }
            Op::CallBuiltin => self.builtin_call(inst, false, true)?,
            Op::CallBuiltinMethod => self.builtin_call(inst, true, true)?,
            Op::GetBuiltinFunction
            | Op::CallBuiltin0
            | Op::CallBuiltin1
            | Op::CallBuiltin2
            | Op::CallBuiltin3
            | Op::CallBuiltin4
            | Op::CallBuiltin5 => self.builtin_call(inst, false, false)?,
            Op::GetBuiltinMethod
            | Op::CallBuiltinMethod0
            | Op::CallBuiltinMethod1
            | Op::CallBuiltinMethod2
            | Op::CallBuiltinMethod3
            | Op::CallBuiltinMethod4
            | Op::CallBuiltinMethod5 => self.builtin_call(inst, true, false)?,
            Op::JumpOnFalse | Op::JumpOnTrue | Op::JumpOnFalseExpr | Op::JumpOnTrueExpr =>
            {
                let addr = inst.index as i64 + 3 + self.script.u16()? as i16 as i64;
                let name = self.label(labels, addr);
                inst.data.push(name);
            }
            Op::jumpback =>
            {
                let addr = inst.index as i64 + 3 - self.script.u16()? as i64;
                let name = self.label(labels, addr);
                inst.data.push(name);
            }
            Op::jump =>
            {
                let addr = inst.index as i64 + 5 + self.script.u32()? as i32 as i64;
                let name = self.label(labels, addr);
                inst.data.push(name);
            }
            Op::switch =>
            {
                let addr = inst.index as i64 + 4 + self.script.u32()? as i32 as i64;
                let name = self.label(labels, addr);
                inst.data.push(name);
            }
            Op::endswitch => self.end_switch(inst, labels)?,
            Op::FormalParams =>
            {
                let count = self.script.u8()?;
                inst.size += match p.hash
                {
                    true => count as u32 * 8,
                    false => count as u32,
                };
                inst.data.push(count.to_string());
                for _ in 0..count
                {
                    let v = match p.hash
                    {
                        true => hash_name(self.script.u64()?),
                        false => self.script.u8()?.to_string(),
                    };
                    inst.data.push(v);
                }
            }
            op if self.spec.opcode_size(op)? == 1 => {}
            op => return Err(Fault::bare(format!("unhandled opcode {} at index {:04X}", op.name(), inst.index))),
        }
        Ok(())
    }

    fn builtin_call(&mut self, inst: &mut Inst, method: bool, args: bool) -> Done<()>
    {
        let t = self.spec.tables();
        let argc = match args
        {
            true => Some(self.script.u8()?.to_string()),
            false => None,
        };
        let name = match self.spec.props.hash
        {
            true =>
            {
                let text = crate::text_of(self.stack.cstr()?);
                self.script.take(2)?;
                match text.strip_prefix("#xS").and_then(|h| tables::parse_hex(h, 64))
                {
                    Some(id) if method => t.meth_hash_name(id),
                    Some(id) => t.func_hash_name(id),
                    None => text,
                }
            }
            false =>
            {
                let id = self.script.u16()?;
                match method
                {
                    true => t.meth_name(id),
                    false => t.func_name(id),
                }
            }
        };
        inst.data.push(name);
        if let Some(argc) = argc
        {
            inst.data.push(argc);
        }
        Ok(())
    }

    fn far_call(&mut self, inst: &mut Inst, thread: bool) -> Done<()>
    {
        let p = self.spec.props;
        if p.farcall
        {
            let offs = self.script.u32()?;
            let argc = match thread
            {
                true => Some(self.script.u8()?.to_string()),
                false => None,
            };
            let file = self.stack.u64()?;
            let name = self.stack.u64()?;
            if file == 0
            {
                inst.data.push(String::new());
                inst.data.push((inst.index.wrapping_add(1).wrapping_add(offs)).to_string());
            }
            else
            {
                inst.data.push(hash_name(file));
                inst.data.push(hash_name(name));
            }
            if let Some(argc) = argc
            {
                inst.data.push(argc);
            }
            return Ok(());
        }
        self.script.take(3)?;
        let argc = match thread
        {
            true => Some(self.script.u8()?.to_string()),
            false => None,
        };
        let id = |d: &mut Self| -> Done<u32> {
            match p.tok4
            {
                true => d.stack.u32(),
                false => Ok(d.stack.u16()? as u32),
            }
        };
        let file_id = id(self)?;
        let mut file = match file_id
        {
            0 => decrypt(self.stack.cstr()?),
            n => self.token_name(n),
        };
        let func_id = id(self)?;
        let func = match func_id
        {
            0 => decrypt(self.stack.cstr()?),
            n => self.token_name(n),
        };
        if p.extension && file.ends_with(".gsc")
        {
            file.truncate(file.len() - 4);
        }
        inst.data.push(file);
        inst.data.push(func);
        if let Some(argc) = argc
        {
            inst.data.push(argc);
        }
        Ok(())
    }

    fn end_switch(&mut self, inst: &mut Inst, labels: &mut FxMap<u32, String>) -> Done<()>
    {
        let count = self.script.u16()?;
        inst.data.push(count.to_string());
        let mut kind = 0u32;
        let mut index = inst.index as i64 + 3;
        for _ in 0..count
        {
            if self.spec.engine == Engine::Iw9
            {
                let data = self.script.u32()?;
                let offs = self.script.u16()? as i16;
                self.script.take(1)?;
                let byte = self.script.u8()?;
                match byte
                {
                    1 => inst.data.extend(["case".to_string(), "1".to_string(), data.to_string()]),
                    2 =>
                    {
                        let text = crate::text_of(self.stack.cstr()?);
                        inst.data.extend(["case".to_string(), "2".to_string(), text]);
                    }
                    _ => inst.data.push("default".to_string()),
                }
                let name = self.label(labels, index + 4 + offs as i64);
                inst.data.push(name);
                index += 8;
                inst.size += 8;
            }
            else if self.spec.props.measured
            {
                self.typed_case(inst)?;
                let offs = self.offset()?;
                let name = self.label(labels, index + 4 + offs as i64);
                inst.data.push(name);
                index += 7;
                inst.size += 7;
            }
            else
            {
                let value = self.script.u32()?;
                if value == 0
                {
                    inst.data.push("default".to_string());
                    self.stack.cstr()?;
                }
                else if value < 0x80000
                {
                    if kind == 1
                    {
                        return Err(Fault::bare("disassembler: endswitch type mismatch"));
                    }
                    kind = 2;
                    inst.data.push("case".to_string());
                    inst.data.push(decrypt(self.stack.cstr()?));
                }
                else
                {
                    if kind == 2
                    {
                        return Err(Fault::bare("disassembler: endswitch type mismatch"));
                    }
                    kind = 1;
                    inst.data.push("case".to_string());
                    inst.data.push((value.wrapping_sub(0x800000) & 0xFFFFFF).to_string());
                }
                let offs = self.offset()?;
                let name = self.label(labels, index + 4 + offs as i64);
                inst.data.push(name);
                index += 7;
                inst.size += 7;
            }
        }
        if !self.spec.props.measured
        {
            inst.data.push(kind.to_string());
        }
        Ok(())
    }

    fn typed_case(&mut self, inst: &mut Inst) -> Done<()>
    {
        let value = self.script.u32()?;
        match value
        {
            0 =>
            {
                let text = self.stack.cstr()?;
                match self.spec.engine == Engine::S2 && text != b"\x01"
                {
                    true => inst.data.extend(["case".to_string(), "2".to_string(), decrypt(text)]),
                    false => inst.data.push("default".to_string()),
                }
            }
            1..0x100000 => inst.data.extend(["case".to_string(), "2".to_string(), decrypt(self.stack.cstr()?)]),
            _ =>
            {
                let bits = value.wrapping_sub(0x800000) & 0xFFFFFF;
                let shown = match self.source
                {
                    true => (((bits << 8) as i32) >> 8).to_string(),
                    false => bits.to_string(),
                };
                inst.data.extend(["case".to_string(), "1".to_string(), shown]);
            }
        }
        Ok(())
    }
}

fn resolve_functions(spec: &Spec, funcs: &mut [Func]) -> Done<()>
{
    let mut at: FxMap<u32, String> = FxMap::with_capacity_and_hasher(funcs.len(), Default::default());
    for f in funcs.iter()
    {
        at.insert(f.index, f.name.clone());
    }
    let name = |text: &str| -> Done<String> {
        text.parse::<u32>()
            .ok()
            .and_then(|i| at.get(&i).cloned())
            .ok_or_else(|| Fault::bare(format!("couldn't resolve function name at index 0x{text}")))
    };
    for func in funcs.iter_mut()
    {
        for inst in &mut func.insts
        {
            match inst.op
            {
                Op::GetLocalFunction
                | Op::ScriptLocalFunctionCall
                | Op::ScriptLocalFunctionCall2
                | Op::ScriptLocalMethodCall
                | Op::ScriptLocalThreadCall
                | Op::ScriptLocalChildThreadCall
                | Op::ScriptLocalMethodThreadCall
                | Op::ScriptLocalMethodChildThreadCall =>
                {
                    if let Some(first) = inst.data.first()
                    {
                        inst.data[0] = name(first)?;
                    }
                }
                Op::GetFarFunction
                | Op::ScriptFarFunctionCall
                | Op::ScriptFarMethodCall
                | Op::ScriptFarThreadCall
                | Op::ScriptFarChildThreadCall
                | Op::ScriptFarMethodThreadCall
                | Op::ScriptFarMethodChildThreadCall
                    if spec.props.farcall && inst.data.first().is_some_and(String::is_empty) && inst.data.len() > 1 =>
                {
                    inst.data[1] = name(&inst.data[1])?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

pub fn dump(spec: &Spec, funcs: &[Func]) -> String
{
    let mut out = String::new();
    let _ = writeln!(out, "// {} GSC ASSEMBLY", spec.label);
    let _ = writeln!(out, "// cinnabar, after gsc-tool by xensik");
    let name = |name: &str| match spec.props.measured
    {
        true => operand(name),
        false => name.to_string(),
    };
    for func in funcs
    {
        let _ = write!(out, "\nsub:{}\n", name(&func.name));
        for inst in &func.insts
        {
            if let Some(label) = func.labels.get(&inst.index)
            {
                let _ = writeln!(out, "\t{label}");
            }
            match spec.props.measured
            {
                true => dump_main(inst, &mut out),
                false => dump_instruction(spec, inst, &mut out),
            }
        }
        let _ = writeln!(out, "end:{}", name(&func.name));
    }
    out
}

fn literal(text: &str) -> String
{
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars()
    {
        match c
        {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn operand(text: &str) -> String
{
    match text.is_empty() || text.contains([' ', '"', '\n', '\t', '\r'])
    {
        true => literal(text),
        false => text.to_string(),
    }
}

fn dump_main(inst: &Inst, out: &mut String)
{
    let _ = write!(out, "\t\t{}", inst.op.name());
    let d = |i: usize| inst.data.get(i).map_or("", String::as_str);
    match inst.op
    {
        Op::GetString | Op::GetIString | Op::GetAnimTree =>
        {
            let _ = write!(out, " {}", literal(d(0)));
        }
        Op::GetAnimation =>
        {
            let _ = write!(out, " {} {}", literal(d(0)), literal(d(1)));
        }
        Op::endswitch =>
        {
            let count: usize = d(0).parse().unwrap_or(0);
            let mut index = 1;
            let _ = writeln!(out, " {count}");
            for i in 0..count
            {
                match d(index)
                {
                    "case" =>
                    {
                        let value = match d(index + 1)
                        {
                            "1" => d(index + 2).to_string(),
                            _ => literal(d(index + 2)),
                        };
                        let _ = write!(out, "\t\t\tcase {value} {}", d(index + 3));
                        index += 4;
                    }
                    "default" =>
                    {
                        let _ = write!(out, "\t\t\tdefault {}", d(index + 1));
                        index += 2;
                    }
                    _ => {}
                }
                if i + 1 != count
                {
                    out.push('\n');
                }
            }
        }
        _ =>
        {
            for entry in &inst.data
            {
                let _ = write!(out, " {}", operand(entry));
            }
        }
    }
    out.push('\n');
}

fn dump_instruction(spec: &Spec, inst: &Inst, out: &mut String)
{
    let _ = write!(out, "\t\t{}", inst.op.name());
    let d = |i: usize| inst.data.get(i).map_or("", String::as_str);
    match inst.op
    {
        Op::GetString | Op::GetIString | Op::GetAnimTree =>
        {
            let _ = write!(out, " \"{}\"", d(0));
        }
        Op::GetAnimation =>
        {
            let _ = write!(out, " \"{}\" \"{}\"", d(0), d(1));
        }
        Op::GetLocalFunction | Op::ScriptLocalFunctionCall | Op::ScriptLocalFunctionCall2 | Op::ScriptLocalMethodCall =>
        {
            let _ = write!(out, " {}", d(0));
        }
        Op::ScriptLocalThreadCall
        | Op::ScriptLocalChildThreadCall
        | Op::ScriptLocalMethodThreadCall
        | Op::ScriptLocalMethodChildThreadCall =>
        {
            let _ = writeln!(out, " {} {}", d(0), d(1));
        }
        Op::endswitch =>
        {
            let count: usize = d(0).parse().unwrap_or(0);
            let mut kind: u32 = inst.data.last().and_then(|v| v.parse().ok()).unwrap_or(0);
            let mut index = 1;
            let _ = writeln!(out, " {count}");
            for i in 0..count
            {
                match d(index)
                {
                    "case" if spec.engine == Engine::Iw9 =>
                    {
                        kind = d(index + 1).parse().unwrap_or(0);
                        let value = match kind
                        {
                            1 => d(index + 2).to_string(),
                            _ => format!("\"{}\"", d(index + 2)),
                        };
                        let _ = write!(out, "\t\t\t{} {} {}", d(index), value, d(index + 3));
                        index += 4;
                    }
                    "case" =>
                    {
                        let value = match kind
                        {
                            1 => d(index + 1).to_string(),
                            _ => format!("\"{}\"", d(index + 1)),
                        };
                        let _ = write!(out, "\t\t\t{} {} {}", d(index), value, d(index + 2));
                        index += 3;
                    }
                    "default" =>
                    {
                        let _ = write!(out, "\t\t\t{} {}", d(index), d(index + 1));
                        index += 2;
                    }
                    _ => {}
                }
                if i + 1 != count
                {
                    out.push('\n');
                }
            }
        }
        _ =>
        {
            for entry in &inst.data
            {
                let _ = write!(out, " {entry}");
            }
        }
    }
    out.push('\n');
}

pub fn listing(spec: &Spec, compiled: &Compiled) -> String
{
    match disassemble(spec, compiled)
    {
        Ok(funcs) => dump(spec, &funcs),
        Err(f) =>
        {
            let mut out = format!("// {} GSC ASSEMBLY\n", spec.label);
            let _ = writeln!(out, "// {}", f.said);
            out
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn floats_read_as_gsc_tool_writes_them()
    {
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
    fn floats_read_as_gsc_tool_main_writes_them()
    {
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
    fn strings_that_start_odd_list_as_hex()
    {
        assert_eq!(decrypt(&[0x85, 0x41]), "_encstr_8541");
        assert_eq!(decrypt(b"abc"), "abc");
    }
}

#[cfg(test)]
mod round_trip
{
    use super::*;
    use crate::iw::assembler::assemble;
    use crate::iw::compiler::tests::funcs;
    use crate::iw::{IW8, S4};

    const SCRIPT: &str = "main(a, b)\n{\n    level.x = a;\n    foo(1, \"two\");\n    thread foo(3, 4);\n    self endon(\"death\");\n\
        switch (b)\n    {\n    case 1:\n        break;\n    default:\n        x = 2;\n        break;\n    }\n\
        foreach (v in a)\n    {\n        if (!isdefined(v))\n            continue;\n        iprintln(v);\n    }\n\
        while (true)\n    {\n        self waittill(\"x\", y);\n        if (y)\n            break;\n    }\n    return (1, 2, 3);\n}\n\
        foo(c, d)\n{\n    return c + d * 0.5;\n}\n";

    fn resolve(func: &Func, inst: &Inst) -> Vec<String>
    {
        let at: FxMap<&str, u32> = func.labels.iter().map(|(k, v)| (v.as_str(), *k)).collect();
        inst.data
            .iter()
            .map(|d| match at.get(d.as_str())
            {
                Some(addr) => format!("@{addr}"),
                None => match d.parse::<f32>()
                {
                    Ok(f) if d.contains('.') => format!("{f}"),
                    _ => d.clone(),
                },
            })
            .collect()
    }

    #[test]
    fn what_is_assembled_reads_back_the_same()
    {
        for spec in [&IW8, &S4]
        {
            let made = funcs(SCRIPT, spec);
            let (bytecode, stack, devmap) = assemble(spec, &made, true).unwrap();
            let read = disassemble(spec, &Compiled { bytecode, stack, devmap }).unwrap();
            assert_eq!(made.len(), read.len());
            for (a, b) in made.iter().zip(&read)
            {
                assert_eq!(a.name, b.name);
                assert_eq!((a.index, a.size), (b.index, b.size));
                assert_eq!(a.insts.len(), b.insts.len(), "{}", a.name);
                for (x, y) in a.insts.iter().zip(&b.insts)
                {
                    assert_eq!((x.op, x.index, x.size), (y.op, y.index, y.size));
                    assert_eq!(resolve(a, x), resolve(b, y), "{} at {}", x.op.name(), x.index);
                }
            }
        }
    }
}
