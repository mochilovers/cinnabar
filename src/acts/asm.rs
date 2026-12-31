use std::collections::BTreeSet;
use std::rc::Rc;

use crate::{FxMap, FxSet};

use super::ir::{Arg, Call, CaseValue, Function, Inst, Local, Text, VAR_VARIADIC, Vm};
use super::node::*;
use super::opcode::Op;

const MISSING: Node = Node::Word("undefined /* no value in the file */");

#[derive(Clone, Debug)]
enum Late {
    Op { left: Node, op: &'static str },
    Ternary { cond: Node, value: Node, reverse: bool },
}

#[derive(Clone, Debug, Default)]
struct Loc {
    handled: bool,
    stack: Vec<Node>,
    object: Option<Node>,
    field: Option<Node>,
    late: Vec<Late>,
}

pub struct Ctx<'a> {
    pub vm: Vm,
    pub f: &'a Function,
    handled: Vec<bool>,
    has_loc: Vec<bool>,
    max_loc: i32,
    locs: FxMap<i32, Loc>,
    waiting: BTreeSet<i32>,
    stack: Vec<Node>,
    object: Option<Node>,
    field: Option<Node>,
    pub stmts: Vec<Stmt>,
    last_op: i32,
    pub vars: Vec<Local>,
    pub refs: FxMap<u64, i32>,
    pub anim_tree: Option<Text>,
    pub defaults: FxMap<u64, Node>,
    pub dev_blocks: Vec<(i32, i32)>,
    pub temps: &'a Temps,
    pub fault: Option<String>,
}

#[derive(Default)]
pub struct Temps {
    pub acts: bool,
    pub tmp: u64,
    pub rnd: FxSet<u64>,
    pub each_keys: FxSet<u64>,
    pub getfirstarraykey: u64,
    pub getnextarraykey: u64,
    pub getarraykeys: u64,
    pub dev_calls: Vec<u64>,
    pub datatypes: Vec<(u64, &'static str)>,
    pub known: Vec<(u64, &'static str)>,
}

impl Temps {
    #[inline]
    pub fn is_rnd(&self, name: u64) -> bool {
        self.rnd.contains(&name)
    }
}

fn scaled(vector: &Node, factor: &Node) -> Option<Node> {
    let (Node::Vector(parts), Node::Float(factor)) = (vector, factor) else {
        return None;
    };

    if !factor.is_finite() || *factor <= 0.0 || *factor == 1.0 {
        return None;
    }

    let parts: Option<Vec<f32>> = parts
        .iter()
        .map(|part| match part {
            Node::Float(part) if matches!(*part, -1.0 | 0.0 | 1.0) => Some(part * factor),
            _ => None,
        })
        .collect();

    let parts = parts.filter(|parts| parts.iter().any(|part| *part != 0.0))?;

    Some(Node::Vector(parts.into_iter().map(Node::Float).collect()))
}

const ERROR_VAR: u64 = 0x3d2d2d2d2d2d2d2d;

impl<'a> Ctx<'a> {
    pub fn new(vm: Vm, f: &'a Function, temps: &'a Temps) -> Ctx<'a> {
        let n = f.insts.len();
        let mut ctx = Ctx {
            vm,
            f,
            handled: vec![false; n],
            has_loc: vec![false; n],
            max_loc: i32::MIN,
            locs: FxMap::default(),
            waiting: BTreeSet::new(),
            stack: Vec::with_capacity(16),
            object: None,
            field: None,
            stmts: Vec::with_capacity(n / 2 + 4),
            last_op: -1,
            vars: Vec::new(),
            refs: FxMap::default(),
            anim_tree: None,
            defaults: FxMap::default(),
            dev_blocks: Vec::new(),
            temps,
            fault: None,
        };

        ctx.push_location(0);

        ctx
    }

    #[inline]
    fn rel(&self, at: usize) -> i32 {
        (at as i32).wrapping_sub(self.f.address as i32)
    }

    #[inline]
    fn pos_of(&self, rel_at: i32) -> Option<usize> {
        let base = self.f.address as i32;

        self.f
            .insts
            .binary_search_by_key(&rel_at, |inst| (inst.at as i32).wrapping_sub(base))
            .ok()
    }

    fn push_location(&mut self, at: i32) -> &mut Loc {
        if at > self.max_loc {
            self.max_loc = at;
        }

        let pos = self.pos_of(at);
        let already_handled = pos.is_some_and(|p| self.handled[p]);
        if let Some(p) = pos {
            self.has_loc[p] = true;
        }

        let (stack, object, field) = (&self.stack, &self.object, &self.field);
        let loc = self.locs.entry(at).or_default();
        if already_handled {
            loc.handled = true;
        }

        if !loc.handled {
            self.waiting.insert(at);
        }

        if loc.object.is_none() {
            loc.object = object.clone();
        }

        if loc.field.is_none() {
            loc.field = field.clone();
        }

        if loc.stack.is_empty() && !loc.handled {
            loc.stack = stack.clone();
        }

        loc
    }

    fn handled(&mut self, at: i32) {
        if at > self.max_loc {
            self.max_loc = at;
        }

        if let Some(loc) = self.locs.get_mut(&at) {
            loc.handled = true;
        }

        self.waiting.remove(&at);
    }

    fn closes_loop(&self, at: i32) -> bool {
        let Some(pos) = self.pos_of(at) else { return false };

        let mut jumps = self.f.insts[pos..].iter().map_while(|inst| match inst.arg {
            Arg::Jump(target) if matches!(inst.op, Op::Jump | Op::IwJumpBack) => Some(self.rel(target)),
            _ => None,
        });

        jumps.any(|target| target < at)
    }

    fn next_location(&mut self) -> Option<i32> {
        let at = *self.waiting.first()?;
        let loc = self.locs.get_mut(&at)?;
        self.stack = std::mem::take(&mut loc.stack);
        self.object = loc.object.take();
        self.field = loc.field.take();

        Some(at)
    }

    fn push(&mut self, node: Node) {
        self.stack.push(node);
    }

    fn pop_name(&mut self) -> Node {
        match self.pop() {
            name @ Node::Var(_) => Node::Named(Rc::new(name)),
            name => name,
        }
    }

    fn pop(&mut self) -> Node {
        self.stack.pop().unwrap_or(MISSING)
    }

    fn take(&mut self, n: usize) -> Vec<Node> {
        (0..n).map(|_| self.pop()).collect()
    }

    fn take_mark(&mut self) -> bool {
        let marked = matches!(self.peek(), Some(Node::Empty(_)));
        if marked {
            self.pop();
        }

        marked
    }

    fn peek(&self) -> Option<&Node> {
        self.stack.last()
    }

    fn object(&self) -> Node {
        self.object.clone().unwrap_or(Node::Word("<error objectid>"))
    }

    fn cast_call(&mut self) {
        if self.object.is_none() && matches!(self.peek(), Some(Node::Call { .. })) {
            self.object = Some(self.pop());
        }
    }

    fn field(&self) -> Node {
        self.field.clone().unwrap_or(Node::Word("<error fieldid>"))
    }

    fn assign(&mut self, left: Node, value: Node) {
        self.push(Node::set(left, value));
        self.complete();
    }

    fn complete(&mut self) {
        if !self.stack.is_empty() && self.last_op != -1 {
            let node = self.pop();
            self.stmts.push(Stmt { node, loc: self.last_op });
            self.last_op = -1;
        }
    }

    fn var(&mut self, place: u8) -> u64 {
        match self.vars.get(place as usize) {
            Some(local) => {
                let name = local.name;
                *self.refs.entry(name).or_default() += 1;

                name
            }
            None => ERROR_VAR,
        }
    }

    fn register(&mut self, local: Local) {
        if self.vars.is_empty() {
            self.vars.reserve(16);
            self.vars.push(Local { name: ERROR_VAR, flags: 0 });
        }

        self.vars.insert(0, local);
    }

    pub fn locals(&self) -> impl Iterator<Item = u64> {
        self.vars.iter().map(|local| local.name)
    }

    pub fn params(&self) -> &[Local] {
        let n = self.f.params as usize;
        if self.vars.len() <= n {
            return &[];
        }

        let end = self.vars.len() - 1;

        &self.vars[end - n..end]
    }

    pub fn run(&mut self) {
        while let Some(start) = self.next_location() {
            let Some(mut pos) = self.pos_of(start) else {
                self.fault = Some(format!("a jump lands inside an opcode at {start:#x}"));
                self.handled(start);
                continue;
            };

            loop {
                let inst = &self.f.insts[pos];
                let at = self.rel(inst.at);
                self.handled[pos] = true;

                if at > self.max_loc {
                    self.max_loc = at;
                }

                if self.last_op == -1 {
                    self.last_op = at;
                }

                if self.has_loc[pos] {
                    self.waiting.remove(&at);
                    self.half_ternary(at);

                    let late = if let Some(l) = self.locs.get_mut(&at) {
                        l.handled = true;

                        std::mem::take(&mut l.late)
                    } else {
                        Vec::new()
                    };

                    for op in late.into_iter().rev() {
                        self.late(op);
                    }
                }

                let next = self
                    .f
                    .insts
                    .get(pos + 1)
                    .map_or((self.f.end - self.f.address) as i32, |i| self.rel(i.at));

                if self.handle(inst, at, next) {
                    break;
                }

                pos += 1;
                if pos >= self.f.insts.len() {
                    break;
                }
            }
        }

        self.locs.clear();
        self.stack.clear();
        self.object = None;
        self.field = None;
    }

    fn half_ternary(&mut self, at: i32) {
        if !matches!(self.peek(), Some(node) if !matches!(node, Node::Empty(_))) {
            return;
        }

        let [.., first, second] = &self.stmts[..] else { return };
        let (Some(test), Some(over)) = (first.node.jump(), second.node.jump()) else {
            return;
        };

        let fits = over.kind == JumpKind::Goto && over.target == at && test.kind.conditional() && test.target > over.at;
        let Some(cond) = test.cond.as_deref().filter(|_| fits) else {
            return;
        };

        let (cond, reverse) = (cond.clone().into_bool(), test.kind != JumpKind::OnFalse);
        self.last_op = first.loc;
        self.stmts.truncate(self.stmts.len() - 2);
        self.late(Late::Ternary {
            cond,
            value: MISSING,
            reverse,
        });
    }

    fn late(&mut self, op: Late) {
        match op {
            Late::Op { left, op } => {
                let right = self.pop();
                if op == "&&"
                    && let Some(node) = self.is_false(&left, &right)
                {
                    self.push(node);

                    return;
                }

                self.push(Node::Binary {
                    op,
                    sides: Rc::new([left, right]),
                    boolish: op != "??",
                });
            }
            Late::Ternary { cond, value, reverse } => {
                let last = self.pop();
                if reverse && let Some(node) = self.coalesce(&cond, &last, &value) {
                    self.push(node);

                    return;
                }

                if !reverse && let Some(node) = self.safe_access(&cond, &value, &last) {
                    self.push(node);

                    return;
                }

                let node = match reverse {
                    true => Node::Ternary(Rc::new([cond, last, value])),
                    false => Node::Ternary(Rc::new([cond, value, last])),
                };

                self.push(node);
            }
        }
    }

    fn coalesce(&mut self, cond: &Node, defined: &Node, otherwise: &Node) -> Option<Node> {
        let Node::IsDefined(inner) = cond else { return None };
        let t = inner.var()?;
        if defined.var() != Some(t) {
            return None;
        }

        let a = self.take_tmp_set(t)?;

        Some(Node::Binary {
            op: "??",
            sides: Rc::new([a, otherwise.clone()]),
            boolish: false,
        })
    }

    fn take_tmp_set(&mut self, t: u64) -> Option<Node> {
        if t != self.temps.tmp || self.temps.tmp == 0 {
            return None;
        }

        let last = self.stmts.last()?;
        let Node::Set { sides, op: None, .. } = &last.node else {
            return None;
        };

        if sides[0].var() != Some(t) {
            return None;
        }

        let a = sides[1].clone();
        let loc = last.loc;
        self.stmts.pop();
        self.last_op = loc;

        Some(a)
    }

    fn safe_access(&mut self, cond: &Node, value: &Node, otherwise: &Node) -> Option<Node> {
        let Node::IsDefined(inner) = cond else { return None };
        let t = inner.var()?;
        let Node::Access(parts) = value else { return None };
        let [object, field] = &**parts;
        if object.var() != Some(t) || !matches!(otherwise, Node::Undefined) || !matches!(field, Node::Var(_) | Node::Word("size")) {
            return None;
        }

        let a = self.take_tmp_set(t)?;

        Some(Node::SafeAccess(Rc::new([a, field.clone()])))
    }

    fn is_false(&mut self, left: &Node, right: &Node) -> Option<Node> {
        let Node::IsDefined(inner) = left else { return None };
        let t = inner.var()?;
        let Node::Binary { op, sides, .. } = right else { return None };
        if sides[0].var() != Some(t) || sides[1].int() != Some(0) || !matches!(*op, "==" | "!=") {
            return None;
        }

        let not = *op == "!=";
        let value = self.take_tmp_set(t)?;

        Some(Node::IsFalse {
            value: Rc::new(value),
            not,
        })
    }

    fn fail(&mut self, words: String) {
        if self.fault.is_none() {
            self.fault = Some(words);
        }
    }

    fn handle(&mut self, inst: &Inst, at: i32, next: i32) -> bool {
        use Op::*;

        let op = inst.op;
        match (op, &inst.arg) {
            (CheckClearParams, _) => self.last_op = -1,
            (SafeCreateLocalVariables | IwRegisterMultipleVariables, Arg::Locals(locals)) => {
                let mut va = false;
                for local in locals {
                    let mut local = *local;
                    if va {
                        local.flags |= 0x80;
                        va = false;
                    }

                    if local.flags & VAR_VARIADIC != 0 {
                        va = true;
                    }

                    self.register(local);
                }

                self.last_op = -1;
            }
            (IwRegisterVariable, Arg::Hash(name)) => {
                self.register(Local { name: *name, flags: 0 });
                self.last_op = -1;
            }
            (GetUndefined, _) => self.push(Node::Undefined),
            (GetTime, _) => self.push(Node::Word("gettime()")),
            (EmptyArray, _) => self.push(Node::Word("[]")),
            (IwGetThread, _) => self.push(Node::Word("getthread()")),
            (GetSelf, _) => self.push(Node::SelfValue),
            (GetSelfObject, _) => self.object = Some(Node::SelfValue),
            (GetZero, _) => self.push(Node::Int { value: 0, boolish: true }),
            (
                GetByte
                | GetSignedByte
                | GetShort
                | GetUnsignedShort
                | GetInteger
                | GetUnsignedInteger
                | GetLongInteger
                | GetUIntPtr
                | GetNegByte
                | GetNegUnsignedShort
                | GetNegUnsignedInteger
                | NegUnsignedLongInteger,
                Arg::Int(v),
            ) => self.push(Node::Int { value: *v, boolish: true }),
            (GetByte | GetShort | GetInteger | GetUnsignedInteger | GetUnsignedShort | IwGetAnimationTree, Arg::AnimTree(tree)) => {
                let node = self.anim_tree_node(tree.clone());
                self.push(node);
            }
            (GetFloat, Arg::Float(v)) => self.push(Node::Float(*v)),
            (GetVector | VectorConstant, Arg::Vector(v)) => {
                self.push(Node::Vector(Rc::new([Node::Float(v[0]), Node::Float(v[1]), Node::Float(v[2])])))
            }
            (Vector, _) => {
                let (x, y, z) = (self.pop(), self.pop(), self.pop());
                self.push(Node::Vector(Rc::new([x, y, z])));
            }
            (T10GetVector2 | T10GetVector4, Arg::Floats(v)) => self.push(Node::Vector(v.iter().map(|v| Node::Float(*v)).collect())),
            (T10Vector2 | T10Vector4, _) => {
                let count = if op == T10Vector2 { 2 } else { 4 };
                let parts = (0..count).map(|_| self.pop()).collect();
                self.push(Node::Vector(parts));
            }
            (VectorScale, _) => {
                let (vector, factor) = (self.pop(), self.pop());
                let folded = scaled(&vector, &factor);
                self.push(folded.unwrap_or_else(|| Node::mult("vectorscale", MultKind::Statement, vec![vector, factor])));
            }
            (GetHash | GetHash32, Arg::Hash(h)) => self.push(Node::hash(*h, "#")),
            (IwGetDVarHash, Arg::Hash(h)) => self.push(Node::hash(*h, "@")),
            (IwGetResourceHash, Arg::Hash(h)) => self.push(Node::hash(*h, "%")),
            (IwGetTagHash, Arg::Hash(h)) => self.push(Node::hash(*h, "t")),
            (T10GetScrHash, Arg::Hash(h)) => self.push(Node::hash(*h, "s")),
            (SatGetOmnVarHash, Arg::Hash(h)) => self.push(Node::hash(*h, "o")),
            (IwGetLocalizedHash, Arg::Hash(h)) => self.push(Node::hash(*h, "&")),
            (GetString, Arg::Str(text)) => self.push(Node::Str {
                text: text.clone(),
                istr: false,
            }),
            (IwGetIString, Arg::Str(text)) => self.push(Node::Str {
                text: text.clone(),
                istr: true,
            }),
            (IwGetAnimation, Arg::Anim(tree, anim)) => {
                let node = self.anim_node(tree.clone(), anim.clone());
                self.push(node);
            }
            (GetObjectType, Arg::Hash(class)) => {
                self.push(Node::Empty("emptypos_getobjecttype"));
                self.push(Node::New { class: *class, call: None });
            }
            (
                Jump | JumpOnFalse | JumpOnTrue | JumpOnGreaterThan | JumpOnLessThan | JumpOnDefined | DevblockBegin | IwJump32
                | IwJumpBack,
                Arg::Jump(target),
            ) => self.jump(op, at, self.rel(*target), next),
            (JumpOnFalseExpr | JumpOnTrueExpr | JumpOnDefinedExpr, Arg::Jump(target)) => {
                let target = self.rel(*target);
                let left = self.pop();
                let op = match op {
                    JumpOnFalseExpr => "&&",
                    JumpOnTrueExpr => "||",
                    _ => "??",
                };

                self.push_location(target).late.push(Late::Op { left, op });
            }
            (EndSwitch | IwEndSwitch, Arg::Jump(target)) => {
                let target = self.rel(*target);
                self.push_location(target);

                self.push(Node::Jump(super::node::Jump {
                    kind: JumpKind::EndSwitch,
                    cond: None,
                    target,
                    at,
                    special: Special::None,
                }));

                self.complete();
            }
            (Switch | IwSwitch, Arg::Switch(cases, end)) => {
                let value = self.pop();
                let mut out = Vec::new();
                for (case, target) in cases {
                    let target = self.rel(*target);
                    self.push_location(target);

                    let node = match case {
                        CaseValue::Default => None,
                        CaseValue::Int(v) => Some(Node::Int { value: *v, boolish: false }),
                        CaseValue::Str(t) => Some(Node::Str {
                            text: t.clone(),
                            istr: false,
                        }),
                        CaseValue::Hash(h, prefix) => Some(Node::hash(*h, prefix)),
                    };

                    out.push((node, target));
                }

                let end = self.rel(*end);
                self.push(Node::SwitchPre {
                    value: Rc::new(value),
                    cases: out,
                    end,
                });

                self.complete();
                if self.pos_of(end).is_some() {
                    self.push_location(end);
                }

                return true;
            }
            (EvalArrayRef, _) => {
                self.object = Some(self.field());
                let key = self.pop();
                self.field = Some(Node::Index(Rc::new([self.object(), key])));
            }
            (EvalArray, _) => {
                let array = self.pop();
                let key = self.pop();
                self.push(Node::Index(Rc::new([array, key])));
            }
            (CreateArray, _) => self.push(Node::Array(Vec::new())),
            (AddToArray | IwAppendToArray, _) => {
                let key = match op {
                    AddToArray => Some(self.pop()),
                    _ => None,
                };

                let value = self.pop();
                let front = self.vm.adds_at_front() && !self.temps.acts;
                match self.stack.last_mut() {
                    Some(Node::Array(items)) => match front {
                        true => items.insert(0, (key, value)),
                        false => items.push((key, value)),
                    },
                    _ => {
                        let array = self.pop();
                        let mut args = vec![array];
                        args.extend(key);
                        args.push(value);
                        self.push(Node::mult("$addtoarray", MultKind::Statement, args));
                    }
                }
            }
            (CreateStruct, _) => self.push(Node::Struct(Vec::new())),
            (AddToStruct | IwAddToStruct, arg) => {
                let key = match arg {
                    Arg::Hash(h) => Node::Hash {
                        value: *h,
                        prefix: "#",
                        canon: true,
                    },
                    _ => match self.pop() {
                        Node::Hash { value, prefix, .. } => Node::Hash {
                            value,
                            prefix,
                            canon: true,
                        },
                        other => other,
                    },
                };

                let value = self.pop();
                let front = self.vm.adds_at_front() && !self.temps.acts;
                match self.stack.last_mut() {
                    Some(Node::Struct(items)) => match front {
                        true => items.insert(0, (key, value)),
                        false => items.push((key, value)),
                    },
                    _ => {
                        let target = self.pop();
                        self.push(Node::mult("addtostruct", MultKind::Statement, vec![target, key, value]));
                    }
                }
            }
            (CastFieldObject, _) => self.object = Some(self.pop()),
            (SetVariableField, _) => {
                if !matches!(self.peek(), Some(Node::Delta { .. })) {
                    let value = self.pop();
                    self.push(Node::set(self.field(), value));
                }

                self.complete();
            }
            (SetVariableFieldRef, Arg::Hash(name)) => {
                let value = self.pop();
                let left = Node::Access(Rc::new([self.object(), Node::Var(*name)]));
                let node = Node::set(left, value);
                self.field = Some(node.clone());
                self.push(node);
                self.complete();
            }
            (ClearFieldVariable | ClearFieldVariableOnStack | IwClearFieldVariableRef, arg) => {
                let name = match (op, arg) {
                    (ClearFieldVariableOnStack, _) => self.pop_name(),
                    (IwClearFieldVariableRef, Arg::Var(v)) => {
                        let v = self.var(*v);
                        self.assign(Node::Var(v), Node::Undefined);

                        return false;
                    }
                    (_, Arg::Hash(h)) => Node::Var(*h),
                    _ => Node::Word("<error field>"),
                };

                let left = Node::Access(Rc::new([self.object(), name]));
                self.assign(left, Node::Undefined);
            }
            (ClearArray, _) => {
                let key = self.pop();
                let left = Node::Index(Rc::new([self.field(), key]));
                self.assign(left, Node::Undefined);
            }
            (EvalSelfFieldVariable, Arg::Hash(name)) => {
                self.object = Some(Node::SelfValue);
                self.push(Node::Access(Rc::new([Node::SelfValue, Node::Var(*name)])));
            }
            (EvalGlobalObjectFieldVariable, Arg::GlobalField(global, name)) => {
                self.object = Some(Node::Var(*global));
                self.push(Node::Access(Rc::new([Node::Var(*global), Node::Var(*name)])));
            }
            (IwEvalLevelFieldVariable | IwEvalAnimFieldVar | IwEvalSelfFieldVar, Arg::Hash(name)) => {
                let base = self.global_word(op);
                self.object = Some(base.clone());
                self.push(Node::Access(Rc::new([base, Node::Var(*name)])));
            }
            (IwEvalLevelFieldVariableRef | IwEvalAnimFieldVarRef | IwEvalSelfFieldVarRef, Arg::Hash(name)) => {
                let base = self.global_word(op);
                self.object = Some(base.clone());
                self.field = Some(Node::Access(Rc::new([base, Node::Var(*name)])));
            }
            (IwSetLevelFieldVariable | IwSetAnimFieldVar | IwSetSelfFieldVar, Arg::Hash(name)) => {
                let base = self.global_word(op);
                let value = self.pop();
                let left = Node::Access(Rc::new([base, Node::Var(*name)]));
                self.assign(left, value);
            }
            (CastAndEvalFieldVariable, Arg::Hash(name)) => {
                let object = self.pop();
                self.object = Some(object.clone());
                self.push(Node::Access(Rc::new([object, Node::Var(*name)])));
            }
            (EvalFieldVariable, Arg::Hash(name)) => {
                self.cast_call();
                self.push(Node::Access(Rc::new([self.object(), Node::Var(*name)])));
            }
            (EvalFieldVariableRef, Arg::Hash(name)) => self.field = Some(Node::Access(Rc::new([self.object(), Node::Var(*name)]))),
            (EvalFieldVariableOnStack, _) => {
                let name = self.pop_name();
                self.push(Node::Access(Rc::new([self.object(), name])));
            }
            (EvalFieldVariableOnStackRef, _) => {
                let name = self.pop_name();
                self.field = Some(Node::Access(Rc::new([self.object(), name])));
            }
            (CastCanon, _) => {}
            (
                EvalLocalVariableCached
                | EvalLocalVariableCachedSafe
                | IwEvalLocalVariableCached0
                | IwEvalLocalVariableCached1
                | IwEvalLocalVariableCached2
                | IwEvalLocalVariableCached3
                | IwEvalLocalVariableCached4
                | IwEvalLocalVariableCached5,
                arg,
            ) => {
                let place = match (op, arg) {
                    (_, Arg::Var(v)) => *v,
                    (IwEvalLocalVariableCached0, _) => 0,
                    (IwEvalLocalVariableCached1, _) => 1,
                    (IwEvalLocalVariableCached2, _) => 2,
                    (IwEvalLocalVariableCached3, _) => 3,
                    (IwEvalLocalVariableCached4, _) => 4,
                    _ => 5,
                };

                let name = self.var(place);
                self.push(Node::Var(name));
            }
            (T9EvalLocalVariableCachedDouble, Arg::Vars(a, b)) => {
                let (a, b) = (self.var(*a), self.var(*b));
                self.push(Node::Var(a));
                self.push(Node::Var(b));
            }
            (T10EvalLocalVariableCachedTriple, Arg::Vars3(a, b, c)) => {
                for place in [*a, *b, *c] {
                    let name = self.var(place);
                    self.push(Node::Var(name));
                }
            }
            (SetLocalVariableCached | SetLocalVariableCachedOnStack, Arg::Var(v)) => {
                let name = self.var(*v);
                let value = self.pop();
                if op == SetLocalVariableCached {
                    self.field = Some(Node::Var(name));
                }

                self.push(Node::Set {
                    sides: Rc::new([Node::Var(name), value]),
                    op: None,
                    cached: true,
                });

                self.complete();
            }
            (EvalLocalVariableRefCached, Arg::Var(v)) => {
                let name = self.var(*v);
                self.field = Some(Node::Var(name));
            }
            (EvalLocalVariableDefined, Arg::Var(v)) => {
                let name = self.var(*v);
                self.push(Node::IsDefined(Rc::new(Node::Var(name))));
            }
            (IwEvalLocalArrayCached, Arg::Var(v)) => {
                let name = self.var(*v);
                let key = self.pop();
                self.push(Node::Index(Rc::new([Node::Var(name), key])));
            }
            (IwEvalLocalVariableObjectCached | EvalFieldObjectFromRef, Arg::Var(v)) => {
                let name = self.var(*v);
                self.object = Some(Node::Var(name));
            }
            (IwEvalArrayCachedField | T9EvalArrayCached, Arg::Var(v)) => {
                let name = self.var(*v);
                let key = self.pop();
                let node = Node::Index(Rc::new([Node::Var(name), key]));
                match op {
                    T9EvalArrayCached => self.push(node),
                    _ => self.field = Some(node),
                }
            }
            (FirstArrayKey, _) => {
                let array = self.pop();
                self.push(Node::mult("firstarray", MultKind::FirstArray, vec![array]));
            }
            (FirstArrayKeyCached, Arg::Var(v)) => {
                let name = self.var(*v);
                self.push(Node::mult("firstarray", MultKind::FirstArray, vec![Node::Var(name)]));
            }
            (SetNextArrayKeyCached | NextArrayKey, arg) => {
                let (array, thing) = (self.pop(), self.pop());
                match arg {
                    Arg::Var(v) => {
                        let name = self.var(*v);
                        self.push(Node::mult("nextarray", MultKind::NextArray, vec![array, thing, Node::Var(name)]));
                        self.complete();
                    }
                    _ => self.push(Node::mult("nextarray", MultKind::NextArray, vec![array, thing])),
                }
            }
            (T9IteratorKey | T9IteratorVal | T9IteratorNext, _) => {
                let it = self.pop();
                let (name, kind) = match op {
                    T9IteratorKey => ("iteratorkey", MultKind::IterKey),
                    T9IteratorVal => ("iteratorval", MultKind::IterVal),
                    _ => ("iteratornext", MultKind::IterNext),
                };

                self.push(Node::mult(name, kind, vec![it]));
            }
            (T9EvalFieldVariableFromObjectCached | T9EvalFieldVariableFromObjectFromRef, Arg::VarField(v, field)) => {
                let name = self.var(*v);
                let node = Node::Access(Rc::new([Node::Var(name), Node::Var(*field)]));
                match op {
                    T9EvalFieldVariableFromObjectFromRef => self.push(node),
                    _ => self.field = Some(node),
                }
            }
            (T9SetFieldVariableFromObjectFromRef, Arg::VarField(v, field)) => {
                let name = self.var(*v);
                let value = self.pop();
                let left = Node::Access(Rc::new([Node::Var(name), Node::Var(*field)]));
                let node = Node::set(left, value);
                self.field = Some(node.clone());
                self.push(node);
                self.complete();
            }
            (T9EvalFieldVariableFromGlobalObject, Arg::GlobalField(global, field)) => {
                self.object = Some(Node::Var(*global));
                self.field = Some(Node::Access(Rc::new([Node::Var(*global), Node::Var(*field)])));
            }
            (T9SetVariableFieldFromEvalArrayRef, _) => {
                self.object = Some(self.field());
                let key = self.pop();
                let left = Node::Index(Rc::new([self.object(), key]));
                self.field = Some(left.clone());
                let value = self.pop();
                self.assign(left, value);
            }
            (T9IncLocalVariableCached | T9DecLocalVariableCached, Arg::Var(v)) => {
                let name = self.var(*v);
                let op = if op == T9IncLocalVariableCached { "++" } else { "--" };
                self.push(Node::Delta {
                    op,
                    target: Rc::new(Node::Var(name)),
                });

                self.complete();
            }
            (T9GetVarRef, _) => self.push(Node::VarRef(Rc::new(self.field()))),
            (GetGlobal, Arg::Hash(name)) => self.push(Node::Var(*name)),
            (GetGlobalObject, Arg::Hash(name)) => {
                self.object = Some(Node::Var(*name));
                self.field = self.object.clone();
            }
            (IwGetLevel | IwGetGame | IwGetAnim | GetWorld | GetClasses, _) => {
                let word = self.global_word(op);
                self.push(word);
            }
            (IwGetLevelGRef | GetAnimGRef | GetWorldObject | GetClassesObject, _) => self.object = Some(self.global_word(op)),
            (IwGetGameRef, _) => self.field = Some(Node::Word("game")),
            (SizeOf, _) => {
                let left = self.pop();
                self.push(Node::Access(Rc::new([left, Node::Word("size")])));
            }
            (PreScriptCall | IwVoidCodePos, _) => self.push(Node::Empty("emptypos_prescriptcall")),
            (End, _) => {
                self.push(Node::End);
                self.complete();

                return self.max_loc <= at && !self.closes_loop(next);
            }
            (Return, _) => {
                let value = self.pop();
                self.push(Node::Return(Rc::new(value)));
                self.complete();

                return self.max_loc <= at && !self.closes_loop(next);
            }
            (DecTop | SafeDecTop, _) => {
                if !matches!(self.peek(), Some(Node::New { call: Some(_), .. })) {
                    self.complete();
                }
            }
            (Wait | Wait2, _) => {
                let time = self.pop();
                self.push(Node::Mult {
                    name: "wait",
                    caller: false,
                    args: vec![time],
                    kind: MultKind::Statement,
                    boolish: false,
                    bare: true,
                });

                self.complete();
            }
            (WaitFrame, _) => {
                let frames = self.pop();
                self.push(Node::mult("waitframe", MultKind::Statement, vec![frames]));
                self.complete();
            }
            (IwWaitFrame, _) => self.statement("waitframe()"),
            (WaitTillFrameEnd, _) => self.statement("waittillframeend()"),
            (ProfileStop, _) => self.statement("profilestop()"),
            (ProfileStart, _) => self.statement("profilestart()"),
            (PixBeginEvent, Arg::Hash(h)) => {
                self.push(Node::mult("pixbeginevent", MultKind::Statement, vec![Node::hash(*h, "#")]));
                self.complete();
            }
            (PixEndEvent, _) => self.statement("pixendevent()"),
            (T7ProfileStart, Arg::Hash(h)) => self.push(Node::mult("profilestart", MultKind::Statement, vec![Node::hash(*h, "#")])),
            (Nop | Unknown35 | Unknown9e, _) => {}
            (IsDefined, _) => {
                let v = self.pop();
                self.push(Node::IsDefined(Rc::new(v)));
            }
            (T10FlatArgs, _) => {
                let (array, count) = (self.pop(), self.pop());
                self.push(Node::mult("flat_args", MultKind::Statement, vec![array, count]));
            }
            (IwIsTrue, _) => {
                let v = self.pop();
                self.push(Node::Mult {
                    name: "istrue",
                    caller: false,
                    args: vec![v],
                    kind: MultKind::Statement,
                    boolish: true,
                    bare: false,
                });
            }
            (Notify, _) => {
                let mut args = self.take(2);
                if !self.take_mark() && !self.stack.is_empty() {
                    args.push(self.pop());
                    self.take_mark();
                }

                self.push(Node::on_caller("notify", MultKind::Statement, args));
                self.complete();
            }
            (IwNotify | SatEndon, _) => {
                let name = if op == SatEndon { "endon" } else { "notify" };
                let mut args = vec![self.pop()];
                self.call_args(&mut args, None);
                self.push(Node::on_caller(name, MultKind::Statement, args));
                self.complete();
            }
            (IwSingleEndon, _) => {
                let args = self.take(2);
                self.push(Node::on_caller("endon", MultKind::Statement, args));
                self.complete();
            }
            (IwSingleWaitTill, _) => {
                let args = self.take(2);
                self.push(Node::on_caller("waittill", MultKind::Waittill, args));
            }
            (IwWaitTillMatch, _) => {
                let args = self.take(3);
                self.push(Node::on_caller("waittillmatch", MultKind::Waittill, args));
            }
            (EndOn | EndOnCallback | T9EndOnCallbackParam, Arg::Count(n)) => {
                let name = match op {
                    EndOn => "endon",
                    EndOnCallback => "endoncallback",
                    _ => "endoncallbackparam",
                };

                let args = self.take(1 + usize::from(*n));
                self.push(Node::on_caller(name, MultKind::Statement, args));
                self.complete();
            }
            (WaitTill | WaitTillMatch | WaitTillMatchTimeout | WaittillTimeout | WaitTillMatch2, Arg::Count(n)) => {
                let (name, added) = match op {
                    WaitTill => ("waittill", 0),
                    WaitTillMatch => ("waittillmatch", 0),
                    WaitTillMatchTimeout => ("waittillmatchtimeout", 0),
                    WaittillTimeout => ("waittilltimeout", 0),
                    _ => ("waittillmatch", 1),
                };

                let args = self.take(1 + usize::from(*n) + added);
                self.push(Node::on_caller(name, MultKind::Waittill, args));
            }
            (IwSetWaittillVariableFieldCached | IgnoreWaittillVariableFieldCached, arg) => {
                let name = match arg {
                    Arg::Var(v) => Node::Var(self.var(*v)),
                    _ => Node::Word("_"),
                };

                match self.stack.last_mut() {
                    Some(Node::Mult {
                        kind: MultKind::Waittill,
                        args,
                        ..
                    }) => {
                        args.push(name.clone());
                        self.field = Some(name);
                    }
                    _ => {
                        let prev = self.pop();
                        let node = match prev {
                            Node::WaittillSet { mut names, call } => {
                                names.push(name);

                                Node::WaittillSet { names, call }
                            }
                            other => Node::WaittillSet {
                                names: vec![name],
                                call: Rc::new(other),
                            },
                        };

                        self.field = Some(node.clone());
                        self.push(node);
                    }
                }
            }
            (ClearParams, _) if self.vm.waittill_returns() => {}
            (ClearParams, _) => self.complete(),
            (Inc | Dec, _) => {
                let op = if op == Inc { "++" } else { "--" };
                let target = match self.field.clone() {
                    Some(f) => f,
                    None => self.pop(),
                };

                self.push(Node::Delta {
                    op,
                    target: Rc::new(target),
                });

                self.complete();
            }
            (BoolNot, _) => {
                let v = self.pop().into_bool();
                self.push(Node::not(v));
            }
            (BoolComplement, _) => {
                let v = self.pop();
                self.push(Node::Unary {
                    op: "~",
                    operand: Rc::new(v),
                    boolish: false,
                });
            }
            (CastBool, _) => {
                let v = self.pop().into_bool();
                self.push(v);
            }
            (
                BitAnd
                | BitOr
                | BitXor
                | GreaterThan
                | LessThan
                | GreaterThanOrEqualTo
                | LessThanOrEqualTo
                | ShiftRight
                | ShiftLeft
                | Plus
                | Minus
                | Divide
                | Modulus
                | Multiply
                | Equal
                | SuperEqual
                | NotEqual
                | SuperNotEqual
                | T10GreaterThanOrSuperEqualTo
                | T10LowerThanOrSuperEqualTo,
                _,
            ) => {
                let (text, boolish) = match op {
                    BitAnd => ("&", false),
                    BitOr => ("|", false),
                    BitXor => ("^", false),
                    GreaterThan => (">", true),
                    LessThan => ("<", true),
                    GreaterThanOrEqualTo => (">=", true),
                    LessThanOrEqualTo => ("<=", true),
                    ShiftRight => (">>", false),
                    ShiftLeft => ("<<", false),
                    Plus => ("+", false),
                    Minus => ("-", false),
                    Divide => ("/", false),
                    Modulus => ("%", false),
                    Multiply => ("*", false),
                    Equal => ("==", true),
                    SuperEqual => ("===", true),
                    NotEqual => ("!=", true),
                    SuperNotEqual => ("!==", true),
                    T10GreaterThanOrSuperEqualTo => (">==", true),
                    _ => ("<==", true),
                };

                let b = self.pop();
                let a = self.pop();
                self.push(Node::Binary {
                    op: text,
                    sides: Rc::new([a, b]),
                    boolish,
                });
            }
            (
                ScriptFunctionCall
                | ScriptThreadCall
                | ScriptThreadCallEndOn
                | ScriptMethodCall
                | ScriptMethodThreadCall
                | ScriptMethodThreadCallEndOn
                | CallBuiltinFunction
                | CallBuiltinMethod,
                Arg::Call(call),
            ) => {
                let flags = call_flags(op);
                let mut operands = Vec::with_capacity(2 + usize::from(call.params.unwrap_or(2)));
                if flags & SELF_CALL != 0 {
                    operands.push(self.pop());
                }

                operands.push(self.func_ref("", call));
                let pre = self.call_args(&mut operands, call.params);
                let kind = self.temps.datatypes.iter().find(|(h, _)| *h == call.name).map(|(_, k)| *k);
                if let (false, CallBuiltinFunction, "", Some(kind), [_, value]) = (pre, op, call.prefix, kind, operands.as_slice()) {
                    let value = value.clone();
                    self.push(Node::IsType {
                        value: Rc::new(value),
                        kind,
                    });

                    return false;
                }

                self.call(CallKind::Function, flags, operands);
            }
            (GetResolveFunction | GetFunction | IwGetBuiltinFunction | IwGetBuiltinMethod | IwGetLocal, Arg::Call(call)) => {
                self.push(self.func_ref("&", call))
            }
            (
                ScriptThreadCallPointer
                | ScriptMethodThreadCallPointer
                | ScriptThreadCallPointerEndOn
                | ScriptMethodThreadCallPointerEndOn
                | ScriptMethodCallPointer
                | ScriptFunctionCallPointer
                | IwBuiltinFunctionCallPointer
                | IwBuiltinMethodCallPointer,
                arg,
            ) => {
                let flags = call_flags(op);
                let params = match arg {
                    Arg::Count(n) => Some(*n),
                    _ => None,
                };

                let func = self.pop();
                let mut operands = Vec::with_capacity(2 + usize::from(params.unwrap_or(2)));
                if flags & SELF_CALL != 0 {
                    operands.push(self.pop());
                }

                operands.push(func);
                self.call_args(&mut operands, params);
                self.call(CallKind::Pointer, flags, operands);
            }
            (ClassFunctionCall | ClassFunctionThreadCall | ClassFunctionThreadCallEndOn, Arg::ClassCall(params, method)) => {
                let caller = self.pop();
                let flags = call_flags(op);
                let mut operands = Vec::with_capacity(2 + usize::from(*params));
                match caller {
                    Node::New { class, .. } if flags == 0 => {
                        self.call_args(&mut operands, Some(*params));
                        let call = Node::Call {
                            kind: CallKind::Params,
                            flags,
                            operands,
                        };

                        self.push(Node::New {
                            class,
                            call: Some(Rc::new(call)),
                        });

                        self.field = None;
                        self.object = None;
                    }
                    caller => {
                        operands.push(caller);
                        operands.push(Node::Var(*method));
                        self.call_args(&mut operands, Some(*params));
                        self.call(CallKind::Class, flags, operands);
                    }
                }
            }
            (T8cGetLazyFunction, Arg::Lazy(ns, func, script)) => self.push(Node::FuncRef {
                op: "@",
                func: *func,
                ns: *ns,
                script: *script,
                path: false,
                prefix: "",
            }),
            (DevOpcode, Arg::Int(v)) => {
                let value = Node::Int { value: *v, boolish: false };
                self.push(Node::mult("DevOp", MultKind::Statement, vec![value]));
                self.complete();
            }
            (Abort | Breakpoint | AutoBreakpoint | ErrorBreakpoint | WatchBreakpoint | NotifyBreakpoint | ThreadEndBreakpoint, _) => self
                .statement(match op {
                    Abort => "abort()",
                    Breakpoint => "breakpoint()",
                    AutoBreakpoint => "autobreakpoint()",
                    ErrorBreakpoint => "errorbreakpoint()",
                    WatchBreakpoint => "watchbreakpoint()",
                    NotifyBreakpoint => "notifybreakpoint()",
                    _ => "threadendbreakpoint()",
                }),
            (op, _) => {
                self.fail(format!("can't decompile {} at {at:#x}", op.name()));
                self.push(Node::Comment(format!("{} not decompiled", op.name())));
                self.complete();

                return true;
            }
        }

        false
    }

    fn statement(&mut self, word: &'static str) {
        self.push(Node::Word(word));
        self.complete();
    }

    fn global_word(&self, op: Op) -> Node {
        use Op::*;

        match op {
            IwGetLevel | IwGetLevelGRef | IwEvalLevelFieldVariable | IwEvalLevelFieldVariableRef | IwSetLevelFieldVariable => {
                Node::Word("level")
            }
            IwGetGame | IwGetGameRef => Node::Word("game"),
            IwGetAnim | GetAnimGRef | IwEvalAnimFieldVar | IwEvalAnimFieldVarRef | IwSetAnimFieldVar => Node::Word("anim"),
            GetWorld | GetWorldObject => Node::Word("world"),
            GetClasses | GetClassesObject => Node::Word("classes"),
            _ => Node::SelfValue,
        }
    }

    fn func_ref(&self, op: &'static str, call: &Call) -> Node {
        let own = [0x222276a9, 0xc1243180, self.f.ns].contains(&call.ns) || !call.prefix.is_empty();
        let shown = call.qualified || call.path || !own;

        Node::FuncRef {
            op,
            func: call.name,
            ns: if shown { call.ns } else { 0 },
            script: 0,
            path: call.path,
            prefix: call.prefix,
        }
    }

    fn call(&mut self, kind: CallKind, flags: u8, operands: Vec<Node>) {
        self.push(Node::Call { kind, flags, operands });
        self.field = None;
        self.object = None;
    }

    fn call_args(&mut self, operands: &mut Vec<Node>, params: Option<u8>) -> bool {
        match params {
            Some(n) => {
                operands.extend((0..n).map(|_| self.pop()));
            }
            None => {
                while matches!(self.peek(), Some(n) if !matches!(n, Node::Empty(_))) {
                    operands.push(self.pop());
                }
            }
        }

        self.take_mark()
    }

    fn anim_tree_node(&mut self, tree: Text) -> Node {
        match &self.anim_tree {
            Some(t) if *t != tree => Node::AnimTree(Some(tree)),
            _ => {
                self.anim_tree = Some(tree);

                Node::AnimTree(None)
            }
        }
    }

    fn anim_node(&mut self, tree: Text, anim: Text) -> Node {
        match &self.anim_tree {
            Some(t) if *t != tree => Node::Anim { tree: Some(tree), anim },
            _ => {
                self.anim_tree = Some(tree);

                Node::Anim { tree: None, anim }
            }
        }
    }

    fn jump(&mut self, op: Op, at: i32, target: i32, next: i32) {
        let (kind, cond) = match op {
            Op::JumpOnGreaterThan | Op::JumpOnLessThan => {
                let (b, a) = (self.pop(), self.pop());
                let (kind, word) = match op {
                    Op::JumpOnGreaterThan => (JumpKind::GreaterThan, ">"),
                    _ => (JumpKind::LessThan, "<"),
                };

                (
                    kind,
                    Some(Node::Binary {
                        op: word,
                        sides: Rc::new([a, b]),
                        boolish: true,
                    }),
                )
            }
            Op::JumpOnDefined => (JumpKind::OnDefined, Some(self.pop())),
            Op::JumpOnFalse => (JumpKind::OnFalse, Some(self.pop())),
            Op::JumpOnTrue => (JumpKind::OnTrue, Some(self.pop())),
            Op::DevblockBegin => (JumpKind::Dev, None),
            _ => (JumpKind::Goto, None),
        };

        self.push_location(target);
        if target != next || kind == JumpKind::Dev || kind == JumpKind::Goto {
            let mut inject = true;
            if kind == JumpKind::Goto && target > at && !self.stack.is_empty() {
                let fits = self
                    .stmts
                    .last()
                    .and_then(|s| s.node.jump())
                    .is_some_and(|j| j.kind.conditional() && j.target > j.at && j.target == next && j.cond.is_some());

                if fits {
                    let top = self.pop();
                    if !matches!(top, Node::Empty(_)) {
                        let last = self.stmts.pop().expect("a statement");
                        self.last_op = last.loc;

                        if let Node::Jump(j) = last.node {
                            let reverse = j.kind != JumpKind::OnFalse;
                            let cond = j.cond.map_or(Node::Word("<error cond>"), |c| Rc::unwrap_or_clone(c).into_bool());
                            self.push_location(target).late.push(Late::Ternary { cond, value: top, reverse });
                            inject = false;
                        }
                    }
                }
            }

            if inject {
                self.push(Node::Jump(Jump {
                    kind,
                    cond: cond.map(Rc::new),
                    target,
                    at,
                    special: Special::None,
                }));

                self.complete();
            }
        } else {
            match cond {
                None => self.push(Node::Empty("emptypos_jump")),
                Some(c) => self.push(Node::If {
                    cond: Rc::new(c.into_bool()),
                    then: Block::new(BlockKind::Padding),
                    otherwise: None,
                }),
            }

            self.complete();
        }

        if kind == JumpKind::Dev {
            self.dev_blocks.push((at, target));
        }
    }
}

fn call_flags(op: Op) -> u8 {
    use Op::*;

    match op {
        ScriptThreadCall | ScriptThreadCallPointer | ClassFunctionThreadCall => THREAD,
        ScriptMethodThreadCall | ScriptMethodThreadCallPointer => THREAD | SELF_CALL,
        ScriptThreadCallEndOn | ScriptThreadCallPointerEndOn | ClassFunctionThreadCallEndOn => CHILDTHREAD,
        ScriptMethodThreadCallEndOn | ScriptMethodThreadCallPointerEndOn => CHILDTHREAD | SELF_CALL,
        ScriptMethodCall | CallBuiltinMethod | ScriptMethodCallPointer => SELF_CALL,
        IwBuiltinFunctionCallPointer => BUILTIN,
        IwBuiltinMethodCallPointer => SELF_CALL | BUILTIN,
        _ => 0,
    }
}
