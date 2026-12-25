use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::acts::ir::{Arg, Call, CaseValue, Inst, Local, Text, Vm};
use crate::acts::opcode::{Map, Op};

#[derive(Default)]
pub struct Links
{
    pub calls: HashMap<usize, (Call, u8)>,
    pub strings: HashMap<usize, Text>,
    pub globals: HashMap<usize, u64>,
    pub trees: HashMap<usize, Text>,
    pub anims: HashMap<usize, (Text, Text)>,
}

pub struct Code<'a>
{
    pub bytes: &'a [u8],
    pub map: &'a Map,
    pub vm: Vm,
    pub op16: bool,
    pub wide_switch: bool,
    pub links: Links,
}

fn align(at: usize, n: usize) -> usize
{
    (at + n - 1) & !(n - 1)
}

fn call_ops(flags: u8) -> &'static [Op]
{
    match flags & 0xF
    {
        0x1 => &[Op::GetResolveFunction, Op::GetFunction],
        0x2 => &[Op::ScriptFunctionCall],
        0x3 => &[Op::ScriptThreadCall],
        0x4 => &[Op::ScriptThreadCallEndOn],
        0x5 => &[Op::ScriptMethodCall],
        0x6 => &[Op::ScriptMethodThreadCall],
        0x7 => &[Op::ScriptMethodThreadCallEndOn],
        _ => &[],
    }
}

impl Code<'_>
{
    fn u8(&self, at: usize) -> Result<u8, String>
    {
        self.bytes.get(at).copied().ok_or_else(|| format!("read past the end at {at:#x}"))
    }

    fn take<const N: usize>(&self, at: usize) -> Result<[u8; N], String>
    {
        self.bytes
            .get(at..at + N)
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| format!("read past the end at {at:#x}"))
    }

    fn u16(&self, at: usize) -> Result<u16, String>
    {
        self.take::<2>(at).map(u16::from_le_bytes)
    }

    fn u32(&self, at: usize) -> Result<u32, String>
    {
        self.take::<4>(at).map(u32::from_le_bytes)
    }

    fn u64(&self, at: usize) -> Result<u64, String>
    {
        self.take::<8>(at).map(u64::from_le_bytes)
    }

    fn lands(&self, from: usize, delta: i64) -> Option<usize>
    {
        let at = (from as i64).checked_add(delta)?;
        usize::try_from(at).ok().filter(|&at| at <= self.bytes.len())
    }

    fn opcode(&self, at: usize) -> Result<(usize, Op, usize), String>
    {
        let (place, value, next) = match self.op16
        {
            true =>
            {
                let place = align(at, 2);
                (place, self.u16(place)?, place + 2)
            }
            false => (at, self.u8(at)? as u16, at + 1),
        };
        let mut op = self
            .map
            .op(value)
            .ok_or_else(|| format!("unknown opcode {value:#x} at {place:#x}"))?;
        if let Some((_, flags)) = self.links.calls.get(&place)
        {
            let ok = call_ops(*flags);
            if !ok.is_empty() && !ok.contains(&op)
            {
                op = ok[0];
            }
        }
        if matches!(op, Op::InvalidOpCode | Op::Undefined)
        {
            return Err(format!("invalid opcode {value:#x} at {place:#x}"));
        }
        Ok((place, op, next))
    }

    fn text(&self, at: usize) -> Text
    {
        self.links
            .strings
            .get(&at)
            .cloned()
            .unwrap_or(Text::Dev(b"<unknown string>".to_vec()))
    }

    #[allow(clippy::type_complexity)]
    fn decode(&self, at: usize) -> Result<(Inst, usize, Vec<usize>, bool), String>
    {
        use Op::*;
        let (place, op, mut q) = self.opcode(at)?;
        let mut targets = Vec::new();
        let mut stop = false;
        macro_rules! num {
            ($t:ty, $n:expr) => {{
                q = align(q, $n);
                let v = <$t>::from_le_bytes(self.take::<$n>(q)?) as i64;
                let at_operand = q;
                q += $n;
                match self.links.trees.get(&at_operand) {
                    Some(tree) => Arg::AnimTree(tree.clone()),
                    None => Arg::Int(v),
                }
            }};
        }
        let arg = if let Some((call, flags)) = self.links.calls.get(&place)
        {
            match flags & 0xF
            {
                0x1 =>
                {
                    q = align(q, 8) + 8;
                }
                _ =>
                {
                    q = align(q + 1, 8) + 8;
                }
            }
            let mut call = call.clone();
            if flags & 0xF != 0x1
            {
                call.params = Some(self.u8(place + if self.op16 { 2 } else { 1 })?);
            }
            Arg::Call(call)
        }
        else
        {
            match op
            {
                GetByte => num!(u8, 1),
                GetSignedByte => num!(i8, 1),
                GetShort => num!(i16, 2),
                GetUnsignedShort => num!(u16, 2),
                GetInteger => num!(i32, 4),
                GetUnsignedInteger => num!(u32, 4),
                GetLongInteger => num!(i64, 8),
                GetUIntPtr => num!(u64, 8),
                GetNegByte =>
                {
                    let v = self.u8(q)? as i64;
                    q += 1;
                    Arg::Int(-v)
                }
                GetNegUnsignedShort =>
                {
                    q = align(q, 2);
                    let v = self.u16(q)? as i64;
                    q += 2;
                    Arg::Int(-v)
                }
                GetNegUnsignedInteger =>
                {
                    q = align(q, 4);
                    let v = self.u32(q)? as i64;
                    q += 4;
                    Arg::Int(-v)
                }
                GetFloat =>
                {
                    q = align(q, 4);
                    let v = f32::from_le_bytes(self.take::<4>(q)?);
                    q += 4;
                    Arg::Float(v)
                }
                GetHash | T7ProfileStart | PixBeginEvent =>
                {
                    q = align(q, 8);
                    let v = self.u64(q)?;
                    q += 8;
                    Arg::Hash(v)
                }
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
                | EvalLocalVariableRefCachedDebug =>
                {
                    q = align(q, 4);
                    let v = self.u32(q)? as u64;
                    q += 4;
                    Arg::Hash(v)
                }
                Jump | JumpOnFalse | JumpOnTrue | JumpOnGreaterThan | JumpOnLessThan | JumpOnDefined | DevblockBegin | JumpOnFalseExpr
                | JumpOnTrueExpr | JumpOnDefinedExpr =>
                {
                    q = align(q, 2);
                    let delta = self.u16(q)? as i16 as i64;
                    q += 2;
                    let target = self
                        .lands(q, delta)
                        .ok_or_else(|| format!("a jump at {place:#x} lands outside the file"))?;
                    targets.push(target);
                    Arg::Jump(target)
                }
                JumpPush =>
                {
                    q = align(q, 8) + 8;
                    stop = true;
                    Arg::None
                }
                GetString | IwGetIString =>
                {
                    q = align(q, 4);
                    let text = self.text(q);
                    q += 4;
                    Arg::Str(text)
                }
                GetVector =>
                {
                    q = align(q, 4);
                    let mut v = [0f32; 3];
                    for (i, c) in v.iter_mut().enumerate()
                    {
                        *c = f32::from_le_bytes(self.take::<4>(q + 4 * i)?);
                    }
                    q += 12;
                    Arg::Vector(v)
                }
                VectorConstant =>
                {
                    let flag = self.u8(q)?;
                    q += 1;
                    let of = |b: u8| match b & 3
                    {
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
                | Unknownc7 =>
                {
                    let v = self.u8(q)?;
                    q += 1;
                    Arg::Var(v)
                }
                T9EvalLocalVariableCachedDouble =>
                {
                    let (a, b) = (self.u8(q)?, self.u8(q + 1)?);
                    q += 2;
                    Arg::Vars(a, b)
                }
                SafeCreateLocalVariables =>
                {
                    let count = self.u8(q)?;
                    q += 1;
                    let mut locals = Vec::new();
                    for _ in 0..count
                    {
                        q = align(q, 4);
                        let name = self.u32(q)? as u64;
                        let flags = self.u8(q + 4)?;
                        q += 5;
                        locals.push(Local { name, flags });
                    }
                    Arg::Locals(locals)
                }
                EvalGlobalObjectFieldVariable | T9EvalFieldVariableFromGlobalObject =>
                {
                    q = align(q, 2);
                    let global = self.links.globals.get(&q).copied().unwrap_or(0);
                    q += 2;
                    q = align(q, 4);
                    let field = self.u32(q)? as u64;
                    q += 4;
                    Arg::GlobalField(global, field)
                }
                GetGlobal | GetGlobalObject =>
                {
                    q = align(q, 2);
                    let global = self.links.globals.get(&q).copied().unwrap_or(0);
                    q += 2;
                    Arg::Hash(global)
                }
                T9EvalFieldVariableFromObjectCached | T9EvalFieldVariableFromObjectFromRef | T9SetFieldVariableFromObjectFromRef =>
                {
                    let v = self.u8(q)?;
                    q = align(q + 1, 4);
                    let field = self.u32(q)? as u64;
                    q += 4;
                    Arg::VarField(v, field)
                }
                ScriptFunctionCall
                | ScriptThreadCall
                | ScriptThreadCallEndOn
                | ScriptMethodCall
                | ScriptMethodThreadCall
                | ScriptMethodThreadCallEndOn
                | CallBuiltinFunction
                | CallBuiltinMethod =>
                {
                    let params = self.u8(q)?;
                    q = align(q + 1, 8);
                    let (name, ns) = (self.u32(q)? as u64, self.u32(q + 4)? as u64);
                    q += 8;
                    Arg::Call(Call {
                        name,
                        ns,
                        params: Some(params),
                        path: false,
                        qualified: false,
                    })
                }
                GetResolveFunction | GetFunction =>
                {
                    q = align(q, 8);
                    let (name, ns) = (self.u32(q)? as u64, self.u32(q + 4)? as u64);
                    q += 8;
                    Arg::Call(Call {
                        name,
                        ns,
                        params: None,
                        path: false,
                        qualified: false,
                    })
                }
                ScriptThreadCallPointer
                | ScriptMethodThreadCallPointer
                | ScriptThreadCallPointerEndOn
                | ScriptMethodThreadCallPointerEndOn
                | ScriptMethodCallPointer
                | ScriptFunctionCallPointer =>
                {
                    let params = self.u8(q)?;
                    q += 1;
                    Arg::Count(params)
                }
                ClassFunctionCall | ClassFunctionThreadCall | ClassFunctionThreadCallEndOn =>
                {
                    let params = self.u8(q)?;
                    q = align(q + 1, 4);
                    let method = self.u32(q)? as u64;
                    q += 4;
                    Arg::ClassCall(params, method)
                }
                EndOn | EndOnCallback | WaitTill | WaitTillMatch | WaitTillMatchTimeout | WaittillTimeout | WaitTillMatch2
                | T9EndOnCallbackParam =>
                {
                    let n = self.u8(q)?;
                    q += 1;
                    Arg::Count(n)
                }
                IwGetAnimation =>
                {
                    q = align(q, 8);
                    let anim = self.links.anims.get(&q).cloned();
                    q += 8;
                    match anim
                    {
                        Some((tree, anim)) => Arg::Anim(tree, anim),
                        None => Arg::Anim(Text::Dev(b"<unknown tree>".to_vec()), Text::Dev(b"<unknown anim>".to_vec())),
                    }
                }
                T8cGetLazyFunction =>
                {
                    q = align(q, 4);
                    let (ns, func, script) = (self.u32(q)? as u64, self.u32(q + 4)? as u64, self.u64(q + 8)?);
                    q += 16;
                    Arg::Lazy(ns, func, script)
                }
                Switch =>
                {
                    q = align(q, 4);
                    let delta = self.u32(q)? as i32 as i64;
                    q += 4;
                    let table = self
                        .lands(q, delta)
                        .ok_or_else(|| format!("the switch at {place:#x} has its table outside the file"))?;
                    let mut t = align(table, 4);
                    let count = (self.u32(t)? & 0x7FFF_FFFF) as usize;
                    t += 4;
                    let mut cases = Vec::new();
                    for c in 1..=count
                    {
                        let (value, value_at, delta) = match self.wide_switch
                        {
                            true =>
                            {
                                t = align(t, 8);
                                let (v, at) = (self.u64(t)?, t);
                                t = align(t + 8, 8);
                                let d = self.u64(t)? as i64;
                                t += 8;
                                (v, at, d)
                            }
                            false =>
                            {
                                t = align(t, 4);
                                let (v, at) = (self.u32(t)? as u64, t);
                                t = align(t + 4, 4);
                                let d = self.u32(t)? as i32 as i64;
                                t += 4;
                                (v, at, d)
                            }
                        };
                        let target = self
                            .lands(t, delta)
                            .ok_or_else(|| format!("a case of the switch at {place:#x} lands outside the file"))?;
                        targets.push(target);
                        let case = match (
                            c == count && (value == 0 || value == 0xdefdefdefdefdef0),
                            self.links.strings.get(&value_at),
                        )
                        {
                            (true, _) => CaseValue::Default,
                            (_, Some(text)) => CaseValue::Str(text.clone()),
                            _ if value >= 0x1_0000_0000 || (self.vm == Vm::T8(0x31) && value >= 0x10000) => CaseValue::Hash(value, "#"),
                            _ => CaseValue::Int(value as i64),
                        };
                        cases.push((case, target));
                    }
                    let end = align(t, 2);
                    stop = true;
                    Arg::Switch(cases, end)
                }
                EndSwitch =>
                {
                    q = align(q, 4);
                    let count = self.u32(q)? as usize;
                    q += 4;
                    q = match self.wide_switch
                    {
                        true => align(q, 8) + 16 * count,
                        false => align(q, 4) + 8 * count,
                    };
                    if q > self.bytes.len()
                    {
                        return Err(format!("the switch table at {place:#x} runs past the end"));
                    }
                    targets.push(q);
                    Arg::Jump(q)
                }
                _ => Arg::None,
            }
        };
        if matches!(op, End | Return)
        {
            stop = true;
        }
        Ok((Inst { at: place, op, arg }, q, targets, stop))
    }

    pub fn function(&self, start: usize, limit: usize) -> Result<(Vec<Inst>, usize), String>
    {
        let mut done: BTreeMap<usize, Inst> = BTreeMap::new();
        let mut known: BTreeSet<usize> = BTreeSet::new();
        let mut pending: BTreeSet<usize> = BTreeSet::from([start]);
        let mut end = start;
        while let Some(&from) = pending.iter().next()
        {
            pending.remove(&from);
            let mut at = from;
            loop
            {
                if at < start || at >= limit || done.contains_key(&align(at, if self.op16 { 2 } else { 1 }))
                {
                    break;
                }
                let (inst, next, targets, stop) = self.decode(at)?;
                known.insert(inst.at);
                for t in targets
                {
                    known.insert(t);
                    if !done.contains_key(&t)
                    {
                        pending.insert(t);
                    }
                }
                end = end.max(next);
                let place = inst.at;
                done.insert(place, inst);
                if stop && !known.iter().any(|&k| k > place)
                {
                    break;
                }
                if stop && matches!(done[&place].op, Op::Switch | Op::JumpPush)
                {
                    break;
                }
                at = next;
            }
        }
        Ok((done.into_values().collect(), end))
    }
}
