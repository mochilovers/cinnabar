use crate::fault::{Done, Fault, Pos};
use crate::front::ast::*;
use crate::iw::function::{Func, Inst};
use crate::iw::includes::Includes;
use crate::iw::names::Dialect;
use crate::iw::opcode::Op;
use crate::iw::scope::{self, Abort, Scope, Var};
use crate::iw::stable_sort::gnu_stable_sort;
use crate::iw::{Engine, tables};
use crate::number::{atoll, reads_nonzero, stof, stoi};
use crate::text::{Text, text};
use crate::{FxMap, FxSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CallType {
    Local,
    Far,
    Builtin,
}

fn key<T>(node: &T) -> usize {
    std::ptr::from_ref(node).addr()
}

fn at(pos: Pos, said: impl Into<String>) -> Fault {
    Fault::at(pos, said)
}

pub struct Compiler<'a> {
    spec: Dialect<'a>,
    includes: &'a Includes,
    funcs: Vec<Func>,
    func: Func,
    localfuncs: FxSet<Text>,
    stackframe: Vec<Text>,
    constants: FxMap<Text, &'a Expr>,
    expanding: Vec<Text>,
    arena: Vec<Scope>,
    scopes: FxMap<usize, usize>,
    break_blks: Vec<usize>,
    continue_blks: Vec<usize>,
    animname: Text,
    debug_pos: (u16, u16),
    index: u32,
    label_idx: u32,
    can_break: bool,
    break_from: usize,
    can_continue: bool,
    developer_thread: u8,
    animload: bool,
    dev: bool,
}

fn blank() -> Func {
    Func {
        index: 0,
        size: 0,
        id: 0,
        name: Text::new(),
        insts: Vec::new(),
        data: Vec::new(),
        labels: FxMap::default(),
    }
}

impl<'a> Compiler<'a> {
    pub fn new(spec: Dialect<'a>, includes: &'a Includes, dev: bool) -> Compiler<'a> {
        Compiler {
            spec,
            includes,
            funcs: Vec::new(),
            func: blank(),
            localfuncs: FxSet::default(),
            stackframe: Vec::new(),
            constants: FxMap::default(),
            expanding: Vec::new(),
            arena: Vec::new(),
            scopes: FxMap::default(),
            break_blks: Vec::new(),
            continue_blks: Vec::new(),
            animname: Text::new(),
            debug_pos: (0, 0),
            index: 1,
            label_idx: 0,
            can_break: false,
            break_from: 0,
            can_continue: false,
            developer_thread: 0,
            animload: false,
            dev,
        }
    }

    pub fn compile(mut self, program: &'a Program) -> Done<Vec<Func>> {
        for decl in &program.decls {
            match decl {
                Decl::DevBegin(_, level) => self.developer_thread = *level,
                Decl::DevEnd(_) => self.developer_thread = 0,
                Decl::Function(f) if !self.drop_dev() => self.local(f)?,
                _ => {}
            }
        }

        self.developer_thread = 0;
        for decl in &program.decls {
            self.emit_decl(decl)?;
        }

        Ok(self.funcs)
    }

    fn local(&mut self, f: &Function) -> Done<()> {
        let name = &f.name.value;
        if self.spec.has_builtin(name) {
            return Err(at(f.pos, format!("function name '{name}' already defined as builtin")));
        }

        if !self.localfuncs.insert(name.clone()) {
            return Err(at(f.pos, format!("function name '{name}' already defined as local function")));
        }

        Ok(())
    }

    fn keep_dev(&self, level: u8) -> bool {
        match self.spec.props.measured {
            true => level == 1 && self.dev,
            false => true,
        }
    }

    fn drop_dev(&self) -> bool {
        self.developer_thread != 0 && !self.keep_dev(self.developer_thread)
    }

    fn transfer(&mut self, scp: usize, child: usize) {
        scope::transfer(&mut self.arena, scp, child);
        if self.arena[child].breaks {
            scope::order_kept(&mut self.arena, self.break_from, child);
        }
    }

    fn stays(&self, scp: usize) -> bool {
        let s = &self.arena[scp];

        s.abort == Abort::None && !s.leaves && !s.dead
    }

    fn kept(&self, stmt: &Stmt) -> bool {
        match &stmt.kind {
            S::Dev(_, level) => self.keep_dev(*level),
            _ => true,
        }
    }

    fn includecall(&self, name: &str) -> Option<Text> {
        let hash = match self.spec.props.hash {
            true => tables::hash_id(name).ok(),
            false => None,
        };

        let same = |held: &str| {
            held == name || hash.is_some() && (held.starts_with("_id_") || name.starts_with("_id_")) && tables::hash_id(held).ok() == hash
        };

        self.includes
            .files
            .iter()
            .find(|inc| inc.funcs.iter().any(|f| same(f)))
            .map(|inc| inc.path.clone())
    }

    fn emit_decl(&mut self, decl: &'a Decl) -> Done<()> {
        match decl {
            Decl::DevBegin(_, level) => self.developer_thread = *level,
            Decl::DevEnd(_) => self.developer_thread = 0,
            _ if self.drop_dev() => {}
            Decl::UsingTree { pos, name } => {
                if self.developer_thread != 0 {
                    return Err(at(*pos, "cannot put #using_animtree inside developer comment"));
                }

                self.animname = name.clone();
                self.animload = false;
            }
            Decl::Constant { pos, name, value } => {
                if self.constants.contains_key(&name.value) {
                    return Err(at(*pos, format!("duplicated constant '{}'", name.value)));
                }

                self.constants.insert(name.value.clone(), value);
            }
            Decl::Function(f) => self.emit_decl_function(f)?,
        }

        Ok(())
    }

    fn emit_decl_function(&mut self, f: &'a Function) -> Done<()> {
        self.label_idx = 0;
        self.can_break = false;
        self.can_continue = false;
        self.scopes.clear();
        self.arena.clear();
        self.stackframe.clear();
        self.break_blks.clear();
        self.continue_blks.clear();

        let id = match self.spec.props.hash {
            true => 0,
            false => self.spec.token_id(&f.name.value).map_err(|e| e.or_at(f.pos))?,
        };

        self.func = Func {
            index: self.index,
            size: 0,
            id,
            name: f.name.value.clone(),
            insts: Vec::with_capacity(16),
            data: Vec::with_capacity(16),
            labels: FxMap::default(),
        };

        self.process_function(f)?;
        let scp = self.scope_of(key(&f.body), f.pos)?;
        self.emit_expr_parameters(&f.params, scp)?;
        self.emit_block(&f.body, scp, true)?;
        self.emit(Op::End)?;

        self.func.size = self.index - self.func.index;
        let done = std::mem::replace(&mut self.func, blank());
        self.funcs.push(done);

        Ok(())
    }

    fn emit_block(&mut self, block: &'a Block, scp: usize, last: bool) -> Done<()> {
        let tail = block.list.iter().rposition(|stmt| self.kept(stmt));
        for (i, stmt) in block.list.iter().enumerate() {
            self.emit_stmt(stmt, scp, last && tail == Some(i))?;
        }

        Ok(())
    }

    fn emit_stmt(&mut self, stmt: &'a Stmt, scp: usize, last: bool) -> Done<()> {
        self.debug_pos = (stmt.pos.line as u16, stmt.pos.col as u16);
        match &stmt.kind {
            S::Comp(block) => self.emit_block(block, scp, last)?,
            S::Dev(block, level) => {
                if self.keep_dev(*level) {
                    self.emit_block(block, scp, last)?;
                }
            }
            S::Expr(e) => self.emit_stmt_expr(e, stmt.pos, scp)?,
            S::Endon(on) => {
                self.emit_expr(&on.event, scp)?;
                self.emit_expr(&on.obj, scp)?;
                self.emit(Op::endon)?;
            }
            S::Notify(on) => {
                self.emit(Op::voidCodepos)?;
                for arg in on.args.iter().rev() {
                    self.emit_expr(arg, scp)?;
                }

                self.emit_expr(&on.event, scp)?;
                self.emit_expr(&on.obj, scp)?;
                self.emit(Op::notify)?;
            }
            S::Wait(time) => {
                self.emit_expr(time, scp)?;
                self.emit(Op::wait)?;
            }
            S::Waittill(on) => {
                self.emit_expr(&on.event, scp)?;
                self.emit_expr(&on.obj, scp)?;
                self.emit(Op::waittill)?;

                for arg in &on.args {
                    let name = arg.identifier().unwrap_or("");
                    let index = self.variable_create(name, arg.pos, scp)?;
                    self.emit_with(Op::SafeSetWaittillVariableFieldCached, index.into())?;
                }

                self.emit(Op::clearparams)?;
            }
            S::Waittillmatch(on) => {
                self.emit_expr_arguments(&on.args, scp)?;
                self.emit_expr(&on.event, scp)?;
                self.emit_expr(&on.obj, scp)?;
                self.emit_with(Op::waittillmatch, on.args.len().into())?;
                self.emit(Op::waittillmatch2)?;
                self.emit(Op::clearparams)?;
            }
            S::Waittillframeend => self.emit(Op::waittillFrameEnd)?,
            S::Waitframe => self.emit(Op::waitframe)?,
            S::If { test, body } => self.emit_stmt_if(test, body, scp, last)?,
            S::IfElse { test, then, other } => self.emit_stmt_ifelse(test, then, other, scp, last)?,
            S::While { test, body } => self.emit_stmt_while(test, body, scp)?,
            S::DoWhile { test, body } => self.emit_stmt_dowhile(test, body, scp)?,
            S::For { init, test, iter, body } => self.emit_stmt_for(init, test, iter, body, scp)?,
            S::Foreach(each) => self.emit_stmt_foreach(each, scp)?,
            S::Switch { test, body } => self.emit_stmt_switch(test, body, scp)?,
            S::Case { .. } => return Err(at(stmt.pos, "illegal case statement")),
            S::Default { .. } => return Err(at(stmt.pos, "illegal default statement")),
            S::Break => {
                let s = &self.arena[scp];
                if !self.can_break || s.loc_break.is_empty() {
                    return Err(at(stmt.pos, "illegal break statement"));
                }

                if self.arena[scp].abort == Abort::None {
                    if !self.arena[scp].dead {
                        self.break_blks.push(scp);
                    }

                    self.arena[scp].public_count = self.arena[self.break_from].public_count;
                    self.emit_remove_local_vars(scp)?;
                    self.arena[scp].abort = Abort::Break;
                }

                let label = self.arena[scp].loc_break.clone();
                self.emit_with(Op::jump, label)?;
            }
            S::Continue => {
                let s = &self.arena[scp];
                if !self.can_continue || s.loc_cont.is_empty() {
                    return Err(at(stmt.pos, "illegal continue statement"));
                }

                if self.arena[scp].abort == Abort::None {
                    self.continue_blks.push(scp);
                    self.emit_remove_local_vars(scp)?;
                    self.arena[scp].abort = Abort::Continue;
                }

                let label = self.arena[scp].loc_cont.clone();
                self.emit_with(Op::jump, label)?;
            }
            S::Return(value) => {
                if self.arena[scp].abort == Abort::None {
                    self.arena[scp].abort = Abort::Return;
                }

                match value.kind {
                    E::Empty => self.emit(Op::End)?,
                    _ => {
                        self.emit_expr(value, scp)?;
                        self.emit(Op::Return)?;
                    }
                }
            }
            S::Breakpoint | S::ProfBegin(_) | S::ProfEnd(_) | S::Assert(_) | S::AssertEx(_) | S::AssertMsg(_) => {}
        }

        Ok(())
    }

    fn emit_stmt_expr(&mut self, e: &'a Expr, pos: Pos, scp: usize) -> Done<()> {
        match &e.kind {
            E::Increment(lvalue, _) => {
                self.made_before(lvalue, scp)?;
                self.emit_expr_variable_ref(lvalue, scp, false)?;
                self.emit(Op::inc)?;

                self.emit(Op::SetVariableField)
            }
            E::Decrement(lvalue, _) => {
                self.made_before(lvalue, scp)?;
                self.emit_expr_variable_ref(lvalue, scp, false)?;
                self.emit(Op::dec)?;

                self.emit(Op::SetVariableField)
            }
            E::Assign(op, pair) => self.emit_expr_assign(*op, &pair[0], &pair[1], scp),
            E::Call(call) => self.emit_expr_call(call, scp, true),
            E::Method(obj, call) => self.emit_expr_method(obj, call, scp, true),
            E::Empty => Ok(()),
            _ => Err(at(pos, "unknown expr statement expression")),
        }
    }

    fn emit_test(&mut self, test: &'a Expr, label: &str, scp: usize) -> Done<()> {
        match &test.kind {
            E::Not(inner) => {
                self.emit_expr(inner, scp)?;

                self.emit_with(Op::JumpOnTrue, label.into())
            }
            _ => {
                self.emit_expr(test, scp)?;

                self.emit_with(Op::JumpOnFalse, label.into())
            }
        }
    }

    fn emit_stmt_if(&mut self, test: &'a Expr, body: &'a Stmt, scp: usize, last: bool) -> Done<()> {
        let end_loc = self.create_label();
        self.emit_test(test, &end_loc, scp)?;
        let scp_body = self.scope_of(key(body), body.pos)?;
        self.transfer(scp, scp_body);
        self.emit_stmt(body, scp_body, last)?;

        match last {
            true => self.emit(Op::End)?,
            false => self.emit_remove_local_vars(scp_body)?,
        }

        self.insert_label(&end_loc);

        Ok(())
    }

    fn emit_stmt_ifelse(&mut self, test: &'a Expr, then: &'a Stmt, other: &'a Stmt, scp: usize, last: bool) -> Done<()> {
        let mut childs = Vec::new();
        let else_loc = self.create_label();
        let end_loc = self.create_label();
        self.emit_test(test, &else_loc, scp)?;

        let scp_then = self.scope_of(key(then), then.pos)?;
        self.transfer(scp, scp_then);
        self.emit_stmt(then, scp_then, last)?;
        self.emit_remove_local_vars(scp_then)?;

        if self.stays(scp_then) {
            childs.push(scp_then);
        }

        match last {
            true => self.emit(Op::End)?,
            false => self.emit_with(Op::jump, end_loc.clone())?,
        }

        self.insert_label(&else_loc);
        let scp_else = self.scope_of(key(other), other.pos)?;
        self.transfer(scp, scp_else);
        self.emit_stmt(other, scp_else, last)?;

        match last {
            true => self.emit(Op::End)?,
            false => self.emit_remove_local_vars(scp_else)?,
        }

        if self.stays(scp_else) {
            childs.push(scp_else);
        }

        self.insert_label(&end_loc);
        self.arena[scp].dead |= childs.is_empty();
        scope::init_many(&mut self.arena, scp, &childs);

        Ok(())
    }

    fn enter_loop(&mut self) -> (Vec<usize>, Vec<usize>, bool, bool, usize) {
        (
            std::mem::take(&mut self.break_blks),
            std::mem::take(&mut self.continue_blks),
            self.can_break,
            self.can_continue,
            self.break_from,
        )
    }

    fn leave_loop(&mut self, saved: (Vec<usize>, Vec<usize>, bool, bool, usize)) {
        self.break_blks = saved.0;
        self.continue_blks = saved.1;
        self.can_break = saved.2;
        self.can_continue = saved.3;
        self.break_from = saved.4;
    }

    fn loop_body(&mut self, body: &'a Stmt, scp: usize, break_loc: &str, continue_loc: &str) -> Done<usize> {
        let scp_body = self.scope_of(key(body), body.pos)?;
        scope::transfer(&mut self.arena, scp, scp_body);
        self.arena[scp_body].loc_break = break_loc.into();
        self.arena[scp_body].loc_cont = continue_loc.into();
        self.emit_create_local_vars(scp_body)?;
        scope::init_one(&mut self.arena, scp, scp_body);
        self.break_from = scp_body;

        Ok(scp_body)
    }

    fn emit_iterated(&mut self, body: &'a Stmt, scp_body: usize, scp_iter: usize, continue_loc: &str) -> Done<()> {
        self.can_break = true;
        self.can_continue = true;
        self.emit_stmt(body, scp_body, false)?;

        if self.arena[scp_body].abort == Abort::None {
            self.continue_blks.push(scp_body);
        }

        self.can_break = false;
        self.can_continue = false;
        self.insert_label(continue_loc);
        scope::init_many(&mut self.arena, scp_iter, &self.continue_blks);

        Ok(())
    }

    fn emit_loop_test(&mut self, test: &'a Expr, break_loc: &str, scp: usize) -> Done<bool> {
        let endless = self.is_constant_condition(test)?;
        if !endless {
            self.emit_test(test, break_loc, scp)?;
        }

        Ok(endless)
    }

    fn emit_loop_end(&mut self, begin_loc: Text, break_loc: &str, endless: bool, scp: usize) -> Done<()> {
        self.emit_with(Op::jumpback, begin_loc)?;
        self.insert_label(break_loc);

        if endless {
            scope::init_many(&mut self.arena, scp, &self.break_blks);
        }

        Ok(())
    }

    fn emit_stmt_while(&mut self, test: &'a Expr, body: &'a Stmt, scp: usize) -> Done<()> {
        let saved = self.enter_loop();
        self.can_break = true;
        self.can_continue = true;
        let break_loc = self.create_label();
        let continue_loc = self.create_label();
        let scp_body = self.loop_body(body, scp, &break_loc, &continue_loc)?;
        let begin_loc = self.insert_label_here();
        let endless = self.emit_loop_test(test, &break_loc, scp)?;
        self.emit_stmt(body, scp_body, false)?;
        self.insert_label(&continue_loc);
        self.emit_loop_end(begin_loc, &break_loc, endless, scp)?;
        self.leave_loop(saved);

        Ok(())
    }

    fn emit_stmt_dowhile(&mut self, test: &'a Expr, body: &'a Stmt, scp: usize) -> Done<()> {
        let saved = self.enter_loop();
        self.can_break = true;
        self.can_continue = true;
        let break_loc = self.create_label();
        let continue_loc = self.create_label();
        let scp_body = self.loop_body(body, scp, &break_loc, &continue_loc)?;
        let begin_loc = self.insert_label_here();
        self.emit_stmt(body, scp_body, false)?;
        self.insert_label(&continue_loc);
        let endless = self.emit_loop_test(test, &break_loc, scp)?;
        self.emit_loop_end(begin_loc, &break_loc, endless, scp)?;
        self.leave_loop(saved);

        Ok(())
    }

    fn emit_stmt_for(&mut self, init: &'a Stmt, test: &'a Expr, iter: &'a Stmt, body: &'a Stmt, scp: usize) -> Done<()> {
        let saved = self.enter_loop();
        self.can_break = false;
        self.can_continue = false;
        let break_loc = self.create_label();
        let continue_loc = self.create_label();

        self.emit_stmt(init, scp, false)?;
        let scp_body = self.loop_body(body, scp, &break_loc, &continue_loc)?;
        let scp_iter = self.scope_of(key(iter), iter.pos)?;
        scope::transfer(&mut self.arena, scp, scp_iter);

        let begin_loc = self.insert_label_here();
        let endless = self.emit_loop_test(test, &break_loc, scp)?;
        self.emit_iterated(body, scp_body, scp_iter, &continue_loc)?;
        self.emit_stmt(iter, scp_iter, false)?;
        self.emit_loop_end(begin_loc, &break_loc, endless, scp)?;
        self.leave_loop(saved);

        Ok(())
    }

    fn call_builtin(&mut self, name: Text, args: usize) -> Done<()> {
        let op = match args {
            _ if self.spec.props.farcall => Op::CallBuiltin,
            0 => Op::CallBuiltin0,
            1 => Op::CallBuiltin1,
            2 => Op::CallBuiltin2,
            3 => Op::CallBuiltin3,
            4 => Op::CallBuiltin4,
            5 => Op::CallBuiltin5,
            _ => Op::CallBuiltin,
        };

        match op {
            Op::CallBuiltin => self.emit_data(op, [name, args.into()]),
            _ => self.emit_with(op, name),
        }
    }

    fn emit_stmt_foreach(&mut self, each: &'a Foreach, scp: usize) -> Done<()> {
        let Foreach {
            container,
            value,
            index,
            array,
            key: k,
            body,
            use_key,
        } = each;

        let use_key = *use_key;
        let foreach = self.spec.props.foreach;
        let saved = self.enter_loop();
        self.can_break = false;
        self.can_continue = false;
        let break_loc = self.create_label();
        let continue_loc = self.create_label();

        self.emit_expr(container, scp)?;
        self.emit_expr_variable_ref(array, scp, true)?;
        self.emit_expr_variable(array, scp)?;
        self.call_builtin("getfirstarraykey".into(), 1)?;
        self.emit_expr_variable_ref(k, scp, true)?;

        if foreach && use_key {
            self.emit(Op::GetUndefined)?;
            self.emit_expr_variable_ref(index, scp, true)?;
        }

        let scp_body = self.loop_body(body, scp, &break_loc, &continue_loc)?;
        let scp_iter = self.scope_of(key(k), k.pos)?;
        scope::transfer(&mut self.arena, scp, scp_iter);

        let begin_loc = self.insert_label_here();
        self.emit_expr_variable(k, scp)?;

        match self.spec.props.boolfuncs {
            true => self.emit(Op::IsDefined)?,
            false => self.emit_with(Op::CallBuiltin1, "isdefined".into())?,
        }

        self.emit_with(Op::JumpOnFalse, break_loc.clone())?;

        self.emit_expr_variable(k, scp_body)?;
        let slot = self.variable_access(array.identifier().unwrap_or(""), array.pos, scp_body)?;
        self.emit_with(Op::EvalLocalArrayCached, slot.into())?;
        self.emit_expr_variable_ref(value, scp_body, true)?;

        if foreach && use_key {
            self.emit_expr_variable(k, scp_body)?;
            self.emit_expr_variable_ref(index, scp_body, true)?;
        }

        self.emit_iterated(body, scp_body, scp_iter, &continue_loc)?;

        self.emit_expr_variable(k, scp_iter)?;
        self.emit_expr_variable(array, scp_iter)?;
        self.call_builtin("getnextarraykey".into(), 2)?;
        self.emit_expr_variable_ref(k, scp_iter, true)?;
        self.emit_with(Op::jumpback, begin_loc)?;

        self.insert_label(&break_loc);
        self.emit_expr_clear_local(array.identifier().unwrap_or(""), array.pos, scp)?;

        if foreach || !use_key {
            self.emit_expr_clear_local(k.identifier().unwrap_or(""), k.pos, scp)?;
        }

        self.leave_loop(saved);

        Ok(())
    }

    fn emit_stmt_switch(&mut self, test: &'a Expr, body: &'a Block, scp: usize) -> Done<()> {
        let iw9 = self.spec.engine == Engine::Iw9;
        let old_breaks = std::mem::take(&mut self.break_blks);
        let old_break = self.can_break;
        let old_from = self.break_from;
        self.can_break = false;

        let table_loc = self.create_label();
        let break_loc = self.create_label();
        self.emit_expr(test, scp)?;
        self.emit_with(Op::switch, table_loc.clone())?;
        self.can_break = true;

        let mut cases = Vec::new();
        let mut loc_default = Text::new();
        let default = body.list.iter().any(|entry| matches!(entry.kind, S::Default { .. }));
        let ends = |i: usize| default && i + 1 == body.list.len();

        for (i, entry) in body.list.iter().enumerate() {
            match &entry.kind {
                S::Case { value, body: list } => {
                    let (kind, text) = match &value.kind {
                        E::Integer(v) => ("1", v.clone()),
                        E::Str(v) => ("2", v.clone()),
                        _ => return Err(at(entry.pos, "case type must be int or string")),
                    };

                    cases.push(["case".into(), kind.into(), text, self.insert_label_here()]);
                    self.emit_case(list, entry.pos, scp, &break_loc, ends(i))?;
                }
                S::Default { body: list } => {
                    loc_default = self.insert_label_here();
                    self.emit_case(list, entry.pos, scp, &break_loc, ends(i))?;
                }
                _ => return Err(at(entry.pos, "missing case statement")),
            }
        }

        if self.spec.props.measured {
            let higher = |a: &[Text; 4], b: &[Text; 4]| a[1] == "1" && b[1] == "1" && stoi(&a[2]).unwrap_or(0) > stoi(&b[2]).unwrap_or(0);
            gnu_stable_sort(&mut cases, higher);
        }

        let mut data = vec![body.list.len().into()];
        data.extend(cases.into_iter().flatten());

        if default {
            data.push("default".into());
            data.push(loc_default);
            scope::init_many(&mut self.arena, scp, &self.break_blks);
        }

        self.insert_label(&table_loc);
        self.emit_data(Op::endswitch, data)?;
        self.widen((if iw9 { 8 } else { 7 }) * body.list.len() as u32);
        self.insert_label(&break_loc);

        self.can_break = old_break;
        self.break_from = old_from;
        self.break_blks = old_breaks;

        Ok(())
    }

    fn emit_case(&mut self, list: &'a Block, pos: Pos, scp: usize, break_loc: &Text, ends: bool) -> Done<()> {
        let scp_body = self.scope_of(key(list), pos)?;
        scope::transfer(&mut self.arena, scp, scp_body);
        self.arena[scp_body].loc_break = break_loc.clone();
        self.break_from = scp_body;
        self.emit_block(list, scp_body, false)?;

        if self.stays(scp_body) {
            match ends {
                true => self.break_blks.push(scp_body),
                false => self.arena[scp_body].public_count = self.arena[scp].create_count,
            }
        }

        if !list.list.is_empty() {
            self.emit_remove_local_vars(scp_body)?;
        }

        Ok(())
    }

    fn emit_expr(&mut self, e: &'a Expr, scp: usize) -> Done<()> {
        self.debug_pos = (e.pos.line as u16, e.pos.col as u16);
        if self.spec.props.measured && matches!(e.kind, E::Binary(..) | E::Negate(_)) {
            match self.fold(e, 0) {
                Some(Folded::Int(value)) => return self.emit_expr_integer(&Text::from(value)),
                Some(Folded::Float(value)) => return self.emit_with(Op::GetFloat, float_string(value)),
                None => {}
            }
        }

        match &e.kind {
            E::Paren(inner) => self.emit_expr(inner, scp),
            E::Ternary(parts) => self.emit_expr_ternary(&parts[0], &parts[1], &parts[2], scp),
            E::Binary(op, pair) => self.emit_expr_binary(*op, &pair[0], &pair[1], e.pos, scp),
            E::Complement(v) => {
                self.emit_expr(v, scp)?;

                self.emit(Op::BoolComplement)
            }
            E::Negate(v) => {
                self.emit(Op::GetZero)?;
                self.emit_expr(v, scp)?;

                self.emit(Op::minus)
            }
            E::Not(v) => {
                self.emit_expr(v, scp)?;

                self.emit(Op::BoolNot)
            }
            E::Call(call) => self.emit_expr_call(call, scp, false),
            E::Method(obj, call) => self.emit_expr_method(obj, call, scp, false),
            E::IsDefined(v) => {
                self.emit_expr(v, scp)?;

                self.emit(Op::IsDefined)
            }
            E::IsTrue(v) => {
                self.emit_expr(v, scp)?;

                self.emit(Op::IsTrue)
            }
            E::Reference { path, name } => self.emit_expr_reference(path, name, e.pos),
            E::AddArray(list) => {
                self.emit(Op::EmptyArray)?;
                for arg in list {
                    self.emit_expr(arg, scp)?;
                    self.emit(Op::AddArray)?;
                }

                Ok(())
            }
            E::Array(_) | E::Field(..) | E::Identifier(_) => self.emit_expr_variable(e, scp),
            E::Size(obj) => {
                self.emit_expr(obj, scp)?;

                self.emit(Op::size)
            }
            E::ThisThread => self.emit(Op::GetThisthread),
            E::EmptyArray => self.emit(Op::EmptyArray),
            E::Undefined => self.emit(Op::GetUndefined),
            E::Game => self.emit(Op::GetGame),
            E::SelfKw => self.emit(Op::GetSelf),
            E::Anim => self.emit(Op::GetAnim),
            E::Level => self.emit(Op::GetLevel),
            E::Animation(value) => self.emit_expr_animation(value, e.pos),
            E::Animtree => self.emit_expr_animtree(e.pos),
            E::IStr(value) => self.emit_with(Op::GetIString, value.clone()),
            E::Str(value) => self.emit_expr_string(value),
            E::Vector(parts) => self.emit_expr_vector(&parts[0], &parts[1], &parts[2], scp),
            E::Float(value) => self.emit_with(Op::GetFloat, value.clone()),
            E::Integer(value) => self.emit_expr_integer(value),
            E::False => self.emit(Op::GetZero),
            E::True => self.emit_with(Op::GetByte, "1".into()),
            E::Empty => Ok(()),
            _ => Err(at(e.pos, "unknown expression")),
        }
    }

    fn emit_expr_string(&mut self, value: &Text) -> Done<()> {
        match self.spec.props.hash.then(|| hash_string(value)).flatten() {
            Some((op, hash)) => self.emit_with(op, hash.into()),
            None => self.emit_with(Op::GetString, value.clone()),
        }
    }

    fn emit_expr_assign(&mut self, op: Assign, lvalue: &'a Expr, rvalue: &'a Expr, scp: usize) -> Done<()> {
        if op == Assign::Set {
            if matches!(rvalue.kind, E::Undefined) {
                return self.emit_expr_clear(lvalue, scp);
            }

            if let E::Tuple { list, temp } = &lvalue.kind {
                self.emit_expr(rvalue, scp)?;

                return self.emit_expr_tuple(list, temp, scp);
            }

            self.emit_expr(rvalue, scp)?;

            return self.emit_expr_variable_ref(lvalue, scp, true);
        }

        self.emit_expr(lvalue, scp)?;
        self.emit_expr(rvalue, scp)?;

        let code = match op {
            Assign::Add => Op::plus,
            Assign::Sub => Op::minus,
            Assign::Mul => Op::multiply,
            Assign::Div => Op::divide,
            Assign::Mod => Op::modulo,
            Assign::Shl => Op::shift_left,
            Assign::Shr => Op::shift_right,
            Assign::BitOr => Op::bit_or,
            Assign::BitAnd => Op::bit_and,
            Assign::BitExOr | Assign::Set => Op::bit_ex_or,
        };

        self.emit(code)?;

        self.emit_expr_variable_ref(lvalue, scp, true)
    }

    fn emit_expr_clear(&mut self, e: &'a Expr, scp: usize) -> Done<()> {
        match &e.kind {
            E::Array(pair) => {
                let [obj, k] = &**pair;
                self.emit_expr(k, scp)?;

                match obj.kind {
                    E::Game => self.emit(Op::GetGameRef)?,
                    _ => self.emit_expr_variable_ref(obj, scp, false)?,
                }

                self.emit(Op::ClearArray)
            }
            E::Field(obj, field) => {
                self.emit_expr_object(obj, scp)?;

                self.emit_with(Op::ClearFieldVariable, field.value.clone())
            }
            E::Identifier(name) => {
                self.emit(Op::GetUndefined)?;

                self.emit_expr_local_ref(name, e.pos, scp, true)
            }
            _ => Err(at(e.pos, "unknown clear variable lvalue")),
        }
    }

    fn emit_expr_clear_local(&mut self, name: &str, pos: Pos, scp: usize) -> Done<()> {
        self.emit_cached(
            [Op::ClearLocalVariableFieldCached0, Op::ClearLocalVariableFieldCached],
            name,
            pos,
            scp,
        )
    }

    fn emit_expr_ternary(&mut self, test: &'a Expr, yes: &'a Expr, no: &'a Expr, scp: usize) -> Done<()> {
        let else_loc = self.create_label();
        let end_loc = self.create_label();
        self.emit_test(test, &else_loc, scp)?;
        self.emit_expr(yes, scp)?;
        self.emit_with(Op::jump, end_loc.clone())?;
        self.insert_label(&else_loc);
        self.emit_expr(no, scp)?;
        self.insert_label(&end_loc);

        Ok(())
    }

    fn emit_expr_binary(&mut self, op: Bin, lhs: &'a Expr, rhs: &'a Expr, pos: Pos, scp: usize) -> Done<()> {
        if op == Bin::And || op == Bin::Or {
            let label = self.create_label();
            self.emit_expr(lhs, scp)?;

            let skip = match op {
                Bin::And => Op::JumpOnFalseExpr,
                _ => Op::JumpOnTrueExpr,
            };

            self.emit_with(skip, label.clone())?;
            match &rhs.kind {
                E::Not(inner) if self.spec.props.boolnotand => {
                    self.emit_expr(inner, scp)?;
                    self.emit(Op::BoolNotAfterAnd)?;
                }
                _ => {
                    self.emit_expr(rhs, scp)?;
                    self.emit(Op::CastBool)?;
                }
            }

            self.insert_label(&label);

            return Ok(());
        }

        self.emit_expr(lhs, scp)?;
        self.emit_expr(rhs, scp)?;

        let code = match op {
            Bin::Eq => Op::equality,
            Bin::Ne => Op::inequality,
            Bin::Lt => Op::less,
            Bin::Gt => Op::greater,
            Bin::Le => Op::less_equal,
            Bin::Ge => Op::greater_equal,
            Bin::BitOr => Op::bit_or,
            Bin::BitAnd => Op::bit_and,
            Bin::BitExOr => Op::bit_ex_or,
            Bin::Shl => Op::shift_left,
            Bin::Shr => Op::shift_right,
            Bin::Add => Op::plus,
            Bin::Sub => Op::minus,
            Bin::Mul => Op::multiply,
            Bin::Div => Op::divide,
            Bin::Mod => Op::modulo,
            Bin::And | Bin::Or => return Err(at(pos, "unknown binary expression")),
        };

        self.emit(code)
    }

    fn emit_expr_call(&mut self, call: &'a Call, scp: usize, is_stmt: bool) -> Done<()> {
        match &call.kind {
            CallKind::Pointer { func, args } => self.emit_expr_call_pointer(call.mode, func, args, scp, is_stmt),
            CallKind::Function { path, name, args } => self.emit_expr_call_function(call, path, name, args, scp, is_stmt),
        }
    }

    fn emit_expr_call_pointer(&mut self, mode: Mode, func: &'a Expr, args: &'a [Expr], scp: usize, is_stmt: bool) -> Done<()> {
        if mode == Mode::Normal {
            self.emit(Op::PreScriptCall)?;
        }

        self.emit_expr_arguments(args, scp)?;
        self.emit_expr(func, scp)?;

        let argc = args.len().into();
        match mode {
            Mode::Normal => self.emit(Op::ScriptFunctionCallPointer)?,
            Mode::Thread => self.emit_with(Op::ScriptThreadCallPointer, argc)?,
            Mode::ChildThread => self.emit_with(Op::ScriptChildThreadCallPointer, argc)?,
            Mode::Builtin => self.emit_with(Op::CallBuiltinPointer, argc)?,
        }

        if is_stmt {
            self.emit(Op::DecTop)?;
        }

        Ok(())
    }

    fn emit_expr_call_function(
        &mut self,
        call: &'a Call,
        path: &str,
        name: &'a Name,
        args: &'a [Expr],
        scp: usize,
        is_stmt: bool,
    ) -> Done<()> {
        let farcall = self.spec.props.farcall;
        let head = self.function_pos(call, name);
        let (kind, path) = self.resolve_function_type(path, &name.value, head)?;
        if kind != CallType::Builtin && call.mode == Mode::Normal && (farcall || !args.is_empty()) {
            self.emit(Op::PreScriptCall)?;
        }

        self.emit_expr_arguments(args, scp)?;
        let argc = args.len().into();
        let n = name.value.clone();
        match kind {
            CallType::Local => match call.mode {
                Mode::Normal if !args.is_empty() => self.emit_with(Op::ScriptLocalFunctionCall, n)?,
                Mode::Normal => self.emit_with(Op::ScriptLocalFunctionCall2, n)?,
                Mode::Thread => self.emit_data(Op::ScriptLocalThreadCall, [n, argc])?,
                Mode::ChildThread => self.emit_data(Op::ScriptLocalChildThreadCall, [n, argc])?,
                Mode::Builtin => {}
            },
            CallType::Far => match call.mode {
                Mode::Normal if !farcall && args.is_empty() => self.emit_data(Op::ScriptFarFunctionCall2, [path, n])?,
                Mode::Normal => self.emit_data(Op::ScriptFarFunctionCall, [path, n])?,
                Mode::Thread => self.emit_data(Op::ScriptFarThreadCall, [path, n, argc])?,
                Mode::ChildThread => self.emit_data(Op::ScriptFarChildThreadCall, [path, n, argc])?,
                Mode::Builtin => {}
            },
            CallType::Builtin => {
                if call.mode != Mode::Normal {
                    return Err(at(head, "builtin calls can't be threaded"));
                }

                self.call_builtin(n, args.len())?;
            }
        }

        if is_stmt {
            self.emit(Op::DecTop)?;
        }

        Ok(())
    }

    fn emit_expr_method(&mut self, obj: &'a Expr, call: &'a Call, scp: usize, is_stmt: bool) -> Done<()> {
        match &call.kind {
            CallKind::Pointer { func, args } => {
                if call.mode == Mode::Normal {
                    self.emit(Op::PreScriptCall)?;
                }

                self.emit_expr_arguments(args, scp)?;
                self.emit_expr(obj, scp)?;
                self.emit_expr(func, scp)?;

                let argc = args.len().into();
                match call.mode {
                    Mode::Normal => self.emit(Op::ScriptMethodCallPointer)?,
                    Mode::Thread => self.emit_with(Op::ScriptMethodThreadCallPointer, argc)?,
                    Mode::ChildThread => self.emit_with(Op::ScriptMethodChildThreadCallPointer, argc)?,
                    Mode::Builtin => self.emit_with(Op::CallBuiltinMethodPointer, argc)?,
                }
            }
            CallKind::Function { path, name, args } => {
                let farcall = self.spec.props.farcall;
                let head = self.function_pos(call, name);
                let (kind, path) = self.resolve_function_type(path, &name.value, head)?;
                if kind != CallType::Builtin && call.mode == Mode::Normal {
                    self.emit(Op::PreScriptCall)?;
                }

                self.emit_expr_arguments(args, scp)?;
                self.emit_expr(obj, scp)?;

                let argc = args.len().into();
                let n = name.value.clone();
                match kind {
                    CallType::Local => match call.mode {
                        Mode::Normal => self.emit_with(Op::ScriptLocalMethodCall, n)?,
                        Mode::Thread => self.emit_data(Op::ScriptLocalMethodThreadCall, [n, argc])?,
                        Mode::ChildThread => self.emit_data(Op::ScriptLocalMethodChildThreadCall, [n, argc])?,
                        Mode::Builtin => {}
                    },
                    CallType::Far => match call.mode {
                        Mode::Normal => self.emit_data(Op::ScriptFarMethodCall, [path, n])?,
                        Mode::Thread => self.emit_data(Op::ScriptFarMethodThreadCall, [path, n, argc])?,
                        Mode::ChildThread => self.emit_data(Op::ScriptFarMethodChildThreadCall, [path, n, argc])?,
                        Mode::Builtin => {}
                    },
                    CallType::Builtin => {
                        if call.mode != Mode::Normal {
                            return Err(at(head, "builtin calls can't be threaded"));
                        }

                        match (farcall, args.len()) {
                            (true, _) => self.emit_data(Op::CallBuiltinMethod, [n, argc])?,
                            (false, 0) => self.emit_with(Op::CallBuiltinMethod0, n)?,
                            (false, 1) => self.emit_with(Op::CallBuiltinMethod1, n)?,
                            (false, 2) => self.emit_with(Op::CallBuiltinMethod2, n)?,
                            (false, 3) => self.emit_with(Op::CallBuiltinMethod3, n)?,
                            (false, 4) => self.emit_with(Op::CallBuiltinMethod4, n)?,
                            (false, 5) => self.emit_with(Op::CallBuiltinMethod5, n)?,
                            (false, _) => self.emit_data(Op::CallBuiltinMethod, [n, argc])?,
                        }
                    }
                }
            }
        }

        if is_stmt {
            self.emit(Op::DecTop)?;
        }

        Ok(())
    }

    fn emit_expr_parameters(&mut self, params: &'a [Name], scp: usize) -> Done<()> {
        let hash = self.spec.props.hash;
        if self.spec.props.params {
            let num = params.len() as u32;
            if num == 0 {
                return self.emit(Op::checkclearparams);
            }

            let size = if hash { num * 8 } else { num };
            let mut data = vec![num.into()];
            for p in params {
                let index = self.variable_initialize(&p.value, p.pos, scp)?;
                data.push(self.slot(&p.value, index));
            }

            self.emit_data(Op::FormalParams, data)?;
            self.widen(size);

            return Ok(());
        }

        for p in params {
            match self.spec.props.measured && self.variable_initialized(&p.value, p.pos, scp)? {
                true => self.emit_cached(
                    [Op::SafeSetVariableFieldCached0, Op::SafeSetVariableFieldCached],
                    &p.value,
                    p.pos,
                    scp,
                )?,
                false => {
                    let index = self.variable_initialize(&p.value, p.pos, scp)?;
                    self.emit_with(Op::SafeCreateVariableFieldCached, index.into())?;
                }
            }
        }

        self.emit(Op::checkclearparams)
    }

    fn emit_expr_arguments(&mut self, args: &'a [Expr], scp: usize) -> Done<()> {
        for arg in args.iter().rev() {
            self.emit_expr(arg, scp)?;
        }

        Ok(())
    }

    fn emit_expr_reference(&mut self, path: &str, name: &Name, pos: Pos) -> Done<()> {
        let (kind, path, method) = self.resolve_reference_type(path, &name.value, pos)?;

        match kind {
            CallType::Local => self.emit_with(Op::GetLocalFunction, name.value.clone()),
            CallType::Far => self.emit_data(Op::GetFarFunction, [path, name.value.clone()]),
            CallType::Builtin if method => self.emit_with(Op::GetBuiltinMethod, name.value.clone()),
            CallType::Builtin => self.emit_with(Op::GetBuiltinFunction, name.value.clone()),
        }
    }

    fn emit_expr_tuple(&mut self, list: &'a [Expr], temp: &'a Expr, scp: usize) -> Done<()> {
        self.emit_expr_variable_ref(temp, scp, true)?;
        let name = temp.identifier().unwrap_or("");
        for (index, entry) in list.iter().enumerate() {
            match index {
                0 => self.emit(Op::GetZero)?,
                n => self.emit_with(Op::GetByte, n.into())?,
            }

            let slot = self.variable_access(name, temp.pos, scp)?;
            self.emit_with(Op::EvalLocalArrayCached, slot.into())?;
            self.emit_expr_variable_ref(entry, scp, true)?;
        }

        self.emit_expr_clear_local(name, temp.pos, scp)
    }

    fn emit_expr_variable_ref(&mut self, e: &'a Expr, scp: usize, set: bool) -> Done<()> {
        match &e.kind {
            E::Array(pair) => self.emit_expr_array_ref(&pair[0], &pair[1], e.pos, scp, set),
            E::Field(obj, field) => self.emit_expr_field_ref(obj, field, scp, set),
            E::Identifier(name) => self.emit_expr_local_ref(name, e.pos, scp, set),
            _ => Err(at(e.pos, "invalid lvalue")),
        }
    }

    fn emit_expr_array_ref(&mut self, obj: &'a Expr, k: &'a Expr, pos: Pos, scp: usize, set: bool) -> Done<()> {
        self.emit_expr(k, scp)?;
        match &obj.kind {
            E::Game => {
                self.emit(Op::GetGameRef)?;
                self.emit(Op::EvalArrayRef)?;
            }
            E::Array(..) | E::Field(..) => {
                self.emit_expr_variable_ref(obj, scp, false)?;
                self.emit(Op::EvalArrayRef)?;
            }
            E::Identifier(name) => {
                if !self.variable_initialized(name, obj.pos, scp)? {
                    let index = self.variable_initialize(name, obj.pos, scp)?;
                    self.emit_with(Op::EvalNewLocalArrayRefCached0, self.slot(name, index))?;
                } else {
                    self.emit_cached([Op::EvalLocalArrayRefCached0, Op::EvalLocalArrayRefCached], name, obj.pos, scp)?;
                }
            }
            _ => return Err(at(pos, "invalid array lvalue")),
        }

        if set {
            self.emit(Op::SetVariableField)?;
        }

        Ok(())
    }

    fn emit_expr_field_ref(&mut self, obj: &'a Expr, field: &Name, scp: usize, set: bool) -> Done<()> {
        let name = field.value.clone();
        let fixed = match obj.kind {
            E::Level => Some((Op::SetLevelFieldVariableField, Op::EvalLevelFieldVariableRef)),
            E::Anim => Some((Op::SetAnimFieldVariableField, Op::EvalAnimFieldVariableRef)),
            E::SelfKw => Some((Op::SetSelfFieldVariableField, Op::EvalSelfFieldVariableRef)),
            _ => None,
        };

        if let Some((set_op, ref_op)) = fixed {
            return match set {
                true => self.emit_with(set_op, name),
                false => self.emit_with(ref_op, name),
            };
        }

        self.emit_expr_object(obj, scp)?;
        self.emit_with(Op::EvalFieldVariableRef, name)?;

        if set {
            self.emit(Op::SetVariableField)?;
        }

        Ok(())
    }

    fn emit_expr_local_ref(&mut self, name: &str, pos: Pos, scp: usize, set: bool) -> Done<()> {
        if self.constants.contains_key(name) {
            return Err(at(pos, format!("variable name already defined as constant '{name}'")));
        }

        if !set {
            return self.emit_cached([Op::EvalLocalVariableRefCached0, Op::EvalLocalVariableRefCached], name, pos, scp);
        }

        if !self.variable_initialized(name, pos, scp)? {
            let index = self.variable_initialize(name, pos, scp)?;

            return self.emit_with(Op::SetNewLocalVariableFieldCached0, self.slot(name, index));
        }

        self.emit_cached([Op::SetLocalVariableFieldCached0, Op::SetLocalVariableFieldCached], name, pos, scp)
    }

    fn emit_expr_variable(&mut self, e: &'a Expr, scp: usize) -> Done<()> {
        match &e.kind {
            E::Array(pair) => self.emit_expr_array(&pair[0], &pair[1], scp),
            E::Field(obj, field) => self.emit_expr_field(obj, field, e.pos, scp),
            E::Identifier(name) => self.emit_expr_local(name, e.pos, scp),
            _ => Err(at(e.pos, "invalid variable type.")),
        }
    }

    fn emit_expr_array(&mut self, obj: &'a Expr, k: &'a Expr, scp: usize) -> Done<()> {
        self.emit_expr(k, scp)?;

        match &obj.kind {
            E::Identifier(name) if !(self.spec.props.measured && self.constants.contains_key(name)) => {
                let index = self.variable_access(name, obj.pos, scp)?;

                self.emit_with(Op::EvalLocalArrayCached, index.into())
            }
            _ => {
                self.emit_expr(obj, scp)?;

                self.emit(Op::EvalArray)
            }
        }
    }

    fn emit_expr_field(&mut self, obj: &'a Expr, field: &Name, pos: Pos, scp: usize) -> Done<()> {
        let name = field.value.clone();

        match &obj.kind {
            E::Level => self.emit_with(Op::EvalLevelFieldVariable, name),
            E::Anim => self.emit_with(Op::EvalAnimFieldVariable, name),
            E::SelfKw => self.emit_with(Op::EvalSelfFieldVariable, name),
            E::Array(..) | E::Field(..) | E::Call(_) | E::Method(..) | E::Identifier(_) => {
                self.emit_expr_object(obj, scp)?;

                self.emit_with(Op::EvalFieldVariable, name)
            }
            _ => Err(at(pos, "unknown field variable object type")),
        }
    }

    fn emit_expr_local(&mut self, name: &str, pos: Pos, scp: usize) -> Done<()> {
        if let Some(constant) = self.constants.get(name).copied() {
            if self.expanding.iter().any(|n| n == name) {
                return Err(at(pos, format!("constant '{name}' refers to itself")));
            }

            self.expanding.push(name.into());
            let done = self.emit_expr(constant, scp);
            self.expanding.pop();

            return done;
        }

        match self.variable_access(name, pos, scp)? {
            0 => self.emit(Op::EvalLocalVariableCached0),
            1 => self.emit(Op::EvalLocalVariableCached1),
            2 => self.emit(Op::EvalLocalVariableCached2),
            3 => self.emit(Op::EvalLocalVariableCached3),
            4 => self.emit(Op::EvalLocalVariableCached4),
            5 => self.emit(Op::EvalLocalVariableCached5),
            index => self.emit_with(Op::EvalLocalVariableCached, index.into()),
        }
    }

    fn emit_expr_object(&mut self, e: &'a Expr, scp: usize) -> Done<()> {
        match &e.kind {
            E::Level => return self.emit(Op::GetLevelObject),
            E::Anim => return self.emit(Op::GetAnimObject),
            E::SelfKw => return self.emit(Op::GetSelfObject),
            E::Identifier(name) => {
                let index = self.variable_access(name, e.pos, scp)?;

                return self.emit_with(Op::EvalLocalVariableObjectCached, index.into());
            }
            E::Array(pair) => self.emit_expr_array(&pair[0], &pair[1], scp)?,
            E::Field(obj, field) => self.emit_expr_field(obj, field, e.pos, scp)?,
            E::Call(call) => self.emit_expr_call(call, scp, false)?,
            E::Method(obj, call) => self.emit_expr_method(obj, call, scp, false)?,
            _ => return Err(at(e.pos, "not an object")),
        }

        self.emit(Op::CastFieldObject)
    }

    fn emit_expr_vector(&mut self, x: &'a Expr, y: &'a Expr, z: &'a Expr, scp: usize) -> Done<()> {
        let literal = |e: &Expr| match (&e.kind, self.spec.props.measured) {
            (_, true) => self.fold(e, 0).map(Folded::text),
            (E::Integer(v) | E::Float(v), false) => Some(v.clone()),
            _ => None,
        };

        match (literal(x), literal(y), literal(z)) {
            (Some(a), Some(b), Some(c)) => self.emit_data(Op::GetVector, [a, b, c]),
            _ => {
                self.emit_expr(z, scp)?;
                self.emit_expr(y, scp)?;
                self.emit_expr(x, scp)?;

                self.emit(Op::vector)
            }
        }
    }

    fn emit_expr_animation(&mut self, value: &str, pos: Pos) -> Done<()> {
        let tree = self.animtree("animation", pos)?;

        self.emit_data(Op::GetAnimation, [tree, value.into()])
    }

    fn emit_expr_animtree(&mut self, pos: Pos) -> Done<()> {
        let tree = self.animtree("animtree", pos)?;

        self.emit_with(Op::GetAnimTree, tree)
    }

    fn animtree(&mut self, what: &str, pos: Pos) -> Done<Text> {
        if self.animname.is_empty() {
            return Err(at(pos, format!("trying to use {what} without specified using animtree")));
        }

        match std::mem::replace(&mut self.animload, true) {
            true => Ok(Text::new()),
            false => Ok(self.animname.clone()),
        }
    }

    fn fold(&self, e: &Expr, depth: usize) -> Option<Folded> {
        if depth > FOLD_DEPTH {
            return None;
        }

        let deeper = |e: &Expr| self.fold(e, depth + 1);

        match &e.kind {
            E::Paren(inner) => deeper(inner),
            E::Identifier(name) => self.constants.get(name).and_then(|value| deeper(value)),
            E::Integer(text) => Some(Folded::Int(atoll(text))),
            E::Float(text) => stof(text).map(Folded::Float),
            E::Negate(value) => match deeper(value)? {
                Folded::Int(a) => Some(Folded::Int(a.wrapping_neg())),
                Folded::Float(a) => Some(Folded::Float(-a)),
            },
            E::Binary(op, pair) => {
                let (lhs, rhs) = (deeper(&pair[0])?, deeper(&pair[1])?);
                if let (Folded::Int(a), Folded::Int(b)) = (lhs, rhs) {
                    let shift = (b & 63) as u32;
                    match op {
                        Bin::Add => return Some(Folded::Int(a.wrapping_add(b))),
                        Bin::Sub => return Some(Folded::Int(a.wrapping_sub(b))),
                        Bin::Mul => return Some(Folded::Int(a.wrapping_mul(b))),
                        Bin::Shl => return Some(Folded::Int(a.wrapping_shl(shift))),
                        Bin::Shr => return Some(Folded::Int(a >> shift)),
                        Bin::BitOr => return Some(Folded::Int(a | b)),
                        Bin::BitAnd => return Some(Folded::Int(a & b)),
                        Bin::BitExOr => return Some(Folded::Int(a ^ b)),
                        Bin::Mod if b == 0 => return None,
                        Bin::Mod => return Some(Folded::Int(a.wrapping_rem(b))),
                        Bin::Div => {}
                        _ => return None,
                    }
                }

                let (a, b) = (lhs.as_float(), rhs.as_float());

                match op {
                    Bin::Add => Some(Folded::Float(a + b)),
                    Bin::Sub => Some(Folded::Float(a - b)),
                    Bin::Mul => Some(Folded::Float(a * b)),
                    Bin::Div if b != 0.0 => Some(Folded::Float(a / b)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn emit_expr_integer(&mut self, text: &str) -> Done<()> {
        let value = atoll(text);
        let magnitude = || text.get(1..).unwrap_or("").into();

        match value {
            0 => self.emit(Op::GetZero),
            1..=255 => self.emit_with(Op::GetByte, text.into()),
            -255..=-1 => self.emit_with(Op::GetNegByte, magnitude()),
            256..=65535 => self.emit_with(Op::GetUnsignedShort, text.into()),
            -65535..=-256 => self.emit_with(Op::GetNegUnsignedShort, magnitude()),
            _ if self.spec.engine == Engine::Iw9 => match value {
                65536..=4294967295 => self.emit_with(Op::GetUnsignedInt, text.into()),
                -4294967295..=-65536 => self.emit_with(Op::GetNegUnsignedInt, magnitude()),
                _ => self.emit_with(Op::GetInteger64, text.into()),
            },
            _ => self.emit_with(Op::GetInteger, text.into()),
        }
    }

    fn emit_create_local_vars(&mut self, scp: usize) -> Done<()> {
        let s = &self.arena[scp];
        if s.create_count == s.public_count {
            return Ok(());
        }

        for i in s.create_count as usize..s.vars.len().min(s.public_count as usize) {
            self.create(i, scp)?;
        }

        self.arena[scp].create_count = self.arena[scp].public_count;

        Ok(())
    }

    fn emit_remove_local_vars(&mut self, scp: usize) -> Done<()> {
        let s = &self.arena[scp];
        if s.abort == Abort::None {
            let count = s.create_count.wrapping_sub(s.public_count);
            if count > 0 {
                self.emit_with(Op::RemoveLocalVariables, count.into())?;
            }
        }

        Ok(())
    }

    fn emit_data(&mut self, op: Op, data: impl IntoIterator<Item = Text>) -> Done<()> {
        let size = self.spec.opcode_size(op)?;
        let from = self.func.data.len() as u32;
        self.func.data.extend(data);

        self.func.insts.push(Inst {
            index: self.index,
            size,
            pos: self.debug_pos,
            op,
            from,
            count: self.func.data.len() as u32 - from,
        });

        self.index += size;

        Ok(())
    }

    fn emit(&mut self, op: Op) -> Done<()> {
        self.emit_data(op, [])
    }

    fn emit_with(&mut self, op: Op, data: Text) -> Done<()> {
        self.emit_data(op, [data])
    }

    fn emit_cached(&mut self, [first, other]: [Op; 2], name: &str, pos: Pos, scp: usize) -> Done<()> {
        match self.variable_access(name, pos, scp)? {
            0 => self.emit(first),
            index => self.emit_with(other, index.into()),
        }
    }

    fn widen(&mut self, by: u32) {
        if let Some(last) = self.func.insts.last_mut() {
            last.size += by;
        }

        self.index += by;
    }

    fn insert_label(&mut self, name: &str) {
        match self.func.labels.get(&self.index).cloned() {
            Some(held) => {
                for inst in &self.func.insts {
                    let jumps = matches!(
                        inst.op,
                        Op::JumpOnFalse | Op::JumpOnTrue | Op::JumpOnFalseExpr | Op::JumpOnTrueExpr | Op::jump | Op::jumpback | Op::switch
                    );

                    if jumps
                        && let Some(first) = self.func.data[inst.operands()].first_mut()
                        && first == name
                    {
                        *first = held.clone();
                    }
                }
            }
            None => {
                self.func.labels.insert(self.index, name.into());
            }
        }
    }

    fn insert_label_here(&mut self) -> Text {
        if let Some(held) = self.func.labels.get(&self.index) {
            return held.clone();
        }

        self.label_idx += 1;
        let name = text!("loc_{}", self.label_idx);
        self.func.labels.insert(self.index, name.clone());

        name
    }

    fn create_label(&mut self) -> Text {
        self.label_idx += 1;

        text!("loc_{}", self.label_idx)
    }

    fn new_scope(&mut self, key: usize) -> usize {
        if let Some(index) = self.scopes.get(&key) {
            return *index;
        }

        self.arena.push(Scope::default());
        let index = self.arena.len() - 1;
        self.scopes.insert(key, index);

        index
    }

    fn scope_of(&self, key: usize, pos: Pos) -> Done<usize> {
        self.scopes
            .get(&key)
            .copied()
            .ok_or_else(|| at(pos, "internal: block without a scope"))
    }

    fn process_function(&mut self, f: &'a Function) -> Done<()> {
        let scp = self.new_scope(key(&f.body));
        for p in &f.params {
            self.variable_register(&p.value, scp);
        }

        self.process_block(&f.body, scp)
    }

    fn process_block(&mut self, block: &'a Block, scp: usize) -> Done<()> {
        for stmt in &block.list {
            self.process_stmt(stmt, scp)?;
        }

        Ok(())
    }

    fn process_stmt(&mut self, stmt: &'a Stmt, scp: usize) -> Done<()> {
        match &stmt.kind {
            S::Comp(block) => self.process_block(block, scp),
            S::Dev(block, level) => match self.keep_dev(*level) {
                true => self.process_block(block, scp),
                false => Ok(()),
            },
            S::Expr(e) => match &e.kind {
                E::Increment(lvalue, _) | E::Decrement(lvalue, _) => {
                    self.process_expr(lvalue, scp);

                    Ok(())
                }
                E::Assign(_, pair) => {
                    self.process_expr(&pair[0], scp);

                    Ok(())
                }
                E::Call(_) | E::Method(..) | E::Empty => Ok(()),
                _ => Err(at(stmt.pos, "unknown expr statement expression")),
            },
            S::Waittill(on) => {
                for arg in &on.args {
                    match arg.identifier() {
                        Some(name) => self.variable_register(name, scp),
                        None => return Err(at(arg.pos, "illegal waittill param, must be a local variable")),
                    }
                }

                Ok(())
            }
            S::If { body, .. } => {
                let scp_then = self.new_scope(key(&**body));
                scope::copy(&mut self.arena, scp, scp_then);
                self.process_stmt(body, scp_then)?;
                scope::merge(&mut self.arena, scp, &[scp_then]);

                Ok(())
            }
            S::IfElse { then, other, .. } => {
                let mut childs = Vec::new();
                let scp_then = self.new_scope(key(&**then));
                let scp_else = self.new_scope(key(&**other));
                scope::copy(&mut self.arena, scp, scp_then);
                self.process_stmt(then, scp_then)?;

                let mut abort = self.arena[scp_then].abort;
                if abort == Abort::None {
                    childs.push(scp_then);
                }

                scope::copy(&mut self.arena, scp, scp_else);
                self.process_stmt(other, scp_else)?;

                if self.arena[scp_else].abort <= abort {
                    abort = self.arena[scp_else].abort;
                    if abort == Abort::None {
                        childs.push(scp_else);
                    }
                }

                self.arena[scp_then].leaves = self.arena[scp_then].abort != Abort::None;
                self.arena[scp_else].leaves = self.arena[scp_else].abort != Abort::None;

                if self.arena[scp].abort == Abort::None {
                    self.arena[scp].abort = abort;
                }

                scope::append(&mut self.arena, scp, &childs);
                scope::merge(&mut self.arena, scp, &childs);

                Ok(())
            }
            S::While { test, body } | S::DoWhile { test, body } => {
                let const_cond = self.is_constant_condition(test)?;
                let saved = self.enter_loop();
                let scp_body = self.new_scope(key(&**body));
                scope::copy(&mut self.arena, scp, scp_body);
                self.process_iterated(body, scp, scp_body)?;

                if const_cond {
                    scope::append(&mut self.arena, scp, &self.break_blks);
                }

                scope::merge(&mut self.arena, scp, &[scp_body]);
                self.leave_loop(saved);

                Ok(())
            }
            S::For { init, test, iter, body } => {
                let const_cond = self.is_constant_condition(test)?;
                let scp_body = self.new_scope(key(&**body));
                let scp_iter = self.new_scope(key(&**iter));
                self.process_stmt(init, scp)?;
                let saved = self.enter_loop();
                scope::copy(&mut self.arena, scp, scp_body);
                scope::copy(&mut self.arena, scp, scp_iter);
                self.process_iterated(body, scp, scp_body)?;
                self.process_stmt(iter, scp_iter)?;
                scope::append(&mut self.arena, scp, &[scp_iter]);
                scope::merge(&mut self.arena, scp, &[scp_iter]);

                if const_cond {
                    scope::append(&mut self.arena, scp, &self.break_blks);
                }

                scope::merge(&mut self.arena, scp, &[scp_body]);
                self.leave_loop(saved);

                Ok(())
            }
            S::Foreach(each) => {
                let Foreach {
                    value,
                    index,
                    array,
                    key: k,
                    body,
                    use_key,
                    ..
                } = &**each;

                let foreach = self.spec.props.foreach;
                let scp_body = self.new_scope(key(&**body));
                let scp_iter = self.new_scope(key(k));
                self.process_expr(array, scp);

                if foreach {
                    self.process_expr(k, scp);
                }

                if foreach && *use_key {
                    self.process_expr(index, scp);
                }

                let saved = self.enter_loop();
                scope::copy(&mut self.arena, scp, scp_body);
                scope::copy(&mut self.arena, scp, scp_iter);
                self.process_expr(value, scp_body);
                self.process_iterated(body, scp, scp_body)?;

                if !foreach {
                    self.process_expr(k, scp_iter);
                }

                scope::append(&mut self.arena, scp, &[scp_iter]);
                scope::merge(&mut self.arena, scp, &[scp_iter]);
                scope::merge(&mut self.arena, scp, &[scp_body]);
                self.leave_loop(saved);

                Ok(())
            }
            S::Switch { body, .. } => self.process_switch(body, scp),
            S::Break => {
                if self.arena[scp].abort == Abort::None {
                    self.break_blks.push(scp);
                    self.arena[scp].abort = Abort::Break;
                }

                Ok(())
            }
            S::Continue => {
                if self.arena[scp].abort == Abort::None {
                    self.continue_blks.push(scp);
                    self.arena[scp].abort = Abort::Continue;
                }

                Ok(())
            }
            S::Return(_) => {
                if self.arena[scp].abort == Abort::None {
                    self.arena[scp].abort = Abort::Return;
                }

                Ok(())
            }
            S::Endon(_)
            | S::Notify(_)
            | S::Wait(_)
            | S::Waittillmatch(_)
            | S::Waittillframeend
            | S::Waitframe
            | S::Case { .. }
            | S::Default { .. }
            | S::Breakpoint
            | S::ProfBegin(_)
            | S::ProfEnd(_)
            | S::Assert(_)
            | S::AssertEx(_)
            | S::AssertMsg(_) => Ok(()),
        }
    }

    fn process_iterated(&mut self, body: &'a Stmt, scp: usize, scp_body: usize) -> Done<()> {
        self.process_stmt(body, scp_body)?;
        self.continue_blks.push(scp_body);

        for one in &self.continue_blks {
            scope::append(&mut self.arena, scp, &[*one]);
        }

        Ok(())
    }

    fn process_switch(&mut self, body: &'a Block, scp: usize) -> Done<()> {
        let mut bodies = Vec::new();
        let mut default = None;
        let old_breaks = std::mem::take(&mut self.break_blks);
        for entry in &body.list {
            let list = match &entry.kind {
                S::Case { body, .. } => body,
                S::Default { body } => body,
                _ => continue,
            };

            let scp_body = self.new_scope(key(list));
            if matches!(entry.kind, S::Default { .. }) {
                default = Some(scp_body);
            }

            scope::copy(&mut self.arena, scp, scp_body);
            self.process_block(list, scp_body)?;
            self.arena[scp_body].leaves = self.arena[scp_body].abort != Abort::None;
            bodies.push(scp_body);
        }

        if default.is_some() {
            let on = |body: &usize| self.arena[*body].abort == Abort::None;
            let last = bodies.last().copied().filter(on);
            if last.is_some() || !self.break_blks.is_empty() {
                self.break_blks.extend(default.filter(on));
                self.break_blks.extend(last);
            }

            scope::append(&mut self.arena, scp, &self.break_blks);
            scope::mark_breaks(&mut self.arena, scp, &self.break_blks);
            bodies.retain(|body| self.arena[*body].breaks);
            scope::merge(&mut self.arena, scp, &bodies);
        }

        self.break_blks = old_breaks;

        Ok(())
    }

    fn process_expr(&mut self, e: &'a Expr, scp: usize) {
        match &e.kind {
            E::Identifier(name) => self.variable_register(name, scp),
            E::Array(pair) => self.process_expr(&pair[0], scp),
            E::Tuple { list, temp } => {
                self.process_expr(temp, scp);
                for entry in list {
                    self.process_expr(entry, scp);
                }
            }
            _ => {}
        }
    }

    fn variable_register(&mut self, name: &str, scp: usize) {
        if self.arena[scp].vars.iter().any(|v| v.name == name) {
            return;
        }

        let create = match self.stackframe.iter().position(|n| n == name) {
            Some(i) => i,
            None => {
                self.stackframe.push(name.into());

                self.stackframe.len() - 1
            }
        };

        self.arena[scp].vars.push(Var {
            name: name.into(),
            create: create as u8,
            init: false,
        });
    }

    fn slot(&self, name: &str, create: u8) -> Text {
        match self.spec.props.hash {
            true => name.into(),
            false => create.into(),
        }
    }

    fn create(&mut self, i: usize, scp: usize) -> Done<()> {
        self.arena[scp].vars[i].init = true;
        let var = &self.arena[scp].vars[i];

        self.emit_with(Op::CreateLocalVariable, self.slot(&var.name, var.create))
    }

    fn create_before(&mut self, i: usize, scp: usize) -> Done<()> {
        for j in 0..i {
            if !self.arena[scp].vars[j].init {
                self.create(j, scp)?;
            }
        }

        Ok(())
    }

    fn variable_at(&self, name: &str, pos: Pos, scp: usize) -> Done<usize> {
        self.arena[scp]
            .find(0, name)
            .ok_or_else(|| at(pos, format!("local variable '{name}' not found")))
    }

    fn made_before(&self, lvalue: &Expr, scp: usize) -> Done<()> {
        if let E::Array(pair) = &lvalue.kind
            && let E::Identifier(name) = &pair[0].kind
            && !self.spec.props.measured
            && !self.variable_initialized(name, pair[0].pos, scp)?
        {
            return Err(at(lvalue.pos, "internal: var created but not set"));
        }

        Ok(())
    }

    fn variable_initialized(&self, name: &str, pos: Pos, scp: usize) -> Done<bool> {
        Ok(self.arena[scp].vars[self.variable_at(name, pos, scp)?].init)
    }

    fn variable_initialize(&mut self, name: &str, pos: Pos, scp: usize) -> Done<u8> {
        let i = self.variable_at(name, pos, scp)?;
        if self.arena[scp].vars[i].init {
            let said = match self.spec.props.measured {
                true => "already initialized",
                false => "not found",
            };

            return Err(at(pos, format!("local variable '{name}' {said}")));
        }

        self.create_before(i, scp)?;
        self.arena[scp].vars[i].init = true;
        self.arena[scp].create_count = i as u32 + 1;

        Ok(self.arena[scp].vars[i].create)
    }

    fn variable_create(&mut self, name: &str, pos: Pos, scp: usize) -> Done<u8> {
        let i = self.variable_at(name, pos, scp)?;
        if !self.arena[scp].vars[i].init {
            self.create_before(i, scp)?;
            self.create(i, scp)?;
            self.arena[scp].create_count = i as u32 + 1;
        }

        Ok(self.arena[scp].depth(i))
    }

    fn variable_access(&self, name: &str, pos: Pos, scp: usize) -> Done<u8> {
        let i = self.variable_at(name, pos, scp)?;

        match self.arena[scp].vars[i].init {
            true => Ok(self.arena[scp].depth(i)),
            false => Err(at(pos, format!("local variable '{name}' not initialized"))),
        }
    }

    fn function_pos(&self, call: &Call, name: &Name) -> Pos {
        match self.spec.props.measured {
            true => name.pos,
            false => call.pos,
        }
    }

    fn resolve_function_type(&self, path: &str, name: &str, pos: Pos) -> Done<(CallType, Text)> {
        if !path.is_empty() {
            return Ok((CallType::Far, path.into()));
        }

        if self.spec.has_builtin(name) {
            return Ok((CallType::Builtin, Text::new()));
        }

        self.resolve_script(name)
            .ok_or_else(|| at(pos, "couldn't determine function call type"))
    }

    fn resolve_script(&self, name: &str) -> Option<(CallType, Text)> {
        if self.localfuncs.contains(name) {
            return Some(match self.spec.props.farcall {
                true => (CallType::Far, Text::new()),
                false => (CallType::Local, Text::new()),
            });
        }

        let path = self.includecall(name).or_else(|| self.includes.unread.first().cloned())?;

        Some((CallType::Far, path))
    }

    fn resolve_reference_type(&self, path: &str, name: &str, pos: Pos) -> Done<(CallType, Text, bool)> {
        if !path.is_empty() {
            return Ok((CallType::Far, path.into(), false));
        }

        if self.spec.has_func(name) {
            return Ok((CallType::Builtin, Text::new(), false));
        }

        if self.spec.has_meth(name) {
            return Ok((CallType::Builtin, Text::new(), true));
        }

        match self.resolve_script(name) {
            Some((kind, path)) => Ok((kind, path, false)),
            None => Err(at(pos, "couldn't determine function reference type")),
        }
    }

    fn is_constant_condition(&self, e: &Expr) -> Done<bool> {
        let holds = match &e.kind {
            E::Empty | E::True => true,
            E::False => false,
            E::Integer(value) if self.spec.props.measured => reads_nonzero(value),
            E::Integer(value) => stoi(value).ok_or_else(|| at(e.pos, "integer literal out of range"))? != 0,
            _ => return Ok(false),
        };

        match holds {
            true => Ok(true),
            false => Err(at(e.pos, "condition can't be always false")),
        }
    }
}

const FOLD_DEPTH: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Folded {
    Int(i64),
    Float(f32),
}

impl Folded {
    fn as_float(self) -> f32 {
        match self {
            Folded::Int(value) => value as f32,
            Folded::Float(value) => value,
        }
    }

    fn text(self) -> Text {
        match self {
            Folded::Int(value) => value.into(),
            Folded::Float(value) => float_string(value),
        }
    }
}

fn hash_string(value: &str) -> Option<(Op, &str)> {
    let (kind, hex) = value.split_at_checked(5)?;
    let (op, digits) = match kind {
        "dvar_" => (Op::GetDvarHash, 16),
        "enum_" => (Op::GetEnumHash, 16),
        "stat_" => (Op::GetStatHash, 16),
        "hunk_" => (Op::GetUnkxHash, 8),
        _ => return None,
    };

    (hex.len() == digits && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some((op, hex))
}

fn float_string(value: f32) -> Text {
    let text = text!("{value}");

    match text.contains('.') {
        true => text,
        false => text!("{text}.0"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::front::{Front, parse};
    use crate::iw::{IW8, IW9, Spec};

    pub(crate) fn funcs(source: &str, spec: &Spec) -> Vec<Func> {
        let front = Front {
            dev: true,
            waitframe: true,
            boolfuncs: true,
            foreach: spec.props.foreach,
            dev2: false,
            measured: spec.props.measured,
            label: spec.label,
        };

        let program = parse("t.gsc", source, front, &|_| crate::Include::Missing, "", false)
            .0
            .expect("parses");

        let includes = Includes::default();

        Compiler::new(spec.into(), &includes, true).compile(&program).expect("compiles")
    }

    fn ops(func: &Func) -> Vec<&'static str> {
        func.insts.iter().map(|i| i.op.name()).collect()
    }

    fn operands<'a>(func: &'a Func, inst: &Inst) -> &'a [Text] {
        &func.data[inst.operands()]
    }

    #[test]
    fn locals_are_created_where_gsc_tool_creates_them() {
        let f = &funcs("f(a)\n{\n    x = a;\n    return x;\n}\n", &IW8)[0];
        assert_eq!(
            ops(f),
            vec![
                "OP_FormalParams",
                "OP_EvalLocalVariableCached0",
                "OP_SetNewLocalVariableFieldCached0",
                "OP_EvalLocalVariableCached0",
                "OP_Return",
                "OP_End",
            ]
        );

        assert_eq!(operands(f, &f.insts[0]), ["1", "0"]);
        assert_eq!(operands(f, &f.insts[2]), ["1"]);
    }

    #[test]
    fn iw9_names_its_locals_and_calls_far() {
        let fs = funcs("f(a)\n{\n    x = a;\n    g();\n}\ng()\n{\n}\n", &IW9);
        let f = &fs[0];
        assert_eq!(operands(f, &f.insts[0]), ["1", "a"]);
        assert_eq!(f.insts[2].op, Op::SetNewLocalVariableFieldCached0);
        assert_eq!(operands(f, &f.insts[2]), ["x"]);

        let call = f.insts.iter().find(|i| i.op == Op::ScriptFarFunctionCall).expect("far call");
        assert_eq!(operands(f, call), ["", "g"]);
        assert_eq!(call.size, 5);
        assert_eq!(f.insts[2].size, 9);
    }

    #[test]
    fn jumps_share_a_label_that_lands_on_the_same_place() {
        let f = &funcs(
            "f(a)\n{\n    if (a)\n    {\n        if (a)\n            a = 1;\n    }\n    wait 1;\n}\n",
            &IW8,
        )[0];

        let targets: Vec<&Text> = f
            .insts
            .iter()
            .filter(|i| i.op == Op::JumpOnFalse)
            .map(|i| &operands(f, i)[0])
            .collect();

        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0], targets[1]);
    }
}
