use std::fmt::Write as _;

use super::ir::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpKind
{
    Goto,
    OnFalse,
    OnTrue,
    OnDefined,
    Dev,
    EndSwitch,
    GreaterThan,
    LessThan,
}

impl JumpKind
{
    pub fn conditional(self) -> bool
    {
        !matches!(self, JumpKind::Goto | JumpKind::Dev | JumpKind::EndSwitch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special
{
    None,
    Break,
    Continue,
}

#[derive(Clone, Debug)]
pub struct Jump
{
    pub kind: JumpKind,
    pub cond: Option<Box<Node>>,
    pub target: i32,
    pub at: i32,
    pub special: Special,
}

impl Jump
{
    pub fn back(&self) -> bool
    {
        self.target <= self.at
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind
{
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
pub enum BlockKind
{
    Default,
    Dev,
    Padding,
}

#[derive(Clone, Debug)]
pub struct Stmt
{
    pub node: Node,
    pub loc: i32,
}

#[derive(Clone, Debug)]
pub struct Block
{
    pub kind: BlockKind,
    pub stmts: Vec<Stmt>,
}

impl Block
{
    pub fn new(kind: BlockKind) -> Block
    {
        Block { kind, stmts: Vec::new() }
    }

    pub fn visible(&self) -> usize
    {
        self.stmts.iter().filter(|s| !matches!(s.node, Node::Empty(_))).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultKind
{
    Statement,
    Waittill,
    FirstArray,
    NextArray,
    IterKey,
    IterVal,
    IterNext,
}

#[derive(Clone, Debug)]
pub enum Node
{
    Empty(&'static str),
    Undefined,
    SelfValue,
    Word(&'static str),
    Int
    {
        value: i64,
        boolish: bool,
    },
    Bool(bool),
    Float(f32),
    Str
    {
        text: Text,
        istr: bool,
    },
    Hash
    {
        value: u64,
        prefix: &'static str,
        canon: bool,
    },
    Var(u64),
    Vector(Box<Node>, Box<Node>, Box<Node>),
    AnimTree(Option<Text>),
    Anim
    {
        tree: Option<Text>,
        anim: Text,
    },
    FuncRef
    {
        op: &'static str,
        func: u64,
        ns: u64,
        script: u64,
        path: bool,
    },
    VarRef(Box<Node>),
    Access(Box<Node>, Box<Node>),
    SafeAccess(Box<Node>, Box<Node>),
    Index(Box<Node>, Box<Node>),
    Array(Vec<(Option<Node>, Node)>),
    Struct(Vec<(Node, Node)>),
    Call
    {
        kind: CallKind,
        flags: u8,
        operands: Vec<Node>,
    },
    Ternary(Box<Node>, Box<Node>, Box<Node>),
    Binary
    {
        op: &'static str,
        a: Box<Node>,
        b: Box<Node>,
        boolish: bool,
    },
    Unary
    {
        op: &'static str,
        operand: Box<Node>,
        boolish: bool,
    },
    Delta
    {
        op: &'static str,
        target: Box<Node>,
    },
    Mult
    {
        name: &'static str,
        caller: bool,
        args: Vec<Node>,
        kind: MultKind,
        boolish: bool,
        bare: bool,
    },
    IsDefined(Box<Node>),
    IsFalse
    {
        value: Box<Node>,
        not: bool,
    },
    IsType
    {
        value: Box<Node>,
        kind: &'static str,
    },
    Set
    {
        left: Box<Node>,
        right: Box<Node>,
        op: Option<&'static str>,
        cached: bool,
    },
    WaittillSet
    {
        names: Vec<Node>,
        call: Box<Node>,
    },
    New
    {
        class: u64,
        call: Option<Box<Node>>,
    },
    Jump(Jump),
    End,
    Return(Box<Node>),
    Block(Block),
    If
    {
        cond: Box<Node>,
        then: Block,
        otherwise: Option<Block>,
    },
    While
    {
        cond: Option<Box<Node>>,
        body: Block,
        at_start: bool,
        brk: i32,
        cont: i32,
    },
    DoWhile
    {
        cond: Box<Node>,
        body: Block,
        brk: i32,
        cont: i32,
    },
    For
    {
        init: Box<Node>,
        cond: Option<Box<Node>>,
        step: Box<Node>,
        body: Block,
        brk: i32,
        cont: i32,
    },
    Foreach
    {
        key: Option<u64>,
        value: u64,
        array: Box<Node>,
        body: Block,
        brk: i32,
        cont: i32,
    },
    SwitchPre
    {
        value: Box<Node>,
        cases: Vec<(Option<Node>, i32)>,
        end: i32,
    },
    Switch
    {
        value: Box<Node>,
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

pub fn rank(op: &str) -> u8
{
    match op
    {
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

impl Node
{
    pub fn prio(&self) -> u8
    {
        match self
        {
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

    pub fn boolish(&self, strict: bool) -> bool
    {
        match self
        {
            Node::Int { value, boolish } => *boolish && (!strict || *value == 0 || *value == 1),
            Node::Bool(_) => true,
            Node::Binary { boolish, .. } | Node::Unary { boolish, .. } | Node::Mult { boolish, .. } => *boolish,
            Node::IsDefined(_) | Node::IsFalse { .. } | Node::IsType { .. } => true,
            _ => false,
        }
    }

    pub fn into_bool(self) -> Node
    {
        match self
        {
            Node::Int { value, boolish: true } => Node::Bool(value != 0),
            other => other,
        }
    }

    pub fn int(&self) -> Option<i64>
    {
        match self
        {
            Node::Int { value, .. } => Some(*value),
            _ => None,
        }
    }

    pub fn var(&self) -> Option<u64>
    {
        match self
        {
            Node::Var(v) => Some(*v),
            _ => None,
        }
    }

    pub fn jump(&self) -> Option<&Jump>
    {
        match self
        {
            Node::Jump(j) => Some(j),
            _ => None,
        }
    }

    pub fn jump_mut(&mut self) -> Option<&mut Jump>
    {
        match self
        {
            Node::Jump(j) => Some(j),
            _ => None,
        }
    }

    pub fn is_block_kind(&self) -> bool
    {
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
    pub fn visit_blocks_mut(&mut self, mut f: impl FnMut(&mut Block))
    {
        match self
        {
            Node::Block(b) => f(b),
            Node::If { then, otherwise, .. } =>
            {
                f(then);
                if let Some(e) = otherwise
                {
                    f(e);
                }
            }
            Node::While { body, .. } | Node::DoWhile { body, .. } | Node::For { body, .. } | Node::Foreach { body, .. } => f(body),
            Node::Switch { cases, .. } =>
            {
                for (_, b) in cases
                {
                    f(b);
                }
            }
            _ => {}
        }
    }

    #[inline]
    pub fn visit_blocks(&self, mut f: impl FnMut(&Block))
    {
        match self
        {
            Node::Block(b) => f(b),
            Node::If { then, otherwise, .. } =>
            {
                f(then);
                if let Some(e) = otherwise
                {
                    f(e);
                }
            }
            Node::While { body, .. } | Node::DoWhile { body, .. } | Node::For { body, .. } | Node::Foreach { body, .. } => f(body),
            Node::Switch { cases, .. } =>
            {
                for (_, b) in cases
                {
                    f(b);
                }
            }
            _ => {}
        }
    }

    #[inline]
    pub fn visit_children_mut(&mut self, mut f: impl FnMut(&mut Node))
    {
        match self
        {
            Node::Vector(a, b, c) | Node::Ternary(a, b, c) =>
            {
                f(a);
                f(b);
                f(c);
            }
            Node::VarRef(a) | Node::Unary { operand: a, .. } | Node::Delta { target: a, .. } | Node::IsDefined(a) | Node::Return(a) => f(a),
            Node::Access(a, b) | Node::SafeAccess(a, b) | Node::Index(a, b) | Node::Binary { a, b, .. } =>
            {
                f(a);
                f(b);
            }
            Node::IsFalse { value, .. } | Node::IsType { value, .. } => f(value),
            Node::Set { left, right, .. } =>
            {
                f(left);
                f(right);
            }
            Node::Array(items) =>
            {
                for (k, v) in items
                {
                    if let Some(k) = k
                    {
                        f(k);
                    }
                    f(v);
                }
            }
            Node::Struct(items) =>
            {
                for (k, v) in items
                {
                    f(k);
                    f(v);
                }
            }
            Node::Call { operands, .. } =>
            {
                for o in operands
                {
                    f(o);
                }
            }
            Node::Mult { args, .. } =>
            {
                for a in args
                {
                    f(a);
                }
            }
            Node::WaittillSet { names, call } =>
            {
                for n in names
                {
                    f(n);
                }
                f(call);
            }
            Node::New { call: Some(c), .. } => f(c),
            Node::Jump(j) =>
            {
                if let Some(c) = &mut j.cond
                {
                    f(c);
                }
            }
            Node::If { cond, .. } | Node::DoWhile { cond, .. } => f(cond),
            Node::While { cond: Some(c), .. } => f(c),
            Node::For { init, cond, step, .. } =>
            {
                f(init);
                f(step);
                if let Some(c) = cond
                {
                    f(c);
                }
            }
            Node::Foreach { array, .. } => f(array),
            Node::Switch { value, cases, .. } =>
            {
                f(value);
                for (v, _) in cases
                {
                    if let Some(v) = v
                    {
                        f(v);
                    }
                }
            }
            Node::SwitchPre { value, cases, .. } =>
            {
                f(value);
                for (v, _) in cases
                {
                    if let Some(v) = v
                    {
                        f(v);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn same(&self, other: &Node) -> bool
    {
        match (self, other)
        {
            (Node::SelfValue, Node::SelfValue) | (Node::Undefined, Node::Undefined) => true,
            (Node::Var(a), Node::Var(b)) => a == b,
            (Node::Word(a), Node::Word(b)) => a == b,
            (Node::Int { value: a, .. }, Node::Int { value: b, .. }) => a == b,
            (Node::Float(a), Node::Float(b)) => a.to_bits() == b.to_bits(),
            (Node::Str { text: a, istr: x }, Node::Str { text: b, istr: y }) => a == b && x == y,
            (Node::Hash { value: a, prefix: p, .. }, Node::Hash { value: b, prefix: q, .. }) => a == b && p == q,
            (Node::Vector(a, b, c), Node::Vector(x, y, z)) => a.same(x) && b.same(y) && c.same(z),
            (Node::Ternary(a, b, c), Node::Ternary(x, y, z)) => a.same(x) && b.same(y) && c.same(z),
            (Node::Access(a, b), Node::Access(x, y)) | (Node::Index(a, b), Node::Index(x, y)) => a.same(x) && b.same(y),
            (Node::Binary { op: o, a, b, .. }, Node::Binary { op: p, a: x, b: y, .. }) => o == p && a.same(x) && b.same(y),
            (Node::Unary { op: o, operand: a, .. }, Node::Unary { op: p, operand: b, .. }) => o == p && a.same(b),
            (Node::Delta { op: o, target: a }, Node::Delta { op: p, target: b }) => o == p && a.same(b),
            (
                Node::FuncRef {
                    op,
                    func,
                    ns,
                    script,
                    path,
                },
                Node::FuncRef {
                    op: o,
                    func: f,
                    ns: n,
                    script: s,
                    path: p,
                },
            ) => op == o && func == f && ns == n && script == s && path == p,
            (
                Node::Call { kind, flags, operands },
                Node::Call {
                    kind: k,
                    flags: f,
                    operands: o,
                },
            ) => kind == k && flags == f && operands.len() == o.len() && operands.iter().zip(o).all(|(a, b)| a.same(b)),
            (Node::IsDefined(a), Node::IsDefined(b)) => a.same(b),
            _ => false,
        }
    }
}

#[derive(Default)]
pub struct Names
{
    pub known: Vec<(u64, &'static str)>,
}

impl Names
{
    // hashutils::ExtractTmp
    pub fn tmp(&self, kind: &str, value: u64) -> String
    {
        let mut s = String::new();
        self.write_tmp(&mut s, kind, value);
        s
    }

    #[inline]
    pub fn write_tmp(&self, out: &mut String, kind: &str, value: u64)
    {
        if value == 0
        {
            return;
        }
        if kind == "var"
            && let Some((_, name)) = self.known.iter().find(|(hash, _)| *hash == value)
        {
            out.push_str(name);
            return;
        }
        out.push_str(kind);
        out.push('_');
        write_hex_u64(out, value);
    }
}

#[inline]
pub(crate) fn write_hex_u64(out: &mut String, mut value: u64)
{
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut buf = [0u8; 16];
    let mut i = 16;
    loop
    {
        i -= 1;
        buf[i] = HEX[(value & 0xF) as usize];
        value >>= 4;
        if value == 0
        {
            break;
        }
    }
    out.push_str(unsafe { std::str::from_utf8_unchecked(&buf[i..]) });
}

#[inline]
fn write_hex_i32_8(out: &mut String, value: i32)
{
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut v = value as u32;
    let mut buf = [0u8; 8];
    for i in (0..8).rev()
    {
        buf[i] = HEX[(v & 0xF) as usize];
        v >>= 4;
    }
    out.push_str(unsafe { std::str::from_utf8_unchecked(&buf) });
}

#[inline]
pub(crate) fn write_i64(out: &mut String, value: i64)
{
    let mut buf = [0u8; 20];
    let mut i = 20;
    let neg = value < 0;
    let mut v = value.unsigned_abs();
    loop
    {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0
        {
            break;
        }
    }
    if neg
    {
        i -= 1;
        buf[i] = b'-';
    }
    out.push_str(unsafe { std::str::from_utf8_unchecked(&buf[i..]) });
}

const SPACES: &str = "                                                                ";

#[inline]
fn write_pad(out: &mut String, n: usize)
{
    let mut rem = n * 4;
    while rem >= SPACES.len()
    {
        out.push_str(SPACES);
        rem -= SPACES.len();
    }
    if rem > 0
    {
        out.push_str(&SPACES[..rem]);
    }
}

pub struct Printer<'a>
{
    pub names: &'a Names,
    pub out: &'a mut String,
    pub padding: usize,
    pub labels: &'a std::collections::BTreeSet<i32>,
    pub written: std::collections::BTreeSet<i32>,
}

pub fn quote(text: &[u8]) -> String
{
    let mut out = String::with_capacity(text.len() + 2);
    write_quote(&mut out, text);
    out
}

pub fn write_quote(out: &mut String, text: &[u8])
{
    out.push('"');
    let write_escaped = |out: &mut String, s: &str| {
        let bytes = s.as_bytes();
        let mut start = 0;
        for (i, &b) in bytes.iter().enumerate()
        {
            let esc = match b
            {
                b'\\' => "\\\\",
                b'"' => "\\\"",
                b'\n' => "\\n",
                b'\t' => "\\t",
                b'\r' => "\\r",
                8 => "\\b",
                _ => continue,
            };
            if start < i
            {
                out.push_str(&s[start..i]);
            }
            out.push_str(esc);
            start = i + 1;
        }
        if start < s.len()
        {
            out.push_str(&s[start..]);
        }
    };
    match std::str::from_utf8(text)
    {
        Ok(s) => write_escaped(out, s),
        Err(_) =>
        {
            let lossy = String::from_utf8_lossy(text);
            write_escaped(out, &lossy);
        }
    }
    out.push('"');
}

#[inline]
fn write_float(out: &mut String, v: f32)
{
    let start = out.len();
    let _ = write!(out, "{v:?}");
    if !out[start..].contains(['.', 'e', 'N', 'i'])
    {
        out.push_str(".0");
    }
}

impl Printer<'_>
{
    fn write_text(&mut self, text: &Text)
    {
        match text
        {
            Text::Plain(bytes) => write_quote(self.out, bytes),
            Text::Encrypted(bytes) =>
            {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                self.out.push_str("\"_encstr_");
                for &b in bytes
                {
                    self.out.push(HEX[(b >> 4) as usize] as char);
                    self.out.push(HEX[(b & 0xF) as usize] as char);
                }
                self.out.push('"');
            }
            Text::Dev(stand_in) => write_quote(self.out, stand_in),
        }
    }

    fn write_word_text(&mut self, text: &Text)
    {
        match text
        {
            Text::Plain(bytes) | Text::Dev(bytes) => match std::str::from_utf8(bytes)
            {
                Ok(s) => self.out.push_str(s),
                Err(_) => self.out.push_str(&String::from_utf8_lossy(bytes)),
            },
            Text::Encrypted(bytes) =>
            {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                self.out.push_str("_encstr_");
                for &b in bytes
                {
                    self.out.push(HEX[(b >> 4) as usize] as char);
                    self.out.push(HEX[(b & 0xF) as usize] as char);
                }
            }
        }
    }

    fn write_operand(&mut self, n: &Node, min: u8)
    {
        if n.prio() < min
        {
            self.out.push_str("( ");
            self.write_expr(n);
            self.out.push_str(" )");
        }
        else
        {
            self.write_expr(n);
        }
    }

    fn write_args(&mut self, args: &[Node])
    {
        if args.is_empty()
        {
            self.out.push_str("()");
            return;
        }
        self.out.push_str("( ");
        for (i, a) in args.iter().enumerate()
        {
            if i > 0
            {
                self.out.push_str(", ");
            }
            self.write_operand(a, TERNARY);
        }
        self.out.push_str(" )");
    }

    pub fn write_expr(&mut self, n: &Node)
    {
        let names = self.names;
        match n
        {
            Node::Empty(what) =>
            {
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
            Node::Str { text, istr } =>
            {
                if *istr
                {
                    self.out.push('&');
                }
                self.write_text(text);
            }
            Node::Hash {
                value,
                prefix,
                canon: true,
            } =>
            {
                self.out.push_str(prefix);
                names.write_tmp(self.out, "var", *value);
            }
            Node::Hash { value, prefix, .. } =>
            {
                self.out.push_str(prefix);
                self.out.push('"');
                names.write_tmp(self.out, "hash", *value);
                self.out.push('"');
            }
            Node::Var(v) => names.write_tmp(self.out, "var", *v),
            Node::Vector(x, y, z) =>
            {
                self.out.push_str("( ");
                self.write_operand(x, TERNARY);
                self.out.push_str(", ");
                self.write_operand(y, TERNARY);
                self.out.push_str(", ");
                self.write_operand(z, TERNARY);
                self.out.push_str(" )");
            }
            Node::AnimTree(None) => self.out.push_str("#animtree"),
            Node::AnimTree(Some(tree)) =>
            {
                self.out.push('$');
                self.write_word_text(tree);
            }
            Node::Anim { tree: None, anim } =>
            {
                self.out.push('%');
                self.write_word_text(anim);
            }
            Node::Anim { tree: Some(tree), anim } =>
            {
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
            } =>
            {
                self.out.push_str(op);
                if *ns != 0
                {
                    names.write_tmp(self.out, "namespace", *ns);
                    if *script != 0
                    {
                        self.out.push('<');
                        names.write_tmp(self.out, "script", *script);
                        self.out.push('>');
                    }
                    if *path
                    {
                        self.out.push('\\');
                    }
                    self.out.push_str("::");
                }
                names.write_tmp(self.out, "function", *func);
            }
            Node::VarRef(v) =>
            {
                self.out.push('&');
                self.write_expr(v);
            }
            Node::Access(a, b) =>
            {
                self.write_operand(a, ACCESS);
                self.out.push('.');
                self.write_field(b);
            }
            Node::SafeAccess(a, b) =>
            {
                self.write_operand(a, ACCESS);
                self.out.push_str("?.");
                self.write_field(b);
            }
            Node::IsFalse { value, not } =>
            {
                self.write_operand(value, ACCESS);
                self.out.push_str(if *not { " is not false" } else { " is false" });
            }
            Node::IsType { value, kind } =>
            {
                self.write_operand(value, ACCESS);
                self.out.push_str(" is ");
                self.out.push_str(kind);
            }
            Node::Index(a, b) =>
            {
                self.write_operand(a, ACCESS);
                self.out.push_str("[ ");
                self.write_expr(b);
                self.out.push_str(" ]");
            }
            Node::Array(items) =>
            {
                if items.is_empty()
                {
                    self.out.push_str("[]");
                    return;
                }
                self.out.push_str("[ ");
                for (i, (k, v)) in items.iter().enumerate()
                {
                    if i > 0
                    {
                        self.out.push_str(", ");
                    }
                    let implied = k.as_ref().is_none_or(|k| k.int() == Some(i as i64));
                    if !implied && let Some(k) = k
                    {
                        self.write_operand(k, TERNARY);
                        self.out.push(':');
                    }
                    self.write_operand(v, TERNARY);
                }
                self.out.push_str(" ]");
            }
            Node::Struct(items) =>
            {
                if items.is_empty()
                {
                    self.out.push_str("{}");
                    return;
                }
                self.out.push_str("{ ");
                for (i, (k, v)) in items.iter().enumerate()
                {
                    if i > 0
                    {
                        self.out.push_str(", ");
                    }
                    self.write_expr(k);
                    self.out.push(':');
                    self.write_operand(v, TERNARY);
                }
                self.out.push_str(" }");
            }
            Node::Call { kind, flags, operands } => self.write_call(*kind, *flags, operands),
            Node::Ternary(c, a, b) =>
            {
                self.write_operand(c, COALESCE);
                self.out.push_str(" ? ");
                self.write_operand(a, TERNARY);
                self.out.push_str(" : ");
                self.write_operand(b, TERNARY);
            }
            Node::Binary { op, a, b, .. } =>
            {
                let r = rank(op);
                self.write_operand(a, r);
                self.out.push(' ');
                self.out.push_str(op);
                self.out.push(' ');
                self.write_operand(b, r + 1);
            }
            Node::Unary { op, operand, .. } =>
            {
                self.out.push_str(op);
                self.write_operand(operand, ACCESS);
            }
            Node::Delta { op, target } =>
            {
                self.write_operand(target, ACCESS);
                self.out.push_str(op);
            }
            Node::Mult {
                name, caller, args, bare, ..
            } =>
            {
                let rest = match (*caller, args.split_first())
                {
                    (true, Some((c, rest))) =>
                    {
                        self.write_operand(c, ACCESS);
                        self.out.push(' ');
                        rest
                    }
                    _ => &args[..],
                };
                self.out.push_str(name);
                match (*bare, rest.is_empty())
                {
                    (true, true) => {}
                    (true, false) =>
                    {
                        self.out.push(' ');
                        for (i, a) in rest.iter().enumerate()
                        {
                            if i > 0
                            {
                                self.out.push_str(", ");
                            }
                            self.write_operand(a, TERNARY);
                        }
                    }
                    (false, _) => self.write_args(rest),
                }
            }
            Node::IsDefined(a) =>
            {
                self.out.push_str("isdefined( ");
                self.write_expr(a);
                self.out.push_str(" )");
            }
            Node::Set { left, right, op, .. } =>
            {
                self.write_expr(left);
                match op
                {
                    Some(o) =>
                    {
                        self.out.push(' ');
                        self.out.push_str(o);
                        self.out.push_str("= ");
                    }
                    None => self.out.push_str(" = "),
                }
                self.write_operand(right, SET);
            }
            Node::WaittillSet { names: vars, call } =>
            {
                for (i, v) in vars.iter().enumerate()
                {
                    if i > 0
                    {
                        self.out.push_str(", ");
                    }
                    self.write_expr(v);
                }
                self.out.push_str(" = ");
                self.write_expr(call);
            }
            Node::New { class, call } =>
            {
                self.out.push_str("new ");
                names.write_tmp(self.out, "class", *class);
                match call
                {
                    Some(c) => self.write_expr(c),
                    None => self.out.push_str("()"),
                }
            }
            Node::Jump(j) => self.write_jump(j),
            Node::End => self.out.push_str("return"),
            Node::Return(v) =>
            {
                self.out.push_str("return ");
                self.write_expr(v);
            }
            Node::Comment(c) =>
            {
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

    fn write_field(&mut self, n: &Node)
    {
        match n
        {
            Node::Var(v) => self.names.write_tmp(self.out, "var", *v),
            Node::Word(w) => self.out.push_str(w),
            other =>
            {
                self.out.push_str("( ");
                self.write_expr(other);
                self.out.push_str(" )");
            }
        }
    }

    fn write_call(&mut self, kind: CallKind, flags: u8, operands: &[Node])
    {
        let mut start = 0;
        if flags & SELF_CALL != 0 && !operands.is_empty()
        {
            self.write_operand(&operands[0], ACCESS);
            self.out.push(' ');
            start = 1;
        }
        if flags & CHILDTHREAD != 0
        {
            self.out.push_str("childthread ");
        }
        else if flags & THREAD != 0
        {
            self.out.push_str("thread ");
        }
        else if flags & BUILTIN != 0
        {
            self.out.push_str("builtin ");
        }
        match kind
        {
            CallKind::Class if operands.len() >= start + 2 =>
            {
                self.out.push_str("[[ ");
                self.write_expr(&operands[start]);
                self.out.push_str(" ]]->");
                self.write_method(&operands[start + 1]);
                start += 2;
            }
            CallKind::Pointer if operands.len() > start =>
            {
                self.out.push_str("[[ ");
                self.write_expr(&operands[start]);
                self.out.push_str(" ]]");
                start += 1;
            }
            CallKind::Function if operands.len() > start =>
            {
                self.write_expr(&operands[start]);
                start += 1;
            }
            _ => {}
        }
        self.write_args(&operands[start.min(operands.len())..]);
    }

    fn write_method(&mut self, n: &Node)
    {
        match n
        {
            Node::Var(v) => self.names.write_tmp(self.out, "function", *v),
            other => self.write_expr(other),
        }
    }

    fn write_jump(&mut self, j: &Jump)
    {
        if let (Some(c), true) = (&j.cond, j.kind.conditional())
        {
            let mut cond = String::new();
            let mut tmp_p = Printer {
                names: self.names,
                out: &mut cond,
                padding: 0,
                labels: self.labels,
                written: std::collections::BTreeSet::new(),
            };
            tmp_p.write_expr(c);
            let word = match (j.special, j.kind)
            {
                (Special::Break, _) => "break".to_string(),
                (Special::Continue, _) => "continue".to_string(),
                (_, JumpKind::Dev) => format!("jumpdev LOC_{:08x}", j.target),
                (_, JumpKind::EndSwitch) => format!("endswitch LOC_{:08x}", j.target),
                _ => format!("goto LOC_{:08x}", j.target),
            };
            self.out.push_str(&format!("jump{:?}( {cond} ) {word}", j.kind).to_lowercase());
            return;
        }
        match (j.special, j.kind)
        {
            (Special::Break, _) => self.out.push_str("break"),
            (Special::Continue, _) => self.out.push_str("continue"),
            (_, JumpKind::Dev) =>
            {
                self.out.push_str("jumpdev LOC_");
                write_hex_i32_8(self.out, j.target);
            }
            (_, JumpKind::EndSwitch) =>
            {
                self.out.push_str("endswitch LOC_");
                write_hex_i32_8(self.out, j.target);
            }
            _ =>
            {
                self.out.push_str("goto LOC_");
                write_hex_i32_8(self.out, j.target);
            }
        }
    }

    #[inline]
    fn indent(&mut self)
    {
        write_pad(self.out, self.padding);
    }

    fn line(&mut self, text: &str)
    {
        self.indent();
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn label(&mut self, loc: i32)
    {
        if self.labels.contains(&loc) && self.written.insert(loc)
        {
            write_pad(self.out, self.padding.saturating_sub(1));
            self.out.push_str("LOC_");
            write_hex_i32_8(self.out, loc);
            self.out.push_str(":\n");
        }
    }

    // ASMContextNodeBlock::Dump
    pub fn block(&mut self, block: &Block, braces: bool)
    {
        self.block_with_kind(block, block.kind, braces);
    }

    fn block_with_kind(&mut self, block: &Block, kind: BlockKind, braces: bool)
    {
        match (kind, braces)
        {
            (BlockKind::Dev, _) => self.line("/#"),
            (BlockKind::Default, true) => self.line("{"),
            _ => {}
        }
        if kind != BlockKind::Padding || braces
        {
            self.padding += 1;
        }
        let mut last: Option<bool> = None;
        let count = block.stmts.len();
        let has_any_labels = !self.labels.is_empty();
        for (i, stmt) in block.stmts.iter().enumerate()
        {
            let visible = !matches!(stmt.node, Node::Empty(_)) && !(matches!(stmt.node, Node::End) && i + 1 == count);
            if visible
            {
                let is_block = stmt.node.is_block_kind();
                if let Some(was_block) = last
                    && (is_block || was_block)
                {
                    self.out.push('\n');
                }
                last = Some(is_block);
            }
            if has_any_labels
            {
                let wants_label = self.labels.contains(&stmt.loc) && !self.written.contains(&stmt.loc);
                if wants_label && !visible
                {
                    self.label(stmt.loc);
                    self.line("{}");
                    continue;
                }
                self.label(stmt.loc);
            }
            if !visible
            {
                continue;
            }
            self.statement(&stmt.node);
        }
        if kind != BlockKind::Padding || braces
        {
            self.padding -= 1;
        }
        match (kind, braces)
        {
            (BlockKind::Dev, _) => self.line("#/"),
            (BlockKind::Default, true) => self.line("}"),
            _ => {}
        }
    }

    fn statement(&mut self, node: &Node)
    {
        match node
        {
            Node::Block(b) => self.block(b, true),
            Node::If { cond, then, otherwise } =>
            {
                self.indent();
                self.out.push_str("if ( ");
                self.write_expr(cond);
                self.out.push_str(" )\n");
                self.body_padded(then);
                let mut rest = otherwise.as_ref();
                while let Some(e) = rest
                {
                    let only = (e.visible() == 1)
                        .then(|| e.stmts.iter().find(|s| !matches!(s.node, Node::Empty(_))))
                        .flatten();
                    match only.map(|s| &s.node)
                    {
                        Some(Node::If { cond, then, otherwise })
                            if !self.labels.contains(&only.map(|s| s.loc).unwrap_or(i32::MIN)) && !has_label(e, self.labels) =>
                        {
                            self.indent();
                            self.out.push_str("else if ( ");
                            self.write_expr(cond);
                            self.out.push_str(" )\n");
                            self.body_padded(then);
                            rest = otherwise.as_ref();
                        }
                        _ =>
                        {
                            self.line("else");
                            self.body_padded(e);
                            rest = None;
                        }
                    }
                }
            }
            Node::While { cond, body, at_start, .. } =>
            {
                match (cond, at_start)
                {
                    (Some(c), _) =>
                    {
                        self.indent();
                        self.out.push_str("while ( ");
                        self.write_expr(c);
                        self.out.push_str(" )\n");
                    }
                    (None, true) => self.line("while ( true )"),
                    (None, false) => self.line("for ( ;; )"),
                }
                self.body_padded(body);
            }
            Node::DoWhile { cond, body, .. } =>
            {
                self.line("do");
                self.body_padded(body);
                self.indent();
                self.out.push_str("while ( ");
                self.write_expr(cond);
                self.out.push_str(" );\n");
            }
            Node::For {
                init, cond, step, body, ..
            } =>
            {
                self.indent();
                self.out.push_str("for ( ");
                self.write_expr(init);
                self.out.push_str("; ");
                if let Some(c) = cond
                {
                    self.write_expr(c);
                }
                self.out.push_str("; ");
                self.write_expr(step);
                self.out.push_str(" )\n");
                self.body_padded(body);
            }
            Node::Foreach {
                key, value, array, body, ..
            } =>
            {
                self.indent();
                self.out.push_str("foreach ( ");
                if let Some(k) = key
                {
                    self.names.write_tmp(self.out, "var", *k);
                    self.out.push_str(", ");
                }
                self.names.write_tmp(self.out, "var", *value);
                self.out.push_str(" in ");
                self.write_expr(array);
                self.out.push_str(" )\n");
                self.body_padded(body);
            }
            Node::Switch { value, cases, .. } =>
            {
                self.indent();
                self.out.push_str("switch ( ");
                self.write_expr(value);
                self.out.push_str(" )\n");
                self.line("{");
                self.padding += 1;
                for (value, block) in cases
                {
                    self.indent();
                    match value
                    {
                        Some(v) =>
                        {
                            self.out.push_str("case ");
                            self.write_expr(v);
                            self.out.push_str(":\n");
                        }
                        None => self.out.push_str("default:\n"),
                    }
                    if block.visible() > 0 || has_label(block, self.labels)
                    {
                        self.padding += 1;
                        self.block_with_kind(block, BlockKind::Padding, false);
                        self.padding -= 1;
                    }
                }
                self.padding -= 1;
                self.line("}");
            }
            Node::SwitchPre { value, cases, end } =>
            {
                self.indent();
                self.out.push_str("// switchpre( ");
                self.write_expr(value);
                let _ = writeln!(self.out, " ), {} cases, end LOC_{end:08x}", cases.len());
            }
            Node::Comment(c) =>
            {
                self.indent();
                self.out.push_str("// ");
                self.out.push_str(c);
                self.out.push('\n');
            }
            other =>
            {
                self.indent();
                self.write_expr(other);
                self.out.push_str(";\n");
            }
        }
    }

    fn body_padded(&mut self, block: &Block)
    {
        self.line("{");
        self.padding += 1;
        self.block_with_kind(block, BlockKind::Padding, false);
        self.padding -= 1;
        self.line("}");
    }
}

pub fn has_label(block: &Block, labels: &std::collections::BTreeSet<i32>) -> bool
{
    block.stmts.iter().any(|s| labels.contains(&s.loc))
}
