use std::collections::BTreeSet;
use std::rc::Rc;

use crate::FxMap;
use crate::fault::Pos;

use super::ast::*;
use super::hash;
use super::lexer::{Said, T, Token};
use super::opcode::Op;
use super::order::Ordered;
use super::vm::{OpFunc, RETURN_VALUE, SELF_PARAM, UNPACK, USE_COUNT, USE_PRE_SCRIPT_CALL, Vm};

pub const AUTOEXEC: u8 = 0x02;
pub const PRIVATE: u8 = 0x04;
pub const VE: u8 = 0x20;
pub const EVENT: u8 = 0x40;
pub const CLASS_VTABLE: u8 = 0x86;

pub const VARIADIC: u8 = 0x02;

pub const FUNC_METHOD: u8 = 0x1;
pub const FUNCTION: u8 = 0x2;
pub const FUNCTION_THREAD: u8 = 0x3;
pub const FUNCTION_CHILDTHREAD: u8 = 0x4;
pub const METHOD: u8 = 0x5;
pub const METHOD_THREAD: u8 = 0x6;
pub const METHOD_CHILDTHREAD: u8 = 0x7;
pub const DEV_CALL: u8 = 0x10;
pub const GET_CALL: u8 = 0x20;
pub const ACTS_CALL_BUILTIN_FUNCTION: u8 = 0x9;
pub const ACTS_CALL_BUILTIN_METHOD: u8 = 0xb;
pub const ACTS_USE_FULL_NAMESPACE: u8 = 0x40;

pub const FCF_THREAD: u32 = 0x1;
pub const FCF_CHILDTHREAD: u32 = 0x2;
pub const FCF_METHOD: u32 = 0x4;
pub const FCF_POINTER: u32 = 0x8;
pub const FCF_POINTER_CLASS: u32 = 0x10;
pub const FCF_BUILTIN: u32 = 0x20;
pub const FCF_GETTER: u32 = 0x40;

#[derive(Clone, Copy, Debug)]
pub enum Val
{
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    U64(u64),
    I64(i64),
    F32(f32),
}

impl Val
{
    #[inline]
    pub fn len(self) -> usize
    {
        match self
        {
            Val::U8(_) | Val::I8(_) => 1,
            Val::U16(_) | Val::I16(_) => 2,
            Val::U32(_) | Val::I32(_) | Val::F32(_) => 4,
            Val::U64(_) | Val::I64(_) => 8,
        }
    }

    #[inline]
    pub fn write_to(self, out: &mut Vec<u8>)
    {
        match self
        {
            Val::U8(v) => out.push(v),
            Val::I8(v) => out.push(v as u8),
            Val::U16(v) => out.extend_from_slice(&v.to_le_bytes()),
            Val::I16(v) => out.extend_from_slice(&v.to_le_bytes()),
            Val::U32(v) => out.extend_from_slice(&v.to_le_bytes()),
            Val::I32(v) => out.extend_from_slice(&v.to_le_bytes()),
            Val::U64(v) => out.extend_from_slice(&v.to_le_bytes()),
            Val::I64(v) => out.extend_from_slice(&v.to_le_bytes()),
            Val::F32(v) => out.extend_from_slice(&v.to_le_bytes()),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Node
{
    Label(u32),
    Op(Op),
    Data(Op, Val),
    Hash(Op, u64),
    Raw(Vec<u8>),
    RawOp(u16),
    Call { op: Op, flags: u32, params: u8 },
    Var(Op, usize),
    Locals { vars: Vec<String>, flags: Vec<u8>, params: usize },
    Jump(Op, u32),
    Lazy,
}

#[derive(Clone, Debug)]
pub struct Placed
{
    pub node: Node,
    pub pos: Pos,
    pub link: Option<u32>,
}

#[derive(Default)]
struct Loc
{
    node: Option<u32>,
    def: Option<Pos>,
    defined: bool,
}

pub struct Func
{
    pub name: u64,
    pub ns: u64,
    pub data_name: u64,
    pub params: u8,
    pub flags: u8,
    pub autoexec_order: i64,
    pub vars: Vec<String>,
    pub var_flags: Vec<u8>,
    pub nodes: Vec<Placed>,
    breaks: Vec<u32>,
    continues: Vec<u32>,
    jump_locs: Ordered<String, Loc>,
    tmp: Option<usize>,
    rnd: usize,
    labels: u32,
}

impl Func
{
    pub fn new(name: u64, ns: u64, data_name: u64) -> Func
    {
        Func {
            name,
            ns,
            data_name,
            params: 0,
            flags: 0,
            autoexec_order: 0,
            vars: Vec::new(),
            var_flags: Vec::new(),
            nodes: Vec::new(),
            breaks: Vec::new(),
            continues: Vec::new(),
            jump_locs: Ordered::new(),
            tmp: None,
            rnd: 0,
            labels: 0,
        }
    }

    pub fn label(&mut self) -> u32
    {
        self.labels += 1;
        self.labels - 1
    }

    pub fn add(&mut self, pos: Pos, node: Node)
    {
        self.nodes.push(Placed { node, pos, link: None });
    }

    fn add_linked(&mut self, pos: Pos, node: Node, link: u32)
    {
        self.nodes.push(Placed {
            node,
            pos,
            link: Some(link),
        });
    }

    fn find_var(&self, name: &str) -> Option<usize>
    {
        self.vars.iter().position(|v| v == name)
    }

    fn register(&mut self, name: &str, existing: bool) -> Result<usize, String>
    {
        if let Some(i) = self.find_var(name)
        {
            return match existing
            {
                true => Ok(i),
                false => Err(format!("the var '{name}' already exists")),
            };
        }
        if self.vars.len() >= 256
        {
            return Err(format!("can't create var '{name}': too much variable for function"));
        }
        self.vars.push(name.to_string());
        self.var_flags.push(0);
        Ok(self.vars.len() - 1)
    }

    fn register_rnd(&mut self) -> Result<usize, String>
    {
        let name = format!("$$v{:x}", self.rnd);
        self.rnd += 1;
        self.register(&name, false)
    }

    fn special_tmp(&mut self) -> Result<usize, String>
    {
        if let Some(var) = self.tmp
        {
            return Ok(var);
        }
        let var = self.register("$$tmp", false)?;
        self.tmp = Some(var);
        Ok(var)
    }
}

#[derive(Default)]
pub struct Str
{
    pub dev: bool,
    pub force_len: usize,
    pub nodes: Vec<u32>,
    pub crc: bool,
}

#[derive(Default)]
pub struct Tree
{
    pub animtree: Vec<u32>,
    pub anims: Ordered<String, Vec<u32>>,
}

pub struct Import
{
    pub flags: u8,
    pub params: u8,
    pub nodes: Vec<u32>,
}

pub struct Unit<'a>
{
    pub vm: &'static Vm,
    toks: &'a [Token],
    pub dev_depth: usize,
    pub current_ns: u64,
    pub file_ns: u64,
    last_animtree: String,
    pub includes: BTreeSet<String>,
    pub exports: Ordered<u64, Func>,
    pub strings: Ordered<Vec<u8>, Str>,
    pub animtrees: Ordered<String, Tree>,
    pub imports: Ordered<(u64, u64), Vec<Import>>,
    pub import_pos: FxMap<(u64, u64), Pos>,
    constexprs: FxMap<u64, Rc<Expr>>,
    autoexec_order: i64,
    empty_name: usize,
    links: u32,
    pub errors: Vec<Said>,
    pub crashed: bool,
    pub names: FxMap<u64, String>,
    depth: usize,
}

pub fn u64_hash(key: u64) -> u64
{
    hash::std_hash(&key.to_le_bytes())
}

pub fn located_hash(key: (u64, u64)) -> u64
{
    key.0 ^ key.1.rotate_left(21)
}

pub fn parse_string(text: &str, start: usize) -> Vec<u8>
{
    let node = text.as_bytes();
    if node.len() <= start
    {
        return Vec::new();
    }
    let (mut from, mut end) = (start, node.len());
    if (node[from] == b'"' || node[from] == b'\'') && node[node.len() - 1] == node[from] && end - from >= 2
    {
        end -= 1;
        from += 1;
    }
    let mut out = Vec::with_capacity(end - from);
    let mut i = from;
    while i < end
    {
        if node[i] != b'\\'
        {
            out.push(node[i]);
            i += 1;
            continue;
        }
        i += 1;
        let Some(&c) = node.get(i) else { break };
        out.push(match c
        {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'b' => 0x08,
            other => other,
        });
        i += 1;
    }
    if let Some(nul) = out.iter().position(|&c| c == 0)
    {
        out.truncate(nul);
    }
    out
}

fn strtoll(text: &str, radix: u32) -> i64
{
    let (minus, digits) = match text.strip_prefix('-')
    {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut value: u64 = 0;
    let mut over = false;
    for c in digits.chars()
    {
        let Some(d) = c.to_digit(radix) else { break };
        match value.checked_mul(radix as u64).and_then(|v| v.checked_add(d as u64))
        {
            Some(v) => value = v,
            None => over = true,
        }
    }
    match minus
    {
        true if over || value > i64::MAX as u64 + 1 => i64::MIN,
        true => (value as i64).wrapping_neg(),
        false if over || value > i64::MAX as u64 => i64::MAX,
        false => value as i64,
    }
}

pub fn int_value(kind: T, text: &str) -> i64
{
    let neg = text.starts_with('-');
    let (skip, radix) = match kind
    {
        T::Int16 => (2, 16),
        T::Int8 => (1, 8),
        T::Int2 => (2, 2),
        _ => return strtoll(text, 10),
    };
    let from = (skip + usize::from(neg)).min(text.len());
    let v = strtoll(&text[from..], radix);
    match neg
    {
        true => v.wrapping_neg(),
        false => v,
    }
}

const NUMBERS: [(Op, i64, i64, usize, bool, bool); 11] = [
    (Op::GetZero, 0, 0, 0, false, false),
    (Op::GetNegByte, -0xFF, 0, 1, true, true),
    (Op::GetSignedByte, -0x80, 0x7F, 1, false, false),
    (Op::GetByte, 0, 0xFF, 1, false, true),
    (Op::GetUnsignedShort, 0, 0xFFFF, 2, false, true),
    (Op::GetNegUnsignedShort, -0xFFFF, 0, 2, true, true),
    (Op::GetShort, -0x8000, 0x7FFF, 2, false, false),
    (Op::GetNegUnsignedInteger, -0xFFFF_FFFF, 0, 4, true, true),
    (Op::GetInteger, -0x8000_0000, 0x7FFF_FFFF, 4, false, false),
    (Op::GetUnsignedInteger, 0, 0xFFFF_FFFF, 4, false, true),
    (Op::GetLongInteger, i64::MIN, i64::MAX, 8, false, false),
];

pub fn number_node(vm: &Vm, value: i64) -> Node
{
    for (op, min, max, size, negat, unsign) in NUMBERS
    {
        if min <= value && value <= max && vm.table().has(op)
        {
            let v = match negat
            {
                true => value.wrapping_neg(),
                false => value,
            };
            return match (size, unsign)
            {
                (0, _) => Node::Op(op),
                (1, true) => Node::Data(op, Val::U8(v as u8)),
                (1, false) => Node::Data(op, Val::I8(v as i8)),
                (2, true) => Node::Data(op, Val::U16(v as u16)),
                (2, false) => Node::Data(op, Val::I16(v as i16)),
                (4, true) => Node::Data(op, Val::U32(v as u32)),
                (4, false) => Node::Data(op, Val::I32(v as i32)),
                (_, true) => Node::Data(op, Val::U64(v as u64)),
                (_, false) => Node::Data(op, Val::I64(v)),
            };
        }
    }
    Node::Data(Op::GetLongInteger, Val::I64(value))
}

fn op_func(vm: &'static Vm, hashed: u64) -> Option<&'static OpFunc>
{
    vm.funcs.iter().find(|f| f.hash == hashed)
}

fn dev_call(vm: &Vm, hashed: u64) -> bool
{
    let masked = hashed & hash::MASK60;
    vm.dev_call_hashes.contains(&masked)
}

fn global(vm: &Vm, name: &str) -> Option<(&'static str, Op, Option<Op>)>
{
    let hashed = vm.field(name);
    vm.globals.iter().find(|(h, _, _, _)| *h == hashed).map(|&(_, n, op, r)| (n, op, r))
}

type Hasher = fn(&[u8]) -> u64;

const CONSTEXPR_DEPTH: usize = 256;

impl<'a> Unit<'a>
{
    pub fn new(vm: &'static Vm, toks: &'a [Token]) -> Unit<'a>
    {
        Unit {
            vm,
            toks,
            dev_depth: 0,
            current_ns: 0,
            file_ns: 0,
            last_animtree: String::new(),
            includes: BTreeSet::new(),
            exports: Ordered::new(),
            strings: Ordered::new(),
            animtrees: Ordered::new(),
            imports: Ordered::new(),
            import_pos: FxMap::default(),
            constexprs: FxMap::default(),
            autoexec_order: 0,
            empty_name: 0,
            links: 0,
            errors: Vec::new(),
            crashed: false,
            names: FxMap::default(),
            depth: 0,
        }
    }

    fn error(&mut self, pos: Pos, words: impl Into<String>)
    {
        self.errors.push(Said { pos, said: words.into() });
    }

    fn crash(&mut self, pos: Pos, words: String)
    {
        if !self.crashed
        {
            self.crashed = true;
            self.error(pos, words);
        }
    }

    fn text(&self, e: &Expr) -> String
    {
        let (a, b) = (e.span.0 as usize, (e.span.1 as usize).min(self.toks.len()));
        self.toks[a.min(b)..b].iter().map(|t| &*t.text).collect()
    }

    fn link(&mut self) -> u32
    {
        self.links += 1;
        self.links - 1
    }

    #[inline]
    fn field_hash(&self, name: &str) -> u64
    {
        self.vm.field(name)
    }

    fn named_hash(&mut self, name: &str) -> u64
    {
        let h = self.vm.field(name);
        if !self.names.contains_key(&h)
        {
            self.names.insert(h, name.to_string());
        }
        h
    }

    fn string_node(&mut self, f: &mut Func, pos: Pos, key: Vec<u8>, op: Op)
    {
        let link = self.link();
        let dev = self.dev_depth > 0;
        let hash = hash::std_hash(&key);
        let (i, _) = self.strings.entry(key, hash, Str::default);
        let s = self.strings.at_mut(i);
        if s.nodes.is_empty() || s.dev
        {
            s.dev = dev;
        }
        s.nodes.push(link);
        f.add_linked(pos, Node::Data(op, Val::U32(0x12345678)), link);
    }

    fn add_import(&mut self, link: u32, ns: u64, name: u64, params: usize, mut flags: u8, pos: Pos)
    {
        let getter = flags & 0xF == FUNC_METHOD;
        if self.dev_depth > 0
        {
            flags |= DEV_CALL;
        }
        let key = (ns, name);
        self.import_pos.entry(key).or_insert(pos);
        let (i, _) = self.imports.entry(key, located_hash(key), Vec::new);
        let list = self.imports.at_mut(i);
        let params = params as u8;
        match list.iter_mut().find(|e| (getter || e.params == params) && e.flags == flags)
        {
            Some(e) => e.nodes.push(link),
            None => list.push(Import {
                flags,
                params,
                nodes: vec![link],
            }),
        }
    }

    fn animtree(&mut self, name: &str) -> usize
    {
        let hash = hash::std_hash(name.as_bytes());
        self.animtrees.entry(name.to_string(), hash, Tree::default).0
    }

    pub fn program(&mut self, program: &Program) -> bool
    {
        for item in &program.items
        {
            match item
            {
                Item::Namespace { name, .. } => self.namespace(name),
                Item::FileNamespace { name, .. } => self.file_namespace(name),
                _ => {}
            }
        }
        self.dev_depth = 0;
        for item in &program.items
        {
            let ok = match item
            {
                Item::DevOpen(_) =>
                {
                    self.dev_depth += 1;
                    true
                }
                Item::DevClose(pos) => match self.dev_depth
                {
                    0 =>
                    {
                        self.error(*pos, "usage of #/ with no starting /#");
                        false
                    }
                    _ =>
                    {
                        self.dev_depth -= 1;
                        true
                    }
                },
                Item::Include { path, .. } =>
                {
                    self.includes.insert(path.clone());
                    true
                }
                Item::Precache { .. } => true,
                Item::UsingAnimtree { tree, tree_pos, .. } =>
                {
                    let tree = String::from_utf8_lossy(&parse_string(tree, 0)).into_owned();
                    match tree.is_empty()
                    {
                        true =>
                        {
                            self.error(*tree_pos, "empty animtree");
                            false
                        }
                        false =>
                        {
                            self.animtree(&tree);
                            self.last_animtree = tree;
                            true
                        }
                    }
                }
                Item::Namespace { name, .. } =>
                {
                    self.namespace(name);
                    true
                }
                Item::FileNamespace { name, .. } =>
                {
                    self.file_namespace(name);
                    true
                }
                Item::Constexpr { name, value, .. } =>
                {
                    self.constexprs.insert(hash::hash64(name.as_bytes()), Rc::new(value.clone()));
                    true
                }
                Item::StaticAssert { pos, condition, message } => self.static_assert(*pos, condition, message.as_deref()),
                Item::Class(class) => self.class(class),
                Item::Function(func) => self.function(func, 0).is_some(),
            };
            if !ok
            {
                return false;
            }
        }
        if self.dev_depth > 0
        {
            let pos = program.items.first().map_or(Pos { file: 0, line: 1, col: 1 }, item_pos);
            self.error(pos, format!("missing {} #/", self.dev_depth));
            return false;
        }
        true
    }

    fn static_assert(&mut self, pos: Pos, condition: &Expr, message: Option<&str>) -> bool
    {
        let (value, constant) = self.number_value(condition);
        if !constant
        {
            self.error(condition.pos, "the condition of the static assert isn't a constant number");
            return false;
        }
        if value != 0
        {
            return true;
        }
        let message = message
            .map(|m| String::from_utf8_lossy(&parse_string(m, 0)).into_owned())
            .unwrap_or_default();
        match message.is_empty()
        {
            true => self.error(pos, "static assertion failed"),
            false => self.error(pos, format!("static assertion failed: {message}")),
        }
        false
    }

    fn namespace(&mut self, name: &str)
    {
        self.current_ns = self.vm.field(name);
        if self.file_ns == 0 && self.vm.file_namespace
        {
            self.file_ns = self.vm.field(name);
        }
    }

    fn file_namespace(&mut self, name: &str)
    {
        if !self.vm.file_namespace
        {
            return;
        }
        self.file_ns = self.vm.field(name);
        if self.current_ns == 0
        {
            self.current_ns = self.vm.field(name);
        }
    }

    fn class(&mut self, class: &ClassDef) -> bool
    {
        let hashed = self.field_hash(&class.name);
        if class.parents
        {
            self.error(class.open, format!("parent classes not implemented yet: class {}", class.name));
        }
        for pos in class.vars.iter().skip(1)
        {
            self.error(*pos, format!("class property {0} registered twice in {0}", class.name));
        }
        if self.exports.contains(&hashed)
        {
            self.error(class.pos, format!("the export {} was defined twice", class.name));
            return false;
        }
        self.error(class.pos, "can't find classes global variable, does this vm support classes?");
        false
    }

    pub fn function(&mut self, func: &Function, force: u8) -> Option<u64>
    {
        let name = match &func.name
        {
            Some((name, _)) => name.clone(),
            None =>
            {
                let name = format!("$nameless_{:x}", self.empty_name);
                self.empty_name += 1;
                name
            }
        };
        let hashed = self.field_hash(&name);
        let (index, made) = self.exports.entry(hashed, u64_hash(hashed), || Func::new(hashed, 0, 0));
        if !made
        {
            self.error(func.pos, format!("the export {name} was defined twice"));
            return None;
        }
        let mut f = Func::new(hashed, self.current_ns, self.file_ns);
        f.flags |= force;
        for m in &func.mods
        {
            match m
            {
                Modifier::Function | Modifier::Detour => {}
                Modifier::Private => f.flags |= PRIVATE,
                Modifier::Autoexec { order } =>
                {
                    f.flags |= AUTOEXEC;
                    f.autoexec_order = match order
                    {
                        Some(n) => self.number_value(n).0,
                        None =>
                        {
                            self.autoexec_order += 1;
                            self.autoexec_order - 1
                        }
                    };
                }
                Modifier::EventHandler { pos, event } =>
                {
                    if !self.vm.event_handler
                    {
                        self.error(*pos, "event_handler functions not available for this vm");
                        return None;
                    }
                    f.flags |= EVENT;
                    f.data_name = self.field_hash(event);
                }
            }
        }
        let mut after_vararg = false;
        for param in &func.params
        {
            if after_vararg
            {
                let at = match param
                {
                    Param::Vararg { pos } | Param::Plain { pos, .. } => *pos,
                };
                self.error(at, "can't register param after a vararg");
                return None;
            }
            let (name, name_pos, default) = match param
            {
                Param::Vararg { pos } =>
                {
                    after_vararg = true;
                    if !self.vm.vararg
                    {
                        self.error(*pos, "modifier not available for this vm: vararg...");
                        return None;
                    }
                    if !self.vararg(&mut f, *pos)
                    {
                        return None;
                    }
                    continue;
                }
                Param::Plain {
                    pos, modifier: Some(m), ..
                } =>
                {
                    let shown = match m
                    {
                        T::Star => "*",
                        _ => "&",
                    };
                    self.error(*pos, format!("modifier not available for this vm: {shown}"));
                    return None;
                }
                Param::Plain {
                    modifier: None,
                    name,
                    name_pos,
                    default,
                    ..
                } => (name, name_pos, default),
            };
            f.params = f.params.wrapping_add(1);
            let var = match f.register(name, false)
            {
                Ok(var) => var,
                Err(words) =>
                {
                    self.error(*name_pos, words);
                    return None;
                }
            };
            if let Some(default) = default
            {
                let after = f.label();
                f.add(default.pos, Node::Var(Op::EvalLocalVariableCached, var));
                f.add(default.pos, Node::Op(Op::IsDefined));
                f.add(default.pos, Node::Jump(Op::JumpOnTrue, after));
                if !self.value(&mut f, default, true)
                {
                    self.error(default.pos, format!("can't create expression node for variable {name}"));
                    return None;
                }
                f.add(default.pos, Node::Var(Op::EvalLocalVariableRefCached, var));
                f.add(default.pos, Node::Op(Op::SetVariableField));
                f.add(default.pos, Node::Label(after));
            }
        }
        let end = f.label();
        f.breaks.push(end);
        let mut bad = !self.block(&mut f, &func.body);
        f.breaks.pop();
        if self.dev_depth > 0
        {
            f.nodes.insert(
                0,
                Placed {
                    node: Node::Jump(Op::DevblockBegin, end),
                    pos: func.pos,
                    link: None,
                },
            );
        }
        f.add(func.pos, Node::Label(end));
        f.add(func.pos, Node::Op(Op::End));
        for i in f.jump_locs.order()
        {
            let loc = f.jump_locs.at(i);
            if !loc.defined
            {
                let at = loc.def.unwrap_or(func.body.pos);
                let words = format!("the location {} was used, but isn't declared", f.jump_locs.key(i));
                self.error(at, words);
                bad = true;
            }
        }
        if self.vm.folds_local_sets
        {
            fold_local_sets(&mut f.nodes);
        }
        let locals = Node::Locals {
            vars: f.vars.clone(),
            flags: f.var_flags.clone(),
            params: f.params as usize,
        };
        f.nodes.insert(
            0,
            Placed {
                node: locals,
                pos: func.pos,
                link: None,
            },
        );
        if bad
        {
            let shown = match &func.name
            {
                Some(_) => name.as_str(),
                None => "<no name>",
            };
            self.error(func.pos, format!("can't compile function '{shown}'"));
            return None;
        }
        *self.exports.at_mut(index) = f;
        Some(hashed)
    }

    fn vararg(&mut self, f: &mut Func, pos: Pos) -> bool
    {
        f.flags |= VE;
        for (name, flags) in [("vararg", VARIADIC), ("varargcount", 0)]
        {
            if f.params == u8::MAX
            {
                self.error(pos, format!("can't register param '{name}': too many params"));
                return false;
            }
            f.params += 1;
            match f.register(name, false)
            {
                Ok(var) => f.var_flags[var] = flags,
                Err(words) =>
                {
                    self.error(pos, words);
                    return false;
                }
            }
        }
        true
    }

    fn block(&mut self, f: &mut Func, block: &Block) -> bool
    {
        let mut ok = true;
        for s in &block.stmts
        {
            if !self.stmt(f, s)
            {
                ok = false;
            }
        }
        ok
    }

    fn stmt(&mut self, f: &mut Func, s: &Stmt) -> bool
    {
        if let Some(label) = &s.label
        {
            let (i, _) = f.jump_locs.entry(label.clone(), hash::std_hash(label.as_bytes()), Loc::default);
            if f.jump_locs.at(i).defined
            {
                self.error(s.pos, format!("the location {label} was defined twice!"));
                return false;
            }
            let node = match f.jump_locs.at(i).node
            {
                Some(node) => node,
                None => f.label(),
            };
            let loc = f.jump_locs.at_mut(i);
            loc.defined = true;
            loc.node = Some(node);
            f.add(s.pos, Node::Label(node));
        }
        match &s.kind
        {
            StmtKind::Block(block) => self.block(f, block),
            StmtKind::Dev(block) =>
            {
                let end = f.label();
                f.add(block.pos, Node::Jump(Op::DevblockBegin, end));
                self.dev_depth += 1;
                let ok = self.block(f, block);
                self.dev_depth -= 1;
                f.add(block.end, Node::Label(end));
                ok
            }
            StmtKind::If { cond, then, otherwise } => self.if_stmt(f, cond, then, otherwise.as_ref()),
            StmtKind::While { cond, body } =>
            {
                let (v, extracted) = self.number_value(cond);
                let mut ok = true;
                if !extracted || v != 0
                {
                    let (brk, cont) = (f.label(), f.label());
                    f.continues.push(cont);
                    f.breaks.push(brk);
                    f.add(s.pos, Node::Label(cont));
                    if !extracted
                    {
                        if !self.value(f, cond, true)
                        {
                            ok = false;
                        }
                        f.add(cond.pos, Node::Jump(Op::JumpOnFalse, brk));
                    }
                    if !self.stmt(f, body)
                    {
                        ok = false;
                    }
                    f.add(body.pos, Node::Jump(Op::Jump, cont));
                    f.add(body.pos, Node::Label(brk));
                    f.continues.pop();
                    f.breaks.pop();
                }
                ok
            }
            StmtKind::For {
                init,
                cond,
                step,
                body,
                close,
            } =>
            {
                let mut ok = true;
                if let Some(init) = init
                    && !self.value(f, init, false)
                {
                    ok = false;
                }
                let (start, brk, cont) = (f.label(), f.label(), f.label());
                f.add(s.pos, Node::Label(start));
                if let Some(cond) = cond
                {
                    match self.value(f, cond, true)
                    {
                        true => f.add(cond.pos, Node::Jump(Op::JumpOnFalse, brk)),
                        false => ok = false,
                    }
                }
                f.continues.push(cont);
                f.breaks.push(brk);
                if !self.stmt(f, body)
                {
                    ok = false;
                }
                f.continues.pop();
                f.breaks.pop();
                f.add(body.pos, Node::Label(cont));
                if let Some(step) = step
                    && !self.value(f, step, false)
                {
                    ok = false;
                }
                f.add(*close, Node::Jump(Op::Jump, start));
                f.add(*close, Node::Label(brk));
                ok
            }
            StmtKind::Foreach { key, value, array, body } => self.foreach(f, s.pos, key.as_deref(), value, array, body),
            StmtKind::Switch { value, cases, close } => self.switch(f, s.pos, value, cases, *close),
            StmtKind::Inst(inst) => self.inst(f, s.pos, inst),
        }
    }

    fn if_stmt(&mut self, f: &mut Func, cond: &Expr, then: &Stmt, otherwise: Option<&(Pos, Box<Stmt>)>) -> bool
    {
        let (v, extracted) = self.number_value(cond);
        if extracted
        {
            return match (v != 0, otherwise)
            {
                (true, _) => self.stmt(f, then),
                (false, None) => true,
                (false, Some((_, e))) => self.stmt(f, e),
            };
        }
        let else_start = f.label();
        let mut ok = self.value(f, cond, true);
        f.add(cond.pos, Node::Jump(Op::JumpOnFalse, else_start));
        if !self.stmt(f, then)
        {
            ok = false;
        }
        match otherwise
        {
            Some((at, e)) =>
            {
                let end = f.label();
                f.add(*at, Node::Jump(Op::Jump, end));
                f.add(e.pos, Node::Label(else_start));
                if !self.stmt(f, e)
                {
                    ok = false;
                }
                f.add(e.pos, Node::Label(end));
            }
            None => f.add(then.pos, Node::Label(else_start)),
        }
        ok
    }

    fn foreach(&mut self, f: &mut Func, pos: Pos, key: Option<&str>, value: &str, array: &Expr, body: &Stmt) -> bool
    {
        let arr = match f.register_rnd()
        {
            Ok(v) => v,
            Err(e) =>
            {
                self.error(pos, format!("error when registering foreach variable: {e}"));
                return false;
            }
        };
        let (k, v) = match key
        {
            Some(key) => (f.register(key, true), f.register(value, true)),
            None => (f.register_rnd(), f.register(value, true)),
        };
        let k = match k
        {
            Ok(k) => k,
            Err(e) =>
            {
                self.error(pos, format!("error when registering foreach key variable: {e}"));
                return false;
            }
        };
        let v = match v
        {
            Ok(v) => v,
            Err(e) =>
            {
                self.error(pos, format!("error when registering foreach value variable: {e}"));
                return false;
            }
        };
        let mut ok = self.value(f, array, true);
        let at = array.pos;
        f.add(at, Node::Var(Op::SetLocalVariableCached, arr));
        f.add(at, Node::Op(Op::PreScriptCall));
        f.add(at, Node::Var(Op::EvalLocalVariableCached, arr));
        self.builtin_call(f, at, "getfirstarraykey", 1);
        f.add(at, Node::Var(Op::SetLocalVariableCached, k));
        let (brk, cont, it) = (f.label(), f.label(), f.label());
        f.breaks.push(brk);
        f.continues.push(cont);
        f.add(at, Node::Label(it));
        f.add(at, Node::Var(Op::EvalLocalVariableCached, k));
        f.add(at, Node::Op(Op::IsDefined));
        f.add(at, Node::Jump(Op::JumpOnFalse, brk));
        f.add(at, Node::Var(Op::EvalLocalVariableCached, k));
        f.add(at, Node::Var(Op::EvalLocalVariableCached, arr));
        f.add(at, Node::Op(Op::EvalArray));
        f.add(at, Node::Var(Op::SetLocalVariableCached, v));
        if !self.stmt(f, body)
        {
            ok = false;
        }
        f.add(body.pos, Node::Label(cont));
        f.add(at, Node::Op(Op::PreScriptCall));
        f.add(body.pos, Node::Var(Op::EvalLocalVariableCached, k));
        f.add(body.pos, Node::Var(Op::EvalLocalVariableCached, arr));
        self.builtin_call(f, at, "getnextarraykey", 2);
        f.add(body.pos, Node::Var(Op::SetLocalVariableCached, k));
        f.add(body.pos, Node::Jump(Op::Jump, it));
        f.breaks.pop();
        f.continues.pop();
        f.add(body.pos, Node::Label(brk));
        ok
    }

    fn builtin_call(&mut self, f: &mut Func, pos: Pos, name: &str, params: usize)
    {
        let hashed = self.field_hash(name);
        let link = self.link();
        let ns = self.current_ns;
        self.add_import(link, ns, hashed, params, FUNCTION | GET_CALL, pos);
        f.add_linked(
            pos,
            Node::Call {
                op: Op::CallBuiltinFunction,
                flags: 0,
                params: params as u8,
            },
            link,
        );
    }

    fn switch(&mut self, f: &mut Func, pos: Pos, value: &Expr, cases: &[Case], close: Pos) -> bool
    {
        let var = match f.register_rnd()
        {
            Ok(v) => v,
            Err(e) =>
            {
                self.error(pos, format!("error when registering switch variable: {e}"));
                return false;
            }
        };
        let mut ok = self.value(f, value, true);
        f.add(value.pos, Node::Var(Op::EvalLocalVariableRefCached, var));
        f.add(value.pos, Node::Op(Op::SetVariableField));
        let mut table: Vec<(u32, &Case)> = Vec::new();
        let mut default: Option<u32> = None;
        for case in cases
        {
            match &case.value
            {
                Some(v) =>
                {
                    let label = f.label();
                    if !self.value(f, v, true)
                    {
                        ok = false;
                    }
                    f.add(v.pos, Node::Var(Op::EvalLocalVariableCached, var));
                    f.add(v.pos, Node::Op(Op::Equal));
                    f.add(v.pos, Node::Jump(Op::JumpOnTrue, label));
                    table.push((label, case));
                }
                None =>
                {
                    let label = match default
                    {
                        Some(label) =>
                        {
                            self.error(case.pos, "a switch can't have more than one default block");
                            ok = false;
                            label
                        }
                        None =>
                        {
                            let label = f.label();
                            default = Some(label);
                            label
                        }
                    };
                    table.push((label, case));
                }
            }
        }
        let end = f.label();
        f.breaks.push(end);
        f.add(pos, Node::Jump(Op::Jump, default.unwrap_or(end)));
        for (label, case) in table
        {
            f.add(case.body, Node::Label(label));
            for s in &case.stmts
            {
                if !self.stmt(f, s)
                {
                    ok = false;
                }
            }
        }
        f.add(close, Node::Label(end));
        f.breaks.pop();
        ok
    }

    fn inst(&mut self, f: &mut Func, pos: Pos, inst: &Inst) -> bool
    {
        match inst
        {
            Inst::Expr(e) => self.value(f, e, false),
            Inst::Operator { word, pos, arg } => self.operator(f, *pos, word, arg.as_ref()),
            Inst::DoWhile { body, cond } =>
            {
                let (start, brk, cont) = (f.label(), f.label(), f.label());
                f.continues.push(cont);
                f.breaks.push(brk);
                f.add(pos, Node::Label(start));
                let mut ok = self.stmt(f, body);
                f.add(pos, Node::Label(cont));
                let (v, extracted) = self.number_value(cond);
                match extracted
                {
                    true if v != 0 => f.add(cond.pos, Node::Jump(Op::Jump, start)),
                    true => {}
                    false =>
                    {
                        if !self.value(f, cond, true)
                        {
                            ok = false;
                        }
                        f.add(cond.pos, Node::Jump(Op::JumpOnTrue, start));
                    }
                }
                f.add(cond.pos, Node::Label(brk));
                f.continues.pop();
                f.breaks.pop();
                ok
            }
            Inst::Nop { count } =>
            {
                let n = match count
                {
                    Some(c) => self.number_value(c).0,
                    None => 1,
                };
                if n < 0
                {
                    self.error(pos, "can't define a negative amount of nop");
                    return false;
                }
                if n > 0
                {
                    f.add(pos, Node::Op(Op::Nop));
                }
                true
            }
            Inst::DevOp { value } =>
            {
                let v = self.number_value(value).0;
                if v < 0
                {
                    self.error(pos, "invalid devop value (negative)");
                    return false;
                }
                if v > 0xFF
                {
                    self.error(pos, "invalid devop value (too large)");
                    return false;
                }
                f.add(pos, Node::RawOp(v as u16));
                true
            }
            Inst::Unpack { names, value } =>
            {
                let arr = match f.register_rnd()
                {
                    Ok(v) => v,
                    Err(e) =>
                    {
                        self.error(pos, format!("error when registering array unpack variable: {e}"));
                        return false;
                    }
                };
                if !self.value(f, value, true)
                {
                    return false;
                }
                f.add(pos, Node::Var(Op::EvalLocalVariableRefCached, arr));
                f.add(pos, Node::Op(Op::SetVariableField));
                for (i, (name, at)) in names.iter().enumerate().rev()
                {
                    let var = match f.register(name, true)
                    {
                        Ok(v) => v,
                        Err(e) =>
                        {
                            self.error(*at, format!("error when registering array unpack variable {name}: {e}"));
                            return false;
                        }
                    };
                    f.add(*at, number_node(self.vm, i as i64));
                    f.add(*at, Node::Var(Op::EvalLocalVariableCached, arr));
                    f.add(*at, Node::Op(Op::EvalArray));
                    f.add(*at, Node::Var(Op::EvalLocalVariableRefCached, var));
                    f.add(*at, Node::Op(Op::SetVariableField));
                }
                true
            }
        }
    }

    fn operator(&mut self, f: &mut Func, pos: Pos, word: &str, arg: Option<&OpArg>) -> bool
    {
        let arg_text = |unit: &Unit, arg: &OpArg| match arg
        {
            OpArg::Ident(name, _) => name.clone(),
            OpArg::Expr(e) => unit.text(e),
        };
        match word
        {
            "break" | "continue" =>
            {
                if arg.is_some()
                {
                    self.error(pos, format!("can't specify jump location with {word}"));
                    return false;
                }
                let target = match word
                {
                    "break" => f.breaks.last().copied(),
                    _ => f.continues.last().copied(),
                };
                match target
                {
                    Some(t) =>
                    {
                        f.add(pos, Node::Jump(Op::Jump, t));
                        true
                    }
                    None =>
                    {
                        self.error(pos, format!("not in a {word} context"));
                        false
                    }
                }
            }
            "goto" | "jumpdev" =>
            {
                let Some(arg) = arg
                else
                {
                    self.error(pos, format!("{word} should be used with a jump location"));
                    return false;
                };
                let name = arg_text(self, arg);
                let (i, _) = f.jump_locs.entry(name.clone(), hash::std_hash(name.as_bytes()), Loc::default);
                let node = match f.jump_locs.at(i).node
                {
                    Some(node) => node,
                    None => f.label(),
                };
                let loc = f.jump_locs.at_mut(i);
                loc.node = Some(node);
                loc.def.get_or_insert(pos);
                let op = match word
                {
                    "goto" => Op::Jump,
                    _ => Op::DevblockBegin,
                };
                f.add(pos, Node::Jump(op, node));
                true
            }
            "return" => match arg
            {
                None =>
                {
                    f.add(pos, Node::Op(Op::End));
                    true
                }
                Some(arg) =>
                {
                    if !self.op_arg(f, arg)
                    {
                        return false;
                    }
                    f.add(pos, Node::Op(Op::Return));
                    true
                }
            },
            _ => match arg
            {
                None =>
                {
                    self.error(pos, "wait should be used with a value");
                    false
                }
                Some(arg) =>
                {
                    if !self.op_arg(f, arg)
                    {
                        return false;
                    }
                    f.add(pos, Node::Op(Op::Wait));
                    true
                }
            },
        }
    }

    fn op_arg(&mut self, f: &mut Func, arg: &OpArg) -> bool
    {
        match arg
        {
            OpArg::Ident(name, pos) => self.ident_value(f, *pos, name, true),
            OpArg::Expr(e) => self.value(f, e, true),
        }
    }

    pub fn number_value(&mut self, e: &Expr) -> (i64, bool)
    {
        match &*e.kind
        {
            E::Ident { name, lvalue: false } if !self.constexprs.is_empty() =>
            {
                match self.constexprs.get(&hash::hash64(name.as_bytes())).cloned()
                {
                    Some(tree) => self
                        .through_constexpr(name, e.pos, |unit| unit.number_value(&tree))
                        .unwrap_or((0, false)),
                    None => (0, false),
                }
            }
            E::Paren(inner) | E::Constexpr(inner) => self.number_value(inner),
            E::Int { kind, text } => (int_value(*kind, text), true),
            E::Bool(b) => (*b as i64, true),
            E::Binary { op, left, right } =>
            {
                let (a, ea) = self.number_value(left);
                if !ea
                {
                    return (0, false);
                }
                let (b, eb) = self.number_value(right);
                if !eb
                {
                    return (0, false);
                }
                let truth = |c: bool| (c as i64, true);
                match op
                {
                    T::Coalesce => (if a != 0 { a } else { b }, true),
                    T::AndAnd => truth(a != 0 && b != 0),
                    T::OrOr => truth(a != 0 || b != 0),
                    T::Lt => truth(a < b),
                    T::Gt => truth(a > b),
                    T::EqEq | T::EqEqEq => truth(a == b),
                    T::LtEq | T::LtEqEq => truth(a <= b),
                    T::GtEq | T::GtEqEq => truth(a >= b),
                    T::Plus => (a.wrapping_add(b), true),
                    T::Minus => (a.wrapping_sub(b), true),
                    T::Star => (a.wrapping_mul(b), true),
                    T::Slash | T::Percent => match a.checked_div(b)
                    {
                        Some(q) if *op == T::Slash => (q, true),
                        Some(_) => (a.wrapping_rem(b), true),
                        None =>
                        {
                            self.crash(e.pos, "division by zero in a constant expression".to_string());
                            (0, true)
                        }
                    },
                    T::Pipe => (a | b, true),
                    T::Caret => (a ^ b, true),
                    T::Shl => (a.wrapping_shl(b as u32), true),
                    T::Shr => (a.wrapping_shr(b as u32), true),
                    T::Amp => (a & b, true),
                    _ => (0, false),
                }
            }
            _ => (0, false),
        }
    }

    fn float_value(&mut self, e: &Expr) -> f32
    {
        match &*e.kind
        {
            E::Ident { name, lvalue: false } if !self.constexprs.is_empty() =>
            {
                match self.constexprs.get(&hash::hash64(name.as_bytes())).cloned()
                {
                    Some(tree) => self
                        .through_constexpr(name, e.pos, |unit| unit.float_value(&tree))
                        .unwrap_or(f32::NAN),
                    None => f32::NAN,
                }
            }
            E::Paren(inner) | E::Constexpr(inner) => self.float_value(inner),
            E::Int { kind, text } => int_value(*kind, text) as f32,
            E::Float(text) => text.parse::<f32>().unwrap_or(f32::NAN),
            _ => f32::NAN,
        }
    }

    fn through_constexpr<R>(&mut self, name: &str, pos: Pos, work: impl FnOnce(&mut Self) -> R) -> Option<R>
    {
        if self.depth >= CONSTEXPR_DEPTH
        {
            self.crash(pos, format!("constexpr {name} refers to itself"));
            return None;
        }
        self.depth += 1;
        let out = work(self);
        self.depth -= 1;
        Some(out)
    }

    fn ident_value(&mut self, f: &mut Func, pos: Pos, name: &str, express: bool) -> bool
    {
        if !self.constexprs.is_empty()
            && let Some(tree) = self.constexprs.get(&hash::hash64(name.as_bytes())).cloned()
        {
            let ok = self
                .through_constexpr(name, pos, |unit| unit.value(f, &tree, express))
                .unwrap_or(false);
            if !ok
            {
                self.error(pos, format!("error when using constexpr {name}"));
            }
            return ok;
        }
        if !express
        {
            return true;
        }
        if name == "self"
        {
            f.add(pos, Node::Op(Op::GetSelf));
            return true;
        }
        if let Some((_, op, _)) = global(self.vm, name)
        {
            f.add(pos, Node::Op(op));
            return true;
        }
        match f.find_var(name)
        {
            Some(var) =>
            {
                f.add(pos, Node::Var(Op::EvalLocalVariableCached, var));
                true
            }
            None =>
            {
                self.error(pos, format!("unknown variable: {name}"));
                false
            }
        }
    }

    fn hash_node(&mut self, f: &mut Func, pos: Pos, kind: u8, sub: &[u8], text: &str) -> bool
    {
        let (op, size, hasher): (Op, usize, Hasher) = match map_hash_type(kind)
        {
            b'x' => (Op::GetHash, 8, self.vm.hash),
            b'd' => (Op::IwGetDVarHash, 8, hash::iw_dvar),
            b'a' => (Op::IwGetResourceHash, 8, hash::iw_asset),
            b't' => (Op::IwGetTagHash, 4, hash::x32),
            b's' => (self.vm.scr.0, 8, self.vm.scr.1),
            b'o' if self.vm.table().has(Op::SatGetOmnVarHash) => (Op::SatGetOmnVarHash, 8, hash::t10_omnvar),
            _ =>
            {
                self.error(pos, format!("hash type not available for this vm: {text}"));
                return false;
            }
        };
        let value = match hash::pattern(sub)
        {
            Some(v) => v,
            None =>
            {
                let v = hasher(sub);
                if v == 0
                {
                    self.error(
                        pos,
                        format!("can't hash the string '{}' with the type: {text}", String::from_utf8_lossy(sub)),
                    );
                    return false;
                }
                v
            }
        };
        let val = match size
        {
            8 => Val::U64(value),
            _ => Val::U32(value as u32),
        };
        f.add(pos, Node::Data(op, val));
        true
    }

    pub fn value(&mut self, f: &mut Func, e: &Expr, express: bool) -> bool
    {
        let pos = e.pos;
        match &*e.kind
        {
            E::Ident { lvalue: true, .. } if !express => true,
            E::Ident { name, .. } => self.ident_value(f, pos, name, express),
            E::Paren(inner) => self.value(f, inner, express),
            E::Set { op, target, value } => self.set(f, pos, *op, target, value, express),
            E::Ternary(c, a, b) =>
            {
                let mut ok = self.value(f, c, true);
                let no = f.label();
                f.add(pos, Node::Jump(Op::JumpOnFalse, no));
                if !self.value(f, a, true)
                {
                    ok = false;
                }
                let end = f.label();
                f.add(pos, Node::Jump(Op::Jump, end));
                f.add(b.pos, Node::Label(no));
                if !self.value(f, b, true)
                {
                    ok = false;
                }
                f.add(b.pos, Node::Label(end));
                ok
            }
            E::Binary { op, left, right } => self.binary(f, pos, *op, left, right, express),
            E::Unary { op, operand } =>
            {
                if !self.value(f, operand, true)
                {
                    return false;
                }
                let code = match op
                {
                    T::Bang => Op::BoolNot,
                    _ => Op::BoolComplement,
                };
                f.add(pos, Node::Op(code));
                if !express
                {
                    f.add(pos, Node::Op(Op::DecTop));
                }
                true
            }
            E::PreInc { op, target } =>
            {
                if !self.field(f, target)
                {
                    return false;
                }
                f.add(pos, Node::Op(inc_op(*op)));
                !express || self.value(f, target, true)
            }
            E::PostInc { op, target } =>
            {
                if express && !self.value(f, target, true)
                {
                    return false;
                }
                if !self.field(f, target)
                {
                    return false;
                }
                f.add(pos, Node::Op(inc_op(*op)));
                true
            }
            E::Is { value, not, type_name } => self.is(f, pos, value, *not, type_name, express),
            E::Call(call) => self.call(f, e, call, express),
            E::Field { object, field, safe } =>
            {
                if !express
                {
                    return true;
                }
                match safe
                {
                    false => self.field_value(f, pos, object, field),
                    true => self.safe_field_value(f, pos, object, field),
                }
            }
            E::Index { object, index } =>
            {
                if !express
                {
                    return true;
                }
                if !self.value(f, index, true) || !self.value(f, object, true)
                {
                    return false;
                }
                f.add(pos, Node::Op(Op::EvalArray));
                true
            }
            E::Lambda(func) =>
            {
                let Some(key) = self.function(func, PRIVATE)
                else
                {
                    self.error(pos, "can't parse sub function");
                    return false;
                };
                if express
                {
                    let ns = self.exports.get(&key).map_or(0, |sub| sub.ns);
                    let link = self.link();
                    self.add_import(link, ns, key, 0, FUNC_METHOD | GET_CALL, pos);
                    f.add_linked(
                        pos,
                        Node::Call {
                            op: Op::GetResolveFunction,
                            flags: FCF_GETTER,
                            params: 0,
                        },
                        link,
                    );
                }
                true
            }
            E::ClassInit { name, args } =>
            {
                if *args > 0
                {
                    self.error(pos, "parameters not supported for class constructor");
                    return false;
                }
                let hashed = self.field_hash(name);
                f.add(pos, Node::Hash(Op::GetObjectType, hashed));
                f.add(pos, Node::Op(Op::ClassFunctionCall));
                f.add(pos, Node::Raw(vec![0]));
                f.add(pos, Node::Raw(self.vm.field("__constructor").to_le_bytes().to_vec()));
                f.add(pos, Node::Op(Op::DecTop));
                true
            }
            E::AnimRef { tree, anim } =>
            {
                let tree = match tree
                {
                    Some(tree) => tree.clone(),
                    None if self.last_animtree.is_empty() =>
                    {
                        self.error(pos, "can't use %anim without having a #using_animtree before the function");
                        return false;
                    }
                    None => self.last_animtree.clone(),
                };
                let link = self.link();
                f.add_linked(pos, Node::Data(Op::IwGetAnimation, Val::U64(0x1234567812345678)), link);
                let t = self.animtree(&tree);
                let anims = &mut self.animtrees.at_mut(t).anims;
                let (i, _) = anims.entry(anim.clone(), hash::std_hash(anim.as_bytes()), Vec::new);
                anims.at_mut(i).push(link);
                true
            }
            E::Constexpr(inner) =>
            {
                let (value, constant) = self.number_value(inner);
                if !constant
                {
                    self.error(inner.pos, "the value of constexpr() isn't a constant number");
                    return false;
                }
                if express
                {
                    f.add(pos, number_node(self.vm, value));
                }
                true
            }
            E::DataRef =>
            {
                let text = self.text(e);
                self.error(pos, format!("unhandled rule: {text}"));
                false
            }
            _ if !express => true,
            _ => self.constant(f, e),
        }
    }

    fn constant(&mut self, f: &mut Func, e: &Expr) -> bool
    {
        let pos = e.pos;
        match &*e.kind
        {
            E::Int { kind, text } => f.add(pos, number_node(self.vm, int_value(*kind, text))),
            E::Float(text) => f.add(pos, Node::Data(Op::GetFloat, Val::F32(text.parse::<f32>().unwrap_or(f32::NAN)))),
            E::Bool(b) => f.add(pos, number_node(self.vm, *b as i64)),
            E::Undefined => f.add(pos, Node::Op(Op::GetUndefined)),
            E::HashStr(text) =>
            {
                let (kind, sub) = parse_hash(text);
                return self.hash_node(f, pos, kind, &sub, text);
            }
            E::ScrHash(text) =>
            {
                let name = &text[1..];
                if !name.eq_ignore_ascii_case("animtree")
                {
                    return self.hash_node(f, pos, b's', name.as_bytes(), text);
                }
                if self.last_animtree.is_empty()
                {
                    self.error(pos, "can't use #animtree without having a #using_animtree before the function");
                    return false;
                }
                let tree = self.last_animtree.clone();
                self.animtree_node(f, pos, &tree);
            }
            E::AnimTree(text) =>
            {
                let tree = text[1..].to_string();
                self.animtree_node(f, pos, &tree);
            }
            E::Str(text) =>
            {
                let key = parse_string(text, 0);
                if key.len() >= 256
                {
                    f.add(pos, Node::Data(Op::GetString, Val::U32(0x12345678)));
                    self.error(pos, format!("string too long: {text}"));
                    return false;
                }
                self.string_node(f, pos, key, Op::GetString);
            }
            E::IStr(text) if self.vm.istring_hashed =>
            {
                let key = parse_string(text, 1);
                let hashed = hash::pattern(&key).unwrap_or_else(|| hash::iw_asset(&key));
                f.add(pos, Node::Data(Op::IwGetLocalizedHash, Val::U64(hashed)));
            }
            E::IStr(text) =>
            {
                let key = parse_string(text, 1);
                if key.len() >= 256
                {
                    f.add(pos, Node::Data(Op::IwGetIString, Val::U32(0x12345678)));
                    self.error(pos, format!("istring too long: {text}"));
                    return false;
                }
                self.string_node(f, pos, key, Op::IwGetIString);
            }
            E::Vector(x, y, z) => return self.vector(f, pos, x, y, z),
            E::Array(entries) =>
            {
                f.add(pos, Node::Op(Op::CreateArray));
                let mut ok = true;
                let mut key = 0i64;
                for (k, v) in entries
                {
                    if !self.value(f, v, true)
                    {
                        ok = false;
                    }
                    match k
                    {
                        Some(k) =>
                        {
                            if !self.value(f, k, true)
                            {
                                ok = false;
                            }
                        }
                        None =>
                        {
                            f.add(v.pos, number_node(self.vm, key));
                            key += 1;
                        }
                    }
                    f.add(v.pos, Node::Op(Op::AddToArray));
                }
                return ok;
            }
            E::Struct(entries) =>
            {
                f.add(pos, Node::Op(Op::CreateStruct));
                let mut ok = true;
                for (k, v) in entries
                {
                    if !self.value(f, v, true)
                    {
                        ok = false;
                    }
                    let text = self.text(k);
                    match unique_terminal(k)
                    {
                        Some(E::ScrHash(_)) =>
                        {
                            let sub = text.get(1..).unwrap_or("").to_string();
                            let hashed = self.field_hash(&sub);
                            f.add(v.pos, Node::Hash(Op::IwAddToStruct, hashed));
                        }
                        _ =>
                        {
                            self.error(k.pos, format!("structure names in this vm should be hashes: {text}"));
                            ok = false;
                        }
                    }
                }
                return ok;
            }
            E::FuncRef { ns, name } =>
            {
                let (nsp, flags) = match ns
                {
                    Some(ns) => (self.field_hash(ns), FUNC_METHOD),
                    None => (self.current_ns, FUNC_METHOD | GET_CALL),
                };
                let func = self.named_hash(name);
                let link = self.link();
                self.add_import(link, nsp, func, 0, flags, pos);
                f.add_linked(
                    pos,
                    Node::Call {
                        op: Op::GetResolveFunction,
                        flags: FCF_GETTER,
                        params: 0,
                    },
                    link,
                );
            }
            E::VarRef(target) =>
            {
                if !self.field(f, target)
                {
                    self.error(target.pos, "can't express field ref");
                    return false;
                }
                f.add(pos, Node::Op(Op::T9GetVarRef));
            }
            E::LazyRef => f.add(pos, Node::Lazy),
            _ =>
            {
                let text = self.text(e);
                self.error(pos, format!("unhandled terminal: {text}"));
                return false;
            }
        }
        true
    }

    fn animtree_node(&mut self, f: &mut Func, pos: Pos, tree: &str)
    {
        let link = self.link();
        f.add_linked(pos, Node::Data(Op::IwGetAnimationTree, Val::U8(0x12)), link);
        let t = self.animtree(tree);
        self.animtrees.at_mut(t).animtree.push(link);
    }

    fn vector(&mut self, f: &mut Func, pos: Pos, x: &Expr, y: &Expr, z: &Expr) -> bool
    {
        let (vx, vy, vz) = (self.float_value(x), self.float_value(y), self.float_value(z));
        if !(vx.is_nan() || vy.is_nan() || vz.is_nan())
        {
            f.add(pos, Node::Op(Op::GetVector));
            for v in [vx, vy, vz]
            {
                f.add(pos, Node::Raw(v.to_le_bytes().to_vec()));
            }
            return true;
        }
        self.value(f, z, true);
        self.value(f, y, true);
        if !self.value(f, x, true)
        {
            return false;
        }
        f.add(pos, Node::Op(Op::Vector));
        true
    }

    fn set(&mut self, f: &mut Func, pos: Pos, op: T, target: &Expr, value: &Expr, express: bool) -> bool
    {
        let mut ok = true;
        if op == T::Assign
        {
            if !self.value(f, value, true)
            {
                ok = false;
            }
        }
        else
        {
            if !self.value(f, target, true)
            {
                ok = false;
            }
            if !self.value(f, value, true)
            {
                ok = false;
            }
            let code = match op
            {
                T::PlusAssign => Op::Plus,
                T::MinusAssign => Op::Minus,
                T::DivAssign => Op::Divide,
                T::MulAssign => Op::Multiply,
                T::ModAssign => Op::Modulus,
                T::AndAssign => Op::BitAnd,
                T::OrAssign => Op::BitOr,
                T::XorAssign => Op::BitXor,
                T::ShlAssign => Op::ShiftLeft,
                T::ShrAssign => Op::ShiftRight,
                _ => Op::BoolComplement,
            };
            f.add(pos, Node::Op(code));
        }
        if !self.field(f, target)
        {
            ok = false;
        }
        f.add(pos, Node::Op(Op::SetVariableField));
        if express && !self.value(f, target, true)
        {
            ok = false;
        }
        ok
    }

    fn binary(&mut self, f: &mut Func, pos: Pos, op: T, left: &Expr, right: &Expr, express: bool) -> bool
    {
        match op
        {
            T::OrOr | T::AndAnd =>
            {
                let mut ok = self.value(f, left, true);
                let after = f.label();
                let jump = match op
                {
                    T::AndAnd => Op::JumpOnFalseExpr,
                    _ => Op::JumpOnTrueExpr,
                };
                f.add(pos, Node::Jump(jump, after));
                if !self.value(f, right, true)
                {
                    ok = false;
                }
                f.add(right.pos, Node::Label(after));
                if !express
                {
                    f.add(right.pos, Node::Op(Op::DecTop));
                }
                ok
            }
            T::Coalesce if self.vm.table().has(Op::JumpOnDefinedExpr) =>
            {
                let mut ok = self.value(f, left, true);
                let end = f.label();
                f.add(pos, Node::Jump(Op::JumpOnDefinedExpr, end));
                if !self.value(f, right, true)
                {
                    ok = false;
                }
                f.add(pos, Node::Label(end));
                ok
            }
            T::Coalesce =>
            {
                let tmp = match f.special_tmp()
                {
                    Ok(t) => t,
                    Err(e) =>
                    {
                        self.error(pos, format!("can't create temp variable for ?? operation: {e}"));
                        return false;
                    }
                };
                let mut ok = self.value(f, left, true);
                f.add(pos, Node::Var(Op::EvalLocalVariableRefCached, tmp));
                f.add(pos, Node::Op(Op::SetVariableField));
                let defined = f.label();
                f.add(pos, Node::Var(Op::EvalLocalVariableCached, tmp));
                f.add(pos, Node::Op(Op::IsDefined));
                f.add(pos, Node::Jump(Op::JumpOnTrue, defined));
                if !self.value(f, right, true)
                {
                    ok = false;
                }
                let end = f.label();
                f.add(pos, Node::Jump(Op::Jump, end));
                f.add(pos, Node::Label(defined));
                f.add(pos, Node::Var(Op::EvalLocalVariableCached, tmp));
                f.add(pos, Node::Label(end));
                ok
            }
            _ =>
            {
                let mut ok = self.value(f, left, true);
                if !self.value(f, right, true)
                {
                    ok = false;
                }
                let code = match op
                {
                    T::Pipe => Op::BitOr,
                    T::Caret => Op::BitXor,
                    T::Amp => Op::BitAnd,
                    T::NotEq => Op::NotEqual,
                    T::NotEqEq => Op::SuperNotEqual,
                    T::EqEq => Op::Equal,
                    T::EqEqEq => Op::SuperEqual,
                    T::Lt => Op::LessThan,
                    T::LtEq => Op::LessThanOrEqualTo,
                    T::LtEqEq => Op::T10LowerThanOrSuperEqualTo,
                    T::Gt => Op::GreaterThan,
                    T::GtEq => Op::GreaterThanOrEqualTo,
                    T::GtEqEq => Op::T10GreaterThanOrSuperEqualTo,
                    T::Plus => Op::Plus,
                    T::Minus => Op::Minus,
                    T::Star => Op::Multiply,
                    T::Slash => Op::Divide,
                    T::Percent => Op::Modulus,
                    T::Shl => Op::ShiftLeft,
                    _ => Op::ShiftRight,
                };
                f.add(pos, Node::Op(code));
                if !express
                {
                    f.add(pos, Node::Op(Op::DecTop));
                }
                ok
            }
        }
    }

    fn is(&mut self, f: &mut Func, pos: Pos, value: &Expr, not: bool, type_name: &str, express: bool) -> bool
    {
        if !self.value(f, value, express)
        {
            return false;
        }
        let named = |n: &str| type_name.eq_ignore_ascii_case(n);
        if named("undefined")
        {
            f.add(pos, Node::Op(Op::IsDefined));
            if !not
            {
                f.add(pos, Node::Op(Op::BoolNot));
            }
            return true;
        }
        if named("defined")
        {
            f.add(pos, Node::Op(Op::IsDefined));
            if not
            {
                f.add(pos, Node::Op(Op::BoolNot));
            }
            return true;
        }
        if named("true")
        {
            f.add(pos, Node::Op(Op::IwIsTrue));
            if not
            {
                f.add(pos, Node::Op(Op::BoolNot));
            }
            return true;
        }
        if named("false") && self.vm.table().has(Op::SuperEqual)
        {
            f.add(pos, number_node(self.vm, 0));
            f.add(pos, Node::Op(if not { Op::SuperNotEqual } else { Op::SuperEqual }));
            return true;
        }
        if named("false")
        {
            let tmp = match f.special_tmp()
            {
                Ok(t) => t,
                Err(e) =>
                {
                    self.error(pos, format!("can't create temp variable for is operation: {e}"));
                    return false;
                }
            };
            f.add(pos, Node::Var(Op::EvalLocalVariableRefCached, tmp));
            f.add(pos, Node::Op(Op::SetVariableField));
            f.add(pos, Node::Var(Op::EvalLocalVariableCached, tmp));
            f.add(pos, Node::Op(Op::IsDefined));
            let after = f.label();
            f.add(pos, Node::Jump(Op::JumpOnFalseExpr, after));
            f.add(pos, Node::Var(Op::EvalLocalVariableCached, tmp));
            f.add(pos, number_node(self.vm, 0));
            f.add(pos, Node::Op(if not { Op::NotEqual } else { Op::Equal }));
            f.add(pos, Node::Label(after));
            return true;
        }
        let Some(datatype) = self.vm.datatypes.iter().find(|d| named(d))
        else
        {
            self.error(pos, format!("can't find datatype '{type_name}' for this vm"));
            return false;
        };
        self.builtin_call(f, pos, &format!("is{datatype}"), 1);
        if not
        {
            f.add(pos, Node::Op(Op::BoolNot));
        }
        true
    }

    fn field_value(&mut self, f: &mut Func, pos: Pos, object: &Expr, field: &Field) -> bool
    {
        match field
        {
            Field::Name(name, at) =>
            {
                if !self.value(f, object, true)
                {
                    return false;
                }
                match name.as_str()
                {
                    "size" => f.add(pos, Node::Op(Op::SizeOf)),
                    _ =>
                    {
                        f.add(pos, Node::Op(Op::CastFieldObject));
                        let hashed = self.field_hash(name);
                        f.add(*at, Node::Hash(Op::EvalFieldVariable, hashed));
                    }
                }
                true
            }
            Field::Expr(x) =>
            {
                if !self.value(f, x, true)
                {
                    return false;
                }
                f.add(pos, Node::Op(Op::CastCanon));
                if !self.value(f, object, true)
                {
                    return false;
                }
                f.add(pos, Node::Op(Op::CastFieldObject));
                f.add(pos, Node::Op(Op::EvalFieldVariableOnStack));
                true
            }
        }
    }

    fn safe_field_value(&mut self, f: &mut Func, pos: Pos, object: &Expr, field: &Field) -> bool
    {
        let tmp = match f.special_tmp()
        {
            Ok(t) => t,
            Err(e) =>
            {
                self.error(pos, format!("can't allocate temp variable for ?. operator: {e}"));
                return false;
            }
        };
        if !self.value(f, object, true)
        {
            return false;
        }
        f.add(pos, Node::Var(Op::EvalLocalVariableRefCached, tmp));
        f.add(pos, Node::Op(Op::SetVariableField));
        let undefined = f.label();
        f.add(pos, Node::Var(Op::EvalLocalVariableCached, tmp));
        f.add(pos, Node::Op(Op::IsDefined));
        f.add(pos, Node::Jump(Op::JumpOnFalse, undefined));
        let mut ok = true;
        let end = f.label();
        f.add(pos, Node::Var(Op::EvalLocalVariableCached, tmp));
        match field
        {
            Field::Name(name, _) => match name.as_str()
            {
                "size" => f.add(pos, Node::Op(Op::SizeOf)),
                _ =>
                {
                    f.add(pos, Node::Op(Op::CastFieldObject));
                    let hashed = self.field_hash(name);
                    f.add(pos, Node::Hash(Op::EvalFieldVariable, hashed));
                }
            },
            Field::Expr(x) =>
            {
                if !self.value(f, x, true)
                {
                    ok = false;
                }
                f.add(pos, Node::Op(Op::CastCanon));
                if !self.value(f, object, true)
                {
                    ok = false;
                }
                f.add(pos, Node::Op(Op::CastFieldObject));
                f.add(pos, Node::Op(Op::EvalFieldVariableOnStack));
            }
        }
        f.add(pos, Node::Jump(Op::Jump, end));
        f.add(pos, Node::Label(undefined));
        f.add(pos, Node::Op(Op::GetUndefined));
        f.add(pos, Node::Label(end));
        ok
    }

    fn field(&mut self, f: &mut Func, e: &Expr) -> bool
    {
        let pos = e.pos;
        match &*e.kind
        {
            E::Paren(inner) => self.field(f, inner),
            E::Ident { name, lvalue: true } =>
            {
                if !self.constexprs.is_empty()
                    && let Some(tree) = self.constexprs.get(&hash::hash64(name.as_bytes())).cloned()
                {
                    let ok = self.through_constexpr(name, pos, |unit| unit.field(f, &tree)).unwrap_or(false);
                    if !ok
                    {
                        self.error(pos, format!("error when using constexpr {name}"));
                    }
                    return ok;
                }
                if name == "self"
                {
                    self.error(pos, "self can't be used as a lvalue");
                    return false;
                }
                if let Some((global_name, _, reference)) = global(self.vm, name)
                {
                    return match reference
                    {
                        Some(op) =>
                        {
                            f.add(pos, Node::Op(op));
                            true
                        }
                        None =>
                        {
                            self.error(pos, format!("the {global_name} global variable can't be used as a lvalue"));
                            false
                        }
                    };
                }
                match f.register(name, true)
                {
                    Ok(var) =>
                    {
                        f.add(pos, Node::Var(Op::EvalLocalVariableRefCached, var));
                        true
                    }
                    Err(words) =>
                    {
                        self.error(pos, words);
                        false
                    }
                }
            }
            E::Field { object, field, .. } => match field
            {
                Field::Name(name, at) =>
                {
                    if !self.value(f, object, true)
                    {
                        return false;
                    }
                    if name == "size"
                    {
                        let text = self.text(e);
                        self.error(pos, format!(".size can't be used as a lvalue: {text}"));
                        return false;
                    }
                    f.add(*at, Node::Op(Op::CastFieldObject));
                    let hashed = self.field_hash(name);
                    f.add(*at, Node::Hash(Op::EvalFieldVariableRef, hashed));
                    true
                }
                Field::Expr(x) =>
                {
                    if !self.value(f, x, true)
                    {
                        return false;
                    }
                    f.add(x.pos, Node::Op(Op::CastCanon));
                    if !self.value(f, object, true)
                    {
                        return false;
                    }
                    f.add(object.pos, Node::Op(Op::CastFieldObject));
                    f.add(object.pos, Node::Op(Op::EvalFieldVariableOnStackRef));
                    true
                }
            },
            E::Index { object, index } =>
            {
                if !self.value(f, index, true) || !self.field(f, object)
                {
                    return false;
                }
                f.add(object.pos, Node::Op(Op::EvalArrayRef));
                true
            }
            _ =>
            {
                let text = self.text(e);
                self.error(pos, format!("not a valid lvalue: {text}"));
                false
            }
        }
    }

    fn call(&mut self, f: &mut Func, e: &Expr, c: &Call, express: bool) -> bool
    {
        let pos = e.pos;
        let mut flags = 0u32;
        if c.caller.is_some()
        {
            flags |= FCF_METHOD;
        }
        match c.modifier.map(|(k, _)| k)
        {
            Some(T::Thread) => flags |= FCF_THREAD,
            Some(T::ChildThread | T::ThreadEndOn) => flags |= FCF_CHILDTHREAD,
            Some(_) => flags |= FCF_BUILTIN,
            None => {}
        }
        let mut import_flags = 0u8;
        let mut func_ns = 0u64;
        let mut func_hash = 0u64;
        let mut pointer: Option<&Expr> = None;
        let mut dev_end: Option<u32> = None;
        match &c.target
        {
            Target::Name { ns: None, name, .. } =>
            {
                import_flags |= GET_CALL;
                func_ns = self.current_ns;
                func_hash = self.named_hash(name);
                if let Some(op) = op_func(self.vm, func_hash)
                {
                    return self.operator_call(f, pos, c, op, flags, express);
                }
                if self.dev_depth == 0 && dev_call(self.vm, func_hash) && !express
                {
                    let end = f.label();
                    f.add(pos, Node::Jump(Op::DevblockBegin, end));
                    self.dev_depth += 1;
                    dev_end = Some(end);
                }
            }
            Target::Name {
                ns: Some((ns, is_path)),
                name,
                ..
            } =>
            {
                func_hash = self.field_hash(name);
                if *is_path && !self.vm.full_file_namespace
                {
                    self.error(c.args_pos, "a path names no namespace on this vm");
                    return false;
                }
                if *is_path
                {
                    if !hash_path(ns)
                    {
                        self.includes.insert(ns.clone());
                    }
                    import_flags |= ACTS_USE_FULL_NAMESPACE;
                    func_ns = self.field_hash(ns);
                }
                else if ns.eq_ignore_ascii_case("compiler")
                {
                    self.error(c.args_pos, "no compiler:: function hook name defined for this vm");
                    return false;
                }
                else
                {
                    func_ns = self.field_hash(ns);
                }
            }
            Target::Pointer(p) =>
            {
                pointer = Some(p);
                flags |= FCF_POINTER;
            }
            Target::ClassPointer(p, name) =>
            {
                if flags & FCF_METHOD != 0
                {
                    self.error(c.target_pos, "a class call can't have a self caller");
                    return false;
                }
                self.field_hash(name);
                pointer = Some(p);
                flags |= FCF_POINTER_CLASS | FCF_POINTER;
            }
        }
        f.add(pos, Node::Op(Op::PreScriptCall));
        let mut param_error = false;
        let mut count = 0usize;
        for arg in c.args.iter().rev()
        {
            if !self.value(f, arg, true)
            {
                param_error = true;
            }
            count += 1;
        }
        if let Some(caller) = &c.caller
            && !self.value(f, caller, true)
        {
            self.error(c.target_pos, "error when parsing caller");
            return false;
        }
        if let Some(p) = pointer
            && !self.value(f, p, true)
        {
            self.error(c.target_pos, "error when parsing pointer");
            return false;
        }
        if param_error
        {
            self.error(c.args_pos, "error when parsing param list");
            return false;
        }
        if count >= 256
        {
            self.error(c.args_pos, "too many parameters for call");
            return false;
        }
        let method = flags & FCF_METHOD != 0;
        let (thread, child, builtin) = (flags & FCF_THREAD != 0, flags & FCF_CHILDTHREAD != 0, flags & FCF_BUILTIN != 0);
        if flags & FCF_POINTER != 0
        {
            let op = if flags & FCF_POINTER_CLASS != 0
            {
                match (thread, child, builtin)
                {
                    (true, _, _) => Op::ClassFunctionThreadCall,
                    (_, true, _) => Op::ClassFunctionThreadCallEndOn,
                    (_, _, true) =>
                    {
                        self.error(c.args_pos, "class pointer can't be used with builtin calls");
                        return false;
                    }
                    _ => Op::ClassFunctionCall,
                }
            }
            else
            {
                match (method, thread, child, builtin)
                {
                    (true, true, _, _) => Op::ScriptMethodThreadCallPointer,
                    (true, _, true, _) => Op::ScriptMethodThreadCallPointerEndOn,
                    (true, _, _, true) => Op::IwBuiltinMethodCallPointer,
                    (true, ..) => Op::ScriptMethodCallPointer,
                    (false, true, _, _) => Op::ScriptThreadCallPointer,
                    (false, _, true, _) => Op::ScriptThreadCallPointerEndOn,
                    (false, _, _, true) => Op::IwBuiltinFunctionCallPointer,
                    (false, ..) => Op::ScriptFunctionCallPointer,
                }
            };
            f.add(
                pos,
                Node::Call {
                    op,
                    flags,
                    params: count as u8,
                },
            );
        }
        else
        {
            if builtin
            {
                self.error(c.args_pos, "builtin modifier can only be used with pointer calls");
                return false;
            }
            let (op, kind) = match (method, thread, child)
            {
                (true, true, _) => (Op::ScriptMethodThreadCall, METHOD_THREAD),
                (true, _, true) => (Op::ScriptMethodThreadCallEndOn, METHOD_CHILDTHREAD),
                (true, ..) => (Op::ScriptMethodCall, METHOD),
                (false, true, _) => (Op::ScriptThreadCall, FUNCTION_THREAD),
                (false, _, true) => (Op::ScriptThreadCallEndOn, FUNCTION_CHILDTHREAD),
                (false, ..) => (Op::ScriptFunctionCall, FUNCTION),
            };
            import_flags |= kind;
            let link = self.link();
            self.add_import(link, func_ns, func_hash, count, import_flags, c.target_pos);
            f.add_linked(
                pos,
                Node::Call {
                    op,
                    flags,
                    params: count as u8,
                },
                link,
            );
        }
        if !express
        {
            f.add(pos, Node::Op(Op::DecTop));
        }
        if let Some(end) = dev_end
        {
            self.dev_depth -= 1;
            f.add(pos, Node::Label(end));
        }
        true
    }

    fn operator_call(&mut self, f: &mut Func, pos: Pos, c: &Call, op: &OpFunc, flags: u32, express: bool) -> bool
    {
        let at = c.target_pos;
        if op.has(SELF_PARAM) && flags & FCF_METHOD == 0
        {
            self.error(at, format!("operator '{}' should have a caller, usage: {}", op.name, op.usage));
            return false;
        }
        if express && !op.has(RETURN_VALUE)
        {
            self.error(at, format!("operator '{}' doesn't return a value, usage: {}", op.name, op.usage));
            return false;
        }
        if flags & (FCF_THREAD | FCF_CHILDTHREAD | FCF_BUILTIN) != 0
        {
            self.error(
                at,
                format!("operator '{}' can't have a call modifier, usage: {}", op.name, op.usage),
            );
            return false;
        }
        if op.has(USE_PRE_SCRIPT_CALL)
        {
            f.add(pos, Node::Op(Op::PreScriptCall));
        }
        let mut param_error = false;
        let mut count = 0usize;
        let unpack = op.has(UNPACK);
        if unpack
        {
            if express
            {
                self.error(at, format!("operator '{}' can't express a value, usage: {}", op.name, op.usage));
                param_error = true;
            }
            else if c.args.is_empty()
            {
                self.error(at, format!("operator '{}' needs at least one param, usage: {}", op.name, op.usage));
                param_error = true;
            }
            else
            {
                if !self.value(f, &c.args[0], true)
                {
                    param_error = true;
                }
                count += 1;
                for arg in c.args[1..].iter().rev()
                {
                    if !matches!(*arg.kind, E::Ident { .. })
                    {
                        self.error(
                            at,
                            format!("operator '{}' needs to be unpacked with variables, usage: {}", op.name, op.usage),
                        );
                        return false;
                    }
                    count += 1;
                }
            }
        }
        else
        {
            for arg in c.args.iter().rev()
            {
                if !self.value(f, arg, true)
                {
                    param_error = true;
                }
                count += 1;
            }
        }
        if let Some(caller) = &c.caller
            && !self.value(f, caller, true)
        {
            self.error(at, "error when parsing caller");
            return false;
        }
        if param_error
        {
            self.error(c.args_pos, "error when parsing param list");
            return false;
        }
        if count < op.min
        {
            self.error(
                c.args_pos,
                format!("not enough params for operator '{}', usage: {}", op.name, op.usage),
            );
            return false;
        }
        if count > op.max
        {
            self.error(
                c.args_pos,
                format!("too many params for operator '{}', usage: {}", op.name, op.usage),
            );
            return false;
        }
        f.add(pos, Node::Op(op.op));
        if op.has(USE_COUNT)
        {
            f.add(pos, Node::Raw(vec![count as u8]));
        }
        if unpack
        {
            for arg in &c.args[1..count]
            {
                let name = self.text(arg);
                let var = match f.register(&name, true)
                {
                    Ok(var) => var,
                    Err(e) =>
                    {
                        self.error(arg.pos, format!("can't register variable: {e}"));
                        return false;
                    }
                };
                f.add(arg.pos, Node::Var(Op::IwSetWaittillVariableFieldCached, var));
            }
            f.add(pos, Node::Op(Op::ClearParams));
        }
        if !express && op.has(RETURN_VALUE)
        {
            f.add(pos, Node::Op(Op::DecTop));
        }
        true
    }
}

// FunctionObject::FoldLocalVariableSets
fn fold_local_sets(nodes: &mut Vec<Placed>)
{
    let mut i = 0;
    while i + 1 < nodes.len()
    {
        let folds = matches!(nodes[i].node, Node::Var(Op::EvalLocalVariableRefCached, _))
            && matches!(nodes[i + 1].node, Node::Op(Op::SetVariableField));
        if folds
        {
            if let Node::Var(op, _) = &mut nodes[i].node
            {
                *op = Op::SetLocalVariableCached;
            }
            nodes.remove(i + 1);
        }
        i += 1;
    }
}

fn inc_op(op: T) -> Op
{
    match op
    {
        T::PlusPlus => Op::Inc,
        _ => Op::Dec,
    }
}

fn item_pos(item: &Item) -> Pos
{
    match item
    {
        Item::DevOpen(pos) | Item::DevClose(pos) => *pos,
        Item::Include { pos, .. }
        | Item::Precache { pos }
        | Item::UsingAnimtree { pos, .. }
        | Item::Namespace { pos, .. }
        | Item::FileNamespace { pos, .. }
        | Item::Constexpr { pos, .. }
        | Item::StaticAssert { pos, .. } => *pos,
        Item::Class(c) => c.pos,
        Item::Function(f) => f.pos,
    }
}

pub fn hash_path(path: &str) -> bool
{
    let bare = path.strip_suffix(['\\', '/']).unwrap_or(path);
    bare.len() < path.len() && !bare.contains(['\\', '/']) && hash::pattern(bare.as_bytes()).is_some() && !bare.is_empty()
}

fn map_hash_type(c: u8) -> u8
{
    match c
    {
        b'x' | b'#' => b'x',
        b'd' | b'D' | b'@' => b'd',
        b's' | b'S' => b's',
        b'a' | b'A' | b'%' => b'a',
        b'o' | b'O' => b'o',
        b't' | b'T' => b't',
        other => other,
    }
}

fn parse_hash(text: &str) -> (u8, Vec<u8>)
{
    let node = text.as_bytes();
    if node.first() != Some(&b'#') || node.get(1) == Some(&b'"')
    {
        return (node.first().copied().unwrap_or(0), parse_string(text, 1));
    }
    let quote = node.iter().skip(2).position(|&c| c == b'"').map_or(node.len(), |p| p + 2);
    let name = &text[1..quote];
    let kind = match name.len()
    {
        0 => 0,
        1 => map_hash_type(name.as_bytes()[0]),
        _ => match name.to_ascii_lowercase().as_str()
        {
            "x64" => b'x',
            "x32" => b't',
            "scr" => b's',
            "asset" => b'a',
            "dvar" => b'd',
            "omn" => b'o',
            _ => 0,
        },
    };
    (kind, parse_string(text, quote))
}

fn unique_terminal(e: &Expr) -> Option<&E>
{
    match &*e.kind
    {
        E::Paren(inner) => unique_terminal(inner),
        k @ (E::Ident { .. }
        | E::Int { .. }
        | E::Float(_)
        | E::Bool(_)
        | E::Undefined
        | E::Str(_)
        | E::IStr(_)
        | E::HashStr(_)
        | E::ScrHash(_)
        | E::AnimTree(_)) => Some(k),
        _ => None,
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn integers_take_the_forms_8b_has()
    {
        assert!(matches!(number_node(&crate::jup::vm::MWIII, 0), Node::Op(Op::GetZero)));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, 5),
            Node::Data(Op::GetByte, Val::U8(5))
        ));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, -5),
            Node::Data(Op::GetNegByte, Val::U8(5))
        ));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, 300),
            Node::Data(Op::GetUnsignedShort, Val::U16(300))
        ));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, -300),
            Node::Data(Op::GetNegUnsignedShort, Val::U16(300))
        ));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, 70000),
            Node::Data(Op::GetUnsignedInteger, Val::U32(70000))
        ));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, -70000),
            Node::Data(Op::GetNegUnsignedInteger, Val::U32(70000))
        ));
        assert!(matches!(
            number_node(&crate::jup::vm::MWIII, 5_000_000_000),
            Node::Data(Op::GetLongInteger, Val::I64(5_000_000_000))
        ));
    }

    #[test]
    fn number_tokens_read_as_strtoll_reads_them()
    {
        assert_eq!(int_value(T::Int10, "-12"), -12);
        assert_eq!(int_value(T::Int16, "-0x10"), -16);
        assert_eq!(int_value(T::Int8, "017"), 15);
        assert_eq!(int_value(T::Int8, "0"), 0);
        assert_eq!(int_value(T::Int2, "0b101"), 5);
        assert_eq!(int_value(T::Int2, "0b"), 0);
        assert_eq!(int_value(T::Int10, "99999999999999999999"), i64::MAX);
        assert_eq!(int_value(T::Int16, "0xFFFFFFFFFFFFFFFF"), i64::MAX);
    }

    #[test]
    fn strings_unescape_as_acts()
    {
        assert_eq!(parse_string("\"a\\nb\\q\"", 0), b"a\nbq");
        assert_eq!(parse_string("&\"loc\"", 1), b"loc");
        assert_eq!(parse_hash("#\"x\""), (b'#', b"x".to_vec()));
        assert_eq!(parse_hash("#d\"x\""), (b'd', b"x".to_vec()));
        assert_eq!(parse_hash("#scr\"x\""), (b's', b"x".to_vec()));
        assert_eq!(parse_hash("@\"x\""), (b'@', b"x".to_vec()));
    }
}
