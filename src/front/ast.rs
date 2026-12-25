#![allow(dead_code)]

use crate::fault::Pos;

#[derive(Default, Debug)]
pub struct Program
{
    pub includes: Vec<Include>,
    pub decls: Vec<Decl>,
}

#[derive(Debug)]
pub struct Include
{
    pub pos: Pos,
    pub path: String,
}

#[derive(Debug)]
pub enum Decl
{
    DevBegin(Pos, u8),
    DevEnd(Pos),
    UsingTree { pos: Pos, name: String },
    Constant { pos: Pos, name: Name, value: Expr },
    Function(Function),
}

#[derive(Debug)]
pub struct Function
{
    pub pos: Pos,
    pub name: Name,
    pub params: Vec<Name>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct Name
{
    pub pos: Pos,
    pub value: String,
}

#[derive(Debug)]
pub struct Block
{
    pub pos: Pos,
    pub list: Vec<Stmt>,
}

#[derive(Debug)]
pub struct Stmt
{
    pub pos: Pos,
    pub kind: S,
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum S
{
    Comp(Block),
    Dev(Block, u8),
    Expr(Expr),
    Endon
    {
        obj: Expr,
        event: Expr,
    },
    Notify
    {
        obj: Expr,
        event: Expr,
        args: Vec<Expr>,
    },
    Wait(Expr),
    Waittill
    {
        obj: Expr,
        event: Expr,
        args: Vec<Expr>,
    },
    Waittillmatch
    {
        obj: Expr,
        event: Expr,
        args: Vec<Expr>,
    },
    Waittillframeend,
    Waitframe,
    If
    {
        test: Expr,
        body: Box<Stmt>,
    },
    IfElse
    {
        test: Expr,
        then: Box<Stmt>,
        other: Box<Stmt>,
    },
    While
    {
        test: Expr,
        body: Box<Stmt>,
    },
    DoWhile
    {
        test: Expr,
        body: Box<Stmt>,
    },
    For
    {
        init: Box<Stmt>,
        test: Expr,
        iter: Box<Stmt>,
        body: Box<Stmt>,
    },
    Foreach
    {
        container: Expr,
        value: Expr,
        index: Expr,
        array: Expr,
        key: Expr,
        body: Box<Stmt>,
        use_key: bool,
    },
    Switch
    {
        test: Expr,
        body: Block,
    },
    Case
    {
        value: Expr,
        body: Block,
    },
    Default
    {
        body: Block,
    },
    Break,
    Continue,
    Return(Expr),
    Breakpoint,
    ProfBegin(Vec<Expr>),
    ProfEnd(Vec<Expr>),
    Assert(Vec<Expr>),
    AssertEx(Vec<Expr>),
    AssertMsg(Vec<Expr>),
}

#[derive(Debug)]
pub struct Expr
{
    pub pos: Pos,
    pub kind: E,
    pub depth: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin
{
    Eq,
    Ne,
    Le,
    Ge,
    Lt,
    Gt,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    BitOr,
    BitAnd,
    BitExOr,
    Or,
    And,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assign
{
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    BitOr,
    BitAnd,
    BitExOr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode
{
    Normal,
    Thread,
    ChildThread,
    Builtin,
}

#[derive(Debug)]
pub struct Call
{
    pub pos: Pos,
    pub mode: Mode,
    pub kind: CallKind,
}

#[derive(Debug)]
pub enum CallKind
{
    Function { path: String, name: Name, args: Vec<Expr> },
    Pointer { func: Box<Expr>, args: Vec<Expr> },
}

#[derive(Debug)]
pub enum E
{
    Empty,
    True,
    False,
    Integer(String),
    Float(String),
    Vector(Box<Expr>, Box<Expr>, Box<Expr>),
    Str(String),
    IStr(String),
    Identifier(String),
    Animtree,
    Animation(String),
    Level,
    Anim,
    SelfKw,
    Game,
    Undefined,
    EmptyArray,
    ThisThread,
    Paren(Box<Expr>),
    Size(Box<Expr>),
    Field(Box<Expr>, Name),
    Array(Box<Expr>, Box<Expr>),
    Tuple { list: Vec<Expr>, temp: Box<Expr> },
    Reference { path: String, name: Name },
    IsTrue(Box<Expr>),
    IsDefined(Box<Expr>),
    AddArray(Vec<Expr>),
    Call(Call),
    Method(Box<Expr>, Call),
    Complement(Box<Expr>),
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Binary(Bin, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign(Assign, Box<Expr>, Box<Expr>),
    Increment(Box<Expr>, bool),
    Decrement(Box<Expr>, bool),
}

impl Expr
{
    pub fn new(pos: Pos, kind: E) -> Expr
    {
        let depth = tallest(&kind).saturating_add(1);
        Expr { pos, kind, depth }
    }

    pub fn is_object(&self) -> bool
    {
        matches!(
            self.kind,
            E::Call(_) | E::Method(..) | E::Array(..) | E::Field(..) | E::Game | E::SelfKw | E::Anim | E::Level | E::Identifier(_)
        )
    }

    pub fn identifier(&self) -> Option<&str>
    {
        match &self.kind
        {
            E::Identifier(name) => Some(name),
            _ => None,
        }
    }
}

fn tallest_of(list: &[Expr]) -> u16
{
    list.iter().map(|e| e.depth).max().unwrap_or(0)
}

fn call_depth(call: &Call) -> u16
{
    match &call.kind
    {
        CallKind::Function { args, .. } => tallest_of(args),
        CallKind::Pointer { func, args } => func.depth.max(tallest_of(args)),
    }
}

fn tallest(kind: &E) -> u16
{
    match kind
    {
        E::Vector(x, y, z) | E::Ternary(x, y, z) => x.depth.max(y.depth).max(z.depth),
        E::Paren(v) | E::Size(v) | E::Field(v, _) | E::IsTrue(v) | E::IsDefined(v) | E::Complement(v) | E::Negate(v) | E::Not(v) => v.depth,
        E::Increment(v, _) | E::Decrement(v, _) => v.depth,
        E::Array(a, b) | E::Binary(_, a, b) | E::Assign(_, a, b) => a.depth.max(b.depth),
        E::Tuple { list, temp } => tallest_of(list).max(temp.depth),
        E::AddArray(list) => tallest_of(list),
        E::Call(call) => call_depth(call),
        E::Method(obj, call) => obj.depth.max(call_depth(call)),
        _ => 0,
    }
}
