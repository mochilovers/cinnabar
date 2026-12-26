use std::borrow::Cow;

use crate::FxMap;
use crate::encoding::{ENCSTR, held_bytes};
use crate::fault::{Done, Fault, Pos};
use crate::iw::function::{Func, Inst};
use crate::iw::names::Dialect;
use crate::iw::opcode::Op;
use crate::iw::{Engine, tables};
use crate::number::{self, stoll, stoul, strtoll};
use crate::text::{Text, text};

#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
}

impl Out {
    fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    fn cstr(&mut self, v: &[u8]) {
        self.bytes.extend_from_slice(v);
        self.bytes.push(0);
    }

    fn id(&mut self, wide: bool, id: u32) {
        match wide {
            true => self.u32(id),
            false => self.u16(id as u16),
        }
    }

    fn len(&self) -> u32 {
        self.bytes.len() as u32
    }
}

struct Assembler<'a> {
    spec: Dialect<'a>,
    ends: &'static str,
    funcs: &'a [Func],
    mapped: bool,
    data: &'a [Text],
    labels: FxMap<&'a str, u32>,
    script: Out,
    stack: Out,
    devmap: Out,
    count: u32,
}

pub fn assemble(spec: Dialect, funcs: &[Func], mapped: bool, client: bool) -> Done<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let mut total_size = 1usize;
    let mut total_insts = 0usize;
    for f in funcs {
        total_size += f.size as usize;
        total_insts += f.insts.len();
    }

    let mut asm = Assembler {
        spec,
        funcs,
        ends: match client {
            true => ".csc",
            false => ".gsc",
        },
        mapped,
        data: &[],
        labels: FxMap::default(),
        script: Out {
            bytes: Vec::with_capacity(total_size),
        },
        stack: Out {
            bytes: Vec::with_capacity(total_size / 2 + 64),
        },
        devmap: Out {
            bytes: Vec::with_capacity(if mapped { 4 + total_insts * 8 } else { 4 }),
        },
        count: 0,
    };

    asm.devmap.u32(0);
    let end = spec.tables().opcode_id(Op::End)?;
    asm.script.u8(end);

    for func in funcs {
        asm.function(func)?;
    }

    let count = asm.count.to_le_bytes();
    asm.devmap.bytes[..4].copy_from_slice(&count);

    Ok((asm.script.bytes, asm.stack.bytes, asm.devmap.bytes))
}

fn place(inst: &Inst) -> Pos {
    Pos {
        file: 0,
        line: inst.pos.0 as u32,
        col: inst.pos.1 as u32,
    }
}

pub fn encrypt_string(text: &str) -> Done<Cow<'_, [u8]>> {
    if text.starts_with(ENCSTR) && text.len().is_multiple_of(2) {
        let hex = text.as_bytes();
        let mut out = Vec::with_capacity(text.len() / 2);
        let mut i = 8;
        while i < hex.len() {
            let pair = str::from_utf8(&hex[i..i + 2]).unwrap_or("");
            let byte = number::parse_hex(pair, 32).ok_or_else(|| Fault::bare(format!("couldn't read string '{text}'")))?;
            out.push(byte as u8);
            i += 2;
        }

        return Ok(out.into());
    }

    Ok(held_bytes(text))
}

impl<'a> Assembler<'a> {
    fn function(&mut self, func: &'a Func) -> Done<()> {
        self.data = &func.data;
        self.labels.clear();
        self.labels.extend(func.labels.iter().map(|(at, name)| (name.as_str(), *at)));
        self.stack.u32(func.size);

        let p = self.spec.props;
        if p.hash {
            self.stack.u64(tables::hash_id(&func.name)?);
        } else {
            self.stack.id(p.tok4, func.id);
            if func.id == 0 {
                self.string(&func.name)?;
            }
        }

        for inst in &func.insts {
            self.instruction(inst).map_err(|f| f.or_at(place(inst)))?;
        }

        Ok(())
    }

    fn data(&self, inst: &Inst, at: usize) -> Done<&'a str> {
        self.data
            .get(inst.operands())
            .and_then(|data| data.get(at))
            .map(Text::as_str)
            .ok_or_else(|| Fault::at(place(inst), "internal: operand missing"))
    }

    fn string(&mut self, text: &str) -> Done<()> {
        self.stack.cstr(&encrypt_string(text)?);

        Ok(())
    }

    fn number(&self, inst: &Inst, at: usize) -> Done<u64> {
        let text = self.data(inst, at)?;

        stoul(text).ok_or_else(|| Fault::at(place(inst), "integer literal out of range"))
    }

    fn signed(&self, inst: &Inst, at: usize) -> Done<i32> {
        let text = self.data(inst, at)?;

        number::stoi(text).ok_or_else(|| Fault::at(place(inst), "integer literal out of range"))
    }

    fn argc(&mut self, inst: &Inst, at: usize) -> Done<()> {
        let count = self.signed(inst, at)?;
        self.script.u8(count as u8);

        Ok(())
    }

    fn instruction(&mut self, inst: &Inst) -> Done<()> {
        let p = self.spec.props;
        let byte = self.spec.tables().opcode_id(inst.op)?;
        if self.mapped {
            self.count += 1;
            self.devmap.u32(self.script.len() + p.measured as u32);
            self.devmap.u16(inst.pos.0);
            self.devmap.u16(inst.pos.1);
        }

        self.script.u8(byte);

        match inst.op {
            Op::CastFieldObject
            | Op::plus
            | Op::GetGameRef
            | Op::GetThisthread
            | Op::greater
            | Op::shift_right
            | Op::dec
            | Op::bit_or
            | Op::equality
            | Op::ClearLocalVariableFieldCached0
            | Op::notify
            | Op::PreScriptCall
            | Op::GetUndefined
            | Op::SetLocalVariableFieldCached0
            | Op::GetLevel
            | Op::size
            | Op::AddArray
            | Op::endon
            | Op::shift_left
            | Op::EvalLocalArrayRefCached0
            | Op::Return
            | Op::SafeSetVariableFieldCached0
            | Op::GetSelfObject
            | Op::GetGame
            | Op::EvalArray
            | Op::GetSelf
            | Op::End
            | Op::less_equal
            | Op::EvalLocalVariableCached0
            | Op::EvalLocalVariableCached1
            | Op::EvalLocalVariableCached2
            | Op::EvalLocalVariableCached3
            | Op::EvalLocalVariableCached4
            | Op::EvalLocalVariableCached5
            | Op::ScriptMethodCallPointer
            | Op::checkclearparams
            | Op::waittillmatch2
            | Op::minus
            | Op::greater_equal
            | Op::vector
            | Op::ClearArray
            | Op::DecTop
            | Op::CastBool
            | Op::EvalArrayRef
            | Op::GetZero
            | Op::wait
            | Op::waittill
            | Op::GetAnimObject
            | Op::modulo
            | Op::clearparams
            | Op::ScriptFunctionCallPointer
            | Op::EmptyArray
            | Op::ClearVariableField
            | Op::EvalNewLocalVariableRefCached0
            | Op::BoolComplement
            | Op::less
            | Op::BoolNot
            | Op::waittillFrameEnd
            | Op::waitframe
            | Op::GetLevelObject
            | Op::inc
            | Op::GetAnim
            | Op::SetVariableField
            | Op::divide
            | Op::multiply
            | Op::EvalLocalVariableRefCached0
            | Op::bit_and
            | Op::voidCodepos
            | Op::inequality
            | Op::bit_ex_or
            | Op::BoolNotAfterAnd
            | Op::IsDefined
            | Op::IsTrue => {}
            Op::GetUnsignedShort | Op::GetNegUnsignedShort => {
                let v = self.number(inst, 0)?;
                self.script.u16(v as u16);
            }
            Op::GetUnsignedInt | Op::GetNegUnsignedInt => {
                let v = self.number(inst, 0)?;
                self.script.u32(v as u32);
            }
            Op::GetInteger if p.measured => self.script.u32(strtoll(self.data(inst, 0)?) as i32 as u32),
            Op::GetInteger => {
                let v = self.signed(inst, 0)?;
                self.script.u32(v as u32);
            }
            Op::GetInteger64 => {
                let v = stoll(self.data(inst, 0)?).ok_or_else(|| Fault::at(place(inst), "integer literal out of range"))?;
                self.script.u64(v as u64);
            }
            Op::GetFloat => {
                let v = self.float(inst, 0)?;
                self.script.f32(v);
            }
            Op::GetVector => {
                for at in 0..3 {
                    let v = self.float(inst, at)?;
                    self.script.f32(v);
                }
            }
            Op::GetString | Op::GetIString => {
                match p.str4 {
                    true => self.script.u32(0),
                    false => self.script.u16(0),
                }

                self.string(self.data(inst, 0)?)?;
            }
            Op::GetAnimation => {
                match p.str4 {
                    true => self.script.u64(0),
                    false => self.script.u32(0),
                }

                self.string(self.data(inst, 0)?)?;
                self.string(self.data(inst, 1)?)?;
            }
            Op::GetAnimTree => {
                self.script.u8(0);
                self.string(self.data(inst, 0)?)?;
            }
            Op::GetUnkxHash => {
                let v = number::parse_hex(self.data(inst, 0)?, 32).ok_or_else(|| Fault::at(place(inst), "bad hash"))?;
                self.script.u32(v as u32);
            }
            Op::GetStatHash | Op::GetEnumHash | Op::GetDvarHash => {
                let v = number::parse_hex(self.data(inst, 0)?, 64).ok_or_else(|| Fault::at(place(inst), "bad hash"))?;
                self.script.u64(v);
            }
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
            | Op::ScriptMethodChildThreadCallPointer => {
                let v = self.number(inst, 0)?;
                self.script.u8(v as u8);
            }
            Op::CreateLocalVariable
            | Op::EvalNewLocalArrayRefCached0
            | Op::SafeCreateVariableFieldCached
            | Op::SetNewLocalVariableFieldCached0 => match p.hash {
                true => {
                    let v = tables::hash_id(self.data(inst, 0)?)?;
                    self.script.u64(v);
                }
                false => {
                    let v = self.number(inst, 0)?;
                    self.script.u8(v as u8);
                }
            },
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
            | Op::EvalSelfFieldVariableRef => self.field_variable(inst)?,
            Op::GetLocalFunction | Op::ScriptLocalFunctionCall2 | Op::ScriptLocalFunctionCall | Op::ScriptLocalMethodCall => {
                self.local_call(inst, false)?
            }
            Op::ScriptLocalThreadCall
            | Op::ScriptLocalChildThreadCall
            | Op::ScriptLocalMethodThreadCall
            | Op::ScriptLocalMethodChildThreadCall => self.local_call(inst, true)?,
            Op::GetFarFunction | Op::ScriptFarFunctionCall2 | Op::ScriptFarFunctionCall | Op::ScriptFarMethodCall => {
                self.far_call(inst, false)?
            }
            Op::ScriptFarThreadCall | Op::ScriptFarChildThreadCall | Op::ScriptFarMethodThreadCall | Op::ScriptFarMethodChildThreadCall => {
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
            Op::JumpOnFalseExpr | Op::JumpOnTrueExpr | Op::JumpOnFalse | Op::JumpOnTrue => {
                let addr = self.label(inst, 0)?;
                self.script.u16((addr - inst.index as i64 - 3) as i16 as u16);
            }
            Op::jumpback => {
                let addr = self.label(inst, 0)?;
                self.script.u16((inst.index as i64 + 3 - addr) as i16 as u16);
            }
            Op::jump => {
                let addr = self.label(inst, 0)?;
                self.script.u32((addr - inst.index as i64 - 5) as i32 as u32);
            }
            Op::switch => {
                let addr = self.label(inst, 0)?;
                self.script.u32((addr - inst.index as i64 - 4) as i32 as u32);
            }
            Op::endswitch => self.end_switch(inst)?,
            Op::FormalParams => {
                let count = self.number(inst, 0)?;
                self.script.u8(count as u8);

                for at in 1..=count as usize {
                    match p.hash {
                        true => {
                            let v = tables::hash_id(self.data(inst, at)?)?;
                            self.script.u64(v);
                        }
                        false => self.argc(inst, at)?,
                    }
                }
            }
            op => {
                return Err(Fault::at(
                    place(inst),
                    format!("unhandled opcode {} at index {:04X}", op.name(), inst.index),
                ));
            }
        }

        Ok(())
    }

    fn float(&self, inst: &Inst, at: usize) -> Done<f32> {
        let text = self.data(inst, at)?;

        number::stof(text).ok_or_else(|| Fault::at(place(inst), "float literal out of range"))
    }

    fn label(&self, inst: &Inst, at: usize) -> Done<i64> {
        let name = self.data(inst, at)?;

        self.labels
            .get(name)
            .map(|v| *v as i64)
            .ok_or_else(|| Fault::at(place(inst), format!("couldn't resolve label address of {name}")))
    }

    fn function_at(&self, inst: &Inst, name: &str) -> Done<i64> {
        self.funcs
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.index as i64)
            .ok_or_else(|| Fault::at(place(inst), format!("couldn't resolve local function address of {name}")))
    }

    fn builtin_call(&mut self, inst: &Inst, method: bool, args: bool) -> Done<()> {
        if args {
            self.argc(inst, 1)?;
        }

        let name = self.data(inst, 0)?;
        if self.spec.props.hash {
            let hash = self.spec.builtin_id(method, name)?;
            self.stack.cstr(text!("#xS{hash:x}").as_bytes());
            self.script.u16(0);
        } else {
            let id = self.spec.builtin_id(method, name)?;
            self.script.u16(id as u16);
        }

        Ok(())
    }

    fn local_call(&mut self, inst: &Inst, thread: bool) -> Done<()> {
        let addr = self.function_at(inst, self.data(inst, 0)?)?;
        self.offset((addr - inst.index as i64 - 1) as i32);

        if thread {
            self.argc(inst, 1)?;
        }

        Ok(())
    }

    fn far_call(&mut self, inst: &Inst, thread: bool) -> Done<()> {
        let p = self.spec.props;
        let path = self.data(inst, 0)?;
        let name = self.data(inst, 1)?;
        if p.farcall {
            if path.is_empty() {
                let addr = self.function_at(inst, name)?;
                self.script.u32((addr - inst.index as i64 - 1) as i32 as u32);
                self.stack.u64(0);
                self.stack.u64(0);
            } else {
                let file = match path.starts_with("_id_") {
                    true => path.into(),
                    false => text!("{path}{}", self.ends),
                };

                self.script.u32(0);
                self.stack.u64(tables::path_id(&file)?);
                self.stack.u64(tables::hash_id(name)?);
            }

            if thread {
                self.argc(inst, 2)?;
            }

            return Ok(());
        }

        self.script.u8(0);
        self.script.u16(0);

        if thread {
            self.argc(inst, 2)?;
        }

        let file_id = self.spec.token_id(path)?;
        let func_id = self.spec.token_id(name)?;
        self.stack.id(p.tok4, file_id);

        if file_id == 0 {
            let mut file = path.to_string();
            if p.extension && !file.starts_with(ENCSTR) && !file.ends_with(".gsc") && !file.ends_with(".csc") {
                file.push_str(self.ends);
            }

            self.string(&file)?;
        }

        self.stack.id(p.tok4, func_id);
        if func_id == 0 {
            self.string(name)?;
        }

        Ok(())
    }

    fn end_switch(&mut self, inst: &Inst) -> Done<()> {
        let count = self.number(inst, 0)?;
        self.script.u16(count as u16);

        let mut index = inst.index as i64 + 3;
        let iw9 = self.spec.engine == Engine::Iw9;
        let bad = |what: &str| Fault::at(place(inst), format!("invalid switch case {what}"));
        for i in 0..count as usize {
            if iw9 {
                let at = 1 + 4 * i;
                match self.data(inst, at).unwrap_or("") {
                    "case" => {
                        let kind = self.number(inst, at + 1)?;
                        if kind == 1 {
                            let v = self.signed(inst, at + 2)?;
                            self.script.u32(v as u32);
                        } else {
                            self.script.u32(0);
                            self.stack.cstr(&held_bytes(self.data(inst, at + 2)?));
                        }

                        let addr = self.label(inst, at + 3)?;
                        self.wide_offset((addr - index - 4) as i32, kind as u8);
                    }
                    "default" => {
                        let addr = self.label(inst, at + 1)?;
                        self.script.u32(0);
                        self.wide_offset((addr - index - 4) as i32, 0);
                    }
                    other => return Err(bad(other)),
                }

                index += 8;
            } else {
                let at = 1 + 4 * i;
                match self.data(inst, at).unwrap_or("") {
                    "case" => {
                        if self.number(inst, at + 1)? == 1 {
                            let v = self.signed(inst, at + 2)?;
                            let below = self.spec.props.index24 && (-0x700000..0).contains(&v);
                            let bits = if below { v } else { v & 0xFFFFFF };
                            self.script.u32((bits + 0x800000) as u32);
                        } else {
                            self.script.u32(i as u32 + 1);
                            self.string(self.data(inst, at + 2)?)?;
                        }

                        let addr = self.label(inst, at + 3)?;
                        self.offset((addr - index - 4) as i32);
                    }
                    "default" => {
                        self.script.u32(0);
                        self.stack.cstr(b"\x01");
                        let addr = self.label(inst, at + 1)?;
                        self.offset((addr - index - 4) as i32);
                    }
                    other => return Err(bad(other)),
                }

                index += 7;
            }
        }

        Ok(())
    }

    fn field_variable(&mut self, inst: &Inst) -> Done<()> {
        let p = self.spec.props;
        let name = self.data(inst, 0)?;
        if p.hash {
            self.script.u64(tables::hash_id(name)?);

            return Ok(());
        }

        let mut id = self.spec.token_id(name)?;
        if id == 0 {
            id = 0xFFFFFFFF;
        }

        self.script.id(p.tok4, id);
        if id > self.spec.str_count {
            self.stack.id(p.tok4, 0);
            self.string(name)?;
        }

        Ok(())
    }

    fn wide_offset(&mut self, offs: i32, kind: u8) {
        self.script.bytes.extend_from_slice(&offs.to_le_bytes()[..3]);
        self.script.u8(kind);
    }

    fn offset(&mut self, offs: i32) {
        let p = self.spec.props;
        let shift = match (p.offs8, p.offs9) {
            (true, _) => 8,
            (false, true) => 9,
            _ => 10,
        };

        let packed = offs.wrapping_shl(shift) >> 8;
        self.script.bytes.extend_from_slice(&packed.to_le_bytes()[..3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iw::{IW7, IW8, IW8_120, S4, Spec};

    fn packed(spec: &Spec, offs: i32) -> Vec<u8> {
        let mut asm = Assembler {
            spec: spec.into(),
            ends: ".gsc",
            funcs: &[],
            mapped: true,
            data: &[],
            labels: FxMap::default(),
            script: Out::default(),
            stack: Out::default(),
            devmap: Out::default(),
            count: 0,
        };

        asm.offset(offs);

        asm.script.bytes
    }

    #[test]
    fn call_offsets_pack_as_each_game_shifts() {
        assert_eq!(packed(&IW7, 4), vec![0x08, 0x00, 0x00]);
        assert_eq!(packed(&IW8, 4), vec![0x04, 0x00, 0x00]);
        assert_eq!(packed(&IW8_120, 4), vec![0x08, 0x00, 0x00]);
        assert_eq!(packed(&IW8_120, -1), vec![0xFE, 0xFF, 0xFF]);
        assert_eq!(packed(&S4, 4), vec![0x04, 0x00, 0x00]);
        assert_eq!(packed(&IW7, -1), vec![0xFE, 0xFF, 0xFF]);
    }

    #[test]
    fn strings_written_out_as_hex_come_back_as_bytes() {
        assert_eq!(*encrypt_string("_encstr_8541").unwrap(), [0x85, 0x41]);
        assert_eq!(*encrypt_string("plain").unwrap(), *b"plain");
        assert!(encrypt_string("_encstr_zz").is_err());
    }
}
