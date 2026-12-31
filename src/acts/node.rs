use std::borrow::Cow;
use std::fmt::{self, NumBuffer, Write};
use std::rc::Rc;

use super::ir::{self, TEXT, Text};
use crate::encoding::{text_of, write_encstr};
use crate::jup::{self, hash, lexer};
use crate::names::{Heard, Way};
use crate::text::write_spaces;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpKind {
    Goto,
    OnFalse,
    OnTrue,
    OnDefined,
    Dev,
    EndSwitch,
    GreaterThan,
    LessThan,
}

impl JumpKind {
    pub fn conditional(self) -> bool {
        !matches!(self, JumpKind::Goto | JumpKind::Dev | JumpKind::EndSwitch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    None,
    Break,
    Continue,
}

#[derive(Clone, Debug)]
pub struct Jump {
    pub kind: JumpKind,
    pub cond: Option<Rc<Node>>,
    pub target: i32,
    pub at: i32,
    pub special: Special,
}

impl Jump {
    pub fn back(&self) -> bool {
        self.target <= self.at
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    Function,
    Pointer,
    Class,
    Params,
}

pub const THREAD: u8 = 1;
pub const CHILDTHREAD: u8 = 2;
pub const SELF_CALL: u8 = 4;
pub const BUILTIN: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Default,
    Dev,
    Padding,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub node: Node,
    pub loc: i32,
}

impl Stmt {
    pub fn mark(word: &'static str, loc: i32) -> Stmt {
        Stmt {
            node: Node::Empty(word),
            loc,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: BlockKind,
    pub stmts: Vec<Stmt>,
}

impl Block {
    pub fn new(kind: BlockKind) -> Block {
        Block { kind, stmts: Vec::new() }
    }

    pub fn visible(&self) -> usize {
        self.shown().count()
    }

    pub fn only(&self) -> Option<&Stmt> {
        let mut shown = self.shown();

        shown.next().filter(|_| shown.next().is_none())
    }

    fn shown(&self) -> impl Iterator<Item = &Stmt> {
        self.stmts.iter().filter(|s| !matches!(s.node, Node::Empty(_)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultKind {
    Statement,
    Waittill,
    FirstArray,
    NextArray,
    IterKey,
    IterVal,
    IterNext,
}

#[derive(Clone, Debug)]
pub enum Node {
    Empty(&'static str),
    Undefined,
    SelfValue,
    Word(&'static str),
    Int {
        value: i64,
        boolish: bool,
    },
    Bool(bool),
    Float(f32),
    Str {
        text: Text,
        istr: bool,
    },
    Hash {
        value: u64,
        prefix: &'static str,
        canon: bool,
    },
    Var(u64),
    Vector(Rc<[Node]>),
    AnimTree(Option<Text>),
    Anim {
        tree: Option<Text>,
        anim: Text,
    },
    FuncRef {
        op: &'static str,
        func: u64,
        ns: u64,
        script: u64,
        path: bool,
        prefix: &'static str,
    },
    VarRef(Rc<Node>),
    Named(Rc<Node>),
    Access(Rc<[Node; 2]>),
    SafeAccess(Rc<[Node; 2]>),
    Index(Rc<[Node; 2]>),
    Array(Vec<(Option<Node>, Node)>),
    Struct(Vec<(Node, Node)>),
    Call {
        kind: CallKind,
        flags: u8,
        operands: Vec<Node>,
    },
    Ternary(Rc<[Node; 3]>),
    Binary {
        op: &'static str,
        sides: Rc<[Node; 2]>,
        boolish: bool,
    },
    Unary {
        op: &'static str,
        operand: Rc<Node>,
        boolish: bool,
    },
    Delta {
        op: &'static str,
        target: Rc<Node>,
    },
    Mult {
        name: &'static str,
        caller: bool,
        args: Vec<Node>,
        kind: MultKind,
        boolish: bool,
        bare: bool,
    },
    IsDefined(Rc<Node>),
    IsFalse {
        value: Rc<Node>,
        not: bool,
    },
    IsType {
        value: Rc<Node>,
        kind: &'static str,
    },
    Set {
        sides: Rc<[Node; 2]>,
        op: Option<&'static str>,
        cached: bool,
    },
    WaittillSet {
        names: Vec<Node>,
        call: Rc<Node>,
    },
    New {
        class: u64,
        call: Option<Rc<Node>>,
    },
    Jump(Jump),
    End,
    Return(Rc<Node>),
    Block(Block),
    If {
        cond: Rc<Node>,
        then: Block,
        otherwise: Option<Block>,
    },
    While {
        cond: Option<Rc<Node>>,
        body: Block,
        at_start: bool,
        brk: i32,
        cont: i32,
    },
    DoWhile {
        cond: Rc<Node>,
        body: Block,
        brk: i32,
        cont: i32,
    },
    For {
        init: Rc<Node>,
        cond: Option<Rc<Node>>,
        step: Rc<Node>,
        body: Block,
        brk: i32,
        cont: i32,
    },
    Foreach {
        key: Option<u64>,
        value: u64,
        array: Rc<Node>,
        body: Block,
        brk: i32,
        cont: i32,
    },
    SwitchPre {
        value: Rc<Node>,
        cases: Vec<(Option<Node>, i32)>,
        end: i32,
    },
    Switch {
        value: Rc<Node>,
        cases: Vec<(Option<Node>, Block)>,
        brk: i32,
    },
    Comment(String),
}

pub const SET: u8 = 1;
pub const TERNARY: u8 = 2;
pub const COALESCE: u8 = 3;
pub const OROR: u8 = 4;
pub const ANDAND: u8 = 5;
pub const PIPE: u8 = 6;
pub const CARET: u8 = 7;
pub const AMP: u8 = 8;
pub const EQUALS: u8 = 9;
pub const GREATER: u8 = 10;
pub const LESS: u8 = 11;
pub const SHIFT: u8 = 12;
pub const PLUS: u8 = 13;
pub const MULT: u8 = 14;
pub const UNARY: u8 = 15;
pub const ACCESS: u8 = 16;
pub const VALUE: u8 = 17;
pub const INST: u8 = 0;

pub fn rank(op: &str) -> u8 {
    match op {
        "??" => COALESCE,
        "||" => OROR,
        "&&" => ANDAND,
        "|" => PIPE,
        "^" => CARET,
        "&" => AMP,
        "==" | "!=" | "===" | "!==" => EQUALS,
        ">" | ">=" | "<==" | ">==" => GREATER,
        "<" | "<=" => LESS,
        "<<" | ">>" => SHIFT,
        "+" | "-" => PLUS,
        _ => MULT,
    }
}

impl Node {
    pub fn hash(value: u64, prefix: &'static str) -> Node {
        Node::Hash {
            value,
            prefix,
            canon: false,
        }
    }

    pub fn set(left: Node, value: Node) -> Node {
        Node::Set {
            sides: Rc::new([left, value]),
            op: None,
            cached: false,
        }
    }

    pub fn not(operand: Node) -> Node {
        Node::Unary {
            op: "!",
            operand: Rc::new(operand),
            boolish: true,
        }
    }

    pub fn mult(name: &'static str, kind: MultKind, args: Vec<Node>) -> Node {
        Node::Mult {
            name,
            caller: false,
            args,
            kind,
            boolish: false,
            bare: false,
        }
    }

    pub fn on_caller(name: &'static str, kind: MultKind, args: Vec<Node>) -> Node {
        Node::Mult {
            name,
            caller: true,
            args,
            kind,
            boolish: false,
            bare: false,
        }
    }

    pub fn prio(&self) -> u8 {
        match self {
            Node::Access(..) | Node::SafeAccess(..) | Node::Index(..) | Node::Call { .. } | Node::Array(_) | Node::Struct(_) => ACCESS,
            Node::IsFalse { .. } | Node::IsType { .. } => UNARY,
            Node::Ternary(..) => TERNARY,
            Node::Binary { op, .. } => rank(op),
            Node::Unary { .. } | Node::Delta { .. } => UNARY,
            Node::Set { .. } | Node::WaittillSet { .. } => SET,
            Node::Jump(_) | Node::End | Node::Return(_) | Node::Comment(_) => INST,
            _ => VALUE,
        }
    }

    pub fn boolish(&self, strict: bool) -> bool {
        match self {
            Node::Int { value, boolish } => *boolish && (!strict || *value == 0 || *value == 1),
            Node::Bool(_) => true,
            Node::Binary { boolish, .. } | Node::Unary { boolish, .. } | Node::Mult { boolish, .. } => *boolish,
            Node::IsDefined(_) | Node::IsFalse { .. } | Node::IsType { .. } => true,
            _ => false,
        }
    }

    pub fn into_bool(self) -> Node {
        match self {
            Node::Int { value, boolish: true } => Node::Bool(value != 0),
            other => other,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Node::Int { value, .. } => Some(*value),
            _ => None,
        }
    }

    pub fn var(&self) -> Option<u64> {
        match self {
            Node::Var(v) => Some(*v),
            _ => None,
        }
    }

    pub fn jump(&self) -> Option<&Jump> {
        match self {
            Node::Jump(j) => Some(j),
            _ => None,
        }
    }

    pub fn jump_mut(&mut self) -> Option<&mut Jump> {
        match self {
            Node::Jump(j) => Some(j),
            _ => None,
        }
    }

    fn is_dev(&self) -> bool {
        matches!(self, Node::Block(block) if block.kind == BlockKind::Dev)
    }

    pub fn is_block_kind(&self) -> bool {
        matches!(
            self,
            Node::Block(_)
                | Node::DoWhile { .. }
                | Node::While { .. }
                | Node::For { .. }
                | Node::Foreach { .. }
                | Node::If { .. }
                | Node::Switch { .. }
                | Node::SwitchPre { .. }
        )
    }

    #[inline]
    pub fn visit_blocks_mut(&mut self, mut f: impl FnMut(&mut Block)) {
        match self {
            Node::Block(b) => f(b),
            Node::If { then, otherwise, .. } => {
                f(then);
                if let Some(e) = otherwise {
                    f(e);
                }
            }
            Node::While { body, .. } | Node::DoWhile { body, .. } | Node::For { body, .. } | Node::Foreach { body, .. } => f(body),
            Node::Switch { cases, .. } => {
                for (_, b) in cases {
                    f(b);
                }
            }
            _ => {}
        }
    }

    #[inline]
    pub fn visit_blocks(&self, mut f: impl FnMut(&Block)) {
        match self {
            Node::Block(b) => f(b),
            Node::If { then, otherwise, .. } => {
                f(then);
                if let Some(e) = otherwise {
                    f(e);
                }
            }
            Node::While { body, .. } | Node::DoWhile { body, .. } | Node::For { body, .. } | Node::Foreach { body, .. } => f(body),
            Node::Switch { cases, .. } => {
                for (_, b) in cases {
                    f(b);
                }
            }
            _ => {}
        }
    }

    #[inline]
    pub fn visit_children_mut(&mut self, mut f: impl FnMut(&mut Node)) {
        match self {
            Node::Vector(parts) => Rc::make_mut(parts).iter_mut().for_each(f),
            Node::Ternary(parts) => Rc::make_mut(parts).iter_mut().for_each(f),
            Node::VarRef(a)
            | Node::Named(a)
            | Node::Unary { operand: a, .. }
            | Node::Delta { target: a, .. }
            | Node::IsDefined(a)
            | Node::Return(a) => f(Rc::make_mut(a)),
            Node::Access(sides) | Node::SafeAccess(sides) | Node::Index(sides) | Node::Binary { sides, .. } | Node::Set { sides, .. } => {
                Rc::make_mut(sides).iter_mut().for_each(f)
            }
            Node::IsFalse { value, .. } | Node::IsType { value, .. } => f(Rc::make_mut(value)),
            Node::Array(items) => {
                for (k, v) in items {
                    if let Some(k) = k {
                        f(k);
                    }

                    f(v);
                }
            }
            Node::Struct(items) => {
                for (k, v) in items {
                    f(k);
                    f(v);
                }
            }
            Node::Call { operands, .. } => {
                for o in operands {
                    f(o);
                }
            }
            Node::Mult { args, .. } => {
                for a in args {
                    f(a);
                }
            }
            Node::WaittillSet { names, call } => {
                for n in names {
                    f(n);
                }

                f(Rc::make_mut(call));
            }
            Node::New { call: Some(c), .. } => f(Rc::make_mut(c)),
            Node::Jump(j) => {
                if let Some(c) = &mut j.cond {
                    f(Rc::make_mut(c));
                }
            }
            Node::If { cond, .. } | Node::DoWhile { cond, .. } => f(Rc::make_mut(cond)),
            Node::While { cond: Some(c), .. } => f(Rc::make_mut(c)),
            Node::For { init, cond, step, .. } => {
                f(Rc::make_mut(init));
                f(Rc::make_mut(step));

                if let Some(c) = cond {
                    f(Rc::make_mut(c));
                }
            }
            Node::Foreach { array, .. } => f(Rc::make_mut(array)),
            Node::Switch { value, cases, .. } => {
                f(Rc::make_mut(value));
                for (v, _) in cases {
                    if let Some(v) = v {
                        f(v);
                    }
                }
            }
            Node::SwitchPre { value, cases, .. } => {
                f(Rc::make_mut(value));
                for (v, _) in cases {
                    if let Some(v) = v {
                        f(v);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn same(&self, other: &Node) -> bool {
        match (self, other) {
            (Node::SelfValue, Node::SelfValue) | (Node::Undefined, Node::Undefined) => true,
            (Node::Var(a), Node::Var(b)) => a == b,
            (Node::Word(a), Node::Word(b)) => a == b,
            (Node::Int { value: a, .. }, Node::Int { value: b, .. }) => a == b,
            (Node::Float(a), Node::Float(b)) => a.to_bits() == b.to_bits(),
            (Node::Str { text: a, istr: x }, Node::Str { text: b, istr: y }) => a == b && x == y,
            (Node::Hash { value: a, prefix: p, .. }, Node::Hash { value: b, prefix: q, .. }) => a == b && p == q,
            (Node::Vector(a), Node::Vector(b)) => a.len() == b.len() && a.iter().zip(&**b).all(|(a, b)| a.same(b)),
            (Node::Ternary(a), Node::Ternary(b)) => a.iter().zip(&**b).all(|(a, b)| a.same(b)),
            (Node::Access(a), Node::Access(b)) | (Node::Index(a), Node::Index(b)) => a.iter().zip(&**b).all(|(a, b)| a.same(b)),
            (Node::Binary { op: o, sides: a, .. }, Node::Binary { op: p, sides: b, .. }) => {
                o == p && a.iter().zip(&**b).all(|(a, b)| a.same(b))
            }
            (Node::Unary { op: o, operand: a, .. }, Node::Unary { op: p, operand: b, .. }) => o == p && a.same(b),
            (Node::Delta { op: o, target: a }, Node::Delta { op: p, target: b }) => o == p && a.same(b),
            (
                Node::FuncRef {
                    op,
                    func,
                    ns,
                    script,
                    path,
                    prefix,
                },
                Node::FuncRef {
                    op: o,
                    func: f,
                    ns: n,
                    script: s,
                    path: p,
                    prefix: r,
                },
            ) => op == o && func == f && ns == n && script == s && path == p && prefix == r,
            (
                Node::Call { kind, flags, operands },
                Node::Call {
                    kind: k,
                    flags: f,
                    operands: o,
                },
            ) => kind == k && flags == f && operands.len() == o.len() && operands.iter().zip(o).all(|(a, b)| a.same(b)),
            (Node::IsDefined(a), Node::IsDefined(b)) | (Node::Named(a), Node::Named(b)) => a.same(b),
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Names<'a> {
    pub vm: ir::Vm,
    pub temps: &'a [(u64, &'static str)],
    pub paths: &'a [(u64, &'a str)],
    pub known: Heard<'a>,
}

const DIRECTIVES: &[&str] = &[
    "animtree",
    "constexpr",
    "define",
    "else",
    "endif",
    "endregion",
    "error",
    "file",
    "if",
    "include",
    "insert",
    "namespace",
    "precache",
    "region",
    "static_assert",
    "undef",
    "using",
    "warning",
];

fn plain_path(stem: &str) -> bool {
    let plain = |part: &str| !part.is_empty() && part.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric());

    stem.contains(['/', '\\']) && stem.split(['/', '\\']).all(plain) && !stem.starts_with(|c: char| c.is_ascii_digit())
}

impl<'a> Names<'a> {
    pub fn of(vm: ir::Vm, known: Heard<'a>) -> Names<'a> {
        Names {
            vm,
            temps: &[],
            paths: &[],
            known,
        }
    }

    fn unnamed(&self) -> Names<'a> {
        Names {
            known: Heard::default(),
            ..*self
        }
    }

    // hashutils::ExtractTmp
    pub fn tmp(&self, kind: &str, value: u64) -> String {
        let mut s = String::new();
        self.write_tmp(&mut s, kind, value);

        s
    }

    #[inline]
    pub fn write_tmp(&self, out: &mut String, kind: &str, value: u64) {
        let _ = self.put_tmp(out, kind, value);
    }

    #[inline]
    fn put_tmp(&self, out: &mut impl Write, kind: &str, value: u64) -> fmt::Result {
        if value == 0 {
            return match kind {
                "function" | "var" => write!(out, "{kind}_0"),
                _ => Ok(()),
            };
        }

        if kind == "var"
            && let Some((_, name)) = self.temps.iter().find(|(hash, _)| *hash == value)
        {
            return out.write_str(name);
        }

        if kind == "script"
            && let Some((stem, end)) = self.path_parts(value)
        {
            for (i, part) in stem.split('/').enumerate() {
                if i > 0 {
                    out.write_char('\\')?;
                }

                out.write_str(part)?;
            }

            return out.write_str(end);
        }

        if let Some(name) = self.word(kind, value) {
            return out.write_str(name);
        }

        write!(out, "{kind}_{value:x}")
    }

    pub fn shown<'b>(&'b self, kind: &'b str, value: u64) -> impl fmt::Display + use<'a, 'b> {
        fmt::from_fn(move |f| match value {
            0 => write!(f, "{kind}_0"),
            _ => self.put_tmp(f, kind, value),
        })
    }

    fn word(&self, kind: &str, value: u64) -> Option<&'a str> {
        let name = self.known.find(self.vm.field_way(), value)?;
        let fits = match kind {
            "function" => jup::names::callable(self.vm, name),
            "var" => !matches!(name, "self" | "size") && lexer::plain_word(name),
            "namespace" => !name.eq_ignore_ascii_case("compiler") && lexer::plain_word(name),
            _ => lexer::plain_word(name),
        };

        fits.then_some(name)
    }

    fn key(&self, value: u64) -> Option<&'a str> {
        self.word("var", value)
            .filter(|name| !DIRECTIVES.iter().any(|word| name.starts_with(word)))
    }

    pub fn path(&self, value: u64) -> Option<String> {
        self.path_parts(value)
            .map(|(stem, end)| format!("{}{end}", stem.replace('/', "\\")))
    }

    fn path_parts(&self, value: u64) -> Option<(&'a str, &'static str)> {
        let name = self.known.find(self.vm.path_way(), value)?;
        let (stem, end) = match name.strip_suffix(".gsc") {
            Some(stem) => (stem, ""),
            None => (name.strip_suffix(".csc")?, ".csc"),
        };

        plain_path(stem).then_some((stem, end))
    }

    pub fn file(&self, script: u64, value: u64) -> Option<String> {
        let stem = self.known.find(self.vm.field_way(), value).filter(|stem| plain_path(stem));
        let own = self.path_parts(script).map(|(stem, _)| stem);
        let own = own.filter(|stem| self.vm.field_way().hash(stem) == value);

        stem.or(own).map(|stem| stem.replace('/', "\\"))
    }

    fn write_hash(&self, out: &mut String, prefix: &str, value: u64) {
        if prefix == TEXT
            && let Some(text) = self.known.find(Way::Text, value).filter(|text| jup::names::shown_as_text(text))
        {
            write_quote(out, text.as_bytes());

            return;
        }

        for (prefix, way) in self.vm.hash_ways(prefix) {
            let name = self.known.find(*way, value);
            if let Some(name) = name.filter(|name| name.is_ascii() && hash::pattern(name.as_bytes()).is_none()) {
                out.push_str(prefix);
                out.push('"');
                out.push_str(&name.replace('\\', "/"));
                out.push('"');

                return;
            }
        }

        out.push_str(prefix);
        out.push('"');
        self.unnamed().write_tmp(out, "hash", value);
        out.push('"');
    }
}

#[inline]
pub(crate) fn write_hex_u64(out: &mut String, value: u64) {
    let _ = write!(out, "{value:x}");
}

#[inline]
fn write_hex_i32_8(out: &mut String, value: i32) {
    let _ = write!(out, "{value:08x}");
}

#[inline]
pub(crate) fn write_i64(out: &mut String, value: i64) {
    out.push_str(value.format_into(&mut NumBuffer::new()));
}

pub struct Printer<'a> {
    pub names: &'a Names<'a>,
    pub out: &'a mut String,
    pub padding: usize,
    pub labels: &'a std::collections::BTreeSet<i32>,
    pub written: std::collections::BTreeSet<i32>,
    pub dev_end: Option<i32>,
}

fn shown(bytes: &[u8]) -> Cow<'_, str> {
    match str::from_utf8(bytes) {
        Ok(text) if text.is_ascii() => text.into(),
        _ => text_of(bytes).into(),
    }
}

pub fn write_quote(out: &mut String, text: &[u8]) {
    out.push('"');

    let text = shown(text);
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        let esc = match b {
            b'\\' => "\\\\",
            b'"' => "\\\"",
            b'\n' => "\\n",
            b'\t' => "\\t",
            b'\r' => "\\r",
            8 => "\\b",
            _ => continue,
        };

        out.push_str(&text[start..i]);
        out.push_str(esc);
        start = i + 1;
    }

    out.push_str(&text[start..]);
    out.push('"');
}

#[inline]
fn write_float(out: &mut String, v: f32) {
    let start = out.len();
    let _ = write!(out, "{v:?}");
    if !out[start..].contains(['.', 'e', 'N', 'i']) {
        out.push_str(".0");
    }
}

pub fn write_text(out: &mut String, text: &Text) {
    match text {
        Text::Plain(bytes) | Text::Dev(bytes) => write_quote(out, bytes),
        Text::Encrypted(bytes) => {
            out.push('"');
            let _ = write_encstr(out, bytes);
            out.push('"');
        }
    }
}

impl Printer<'_> {
    fn write_word_text(&mut self, text: &Text) {
        match text {
            Text::Plain(bytes) | Text::Dev(bytes) => self.out.push_str(&shown(bytes)),
            Text::Encrypted(bytes) => {
                let _ = write_encstr(self.out, bytes);
            }
        }
    }

    fn write_operand(&mut self, n: &Node, min: u8) {
        if n.prio() < min {
            self.out.push_str("( ");
            self.write_expr(n);
            self.out.push_str(" )");
        } else {
            self.write_expr(n);
        }
    }

    fn write_base(&mut self, n: &Node) {
        let caller = match n {
            Node::Call { flags, operands, .. } if flags & SELF_CALL != 0 => operands.first(),
            Node::Mult { caller: true, args, .. } => args.first(),
            _ => None,
        };

        let place = matches!(
            caller,
            Some(Node::SelfValue | Node::Word(_) | Node::Var(_) | Node::Access(_) | Node::SafeAccess(_) | Node::Index(_))
        );

        self.write_operand(n, if place { u8::MAX } else { ACCESS });
    }

    fn write_args(&mut self, args: &[Node]) {
        if args.is_empty() {
            self.out.push_str("()");

            return;
        }

        self.out.push_str("( ");
        self.write_list(args, TERNARY);
        self.out.push_str(" )");
    }

    fn write_list(&mut self, items: &[Node], min: u8) {
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }

            self.write_operand(item, min);
        }
    }

    pub fn write_expr(&mut self, n: &Node) {
        let names = self.names;
        match n {
            Node::Empty(what) => {
                self.out.push_str("/* ");
                self.out.push_str(what);
                self.out.push_str(" */");
            }
            Node::Undefined => self.out.push_str("undefined"),
            Node::SelfValue => self.out.push_str("self"),
            Node::Word(w) => self.out.push_str(w),
            Node::Int { value, .. } => write_i64(self.out, *value),
            Node::Bool(b) => self.out.push_str(if *b { "true" } else { "false" }),
            Node::Float(v) => write_float(self.out, *v),
            Node::Str { text, istr } => {
                if *istr {
                    self.out.push('&');
                }

                write_text(self.out, text);
            }
            Node::Hash {
                value,
                prefix,
                canon: true,
            } => {
                self.out.push_str(prefix);
                match names.key(*value) {
                    Some(name) => self.out.push_str(name),
                    None => names.unnamed().write_tmp(self.out, "var", *value),
                }
            }
            Node::Hash { value, prefix, .. } => names.write_hash(self.out, prefix, *value),
            Node::Var(v) => names.write_tmp(self.out, "var", *v),
            Node::Vector(parts) => self.write_args(parts),
            Node::AnimTree(None) => self.out.push_str("#animtree"),
            Node::AnimTree(Some(tree)) => {
                self.out.push('$');
                self.write_word_text(tree);
            }
            Node::Anim { tree: None, anim } => {
                self.out.push('%');
                self.write_word_text(anim);
            }
            Node::Anim { tree: Some(tree), anim } => {
                self.out.push('%');
                self.write_word_text(tree);
                self.out.push_str("::");
                self.write_word_text(anim);
            }
            Node::FuncRef {
                op,
                func,
                ns,
                script,
                path,
                prefix,
            } => {
                self.out.push_str(op);
                self.out.push_str(prefix);
                if *ns != 0 {
                    let written = names.paths.iter().find(|(hash, _)| *path && hash == ns);
                    match (path, written) {
                        (_, Some((_, path))) => self.out.push_str(path),
                        (true, None) => {
                            self.out.push_str("namespace_");
                            write_hex_u64(self.out, *ns);
                            self.out.push('\\');
                        }
                        (false, None) => names.write_tmp(self.out, "namespace", *ns),
                    }

                    if *script != 0 {
                        self.out.push('<');
                        names.write_tmp(self.out, "script", *script);

                        if names.path(*script).is_some_and(|path| !path.ends_with(".csc")) {
                            self.out.push_str(".gsc");
                        }

                        self.out.push('>');
                    }

                    self.out.push_str("::");
                }

                match names.word("builtin", *func).filter(|_| !prefix.is_empty()) {
                    Some(name) => self.out.push_str(name),
                    None => names.write_tmp(self.out, "function", *func),
                }
            }
            Node::Named(name) => self.write_expr(name),
            Node::VarRef(v) => {
                self.out.push('&');
                self.write_expr(v);
            }
            Node::Access(parts) | Node::SafeAccess(parts) => {
                self.write_base(&parts[0]);
                self.out.push_str(if matches!(n, Node::Access(_)) { "." } else { "?." });
                self.write_field(&parts[1]);
            }
            Node::IsFalse { value, not } => {
                self.write_operand(value, ACCESS);
                self.out.push_str(if *not { " is not false" } else { " is false" });
            }
            Node::IsType { value, kind } => {
                self.write_operand(value, ACCESS);
                self.out.push_str(" is ");
                self.out.push_str(kind);
            }
            Node::Index(parts) => {
                let [a, b] = &**parts;
                self.write_base(a);
                self.out.push_str("[ ");
                self.write_expr(b);
                self.out.push_str(" ]");
            }
            Node::Array(items) => {
                if items.is_empty() {
                    self.out.push_str("[]");

                    return;
                }

                let mut in_order = true;
                self.out.push_str("[ ");
                for (i, (k, v)) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }

                    in_order &= k.as_ref().is_none_or(|k| k.int() == Some(i as i64));
                    if !in_order && let Some(k) = k {
                        self.write_operand(k, TERNARY);
                        self.out.push(':');
                    }

                    self.write_operand(v, TERNARY);
                }

                self.out.push_str(" ]");
            }
            Node::Struct(items) => {
                if items.is_empty() {
                    self.out.push_str("{}");

                    return;
                }

                self.out.push_str("{ ");
                for (i, (k, v)) in items.iter().enumerate() {
                    if i > 0 {
                        self.out.push_str(", ");
                    }

                    self.write_expr(k);
                    self.out.push(':');
                    self.write_operand(v, TERNARY);
                }

                self.out.push_str(" }");
            }
            Node::Call { kind, flags, operands } => self.write_call(*kind, *flags, operands),
            Node::Ternary(parts) => {
                let [c, a, b] = &**parts;
                self.write_operand(c, COALESCE);
                self.out.push_str(" ? ");
                self.write_operand(a, TERNARY);
                self.out.push_str(" : ");
                self.write_operand(b, TERNARY);
            }
            Node::Binary { op, sides, .. } => {
                let [a, b] = &**sides;
                let r = rank(op);
                self.write_operand(a, r);
                self.out.push(' ');
                self.out.push_str(op);
                self.out.push(' ');
                self.write_operand(b, r + 1);
            }
            Node::Unary { op, operand, .. } => {
                self.out.push_str(op);
                self.write_operand(operand, ACCESS);
            }
            Node::Delta { op, target } => {
                self.write_operand(target, ACCESS);
                self.out.push_str(op);
            }
            Node::Mult {
                name, caller, args, bare, ..
            } => {
                let rest = match (*caller, args.split_first()) {
                    (true, Some((c, rest))) => {
                        self.write_base(c);
                        self.out.push(' ');

                        rest
                    }
                    _ => &args[..],
                };

                self.out.push_str(name);
                match (*bare, rest.is_empty()) {
                    (true, true) => {}
                    (true, false) => {
                        self.out.push(' ');
                        self.write_list(rest, TERNARY);
                    }
                    (false, _) => self.write_args(rest),
                }
            }
            Node::IsDefined(a) => {
                self.out.push_str("isdefined( ");
                self.write_expr(a);
                self.out.push_str(" )");
            }
            Node::Set { sides, op, .. } => {
                let [left, right] = &**sides;
                self.write_expr(left);

                match op {
                    Some(o) => {
                        self.out.push(' ');
                        self.out.push_str(o);
                        self.out.push_str("= ");
                    }
                    None => self.out.push_str(" = "),
                }

                self.write_operand(right, SET);
            }
            Node::WaittillSet { names: vars, call } => {
                self.write_list(vars, INST);
                self.out.push_str(" = ");
                self.write_expr(call);
            }
            Node::New { class, call } => {
                self.out.push_str("new ");

                let kind = match names.vm {
                    ir::Vm::T9(_) => "var",
                    _ => "class",
                };

                names.write_tmp(self.out, kind, *class);

                match call {
                    Some(c) => self.write_expr(c),
                    None => self.out.push_str("()"),
                }
            }
            Node::Jump(j) => self.write_jump(j),
            Node::End => self.out.push_str("return"),
            Node::Return(v) => {
                self.out.push_str("return ");
                self.write_expr(v);
            }
            Node::Comment(c) => {
                self.out.push_str("// ");
                self.out.push_str(c);
            }
            Node::Block(_)
            | Node::If { .. }
            | Node::While { .. }
            | Node::DoWhile { .. }
            | Node::For { .. }
            | Node::Foreach { .. }
            | Node::Switch { .. }
            | Node::SwitchPre { .. } => self.out.push_str("/* block */"),
        }
    }

    fn write_field(&mut self, n: &Node) {
        match n {
            Node::Var(v) => self.names.write_tmp(self.out, "var", *v),
            Node::Word(w) => self.out.push_str(w),
            other => {
                self.out.push_str("( ");
                self.write_expr(other);
                self.out.push_str(" )");
            }
        }
    }

    fn write_call(&mut self, kind: CallKind, flags: u8, operands: &[Node]) {
        let mut start = 0;
        if flags & SELF_CALL != 0 && !operands.is_empty() {
            self.write_base(&operands[0]);
            self.out.push(' ');
            start = 1;
        }

        if flags & CHILDTHREAD != 0 {
            self.out.push_str("childthread ");
        } else if flags & THREAD != 0 {
            self.out.push_str("thread ");
        } else if flags & BUILTIN != 0 {
            self.out.push_str("builtin ");
        }

        match kind {
            CallKind::Class if operands.len() >= start + 2 => {
                self.out.push_str("[[ ");
                self.write_expr(&operands[start]);
                self.out.push_str(" ]]->");
                self.write_method(&operands[start + 1]);
                start += 2;
            }
            CallKind::Pointer if operands.len() > start => {
                self.out.push_str("[[ ");
                self.write_expr(&operands[start]);
                self.out.push_str(" ]]");
                start += 1;
            }
            CallKind::Function if operands.len() > start => {
                self.write_expr(&operands[start]);
                start += 1;
            }
            _ => {}
        }

        self.write_args(&operands[start.min(operands.len())..]);
    }

    fn write_method(&mut self, n: &Node) {
        match n {
            Node::Var(v) => self.names.write_tmp(self.out, "function", *v),
            other => self.write_expr(other),
        }
    }

    fn write_jump(&mut self, j: &Jump) {
        if let (Some(c), true) = (&j.cond, j.kind.conditional()) {
            let start = self.out.len();
            let _ = write!(self.out, "jump{:?}( ", j.kind);
            self.write_expr(c);
            self.out.push_str(" ) ");
            self.write_target(j);
            let lowered = self.out.split_off(start).to_lowercase();
            self.out.push_str(&lowered);

            return;
        }

        self.write_target(j);
    }

    fn write_target(&mut self, j: &Jump) {
        let word = match (j.special, j.kind) {
            (Special::Break, _) => return self.out.push_str("break"),
            (Special::Continue, _) => return self.out.push_str("continue"),
            (_, JumpKind::Dev) => "jumpdev LOC_",
            (_, JumpKind::EndSwitch) => "endswitch LOC_",
            _ => "goto LOC_",
        };

        self.out.push_str(word);
        write_hex_i32_8(self.out, j.target);
    }

    #[inline]
    fn indent(&mut self) {
        write_spaces(self.out, self.padding * 4);
    }

    fn line(&mut self, text: &str) {
        self.indent();
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn head(&mut self, words: &str, n: &Node) {
        self.indent();
        self.out.push_str(words);
        self.write_expr(n);
        self.out.push_str(" )\n");
    }

    fn label(&mut self, loc: i32) -> bool {
        if self.dev_end == Some(loc) || !self.labels.contains(&loc) || !self.written.insert(loc) {
            return false;
        }

        write_spaces(self.out, self.padding.saturating_sub(1) * 4);
        self.out.push_str("LOC_");
        write_hex_i32_8(self.out, loc);
        self.out.push_str(":\n");

        true
    }

    // ASMContextNodeBlock::Dump
    pub fn block(&mut self, block: &Block, braces: bool) {
        self.block_with_kind(block, block.kind, braces);
    }

    fn block_with_kind(&mut self, block: &Block, kind: BlockKind, braces: bool) {
        let around = self.dev_end;
        if kind == BlockKind::Dev {
            let end = block.stmts.last();
            self.dev_end = end
                .filter(|stmt| matches!(stmt.node, Node::Empty("emptypos_enddev")))
                .map(|stmt| stmt.loc);
        }

        match (kind, braces) {
            (BlockKind::Dev, _) => self.line("/#"),
            (BlockKind::Default, true) => self.line("{"),
            _ => {}
        }

        if kind != BlockKind::Padding || braces {
            self.padding += 1;
        }

        let mut last: Option<bool> = None;
        let count = block.stmts.len();
        let has_any_labels = !self.labels.is_empty();
        let shown = |i: usize, stmt: &Stmt| !matches!(stmt.node, Node::Empty(_)) && !(matches!(stmt.node, Node::End) && i + 1 == count);

        let last_kept = match has_any_labels {
            true => (0..count).rfind(|&i| shown(i, &block.stmts[i]) && !block.stmts[i].node.is_dev()),
            false => None,
        };

        for (i, stmt) in block.stmts.iter().enumerate() {
            let visible = shown(i, stmt);
            if visible {
                let is_block = stmt.node.is_block_kind();
                if let Some(was_block) = last
                    && (is_block || was_block)
                {
                    self.out.push('\n');
                }

                last = Some(is_block);
            }

            if has_any_labels && self.label(stmt.loc) {
                let alone = stmt.node.is_dev() && last_kept.is_none_or(|kept| kept < i);
                if alone || !visible {
                    self.line("{}");
                }

                if alone {
                    self.out.push('\n');
                }
            }

            if !visible {
                continue;
            }

            self.statement(&stmt.node);
        }

        if kind != BlockKind::Padding || braces {
            self.padding -= 1;
        }

        self.dev_end = around;
        match (kind, braces) {
            (BlockKind::Dev, _) => self.line("#/"),
            (BlockKind::Default, true) => self.line("}"),
            _ => {}
        }
    }

    fn statement(&mut self, node: &Node) {
        match node {
            Node::Block(b) => self.block(b, true),
            Node::If { cond, then, otherwise } => {
                self.head("if ( ", cond);
                self.body_padded(then);

                let mut rest = otherwise.as_ref();
                while let Some(e) = rest {
                    match e.only().map(|s| &s.node) {
                        Some(Node::If { cond, then, otherwise }) if !has_label(e, self.labels) => {
                            self.head("else if ( ", cond);
                            self.body_padded(then);
                            rest = otherwise.as_ref();
                        }
                        _ => {
                            self.line("else");
                            self.body_padded(e);
                            rest = None;
                        }
                    }
                }
            }
            Node::While { cond, body, at_start, .. } => {
                match (cond, at_start) {
                    (Some(c), _) => {
                        self.head("while ( ", c);
                    }
                    (None, true) => self.line("while ( true )"),
                    (None, false) => self.line("for ( ;; )"),
                }

                self.body_padded(body);
            }
            Node::DoWhile { cond, body, .. } => {
                self.line("do");
                self.body_padded(body);
                self.indent();
                self.out.push_str("while ( ");
                self.write_expr(cond);
                self.out.push_str(" );\n");
            }
            Node::For {
                init, cond, step, body, ..
            } => {
                self.indent();
                self.out.push_str("for ( ");
                self.write_expr(init);
                self.out.push_str("; ");

                if let Some(c) = cond {
                    self.write_expr(c);
                }

                self.out.push_str("; ");
                self.write_expr(step);
                self.out.push_str(" )\n");
                self.body_padded(body);
            }
            Node::Foreach {
                key, value, array, body, ..
            } => {
                self.indent();
                self.out.push_str("foreach ( ");

                if let Some(k) = key {
                    self.names.write_tmp(self.out, "var", *k);
                    self.out.push_str(", ");
                }

                self.names.write_tmp(self.out, "var", *value);
                self.out.push_str(" in ");
                self.write_expr(array);
                self.out.push_str(" )\n");
                self.body_padded(body);
            }
            Node::Switch { value, cases, .. } => {
                self.head("switch ( ", value);
                self.line("{");
                self.padding += 1;

                for (value, block) in cases {
                    self.indent();
                    match value {
                        Some(v) => {
                            self.out.push_str("case ");
                            self.write_expr(v);
                            self.out.push_str(":\n");
                        }
                        None => self.out.push_str("default:\n"),
                    }

                    if block.visible() > 0 || has_label(block, self.labels) {
                        self.padding += 1;
                        self.block_with_kind(block, BlockKind::Padding, false);
                        self.padding -= 1;
                    }
                }

                self.padding -= 1;
                self.line("}");
            }
            Node::SwitchPre { value, cases, end } => {
                self.indent();
                self.out.push_str("// switchpre( ");
                self.write_expr(value);
                let _ = writeln!(self.out, " ), {} cases, end LOC_{end:08x}", cases.len());
            }
            Node::Comment(_) => {
                self.indent();
                self.write_expr(node);
                self.out.push('\n');
            }
            other => {
                self.indent();
                self.write_expr(other);
                self.out.push_str(";\n");
            }
        }
    }

    fn body_padded(&mut self, block: &Block) {
        self.line("{");
        self.padding += 1;
        self.block_with_kind(block, BlockKind::Padding, false);
        self.padding -= 1;
        self.line("}");
    }
}

pub fn has_label(block: &Block, labels: &std::collections::BTreeSet<i32>) -> bool {
    block.stmts.iter().any(|s| labels.contains(&s.loc))
}
