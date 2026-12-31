use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::acts::ir::{Arg, Call, CaseValue, Inst, Local, Text, Vm};
use crate::acts::opcode::{Map, Op};
use crate::bytes::Reader;

#[derive(Default)]
pub struct Links {
    pub calls: HashMap<usize, (Call, u8)>,
    pub strings: HashMap<usize, Text>,
    pub globals: HashMap<usize, u64>,
    pub trees: HashMap<usize, Text>,
    pub anims: HashMap<usize, (Text, Text)>,
}

pub struct Code<'a> {
    pub r: Reader<'a>,
    pub map: &'a Map,
    pub vm: Vm,
    pub op16: bool,
    pub wide_switch: bool,
    pub links: Links,
}

fn align(at: usize, n: usize) -> usize {
    (at + n - 1) & !(n - 1)
}

fn call_ops(flags: u8) -> &'static [Op] {
    match flags & 0xF {
        0x1 => &[Op::GetResolveFunction, Op::GetFunction],
        0x2 => &[Op::ScriptFunctionCall, Op::CallBuiltinFunction],
        0x3 => &[Op::ScriptThreadCall],
        0x4 => &[Op::ScriptThreadCallEndOn],
        0x5 => &[Op::ScriptMethodCall, Op::CallBuiltinMethod],
        0x6 => &[Op::ScriptMethodThreadCall],
        0x7 => &[Op::ScriptMethodThreadCallEndOn],
        _ => &[],
    }
}

impl Code<'_> {
    fn lands(&self, from: usize, delta: i64) -> Option<usize> {
        let at = usize::try_from((from as i64).checked_add(delta)?).ok()?;
        let at = align(at, if self.op16 { 2 } else { 1 });

        Some(at).filter(|&at| at <= self.r.bytes.len())
    }

    fn opcode(&self, at: usize) -> Result<(usize, Op, usize), String> {
        let (place, value, next) = match self.op16 {
            true => {
                let place = align(at, 2);

                (place, self.r.u16(place)?, place + 2)
            }
            false => (at, self.r.u8(at)? as u16, at + 1),
        };

        let mut op = self
            .map
            .op(value)
            .ok_or_else(|| format!("unknown opcode {value:#x} at {place:#x}"))?;

        if let Some((_, flags)) = self.links.calls.get(&place) {
            let ok = call_ops(*flags);
            if !ok.is_empty() && !ok.contains(&op) {
                op = ok[0];
            }
        }

        if matches!(op, Op::InvalidOpCode | Op::Undefined) {
            return Err(format!("invalid opcode {value:#x} at {place:#x}"));
        }

        Ok((place, op, next))
    }

    fn text(&self, at: usize) -> Text {
        self.links
            .strings
            .get(&at)
            .cloned()
            .unwrap_or(Text::Dev((*b"<unknown string>").into()))
    }

    fn decode(&self, at: usize, targets: &mut Vec<usize>) -> Result<(Inst, usize, bool), String> {
        use Op::*;

        let (place, op, mut q) = self.opcode(at)?;
        let mut stop = false;
        macro_rules! next {
            ($at:ident, $t:ty) => {{
                $at = align($at, size_of::<$t>());
                let v = <$t>::from_le_bytes(self.r.array($at)?);
                $at += size_of::<$t>();

                v
            }};
        }

        macro_rules! num {
            ($t:ty) => {{
                let v = next!(q, $t) as i64;

                match self.links.trees.get(&(q - size_of::<$t>())) {
                    Some(tree) => Arg::AnimTree(tree.clone()),
                    None => Arg::Int(v),
                }
            }};
        }

        let arg = if let Some((call, flags)) = self.links.calls.get(&place) {
            match flags & 0xF {
                0x1 => {
                    q = align(q, 8) + 8;
                }
                _ => {
                    q = align(q + 1, 8) + 8;
                }
            }

            Arg::Call(call.clone())
        } else {
            match op {
                GetByte => num!(u8),
                GetSignedByte => num!(i8),
                GetShort => num!(i16),
                GetUnsignedShort => num!(u16),
                GetInteger => num!(i32),
                GetUnsignedInteger => num!(u32),
                GetLongInteger => num!(i64),
                GetUIntPtr => num!(u64),
                GetNegByte => Arg::Int(-(next!(q, u8) as i64)),
                GetNegUnsignedShort => Arg::Int(-(next!(q, u16) as i64)),
                GetNegUnsignedInteger => Arg::Int(-(next!(q, u32) as i64)),
                GetFloat => Arg::Float(next!(q, f32)),
                GetHash | T7ProfileStart | PixBeginEvent => Arg::Hash(next!(q, u64)),
                GetHash32
                | GetObjectType
                | EvalFieldVariable
                | EvalFieldVariableRef
                | CastAndEvalFieldVariable
                | EvalSelfFieldVariable
                | SetVariableFieldRef
                | ClearFieldVariable
                | IwEvalLevelFieldVariable
                | IwEvalLevelFieldVariableRef
                | IwSetLevelFieldVariable
                | IwEvalAnimFieldVar
                | IwEvalAnimFieldVarRef
                | IwSetAnimFieldVar
                | IwEvalSelfFieldVar
                | IwEvalSelfFieldVarRef
                | IwSetSelfFieldVar
                | EvalLocalVariableCachedDebug
                | EvalLocalVariableRefCachedDebug => Arg::Hash(next!(q, u32) as u64),
                Jump | JumpOnFalse | JumpOnTrue | JumpOnGreaterThan | JumpOnLessThan | JumpOnDefined | DevblockBegin | JumpOnFalseExpr
                | JumpOnTrueExpr | JumpOnDefinedExpr => {
                    let delta = next!(q, i16) as i64;
                    let target = self
                        .lands(q, delta)
                        .ok_or_else(|| format!("a jump at {place:#x} lands outside the file"))?;

                    targets.push(target);

                    Arg::Jump(target)
                }
                JumpPush => {
                    q = align(q, 8) + 8;
                    stop = true;

                    Arg::None
                }
                GetString | IwGetIString => {
                    q = align(q, 4);
                    let text = self.text(q);
                    q += 4;

                    Arg::Str(text)
                }
                GetVector => {
                    let mut v = [0f32; 3];
                    for c in &mut v {
                        *c = next!(q, f32);
                    }

                    Arg::Vector(v)
                }
                VectorConstant => {
                    let flag = next!(q, u8);
                    let of = |b: u8| match b & 3 {
                        0 => 0.0,
                        1 => -1.0,
                        2 => 1.0,
                        _ => 999.0,
                    };

                    Arg::Vector([of(flag >> 4), of(flag >> 2), of(flag)])
                }
                EvalLocalVariableCached
                | EvalLocalVariableCachedSafe
                | SetLocalVariableCached
                | SetLocalVariableCachedOnStack
                | EvalLocalVariableRefCached
                | EvalLocalVariableDefined
                | EvalFieldObjectFromRef
                | FirstArrayKeyCached
                | SetNextArrayKeyCached
                | IwSetWaittillVariableFieldCached
                | IwEvalLocalArrayCached
                | IwEvalLocalVariableObjectCached
                | T9EvalArrayCached
                | T9IncLocalVariableCached
                | T9DecLocalVariableCached
                | IwClearFieldVariableRef
                | IwEvalArrayCachedField
                | Unknownc7 => Arg::Var(next!(q, u8)),
                T9EvalLocalVariableCachedDouble => Arg::Vars(next!(q, u8), next!(q, u8)),
                SafeCreateLocalVariables => {
                    let count = next!(q, u8);
                    let mut locals = Vec::new();
                    for _ in 0..count {
                        let name = next!(q, u32) as u64;
                        let flags = next!(q, u8);
                        locals.push(Local { name, flags });
                    }

                    Arg::Locals(locals)
                }
                EvalGlobalObjectFieldVariable | T9EvalFieldVariableFromGlobalObject => {
                    q = align(q, 2);
                    let global = self.links.globals.get(&q).copied().unwrap_or(0);
                    q += 2;

                    Arg::GlobalField(global, next!(q, u32) as u64)
                }
                GetGlobal | GetGlobalObject => {
                    q = align(q, 2);
                    let global = self.links.globals.get(&q).copied().unwrap_or(0);
                    q += 2;

                    Arg::Hash(global)
                }
                T9EvalFieldVariableFromObjectCached | T9EvalFieldVariableFromObjectFromRef | T9SetFieldVariableFromObjectFromRef => {
                    Arg::VarField(next!(q, u8), next!(q, u32) as u64)
                }
                ScriptFunctionCall
                | ScriptThreadCall
                | ScriptThreadCallEndOn
                | ScriptMethodCall
                | ScriptMethodThreadCall
                | ScriptMethodThreadCallEndOn
                | CallBuiltinFunction
                | CallBuiltinMethod => {
                    let params = Some(next!(q, u8));
                    q = align(q, 8);

                    Arg::Call(Call {
                        name: next!(q, u32) as u64,
                        ns: next!(q, u32) as u64,
                        params,
                        ..Call::default()
                    })
                }
                GetResolveFunction | GetFunction => {
                    q = align(q, 8);

                    Arg::Call(Call {
                        name: next!(q, u32) as u64,
                        ns: next!(q, u32) as u64,
                        ..Call::default()
                    })
                }
                ScriptThreadCallPointer
                | ScriptMethodThreadCallPointer
                | ScriptThreadCallPointerEndOn
                | ScriptMethodThreadCallPointerEndOn
                | ScriptMethodCallPointer
                | ScriptFunctionCallPointer => Arg::Count(next!(q, u8)),
                ClassFunctionCall | ClassFunctionThreadCall | ClassFunctionThreadCallEndOn => {
                    Arg::ClassCall(next!(q, u8), next!(q, u32) as u64)
                }
                EndOn | EndOnCallback | WaitTill | WaitTillMatch | WaitTillMatchTimeout | WaittillTimeout | WaitTillMatch2
                | T9EndOnCallbackParam => Arg::Count(next!(q, u8)),
                IwGetAnimation => {
                    q = align(q, 8);
                    let anim = self.links.anims.get(&q).cloned();
                    q += 8;

                    match anim {
                        Some((tree, anim)) => Arg::Anim(tree, anim),
                        None => Arg::Anim(Text::Dev((*b"<unknown tree>").into()), Text::Dev((*b"<unknown anim>").into())),
                    }
                }
                T8cGetLazyFunction => {
                    q = align(q, 4);
                    let (ns, func, script) = (self.r.u32(q)? as u64, self.r.u32(q + 4)? as u64, self.r.u64(q + 8)?);
                    q += 16;

                    Arg::Lazy(ns, func, script)
                }
                Switch => {
                    let delta = next!(q, i32) as i64;
                    let table = self
                        .lands(q, delta)
                        .ok_or_else(|| format!("the switch at {place:#x} has its table outside the file"))?;

                    let mut t = table;
                    let count = (next!(t, u32) & 0x7FFF_FFFF) as usize;
                    let mut cases = Vec::new();
                    let mut last = None;
                    for c in 1..=count {
                        let (value, value_at, delta) = match self.wide_switch {
                            true => {
                                let v = next!(t, u64);

                                (v, t - 8, next!(t, i64))
                            }
                            false => {
                                let v = next!(t, u32);

                                (v as u64, t - 4, next!(t, i32) as i64)
                            }
                        };

                        let target = self
                            .lands(t, delta)
                            .ok_or_else(|| format!("a case of the switch at {place:#x} lands outside the file"))?;

                        targets.push(target);
                        let case = match (
                            c == count && (value == 0 || value == 0xdefdefdefdefdef0),
                            self.links.strings.get(&value_at),
                        ) {
                            (true, _) => CaseValue::Default,
                            (_, Some(text)) => CaseValue::Str(text.clone()),
                            _ if value >= 0x1_0000_0000 || (self.vm == Vm::T8(0x31) && value >= 0x10000) => CaseValue::Hash(value, "#"),
                            _ => CaseValue::Int(value as i64),
                        };

                        cases.push((case, target));
                        last = Some(value);
                    }

                    let end = align(t, 2);
                    if last != Some(0) {
                        targets.push(end);
                    }

                    stop = true;

                    Arg::Switch(cases, end)
                }
                EndSwitch => {
                    let count = (next!(q, u32) & 0x7FFF_FFFF) as usize;
                    q = match self.wide_switch {
                        true => align(q, 8).saturating_add(count.saturating_mul(16)),
                        false => align(q, 4).saturating_add(count.saturating_mul(8)),
                    };

                    if q > self.r.bytes.len() {
                        return Err(format!("the switch table at {place:#x} runs past the end"));
                    }

                    targets.push(q);

                    Arg::Jump(q)
                }
                _ => Arg::None,
            }
        };

        if matches!(op, End | Return) {
            stop = true;
        }

        Ok((Inst { at: place, op, arg }, q, stop))
    }

    pub fn function(&self, start: usize, limit: usize) -> Result<(Vec<Inst>, usize), String> {
        let held = limit.saturating_sub(start);
        let mut insts: Vec<Inst> = Vec::with_capacity((held / 6).max(4));
        let mut read = vec![false; held + 2];
        let mut targets = Vec::new();
        let mut furthest = start;
        let mut pending = BinaryHeap::from([Reverse(start)]);
        let mut end = start;
        while let Some(Reverse(from)) = pending.pop() {
            let mut at = from;
            loop {
                if at < start || at >= limit || read[align(at, if self.op16 { 2 } else { 1 }) - start] {
                    break;
                }

                let (inst, next, stop) = self.decode(at, &mut targets)?;
                furthest = furthest.max(inst.at);

                for t in targets.drain(..) {
                    furthest = furthest.max(t);
                    if t.checked_sub(start).and_then(|t| read.get(t)) != Some(&true) {
                        pending.push(Reverse(t));
                    }
                }

                end = end.max(next);
                let (place, op) = (inst.at, inst.op);
                read[place - start] = true;
                insts.push(inst);

                if stop && (furthest <= place || matches!(op, Op::Switch | Op::JumpPush)) {
                    break;
                }

                at = next;
            }
        }

        insts.sort_by_key(|inst| inst.at);

        Ok((insts, end))
    }
}
