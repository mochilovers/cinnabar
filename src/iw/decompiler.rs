use crate::fault::{Done, Fault};
use crate::front::ast::{Bin, Mode};
use crate::iw::compiler::{Func, Inst};
use crate::iw::disassembler::disassemble_source;
use crate::iw::opcode::Op;
use crate::iw::scope::{Abort, Scope, Var};
use crate::iw::tree::*;
use crate::iw::{Engine, Spec, printer};
use crate::{Compiled, FxMap, FxSet};

pub fn source(spec: &Spec, compiled: &Compiled) -> Result<String, String>
{
    let work = || -> Result<String, String> {
        let mut funcs = disassemble_source(spec, compiled).map_err(|f| f.said)?;
        if funcs.is_empty() && !compiled.bytecode.is_empty()
        {
            return Err("not a script for this game, the stack names no function".into());
        }
        let program = decompile(spec, &mut funcs).map_err(|f| f.said)?;
        Ok(printer::dump(spec, &program))
    };
    if crate::has_roomy_stack()
    {
        return match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        {
            Ok(out) => out,
            Err(_) => Err("internal decompiler error".to_string()),
        };
    }
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(crate::STACK)
            .spawn_scoped(scope, move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)));
        match worker.map(|w| w.join())
        {
            Ok(Ok(Ok(out))) => out,
            Ok(_) => Err("internal decompiler error".to_string()),
            Err(_) => Err("couldn't start a decompile thread".to_string()),
        }
    })
}

pub fn decompile(spec: &Spec, funcs: &mut [Func]) -> Done<Program>
{
    let mut d = Decompiler {
        spec,
        decls: Vec::with_capacity(funcs.len()),
        params: Vec::new(),
        list: Vec::new(),
        labels: FxMap::default(),
        expr_labels: Vec::new(),
        tern_labels: Vec::new(),
        stack: Vec::new(),
        in_waittill: false,
        locs: Locs::default(),
        iters: FxSet::default(),
    };
    for func in funcs.iter_mut()
    {
        d.function(func).map_err(|f| Fault::bare(format!("{} in {}", f.said, func.name)))?;
    }
    Ok(Program { decls: d.decls })
}

enum Item
{
    Expr(Expr),
    PreScriptCall(u32),
    VoidCodepos(u32),
    Waittill(Box<Stmt>),
    JumpTrue(Expr),
    JumpFalse(Expr),
}

impl Item
{
    fn at(&self) -> u32
    {
        match self
        {
            Item::Expr(e) | Item::JumpTrue(e) | Item::JumpFalse(e) => e.at,
            Item::PreScriptCall(at) | Item::VoidCodepos(at) => *at,
            Item::Waittill(s) => s.at,
        }
    }

    fn expr(self) -> Done<Expr>
    {
        match self
        {
            Item::Expr(e) => Ok(e),
            _ => Err(Fault::bare("decompiler expected a value on the stack")),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Locs
{
    end: u32,
    cnt: Option<u32>,
    brk: Option<u32>,
    itr: Option<u32>,
    last: bool,
}

struct Decompiler<'a>
{
    spec: &'a Spec,
    decls: Vec<Decl>,
    params: Vec<String>,
    list: Vec<Stmt>,
    labels: FxMap<String, u32>,
    expr_labels: Vec<u32>,
    tern_labels: Vec<u32>,
    stack: Vec<Item>,
    in_waittill: bool,
    locs: Locs,
    iters: FxSet<u32>,
}

fn bug(what: &str) -> Fault
{
    Fault::bare(format!("decompiler bug, {what}"))
}

fn operand_str(inst: &Inst, at: usize) -> Done<&str>
{
    inst.data
        .get(at)
        .map(String::as_str)
        .ok_or_else(|| bug(&format!("{} lacks an operand", inst.op.name())))
}

fn operand_take(inst: &mut Inst, at: usize) -> Done<String>
{
    let op = inst.op;
    inst.data
        .get_mut(at)
        .map(std::mem::take)
        .ok_or_else(|| bug(&format!("{} lacks an operand", op.name())))
}

fn count(inst: &Inst, at: usize) -> Done<usize>
{
    operand_str(inst, at)?
        .parse()
        .map_err(|_| bug(&format!("{} has a bad count", inst.op.name())))
}

fn boxed(at: u32, kind: E) -> Box<Expr>
{
    Box::new(Expr::new(at, kind))
}

fn function_call(at: u32, mode: Mode, path: String, name: String, args: Vec<Expr>) -> Call
{
    Call {
        at,
        mode,
        kind: CallKind::Function { path, name, args },
    }
}

fn pointer_call(at: u32, mode: Mode, func: Expr, args: Vec<Expr>) -> Call
{
    Call {
        at,
        mode,
        kind: CallKind::Pointer {
            func: Box::new(func),
            args,
        },
    }
}

fn thread_mode(op: Op) -> Mode
{
    match op
    {
        Op::ScriptLocalChildThreadCall
        | Op::ScriptLocalMethodChildThreadCall
        | Op::ScriptFarChildThreadCall
        | Op::ScriptFarMethodChildThreadCall
        | Op::ScriptChildThreadCallPointer
        | Op::ScriptMethodChildThreadCallPointer => Mode::ChildThread,
        _ => Mode::Thread,
    }
}

fn binary_op(op: Op) -> Option<Bin>
{
    Some(match op
    {
        Op::bit_or => Bin::BitOr,
        Op::bit_ex_or => Bin::BitExOr,
        Op::bit_and => Bin::BitAnd,
        Op::equality => Bin::Eq,
        Op::inequality => Bin::Ne,
        Op::less => Bin::Lt,
        Op::greater => Bin::Gt,
        Op::less_equal => Bin::Le,
        Op::greater_equal => Bin::Ge,
        Op::shift_left => Bin::Shl,
        Op::shift_right => Bin::Shr,
        Op::plus => Bin::Add,
        Op::minus => Bin::Sub,
        Op::multiply => Bin::Mul,
        Op::divide => Bin::Div,
        Op::modulo => Bin::Mod,
        _ => return None,
    })
}

fn is_assign(e: &Expr) -> bool
{
    matches!(e.kind, E::Assign(..) | E::Increment(_) | E::Decrement(_))
}

fn assignment(stmt: Stmt) -> Done<(Expr, Expr)>
{
    match stmt.kind
    {
        S::Expr(Expr {
            kind: E::Assign(lvalue, rvalue),
            ..
        }) => Ok((*lvalue, *rvalue)),
        _ => Err(bug("expected an assignment")),
    }
}

fn jump_cond(stmt: &Stmt) -> Done<u32>
{
    match stmt.kind
    {
        S::JmpCond { to, .. } => Ok(to),
        _ => Err(bug("expected a conditional jump")),
    }
}

fn take_test(stmt: Stmt) -> Done<Expr>
{
    match stmt.kind
    {
        S::JmpCond { test, .. } | S::JmpSwitch { test, .. } => Ok(test),
        _ => Err(bug("expected a jump with a test")),
    }
}

fn past_short(text: String) -> String
{
    match text.parse::<i64>()
    {
        Ok(v) if v.unsigned_abs() < 65536 => match v < 0
        {
            true => (v - (1 << 32)).to_string(),
            false => (v + (1 << 32)).to_string(),
        },
        _ => text,
    }
}

fn nested(stm: &[Stmt], i: usize, j: usize, to: u32) -> bool
{
    stm.get(i + 1..j)
        .unwrap_or(&[])
        .iter()
        .any(|s| matches!(s.kind, S::JmpCond { to: inner, .. } if inner == to))
}

fn take(stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Vec<Stmt>
{
    let begin = begin.min(stm.len());
    let end = end.clamp(begin, stm.len());
    stm.drain(begin..end).collect()
}

fn at(stm: &[Stmt], index: usize) -> Done<&Stmt>
{
    stm.get(index).ok_or_else(|| bug("statement out of range"))
}

fn find_reference(stm: &[Stmt], begin: usize, end: usize, loc: u32) -> bool
{
    let end = end.min(stm.len());
    stm.get(begin.min(end)..end)
        .unwrap_or(&[])
        .iter()
        .any(|s| matches!(s.kind, S::JmpCond { to, .. } | S::Jmp(to) if to == loc))
}

fn else_ends_loop(stm: &[Stmt], j: usize, end: u32) -> bool
{
    let Some((last, tail)) = stm.get(j + 1..).and_then(|t| t.split_last())
    else
    {
        return false;
    };
    let Some(count) = removed(last)
    else
    {
        return false;
    };
    let mut made: i64 = 0;
    for stmt in tail
    {
        made += match &stmt.kind
        {
            S::Create(_) => 1,
            S::Remove(_) => -removed(stmt).unwrap_or(0),
            S::Expr(e) => creates(e),
            S::Waittill { args, .. } => args.iter().map(creates).sum(),
            S::JmpCond { to, .. } | S::Jmp(to) if *to == end => return false,
            S::JmpCond { .. } | S::Jmp(_) | S::Clear(_) => 0,
            S::While { .. } | S::DoWhile { .. } => 0,
            S::For { init, .. } => made_in(init),
            S::Foreach {
                array, key, index, body, ..
            } =>
            {
                let first = match &body.kind
                {
                    S::Comp(list) => list.first().map_or(0, made_in),
                    _ => 0,
                };
                creates(array) + creates(key) + creates(index) + first
            }
            S::Endon { .. } | S::Notify { .. } | S::Wait(_) | S::Waittillmatch { .. } | S::Waittillframeend | S::Waitframe => 0,
            _ => return false,
        };
    }
    made == count
}

fn removed(stmt: &Stmt) -> Option<i64>
{
    match &stmt.kind
    {
        S::Remove(count) => count.parse().ok(),
        _ => None,
    }
}

fn then_removes(stm: &[Stmt], i: usize, j: usize) -> bool
{
    let Some(jump) = stm.get(j)
    else
    {
        return false;
    };
    if j < i + 2 || !matches!(stm[j - 1].kind, S::Remove(_))
    {
        return false;
    }
    !find_reference(stm, i + 1, j - 1, jump.at)
}

fn made_in(stmt: &Stmt) -> i64
{
    match &stmt.kind
    {
        S::List(list) => list.iter().map(made_in).sum(),
        S::Create(_) => 1,
        S::Expr(e) => creates(e),
        _ => 0,
    }
}

fn creates(e: &Expr) -> i64
{
    match &e.kind
    {
        E::VarCreate { vars, .. } => 1 + vars.len() as i64,
        E::Assign(lvalue, _) => creates(lvalue),
        E::Array(obj, _) => creates(obj),
        E::Tuple { list, temp } => creates(temp) + list.iter().map(creates).sum::<i64>(),
        _ => 0,
    }
}

fn tuples(stm: &mut Vec<Stmt>)
{
    let mut i = 1;
    while i < stm.len()
    {
        if !matches!(stm[i].kind, S::Clear(_))
        {
            i += 1;
            continue;
        }
        let mut j = i - 1;
        let mut found = false;
        let mut done = false;
        while let S::Expr(Expr
        {
            kind: E::Assign(lvalue, rvalue),
            ..
        }) = &stm[j].kind
        {
            if done
            {
                found = matches!(lvalue.kind, E::VarCreate { .. } | E::VarAccess(_));
                break;
            }
            let E::Array(_, key) = &rvalue.kind
            else
            {
                break;
            };
            let E::Integer(value) = &key.kind
            else
            {
                break;
            };
            done = value == "0";
            match j.checked_sub(1)
            {
                Some(back) => j = back,
                None => break,
            }
        }
        if found
        {
            let entries: Vec<Stmt> = stm.drain(j + 1..i).collect();
            stm.remove(j + 1);
            let mut list = Vec::with_capacity(entries.len());
            for entry in entries
            {
                if let Ok((lvalue, _)) = assignment(entry)
                {
                    list.push(lvalue);
                }
            }
            let tuple_at = stm[j].at;
            if let S::Expr(Expr
            {
                kind: E::Assign(lvalue, _),
                ..
            }) = &mut stm[j].kind
            {
                let temp = std::mem::replace(lvalue, boxed(tuple_at, E::Empty));
                **lvalue = Expr::new(tuple_at, E::Tuple { list, temp });
            }
            i = j;
        }
        i += 1;
    }
}

impl Decompiler<'_>
{
    fn function(&mut self, func: &mut Func) -> Done<()>
    {
        self.expr_labels.clear();
        self.tern_labels.clear();
        self.in_waittill = false;
        self.labels.clear();
        self.labels.extend(func.labels.iter().map(|(at, name)| (name.clone(), *at)));
        self.locs = Locs::default();
        self.stack.clear();
        self.params.clear();
        self.list.clear();
        self.iters.clear();

        let labels = &func.labels;
        for inst in &mut func.insts
        {
            self.instruction(labels, inst)?;
        }
        if !self.stack.is_empty() && !self.spec.props.measured
        {
            return Err(Fault::bare("stack isn't empty at function end"));
        }

        let mut body = std::mem::take(&mut self.list);
        let end = body.pop().ok_or_else(|| bug("function without an end"))?;
        self.locs.last = true;
        self.locs.end = end.at;
        self.statements(&mut body)?;

        let mut function = Function {
            name: std::mem::take(&mut func.name),
            params: std::mem::take(&mut self.params),
            body,
        };
        self.process_function(&mut function);
        self.decls.push(Decl::Function(function));
        Ok(())
    }

    fn pop(&mut self) -> Done<Item>
    {
        self.stack.pop().ok_or_else(|| bug("stack underflow"))
    }

    fn pop_expr(&mut self) -> Done<Expr>
    {
        self.pop()?.expr()
    }

    fn push(&mut self, at: u32, kind: E)
    {
        self.stack.push(Item::Expr(Expr::new(at, kind)));
    }

    fn statement(&mut self, at: u32, kind: S)
    {
        self.list.push(Stmt::new(at, kind));
    }

    fn label(&self, inst: &Inst) -> Done<u32>
    {
        let name = operand_str(inst, 0)?;
        self.labels
            .get(name)
            .copied()
            .ok_or_else(|| bug(&format!("label {name} not found")))
    }

    fn args_to_call(&mut self, loc: &mut u32) -> Done<Vec<Expr>>
    {
        let mut args = Vec::new();
        loop
        {
            let item = self.pop()?;
            *loc = item.at();
            match item
            {
                Item::PreScriptCall(_) => return Ok(args),
                other => args.push(other.expr()?),
            }
        }
    }

    fn args_counted(&mut self, count: usize, loc: &mut u32) -> Done<Vec<Expr>>
    {
        let mut args = Vec::with_capacity(count);
        for _ in 0..count
        {
            let arg = self.pop_expr()?;
            *loc = arg.at;
            args.push(arg);
        }
        Ok(args)
    }

    fn push_call(&mut self, call: Call)
    {
        let at = call.at;
        self.push(at, E::Call(call));
    }

    fn push_method(&mut self, obj: Expr, call: Call)
    {
        let at = call.at;
        self.push(at, E::Method(Box::new(obj), call));
    }

    fn local(&self, index: &str) -> String
    {
        match self.spec.props.hash
        {
            true => index.to_string(),
            false =>
            {
                let mut s = String::with_capacity(4 + index.len());
                s.push_str("var_");
                s.push_str(index);
                s
            }
        }
    }

    fn param_at(&self, slot: usize) -> String
    {
        match self.params.len().checked_sub(1 + slot)
        {
            Some(index) => self.params[index].clone(),
            None => "<error>".to_string(),
        }
    }

    fn instruction(&mut self, labels: &FxMap<u32, String>, inst: &mut Inst) -> Done<()>
    {
        self.expressions(labels, inst)?;
        let at = inst.index;
        let op = inst.op;
        macro_rules! d {
            ($i:expr) => {
                operand_take(inst, $i)
            };
        }
        match op
        {
            Op::End => self.statement(at, S::Return(Expr::new(at, E::Empty))),
            Op::Return =>
            {
                let value = self.pop_expr()?;
                self.statement(value.at, S::Return(value));
            }
            Op::GetZero => self.push(at, E::Integer("0".to_string())),
            Op::GetInteger if self.spec.props.measured => self.push(at, E::Integer(past_short(d!(0)?))),
            Op::GetByte | Op::GetUnsignedShort | Op::GetUnsignedInt | Op::GetInteger | Op::GetInteger64 =>
            {
                self.push(at, E::Integer(d!(0)?))
            }
            Op::GetNegByte | Op::GetNegUnsignedShort | Op::GetNegUnsignedInt => self.push(at, E::Integer(format!("-{}", d!(0)?))),
            Op::GetFloat => self.push(at, E::Float(d!(0)?)),
            Op::GetVector =>
            {
                let (x, y, z) = (
                    boxed(at, E::Float(d!(0)?)),
                    boxed(at, E::Float(d!(1)?)),
                    boxed(at, E::Float(d!(2)?)),
                );
                self.push(at, E::Vector(x, y, z));
            }
            Op::GetString => self.push(at, E::Str(d!(0)?)),
            Op::GetIString => self.push(at, E::IStr(d!(0)?)),
            Op::GetUndefined => self.push(at, E::Undefined),
            Op::EmptyArray => self.push(at, E::EmptyArray),
            Op::GetLevel | Op::GetLevelObject => self.push(at, E::Level),
            Op::GetAnim | Op::GetAnimObject => self.push(at, E::Anim),
            Op::GetSelf | Op::GetSelfObject => self.push(at, E::SelfKw),
            Op::GetGame | Op::GetGameRef => self.push(at, E::Game),
            Op::GetAnimation =>
            {
                self.using_tree(d!(0)?);
                self.push(at, E::Animation(d!(1)?));
            }
            Op::GetAnimTree =>
            {
                self.using_tree(d!(0)?);
                self.push(at, E::Animtree);
            }
            Op::GetThisthread => self.push(at, E::ThisThread),
            Op::GetBuiltinFunction | Op::GetBuiltinMethod | Op::GetLocalFunction => self.push(
                at,
                E::Reference {
                    path: String::new(),
                    name: d!(0)?,
                },
            ),
            Op::GetFarFunction => self.push(
                at,
                E::Reference {
                    path: d!(0)?,
                    name: d!(1)?,
                },
            ),
            Op::CreateLocalVariable => match self.in_waittill
            {
                true => self.push(
                    at,
                    E::VarCreate {
                        index: d!(0)?,
                        vars: Vec::new(),
                    },
                ),
                false => self.statement(at, S::Create(d!(0)?)),
            },
            Op::RemoveLocalVariables => self.statement(at, S::Remove(d!(0)?)),
            Op::EvalLocalVariableCached0 => self.push(at, E::VarAccess("0".to_string())),
            Op::EvalLocalVariableCached1 => self.push(at, E::VarAccess("1".to_string())),
            Op::EvalLocalVariableCached2 => self.push(at, E::VarAccess("2".to_string())),
            Op::EvalLocalVariableCached3 => self.push(at, E::VarAccess("3".to_string())),
            Op::EvalLocalVariableCached4 => self.push(at, E::VarAccess("4".to_string())),
            Op::EvalLocalVariableCached5 => self.push(at, E::VarAccess("5".to_string())),
            Op::EvalLocalVariableCached | Op::EvalLocalVariableRefCached | Op::EvalLocalVariableObjectCached =>
            {
                self.push(at, E::VarAccess(d!(0)?))
            }
            Op::EvalLocalVariableRefCached0 => self.push(at, E::VarAccess("0".to_string())),
            Op::EvalLocalArrayCached | Op::EvalLocalArrayRefCached =>
            {
                let key = self.pop_expr()?;
                let obj = boxed(at, E::VarAccess(d!(0)?));
                self.push(key.at, E::Array(obj, Box::new(key)));
            }
            Op::EvalLocalArrayRefCached0 =>
            {
                let key = self.pop_expr()?;
                let obj = boxed(at, E::VarAccess("0".to_string()));
                self.push(key.at, E::Array(obj, Box::new(key)));
            }
            Op::EvalNewLocalArrayRefCached0 =>
            {
                let key = self.pop_expr()?;
                let obj = boxed(
                    at,
                    E::VarCreate {
                        index: d!(0)?,
                        vars: Vec::new(),
                    },
                );
                self.push(key.at, E::Array(obj, Box::new(key)));
            }
            Op::EvalArray | Op::EvalArrayRef =>
            {
                let obj = self.pop_expr()?;
                let key = self.pop_expr()?;
                self.push(key.at, E::Array(Box::new(obj), Box::new(key)));
            }
            Op::ClearArray =>
            {
                let obj = self.pop_expr()?;
                let key = self.pop_expr()?;
                let loc = key.at;
                let lvalue = boxed(loc, E::Array(Box::new(obj), Box::new(key)));
                let assign = Expr::new(loc, E::Assign(lvalue, boxed(loc, E::Undefined)));
                self.statement(loc, S::Expr(assign));
            }
            Op::AddArray =>
            {
                let value = self.pop_expr()?;
                let array = self.pop_expr()?;
                let kind = match array.kind
                {
                    E::EmptyArray => E::AddArray(vec![value]),
                    E::AddArray(mut list) =>
                    {
                        list.push(value);
                        E::AddArray(list)
                    }
                    _ => return Err(Fault::bare("unknown add array type (could be an array variable name?)")),
                };
                self.push(array.at, kind);
            }
            Op::PreScriptCall => self.stack.push(Item::PreScriptCall(at)),
            Op::ScriptLocalFunctionCall2 => self.push_call(function_call(at, Mode::Normal, String::new(), d!(0)?, Vec::new())),
            Op::ScriptLocalFunctionCall =>
            {
                let mut loc = at;
                let args = self.args_to_call(&mut loc)?;
                self.push_call(function_call(loc, Mode::Normal, String::new(), d!(0)?, args));
            }
            Op::ScriptLocalMethodCall =>
            {
                let obj = self.pop_expr()?;
                let mut loc = obj.at;
                let args = self.args_to_call(&mut loc)?;
                self.push_method(obj, function_call(loc, Mode::Normal, String::new(), d!(0)?, args));
            }
            Op::ScriptLocalThreadCall | Op::ScriptLocalChildThreadCall =>
            {
                let mut loc = at;
                let args = self.args_counted(count(inst, 1)?, &mut loc)?;
                self.push_call(function_call(loc, thread_mode(op), String::new(), d!(0)?, args));
            }
            Op::ScriptLocalMethodThreadCall | Op::ScriptLocalMethodChildThreadCall =>
            {
                let obj = self.pop_expr()?;
                let mut loc = obj.at;
                let args = self.args_counted(count(inst, 1)?, &mut loc)?;
                self.push_method(obj, function_call(loc, thread_mode(op), String::new(), d!(0)?, args));
            }
            Op::ScriptFarFunctionCall2 => self.push_call(function_call(at, Mode::Normal, d!(0)?, d!(1)?, Vec::new())),
            Op::ScriptFarFunctionCall =>
            {
                let mut loc = at;
                let args = self.args_to_call(&mut loc)?;
                self.push_call(function_call(loc, Mode::Normal, d!(0)?, d!(1)?, args));
            }
            Op::ScriptFarMethodCall =>
            {
                let obj = self.pop_expr()?;
                let mut loc = obj.at;
                let args = self.args_to_call(&mut loc)?;
                self.push_method(obj, function_call(loc, Mode::Normal, d!(0)?, d!(1)?, args));
            }
            Op::ScriptFarThreadCall | Op::ScriptFarChildThreadCall =>
            {
                let mut loc = at;
                let args = self.args_counted(count(inst, 2)?, &mut loc)?;
                self.push_call(function_call(loc, thread_mode(op), d!(0)?, d!(1)?, args));
            }
            Op::ScriptFarMethodThreadCall | Op::ScriptFarMethodChildThreadCall =>
            {
                let obj = self.pop_expr()?;
                let mut loc = obj.at;
                let args = self.args_counted(count(inst, 2)?, &mut loc)?;
                self.push_method(obj, function_call(loc, thread_mode(op), d!(0)?, d!(1)?, args));
            }
            Op::ScriptFunctionCallPointer =>
            {
                let func = self.pop_expr()?;
                let mut loc = at;
                let args = self.args_to_call(&mut loc)?;
                self.push_call(pointer_call(loc, Mode::Normal, func, args));
            }
            Op::ScriptMethodCallPointer =>
            {
                let func = self.pop_expr()?;
                let obj = self.pop_expr()?;
                let mut loc = at;
                let args = self.args_to_call(&mut loc)?;
                self.push_method(obj, pointer_call(loc, Mode::Normal, func, args));
            }
            Op::ScriptThreadCallPointer | Op::ScriptChildThreadCallPointer | Op::CallBuiltinPointer =>
            {
                let func = self.pop_expr()?;
                let mut loc = func.at;
                let args = self.args_counted(count(inst, 0)?, &mut loc)?;
                let mode = match op
                {
                    Op::CallBuiltinPointer => Mode::Builtin,
                    _ => thread_mode(op),
                };
                self.push_call(pointer_call(loc, mode, func, args));
            }
            Op::ScriptMethodThreadCallPointer | Op::ScriptMethodChildThreadCallPointer | Op::CallBuiltinMethodPointer =>
            {
                let func = self.pop_expr()?;
                let obj = self.pop_expr()?;
                let mut loc = obj.at;
                let args = self.args_counted(count(inst, 0)?, &mut loc)?;
                let mode = match op
                {
                    Op::CallBuiltinMethodPointer => Mode::Builtin,
                    _ => thread_mode(op),
                };
                self.push_method(obj, pointer_call(loc, mode, func, args));
            }
            Op::CallBuiltin0 => self.push_call(function_call(at, Mode::Builtin, String::new(), d!(0)?, Vec::new())),
            Op::CallBuiltin1 | Op::CallBuiltin2 | Op::CallBuiltin3 | Op::CallBuiltin4 | Op::CallBuiltin5 | Op::CallBuiltin =>
            {
                let argc = match op
                {
                    Op::CallBuiltin1 => 1,
                    Op::CallBuiltin2 => 2,
                    Op::CallBuiltin3 => 3,
                    Op::CallBuiltin4 => 4,
                    Op::CallBuiltin5 => 5,
                    _ => count(inst, 1)?,
                };
                let mut loc = at;
                let args = self.args_counted(argc, &mut loc)?;
                self.push_call(function_call(loc, Mode::Builtin, String::new(), d!(0)?, args));
            }
            Op::CallBuiltinMethod0 =>
            {
                let obj = self.pop_expr()?;
                let loc = obj.at;
                self.push_method(obj, function_call(loc, Mode::Builtin, String::new(), d!(0)?, Vec::new()));
            }
            Op::CallBuiltinMethod1
            | Op::CallBuiltinMethod2
            | Op::CallBuiltinMethod3
            | Op::CallBuiltinMethod4
            | Op::CallBuiltinMethod5
            | Op::CallBuiltinMethod =>
            {
                let obj = self.pop_expr()?;
                let (argc, mut loc) = match op
                {
                    Op::CallBuiltinMethod1 => (1, at),
                    Op::CallBuiltinMethod2 => (2, at),
                    Op::CallBuiltinMethod3 => (3, at),
                    Op::CallBuiltinMethod4 => (4, at),
                    Op::CallBuiltinMethod5 => (5, at),
                    _ => (count(inst, 1)?, obj.at),
                };
                let args = self.args_counted(argc, &mut loc)?;
                self.push_method(obj, function_call(loc, Mode::Builtin, String::new(), d!(0)?, args));
            }
            Op::DecTop =>
            {
                let exp = self.pop_expr()?;
                self.statement(exp.at, S::Expr(exp));
            }
            Op::inc =>
            {
                let lvalue = self.pop_expr()?;
                self.push(lvalue.at, E::Increment(Box::new(lvalue)));
            }
            Op::dec =>
            {
                let lvalue = self.pop_expr()?;
                self.push(lvalue.at, E::Decrement(Box::new(lvalue)));
            }
            op if binary_op(op).is_some() =>
            {
                let rvalue = self.pop_expr()?;
                let lvalue = self.pop_expr()?;
                let bin = binary_op(op).unwrap_or(Bin::Add);
                self.push(lvalue.at, E::Binary(bin, Box::new(lvalue), Box::new(rvalue)));
            }
            Op::wait =>
            {
                let exp = self.pop_expr()?;
                self.statement(exp.at, S::Wait(exp));
            }
            Op::waittillFrameEnd => self.statement(at, S::Waittillframeend),
            Op::waitframe => self.statement(at, S::Waitframe),
            Op::waittill =>
            {
                let obj = self.pop_expr()?;
                let event = self.pop_expr()?;
                let stmt = Stmt::new(
                    event.at,
                    S::Waittill {
                        obj,
                        event,
                        args: Vec::new(),
                    },
                );
                self.stack.push(Item::Waittill(Box::new(stmt)));
                self.in_waittill = true;
            }
            Op::waittillmatch =>
            {
                let obj = self.pop_expr()?;
                let event = self.pop_expr()?;
                let mut loc = event.at;
                let args = self.args_counted(count(inst, 0)?, &mut loc)?;
                self.statement(loc, S::Waittillmatch { obj, event, args });
            }
            Op::clearparams =>
            {
                if self.in_waittill
                {
                    let mut args = Vec::new();
                    loop
                    {
                        match self.pop()?
                        {
                            Item::Waittill(mut stmt) =>
                            {
                                args.reverse();
                                if let S::Waittill { args: held, .. } = &mut stmt.kind
                                {
                                    *held = args;
                                }
                                self.in_waittill = false;
                                self.list.push(*stmt);
                                break;
                            }
                            other => args.push(other.expr()?),
                        }
                    }
                }
            }
            Op::notify =>
            {
                let obj = self.pop_expr()?;
                let event = self.pop_expr()?;
                let mut args = Vec::new();
                let mut var = self.pop()?;
                let mut loc = var.at();
                while !matches!(var, Item::VoidCodepos(_))
                {
                    args.push(var.expr()?);
                    var = self.pop()?;
                    loc = var.at();
                }
                self.statement(loc, S::Notify { obj, event, args });
            }
            Op::endon =>
            {
                let obj = self.pop_expr()?;
                let event = self.pop_expr()?;
                self.statement(event.at, S::Endon { obj, event });
            }
            Op::voidCodepos => self.stack.push(Item::VoidCodepos(at)),
            Op::vector =>
            {
                let x = self.pop_expr()?;
                let y = self.pop_expr()?;
                let z = self.pop_expr()?;
                let x = match [&x, &y, &z].iter().all(|e| matches!(e.kind, E::Integer(_) | E::Float(_)))
                {
                    true => Expr::new(x.at, E::Paren(Box::new(x))),
                    false => x,
                };
                self.push(z.at, E::Vector(Box::new(x), Box::new(y), Box::new(z)));
            }
            Op::size =>
            {
                let lvalue = self.pop_expr()?;
                self.push(lvalue.at, E::Size(Box::new(lvalue)));
            }
            Op::EvalLevelFieldVariable | Op::EvalLevelFieldVariableRef => self.push(at, E::Field(boxed(at, E::Level), d!(0)?)),
            Op::EvalAnimFieldVariable | Op::EvalAnimFieldVariableRef => self.push(at, E::Field(boxed(at, E::Anim), d!(0)?)),
            Op::EvalSelfFieldVariable | Op::EvalSelfFieldVariableRef => self.push(at, E::Field(boxed(at, E::SelfKw), d!(0)?)),
            Op::EvalFieldVariable | Op::EvalFieldVariableRef =>
            {
                let obj = self.pop_expr()?;
                self.push(obj.at, E::Field(Box::new(obj), d!(0)?));
            }
            Op::ClearFieldVariable =>
            {
                let obj = self.pop_expr()?;
                let loc = obj.at;
                let field = boxed(loc, E::Field(Box::new(obj), d!(0)?));
                let assign = Expr::new(loc, E::Assign(field, boxed(loc, E::Undefined)));
                self.statement(loc, S::Expr(assign));
            }
            Op::SafeCreateVariableFieldCached =>
            {
                let name = self.local(&d!(0)?);
                self.params.push(name);
            }
            Op::SafeSetWaittillVariableFieldCached =>
            {
                let created = matches!(
                    self.stack.last(),
                    Some(Item::Expr(Expr {
                        kind: E::VarCreate { .. },
                        ..
                    }))
                );
                if !created
                {
                    self.push(at, E::VarAccess(d!(0)?));
                }
            }
            Op::SafeSetVariableFieldCached0 => self.params.push(self.param_at(0)),
            Op::SafeSetVariableFieldCached =>
            {
                let slot = d!(0)?.parse().map_err(|_| bug("a slot that is not a number"))?;
                self.params.push(self.param_at(slot));
            }
            Op::SetLevelFieldVariableField | Op::SetAnimFieldVariableField | Op::SetSelfFieldVariableField =>
            {
                let rvalue = self.pop_expr()?;
                let loc = rvalue.at;
                let obj = match op
                {
                    Op::SetLevelFieldVariableField => E::Level,
                    Op::SetAnimFieldVariableField => E::Anim,
                    _ => E::SelfKw,
                };
                let lvalue = boxed(loc, E::Field(boxed(loc, obj), d!(0)?));
                self.statement(loc, S::Expr(Expr::new(loc, E::Assign(lvalue, Box::new(rvalue)))));
            }
            Op::SetVariableField =>
            {
                let lvalue = self.pop_expr()?;
                match lvalue.kind
                {
                    E::Increment(_) | E::Decrement(_) => self.statement(lvalue.at, S::Expr(lvalue)),
                    _ =>
                    {
                        let rvalue = self.pop_expr()?;
                        let loc = rvalue.at;
                        self.statement(loc, S::Expr(Expr::new(loc, E::Assign(Box::new(lvalue), Box::new(rvalue)))));
                    }
                }
            }
            Op::SetLocalVariableFieldCached0 | Op::SetLocalVariableFieldCached =>
            {
                let index = match op
                {
                    Op::SetLocalVariableFieldCached0 => "0".to_string(),
                    _ => d!(0)?,
                };
                let lvalue = boxed(at, E::VarAccess(index));
                let rvalue = self.pop_expr()?;
                let loc = rvalue.at;
                self.statement(loc, S::Expr(Expr::new(loc, E::Assign(lvalue, Box::new(rvalue)))));
            }
            Op::SetNewLocalVariableFieldCached0 =>
            {
                let index = d!(0)?;
                let rvalue = self.pop_expr()?;
                let loc = rvalue.at;
                let vars = self.created_since(loc);
                let lvalue = boxed(at, E::VarCreate { index, vars });
                self.statement(loc, S::Expr(Expr::new(loc, E::Assign(lvalue, Box::new(rvalue)))));
            }
            Op::ClearLocalVariableFieldCached => self.statement(at, S::Clear(d!(0)?)),
            Op::ClearLocalVariableFieldCached0 => self.statement(at, S::Clear("0".to_string())),
            Op::BoolNot | Op::BoolNotAfterAnd =>
            {
                let value = self.pop_expr()?;
                self.push(value.at, E::Not(Box::new(value)));
            }
            Op::BoolComplement =>
            {
                let value = self.pop_expr()?;
                self.push(value.at, E::Complement(Box::new(value)));
            }
            Op::switch =>
            {
                let test = self.pop_expr()?;
                let to = self.label(inst)?;
                self.statement(test.at, S::JmpSwitch { test, to });
            }
            Op::endswitch => self.statement(at, S::JmpEndswitch(std::mem::take(&mut inst.data))),
            Op::jump =>
            {
                let to = self.label(inst)?;
                self.statement(at, S::Jmp(to));
                if !self.stack.is_empty()
                {
                    self.tern_labels.push(to);
                }
            }
            Op::jumpback =>
            {
                let to = self.label(inst)?;
                self.statement(at, S::JmpBack(to));
            }
            Op::JumpOnTrue =>
            {
                let value = self.pop_expr()?;
                let loc = value.at;
                let to = self.label(inst)?;
                self.statement(
                    loc,
                    S::JmpCond {
                        test: Expr::new(loc, E::Not(Box::new(value))),
                        to,
                    },
                );
            }
            Op::JumpOnFalse =>
            {
                let test = self.pop_expr()?;
                let to = self.label(inst)?;
                self.statement(test.at, S::JmpCond { test, to });
            }
            Op::JumpOnTrueExpr | Op::JumpOnFalseExpr =>
            {
                let test = self.pop_expr()?;
                let to = self.label(inst)?;
                self.stack.push(match op
                {
                    Op::JumpOnTrueExpr => Item::JumpTrue(test),
                    _ => Item::JumpFalse(test),
                });
                self.expr_labels.push(to);
            }
            Op::FormalParams =>
            {
                for i in 1..=count(inst, 0)?
                {
                    let name = self.local(&d!(i)?);
                    self.params.push(name);
                }
            }
            Op::IsDefined =>
            {
                let value = self.pop_expr()?;
                self.push(value.at, E::IsDefined(Box::new(value)));
            }
            Op::IsTrue =>
            {
                let value = self.pop_expr()?;
                self.push(value.at, E::IsTrue(Box::new(value)));
            }
            Op::GetStatHash => self.push(at, E::Str(format!("stat_{}", d!(0)?))),
            Op::GetUnkxHash => self.push(at, E::Str(format!("hunk_{}", d!(0)?))),
            Op::GetEnumHash => self.push(at, E::Str(format!("enum_{}", d!(0)?))),
            Op::GetDvarHash => self.push(at, E::Str(format!("dvar_{}", d!(0)?))),
            Op::waittillmatch2 | Op::checkclearparams | Op::CastFieldObject | Op::CastBool => {}
            op => return Err(Fault::bare(format!("unhandled opcode {}", op.name()))),
        }
        Ok(())
    }

    fn using_tree(&mut self, tree: String)
    {
        if !tree.is_empty()
        {
            self.decls.push(Decl::UsingTree(tree));
        }
    }

    fn created_since(&mut self, loc: u32) -> Vec<String>
    {
        let mut vars = Vec::new();
        while let Some(Stmt
        {
            at,
            kind: S::Create(index),
        }) = self.list.last()
        {
            if loc >= *at
            {
                break;
            }
            vars.push(index.clone());
            self.list.pop();
        }
        vars.reverse();
        vars
    }

    fn expressions(&mut self, labels: &FxMap<u32, String>, inst: &Inst) -> Done<()>
    {
        if self.expr_labels.is_empty() && self.tern_labels.is_empty()
        {
            return Ok(());
        }
        let here = inst.index;
        if !labels.contains_key(&here)
        {
            return Ok(());
        }
        for i in 0..self.expr_labels.len()
        {
            if self.expr_labels[i] != here
            {
                continue;
            }
            let rvalue = self.pop_expr()?;
            let (op, lvalue) = match self.pop()?
            {
                Item::JumpTrue(test) => (Bin::Or, test),
                Item::JumpFalse(test) => (Bin::And, test),
                _ => return Err(Fault::bare("invalid conditional expression")),
            };
            self.push(lvalue.at, E::Binary(op, Box::new(lvalue), Box::new(rvalue)));
        }
        for i in 0..self.tern_labels.len()
        {
            if self.tern_labels[i] != here
            {
                continue;
            }
            let rvalue = self.pop_expr()?;
            let lvalue = self.pop_expr()?;
            self.list.pop();
            let stmt = self.list.pop().ok_or_else(|| Fault::bare("invalid ternary expression"))?;
            match stmt.kind
            {
                S::JmpCond { test, .. } => self.push(stmt.at, E::Ternary(Box::new(test), Box::new(lvalue), Box::new(rvalue))),
                _ => return Err(Fault::bare("invalid ternary expression")),
            }
        }
        Ok(())
    }

    fn statements(&mut self, stm: &mut Vec<Stmt>) -> Done<()>
    {
        self.loops(stm)?;
        self.switches(stm)?;
        self.ifelses(stm)?;
        self.aborts(stm);
        tuples(stm);
        Ok(())
    }

    fn find(&self, stm: &[Stmt], loc: u32) -> Done<usize>
    {
        match stm.iter().position(|s| s.at == loc)
        {
            Some(index) => Ok(index),
            None if loc == self.locs.end => Ok(stm.len()),
            None => Err(Fault::bare(format!("location 'loc_{loc:X}' not found"))),
        }
    }

    fn loops(&mut self, stm: &mut Vec<Stmt>) -> Done<()>
    {
        let mut i = stm.len();
        while i > 0
        {
            i -= 1;
            let S::JmpBack(back) = stm[i].kind
            else
            {
                continue;
            };
            let break_loc = match stm.get(i + 1)
            {
                Some(next) => next.at,
                None => self.locs.end,
            };
            let start = self.find(stm, back)?;
            if i > 0
                && let S::JmpCond { to, .. } = stm[i - 1].kind
            {
                if i - 1 == start
                {
                    self.decompile_while(stm, start, i)?;
                    i = stm.len();
                    continue;
                }
                if start < i - 1 && i < self.find(stm, to)?
                {
                    self.dowhile(stm, i - 1, i)?;
                    i = stm.len();
                    continue;
                }
            }
            match &at(stm, start)?.kind
            {
                _ if i == start => self.infinite(stm, start, i)?,
                S::JmpCond { to, .. } if *to == break_loc => self.decompile_loop(stm, start, i)?,
                _ => self.infinite(stm, start, i)?,
            }
            i = stm.len();
        }
        Ok(())
    }

    fn switches(&mut self, stm: &mut Vec<Stmt>) -> Done<()>
    {
        let mut i = 0;
        while i < stm.len()
        {
            if let S::JmpSwitch { to, .. } = stm[i].kind
            {
                let end = self.find(stm, to)?;
                self.switch(stm, i, end)?;
            }
            i += 1;
        }
        Ok(())
    }

    fn ifelses(&mut self, stm: &mut Vec<Stmt>) -> Done<()>
    {
        let mut i = 0;
        while i < stm.len()
        {
            let S::JmpCond { to, .. } = stm[i].kind
            else
            {
                i += 1;
                continue;
            };
            let j = self
                .find(stm, to)?
                .checked_sub(1)
                .ok_or_else(|| bug("jump to the start of a block"))?;
            let last_loc = self.locs.end;
            match &at(stm, j)?.kind
            {
                S::Jmp(jump) if self.spec.props.measured && (nested(stm, i, j, to) || self.leaves(stm, *jump)) =>
                {
                    self.decompile_if(stm, i, j)?;
                }
                S::Jmp(jump) =>
                {
                    let jump = *jump;
                    let span = j.wrapping_sub(i);
                    if Some(jump) == self.locs.cnt
                    {
                        let before = j.checked_sub(1).and_then(|k| stm.get(k)).map(|s| &s.kind);
                        match before
                        {
                            Some(S::Return(_)) if span > 1 => self.ifelse(stm, i, j)?,
                            Some(S::Jmp(prev)) if span > 1 =>
                            {
                                let prev = Some(*prev);
                                if prev == self.locs.brk
                                {
                                    self.ifelse(stm, i, j)?;
                                }
                                else if prev == self.locs.cnt
                                {
                                    let ended = j.checked_sub(2).and_then(|k| stm.get(k)).map(|s| &s.kind);
                                    match ended
                                    {
                                        Some(S::Jmp(_) | S::Return(_)) if span > 2 => self.decompile_if(stm, i, j)?,
                                        _ => self.ifelse(stm, i, j)?,
                                    }
                                }
                                else
                                {
                                    self.decompile_if(stm, i, j)?;
                                }
                            }
                            _ if jump == self.locs.end && (then_removes(stm, i, j) || else_ends_loop(stm, j, self.locs.end)) =>
                            {
                                self.ifelse(stm, i, j)?
                            }
                            _ => self.decompile_if(stm, i, j)?,
                        }
                    }
                    else if Some(jump) == self.locs.brk
                    {
                        self.decompile_if(stm, i, j)?;
                    }
                    else if jump == to && find_reference(stm, i + 1, j, to)
                    {
                        self.decompile_if(stm, i, j)?;
                    }
                    else
                    {
                        self.ifelse(stm, i, j)?;
                        if jump == last_loc && self.locs.last
                        {
                            unlast(stm, i);
                        }
                    }
                }
                S::Return(value) if matches!(value.kind, E::Empty) =>
                {
                    if to != self.locs.end
                    {
                        let after = at(stm, j + 1)?.at;
                        if find_reference(stm, i + 1, j, after)
                        {
                            self.decompile_if(stm, i, j)?;
                            i += 1;
                            continue;
                        }
                    }
                    let last_returns = matches!(stm.last().map(|s| &s.kind), Some(S::Return(value)) if matches!(value.kind, E::Empty));
                    let one = j.wrapping_sub(i) == 1 && !(to == self.locs.end && self.locs.last);
                    let scoped = self.locs.brk.is_some() || self.locs.cnt.is_some();
                    if self.spec.props.measured && !scoped && self.locs.last && j + 1 == stm.len()
                    {
                        self.if_last(stm, i, j)?;
                    }
                    else if scoped || one || !last_returns
                    {
                        self.decompile_if(stm, i, j)?;
                    }
                    else if find_reference(stm, j, stm.len(), last_loc) || !self.locs.last
                    {
                        self.decompile_if(stm, i, j)?;
                    }
                    else
                    {
                        self.ifelse_end(stm, i, j)?;
                    }
                }
                _ =>
                {
                    self.decompile_if(stm, i, j)?;
                    if to == last_loc && self.locs.last
                    {
                        unlast(stm, i);
                    }
                }
            }
            i += 1;
        }
        Ok(())
    }

    fn aborts(&mut self, stm: &mut [Stmt])
    {
        for s in stm.iter_mut()
        {
            if let S::Jmp(to) = s.kind
            {
                if Some(to) == self.locs.brk
                {
                    s.kind = S::Break;
                }
                else if Some(to) == self.locs.cnt
                {
                    s.kind = S::Continue;
                }
                else if Some(to) == self.locs.itr
                {
                    s.kind = S::Continue;
                    self.iters.insert(to);
                }
            }
        }
    }

    fn leaves(&self, stm: &[Stmt], to: u32) -> bool
    {
        to != self.locs.end && stm.iter().all(|s| s.at != to)
    }

    fn decompile_if(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = jump_cond(at(stm, begin)?)?;
        let head = stm.remove(begin);
        let loc = head.at;
        let test = take_test(head)?;
        let mut body = take(stm, begin, end);
        self.statements(&mut body)?;
        self.locs = save;
        let body = Box::new(Stmt::new(loc, S::Comp(body)));
        stm.insert(begin, Stmt::new(loc, S::If { test, body }));
        Ok(())
    }

    fn if_last(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = true;
        self.locs.end = at(stm, end)?.at;
        let head = stm.remove(begin);
        let loc = head.at;
        let test = take_test(head)?;
        let mut body = take(stm, begin, end - 1);
        if begin < stm.len()
        {
            stm.remove(begin);
        }
        self.statements(&mut body)?;
        self.locs = save;
        let body = Box::new(Stmt::new(loc, S::Comp(body)));
        stm.insert(begin, Stmt::new(loc, S::If { test, body }));
        Ok(())
    }

    fn ifelse(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = at(stm, end)?.at;
        let head = stm.remove(begin);
        let loc = head.at;
        let test = take_test(head)?;
        let mut then = take(stm, begin, end - 1);
        self.statements(&mut then)?;
        self.locs = save;

        let S::Jmp(end_loc) = at(stm, begin)?.kind
        else
        {
            return Err(bug("an else without its jump"));
        };
        stm.remove(begin);
        let end = self.find(stm, end_loc)?;
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = end_loc;
        let mut other = take(stm, begin, end);
        self.statements(&mut other)?;
        self.locs = save;
        let then = Box::new(Stmt::new(loc, S::Comp(then)));
        let other = Box::new(Stmt::new(loc, S::Comp(other)));
        stm.insert(begin, Stmt::new(loc, S::IfElse { test, then, other }));
        Ok(())
    }

    fn ifelse_end(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = true;
        let to = jump_cond(at(stm, begin)?)?;
        let ret = self
            .find(stm, to)?
            .checked_sub(1)
            .ok_or_else(|| bug("jump to the start of a block"))?;
        self.locs.end = at(stm, ret)?.at;
        let head = stm.remove(begin);
        let loc = head.at;
        let test = take_test(head)?;
        let mut then = take(stm, begin, end - 1);
        if begin < stm.len()
        {
            stm.remove(begin);
        }
        self.statements(&mut then)?;
        self.locs = save;
        let then = Box::new(Stmt::new(loc, S::Comp(then)));

        if begin == stm.len()
        {
            stm.insert(begin, Stmt::new(loc, S::If { test, body: then }));
            return Ok(());
        }
        let end = stm.len() - 1;
        let save = self.locs;
        self.locs.last = true;
        self.locs.end = stm[end].at;
        let mut other = take(stm, begin, end);
        stm.remove(begin);
        self.statements(&mut other)?;
        self.locs = save;
        let other = Box::new(Stmt::new(loc, S::Comp(other)));
        stm.insert(begin, Stmt::new(loc, S::IfElse { test, then, other }));
        Ok(())
    }

    fn infinite(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.brk = Some(match stm.get(end + 1)
        {
            Some(next) => next.at,
            None => self.locs.end,
        });
        self.locs.end = at(stm, end)?.at;
        self.locs.cnt = Some(self.locs.end);
        self.locs.itr = match end
            .checked_sub(1)
            .filter(|_| end > begin && self.spec.props.measured)
            .map(|last| &stm[last])
        {
            Some(last) if matches!(last.kind, S::Wait(_) | S::Waitframe | S::Expr(_)) => Some(last.at),
            _ => None,
        };
        let loc = at(stm, begin)?.at;
        stm.remove(end);
        let mut body = take(stm, begin, end);
        self.statements(&mut body)?;
        let mut iter = Stmt::new(loc, S::Empty);
        if let Some(itr) = self.locs.itr
            && self.iters.remove(&itr)
        {
            match body.pop()
            {
                Some(last) if last.at == itr => iter = last,
                _ =>
                {
                    return Err(Fault::bare(format!(
                        "continue to 'loc_{itr:X}', which is not the last statement of its loop"
                    )));
                }
            }
        }
        self.locs = save;
        let kind = S::For {
            init: Box::new(Stmt::new(loc, S::Empty)),
            test: Expr::new(loc, E::Empty),
            iter: Box::new(iter),
            body: Box::new(Stmt::new(loc, S::Comp(body))),
        };
        stm.insert(begin, Stmt::new(loc, kind));
        Ok(())
    }

    fn decompile_loop(&mut self, stm: &mut Vec<Stmt>, start: usize, end: usize) -> Done<()>
    {
        let last = &at(stm, end.wrapping_sub(1))?.kind;
        if let S::Expr(value) = last
        {
            if let E::Assign(_, rvalue) = &value.kind
                && let E::Call(Call
                {
                    kind: CallKind::Function { name, .. },
                    ..
                }) = &rvalue.kind
                && name.eq_ignore_ascii_case("getnextarraykey")
                && !find_reference(stm, 0, start, stm[start].at)
            {
                return self.foreach(stm, start, end);
            }
            if start > 0 && is_assign(value)
            {
                let mut index = 1;
                while matches!(stm[start - index].kind, S::Create(_)) && start - index > 0
                {
                    index += 1;
                }
                if let S::Expr(init) = &stm[start - index].kind
                    && is_assign(init)
                {
                    let step = stm[end].at;
                    let after_init = stm[start - index + 1].at;
                    if find_reference(stm, start, end, step)
                    {
                        return self.decompile_while(stm, start, end);
                    }
                    if find_reference(stm, 0, start, after_init) || self.case_lands(stm, after_init)
                    {
                        return self.decompile_while(stm, start, end);
                    }
                    return self.decompile_for(stm, start, end);
                }
            }
        }
        self.decompile_while(stm, start, end)
    }

    fn decompile_while(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = at(stm, end)?.at;
        self.locs.cnt = Some(self.locs.end);
        self.locs.itr = None;
        self.locs.brk = Some(jump_cond(at(stm, begin)?)?);
        let head = stm.remove(begin);
        let loc = head.at;
        let test = take_test(head)?;
        let end = end - 1;
        stm.remove(end);
        let mut body = take(stm, begin, end);
        self.statements(&mut body)?;
        self.locs = save;
        let body = Box::new(Stmt::new(loc, S::Comp(body)));
        stm.insert(begin, Stmt::new(loc, S::While { test, body }));
        Ok(())
    }

    fn dowhile(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = at(stm, begin)?.at;
        self.locs.cnt = Some(self.locs.end);
        self.locs.itr = None;
        self.locs.brk = Some(jump_cond(at(stm, begin)?)?);
        let S::JmpBack(back) = at(stm, end)?.kind
        else
        {
            return Err(bug("a do without its jump back"));
        };
        let start = self.find(stm, back)?;
        if start >= begin
        {
            return Err(bug("a do whose jump back lands after its condition"));
        }
        let loc = stm[start].at;
        let test = take_test(stm.remove(begin))?;
        stm.remove(begin);
        let mut body = take(stm, start, begin);
        self.statements(&mut body)?;
        self.locs = save;
        let body = Box::new(Stmt::new(loc, S::Comp(body)));
        stm.insert(start, Stmt::new(loc, S::DoWhile { test, body }));
        Ok(())
    }

    fn decompile_for(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = at(stm, end - 1)?.at;
        self.locs.cnt = Some(self.locs.end);
        self.locs.itr = None;
        self.locs.brk = Some(jump_cond(at(stm, begin)?)?);
        let mut begin = begin - 1;
        while matches!(stm[begin].kind, S::Create(_))
        {
            begin = begin.checked_sub(1).ok_or_else(|| bug("a for without its first part"))?;
        }
        let loc = stm[begin].at;
        let mut init = Vec::new();
        while !matches!(at(stm, begin)?.kind, S::JmpCond { .. })
        {
            init.push(stm.remove(begin));
        }
        let test = take_test(stm.remove(begin))?;
        let end = end
            .checked_sub(2 + init.len())
            .filter(|e| *e + 1 < stm.len() && *e >= begin)
            .ok_or_else(|| bug("a for without its step"))?;
        let iter = stm.remove(end);
        stm.remove(end);
        let mut body = take(stm, begin, end);
        self.statements(&mut body)?;
        self.locs = save;
        let kind = S::For {
            init: Box::new(Stmt::new(loc, S::List(init))),
            test,
            iter: Box::new(Stmt::new(loc, S::List(vec![iter]))),
            body: Box::new(Stmt::new(loc, S::Comp(body))),
        };
        stm.insert(begin, Stmt::new(loc, kind));
        Ok(())
    }

    fn foreach(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let save = self.locs;
        self.locs.last = false;
        self.locs.end = at(stm, end - 1)?.at;
        self.locs.cnt = Some(self.locs.end);
        self.locs.itr = None;
        self.locs.brk = Some(jump_cond(at(stm, begin)?)?);
        let short = || bug("a foreach without its parts");
        let mut begin = begin.checked_sub(1).ok_or_else(short)?;
        while matches!(stm[begin].kind, S::Create(_))
        {
            begin = begin.checked_sub(1).ok_or_else(short)?;
        }
        let use_index = self.spec.props.foreach
            && matches!(&stm[begin].kind, S::Expr(Expr { kind: E::Assign(_, rvalue), .. }) if matches!(rvalue.kind, E::Undefined));
        if use_index
        {
            begin = begin.checked_sub(1).ok_or_else(short)?;
        }
        begin = begin.checked_sub(1).ok_or_else(short)?;
        let loc = stm[begin].at;

        let (array, container) = assignment(stm.remove(begin))?;
        let (key, _) = assignment(stm.remove(begin))?;
        let index = match use_index
        {
            true => assignment(stm.remove(begin))?.0,
            false => Expr::new(loc, E::Empty),
        };
        let mut init = Vec::new();
        while !matches!(at(stm, begin)?.kind, S::JmpCond { .. })
        {
            init.push(stm.remove(begin));
        }
        stm.remove(begin);
        let (value, _) = assignment(stm.remove(begin))?;
        if use_index
        {
            stm.remove(begin);
        }
        let parts = if use_index { 7 } else { 5 };
        let end = end
            .checked_sub(parts + init.len())
            .filter(|e| *e + 1 < stm.len() && *e >= begin)
            .ok_or_else(short)?;
        stm.remove(end);
        stm.remove(end);

        let mut use_key = true;
        if matches!(stm.get(end).map(|s| &s.kind), Some(S::Clear(_)))
        {
            stm.remove(end);
        }
        if matches!(stm.get(end).map(|s| &s.kind), Some(S::Clear(_)))
        {
            stm.remove(end);
            use_key = false;
        }

        let mut body = take(stm, begin, end);
        self.statements(&mut body)?;
        self.locs = save;
        body.insert(0, Stmt::new(loc, S::List(init)));
        let use_key = match self.spec.props.foreach
        {
            true => use_index,
            false => use_key,
        };
        let kind = S::Foreach {
            container,
            value,
            index,
            array,
            key,
            body: Box::new(Stmt::new(loc, S::Comp(body))),
            use_key,
        };
        stm.insert(begin, Stmt::new(loc, kind));
        Ok(())
    }

    fn switch(&mut self, stm: &mut Vec<Stmt>, begin: usize, end: usize) -> Done<()>
    {
        let S::JmpEndswitch(data) = &at(stm, end)?.kind
        else
        {
            return Err(bug("a switch without its table"));
        };
        let data = data.clone();
        let total: usize = data
            .first()
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| bug("a switch table without a count"))?;
        let mut end = end;
        if total > 0
        {
            let iw9 = self.spec.engine == Engine::Iw9;
            let typed = iw9 || self.spec.props.measured;
            let field = |i: usize| data.get(i).map(String::as_str).ok_or_else(|| bug("a switch table cut short"));
            let mut kind = data.last().map(String::as_str).unwrap_or("0").to_string();
            let mut index = 1;
            for _ in 0..total
            {
                match field(index)?
                {
                    "case" =>
                    {
                        let (value, label) = match typed
                        {
                            true =>
                            {
                                kind = field(index + 1)?.to_string();
                                (field(index + 2)?, field(index + 3)?)
                            }
                            false => (field(index + 1)?, field(index + 2)?),
                        };
                        let mut j = self.find(stm, self.label_at(label)?)?;
                        let loc = at(stm, j)?.at;
                        let value = match kind.as_str()
                        {
                            "1" => Expr::new(loc, E::Integer(case_integer(iw9, value))),
                            _ => Expr::new(loc, E::Str(value.to_string())),
                        };
                        while matches!(stm.get(j).map(|s| &s.kind), Some(S::Case { .. }))
                        {
                            j += 1;
                        }
                        stm.insert(j, Stmt::new(loc, S::Case { value, body: Vec::new() }));
                        index += if typed { 4 } else { 3 };
                    }
                    "default" =>
                    {
                        let mut j = self.find(stm, self.label_at(field(index + 1)?)?)?;
                        let loc = at(stm, j)?.at;
                        while matches!(stm.get(j).map(|s| &s.kind), Some(S::Case { .. }))
                        {
                            j += 1;
                        }
                        stm.insert(j, Stmt::new(loc, S::Default { body: Vec::new() }));
                        index += 2;
                    }
                    _ => return Err(Fault::bare("malformed endswitch statement")),
                }
            }
            end += total;
        }

        let S::JmpSwitch { to, .. } = at(stm, begin)?.kind
        else
        {
            return Err(bug("a switch without its jump"));
        };
        let block_end = match self.spec.props.measured && self.find(stm, to)? != end
        {
            true => at(stm, end)?.at + 1,
            false => to,
        };
        let save = self.locs;
        self.locs.last = false;
        self.locs.brk = Some(match stm.get(end + 1)
        {
            Some(next) => next.at,
            None => self.locs.end,
        });
        self.locs.end = block_end;
        let head = stm.remove(begin);
        let loc = head.at;
        let test = take_test(head)?;
        let end = end - 1;
        if end < stm.len()
        {
            stm.remove(end);
        }
        let mut flat = take(stm, begin, end);
        self.statements(&mut flat)?;
        self.locs = save;

        let mut body: Vec<Stmt> = Vec::new();
        for entry in flat
        {
            match (&entry.kind, body.last_mut())
            {
                (S::Case { .. } | S::Default { .. }, _) => body.push(entry),
                (
                    _,
                    Some(Stmt {
                        kind: S::Case { body: list, .. } | S::Default { body: list },
                        ..
                    }),
                ) => list.push(entry),
                _ => return Err(Fault::bare("missing case or default before stmt inside a switch")),
            }
        }
        stm.insert(begin, Stmt::new(loc, S::Switch { test, body }));
        Ok(())
    }

    fn case_lands(&self, stm: &[Stmt], loc: u32) -> bool
    {
        stm.iter().any(|s| match &s.kind
        {
            S::JmpEndswitch(data) => data.iter().any(|d| self.labels.get(d) == Some(&loc)),
            _ => false,
        })
    }

    fn label_at(&self, name: &str) -> Done<u32>
    {
        self.labels
            .get(name)
            .copied()
            .ok_or_else(|| bug(&format!("label {name} not found")))
    }

    fn process_function(&self, func: &mut Function)
    {
        let mut scp = Scope::default();
        for name in &func.params
        {
            if scp.find(0, name).is_some()
            {
                continue;
            }
            scp.vars.push(Var {
                name: name.clone(),
                create: scp.create_count as u8,
                init: true,
            });
            scp.create_count += 1;
        }
        self.process_list(&mut func.body, &mut scp);
    }

    fn process_list(&self, list: &mut Vec<Stmt>, scp: &mut Scope)
    {
        for stmt in list.iter_mut()
        {
            self.process_stmt(stmt, scp);
        }
        list.retain(|s| !matches!(s.kind, S::Create(_) | S::Remove(_)));
    }

    fn process_stmt(&self, stmt: &mut Stmt, scp: &mut Scope)
    {
        match &mut stmt.kind
        {
            S::List(list) | S::Comp(list) => self.process_list(list, scp),
            S::Expr(e) => self.process_stmt_expr(e, scp),
            S::Endon { obj, event } =>
            {
                self.process_expr(event, scp);
                self.process_expr(obj, scp);
            }
            S::Notify { obj, event, args } | S::Waittillmatch { obj, event, args } =>
            {
                self.process_args(args, scp);
                self.process_expr(event, scp);
                self.process_expr(obj, scp);
            }
            S::Wait(time) => self.process_expr(time, scp),
            S::Waittill { obj, event, args } =>
            {
                self.process_expr(event, scp);
                self.process_expr(obj, scp);
                for arg in args
                {
                    self.process_expr(arg, scp);
                }
            }
            S::If { test, body } =>
            {
                let mut then = Scope::default();
                self.process_expr(test, scp);
                transfer_dec(scp, &mut then);
                self.process_stmt(body, &mut then);
                unbrace(body, Stmt::is_special);
            }
            S::IfElse { test, then, other } => self.process_ifelse(test, then, other, scp),
            S::While { test, body } | S::DoWhile { test, body } =>
            {
                let mut inner = Scope::default();
                self.process_expr(test, scp);
                transfer_dec(scp, &mut inner);
                self.process_stmt(body, &mut inner);
                if matches!(test.kind, E::Empty)
                {
                    append_dec(scp, &inner);
                }
                unbrace(body, Stmt::is_special);
            }
            S::For { init, test, iter, body } =>
            {
                let mut inner = Scope::default();
                self.process_stmt(init, scp);
                flatten(init);
                transfer_dec(scp, &mut inner);
                self.process_expr(test, scp);
                self.process_stmt(body, &mut inner);
                self.process_stmt(iter, scp);
                flatten(iter);
                if matches!(test.kind, E::Empty)
                {
                    append_dec(scp, &inner);
                }
                unbrace(body, Stmt::is_special);
            }
            S::Foreach {
                container,
                value,
                index,
                array,
                key,
                body,
                use_key,
            } =>
            {
                let mut inner = Scope::default();
                self.process_expr(container, scp);
                self.process_expr(array, scp);
                self.process_expr(key, scp);
                if self.spec.props.foreach && *use_key
                {
                    self.process_expr(index, scp);
                }
                if let S::Comp(list) = &mut body.kind
                    && !list.is_empty()
                {
                    let mut init = list.remove(0);
                    self.process_stmt(&mut init, scp);
                }
                transfer_dec(scp, &mut inner);
                self.process_expr(value, &mut inner);
                self.process_stmt(body, &mut inner);
                unbrace(body, Stmt::is_special);
            }
            S::Switch { test, body } =>
            {
                self.process_expr(test, scp);
                let mut breaks: Vec<Scope> = Vec::new();
                let mut default = false;
                let mut falls_out = false;
                for entry in body.iter_mut()
                {
                    let (list, is_default) = match &mut entry.kind
                    {
                        S::Case { body, .. } => (body, false),
                        S::Default { body } => (body, true),
                        _ => continue,
                    };
                    let mut inner = Scope::default();
                    transfer_dec(scp, &mut inner);
                    self.process_list(list, &mut inner);
                    default |= is_default;
                    let runs_off = is_default && inner.abort == Abort::None;
                    falls_out |= runs_off;
                    if inner.abort == Abort::Break || (runs_off && self.spec.props.measured)
                    {
                        breaks.push(inner);
                    }
                }
                if default && (!falls_out || self.spec.props.measured)
                {
                    append(scp, &breaks.iter().collect::<Vec<_>>());
                }
            }
            S::Break => ended(scp, Abort::Break),
            S::Continue => ended(scp, Abort::Continue),
            S::Return(value) =>
            {
                ended(scp, Abort::Return);
                if !matches!(value.kind, E::Empty)
                {
                    self.process_expr(value, scp);
                }
            }
            S::Create(index) =>
            {
                let name = self.local(index);
                scp.vars.push(Var {
                    name,
                    create: scp.create_count as u8,
                    init: true,
                });
                scp.create_count += 1;
            }
            S::Remove(index) =>
            {
                let removed = index.parse::<i32>().unwrap_or(0);
                scp.public_count = (scp.vars.len() as u32).wrapping_sub(removed as u32);
            }
            _ => {}
        }
    }

    fn process_ifelse(&self, test: &mut Expr, then: &mut Box<Stmt>, other: &mut Box<Stmt>, scp: &mut Scope)
    {
        let mut scp_then = Scope::default();
        let mut scp_else = Scope::default();
        self.process_expr(test, scp);
        transfer_dec(scp, &mut scp_then);
        self.process_stmt(then, &mut scp_then);
        let mut abort = scp_then.abort;
        let keep_then = abort == Abort::None;
        transfer_dec(scp, &mut scp_else);
        self.process_stmt(other, &mut scp_else);
        let mut keep_else = false;
        if scp_else.abort <= abort
        {
            abort = scp_else.abort;
            keep_else = abort == Abort::None;
        }
        ended(scp, abort);
        let childs: Vec<&Scope> = [(keep_then, &scp_then), (keep_else, &scp_else)]
            .into_iter()
            .filter_map(|(keep, s)| keep.then_some(s))
            .collect();
        append(scp, &childs);
        unbrace(then, Stmt::is_special);
        unbrace(other, Stmt::is_special_noif);
    }

    fn process_stmt_expr(&self, e: &mut Expr, scp: &mut Scope)
    {
        match &mut e.kind
        {
            E::Increment(lvalue) | E::Decrement(lvalue) => self.process_expr(lvalue, scp),
            E::Assign(lvalue, rvalue) => self.process_assign(lvalue, rvalue, scp),
            E::Call(call) => self.process_call(call, scp),
            E::Method(obj, call) => self.process_method(obj, call, scp),
            _ => {}
        }
    }

    fn process_assign(&self, lvalue: &mut Expr, rvalue: &mut Expr, scp: &mut Scope)
    {
        self.process_expr(rvalue, scp);
        self.process_expr(lvalue, scp);
    }

    fn process_expr(&self, e: &mut Expr, scp: &mut Scope)
    {
        let here = e.at;
        match &mut e.kind
        {
            E::Ternary(test, yes, no) =>
            {
                self.process_expr(test, scp);
                self.process_expr(yes, scp);
                self.process_expr(no, scp);
                if matches!(test.kind, E::Ternary(..))
                {
                    paren(test, here);
                }
            }
            E::Binary(op, lvalue, rvalue) =>
            {
                self.process_expr(lvalue, scp);
                self.process_expr(rvalue, scp);
                let prec = precedence(*op);
                let left = lvalue.precedence();
                if (left != 0 && left < prec) || matches!(lvalue.kind, E::Ternary(..))
                {
                    paren(lvalue, here);
                }
                let right = rvalue.precedence();
                if (right != 0 && right < prec) || right == prec || matches!(rvalue.kind, E::Ternary(..))
                {
                    paren(rvalue, here);
                }
            }
            E::Complement(value) | E::Not(value) =>
            {
                self.process_expr(value, scp);
                if matches!(value.kind, E::Binary(..) | E::Ternary(..))
                {
                    paren(value, here);
                }
            }
            E::Call(call) => self.process_call(call, scp),
            E::Method(obj, call) => self.process_method(obj, call, scp),
            E::IsDefined(value) | E::IsTrue(value) | E::Size(value) | E::Field(value, _) => self.process_expr(value, scp),
            E::AddArray(list) =>
            {
                for entry in list
                {
                    self.process_expr(entry, scp);
                }
            }
            E::Tuple { list, temp } =>
            {
                self.process_expr(temp, scp);
                for entry in list
                {
                    self.process_expr(entry, scp);
                }
            }
            E::Array(obj, key) =>
            {
                self.process_expr(key, scp);
                self.process_expr(obj, scp);
            }
            E::Vector(x, y, z) =>
            {
                self.process_expr(z, scp);
                self.process_expr(y, scp);
                self.process_expr(x, scp);
            }
            E::VarCreate { index, vars } =>
            {
                for entry in vars.iter()
                {
                    let name = self.local(entry);
                    made(scp, name);
                }
                let name = self.local(index);
                made(scp, name.clone());
                e.kind = E::Identifier(name);
            }
            E::VarAccess(index) =>
            {
                if let Ok(back) = index.parse::<usize>()
                    && back < scp.vars.len()
                {
                    e.kind = E::Identifier(scp.vars[scp.vars.len() - 1 - back].name.clone());
                }
            }
            _ => {}
        }
    }

    fn process_call(&self, call: &mut Call, scp: &mut Scope)
    {
        match &mut call.kind
        {
            CallKind::Pointer { func, args } =>
            {
                self.process_args(args, scp);
                self.process_expr(func, scp);
            }
            CallKind::Function { args, .. } => self.process_args(args, scp),
        }
    }

    fn process_method(&self, obj: &mut Expr, call: &mut Call, scp: &mut Scope)
    {
        match &mut call.kind
        {
            CallKind::Pointer { func, args } =>
            {
                self.process_args(args, scp);
                self.process_expr(obj, scp);
                self.process_expr(func, scp);
            }
            CallKind::Function { args, .. } =>
            {
                self.process_args(args, scp);
                self.process_expr(obj, scp);
            }
        }
    }

    fn process_args(&self, args: &mut [Expr], scp: &mut Scope)
    {
        for arg in args.iter_mut().rev()
        {
            self.process_expr(arg, scp);
        }
    }
}

fn case_integer(iw9: bool, value: &str) -> String
{
    match (iw9, value.parse::<u32>())
    {
        (true, Ok(v)) => (v as i32).to_string(),
        _ => value.to_string(),
    }
}

fn unlast(stm: &mut Vec<Stmt>, i: usize)
{
    let at = stm[i].at;
    stm.insert(i + 1, Stmt::new(at, S::Comp(Vec::new())));
}

fn paren(e: &mut Box<Expr>, at: u32)
{
    let inner = std::mem::replace(e, boxed(at, E::Empty));
    **e = Expr::new(at, E::Paren(inner));
}

fn unbrace(body: &mut Box<Stmt>, special: fn(&Stmt) -> bool)
{
    if let S::Comp(list) = &mut body.kind
        && list.len() == 1
        && !special(&list[0])
        && let Some(only) = list.pop()
    {
        **body = only;
    }
}

fn flatten(part: &mut Box<Stmt>)
{
    let at = part.at;
    if let S::List(list) = &mut part.kind
        && matches!(list.first().map(|s| &s.kind), Some(S::Expr(_)))
        && let S::Expr(e) = list.swap_remove(0).kind
    {
        **part = Stmt::new(at, S::Expr(e));
    }
}

fn ended(scp: &mut Scope, how: Abort)
{
    if scp.abort == Abort::None
    {
        scp.abort = how;
    }
}

fn made(scp: &mut Scope, name: String)
{
    scp.vars.push(Var {
        name,
        create: scp.create_count as u8,
        init: true,
    });
    scp.create_count += 1;
}

fn transfer_dec(parent: &Scope, child: &mut Scope)
{
    child.vars.extend(parent.vars.iter().cloned());
    child.public_count = parent.vars.len() as u32;
}

fn append_dec(parent: &mut Scope, child: &Scope)
{
    for i in parent.vars.len()..child.public_count as usize
    {
        if let Some(var) = child.vars.get(i)
        {
            parent.vars.push(var.clone());
        }
    }
}

fn append(parent: &mut Scope, childs: &[&Scope])
{
    let Some(first) = childs.first()
    else
    {
        return;
    };
    for var in &first.vars
    {
        if parent.find(0, &var.name).is_none() && childs[1..].iter().all(|c| c.find(0, &var.name).is_some())
        {
            parent.vars.push(var.clone());
        }
    }
}
