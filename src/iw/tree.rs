use crate::front::ast::{Bin, Mode};

pub struct Program
{
    pub decls: Vec<Decl>,
}

pub enum Decl
{
    UsingTree(String),
    Function(Function),
}

pub struct Function
{
    pub name: String,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
}

pub struct Stmt
{
    pub at: u32,
    pub kind: S,
}

#[allow(clippy::large_enum_variant)]
pub enum S
{
    Empty,
    List(Vec<Stmt>),
    Comp(Vec<Stmt>),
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
        body: Vec<Stmt>,
    },
    Case
    {
        value: Expr,
        body: Vec<Stmt>,
    },
    Default
    {
        body: Vec<Stmt>,
    },
    Break,
    Continue,
    Return(Expr),
    Create(String),
    Remove(String),
    Clear(String),
    Jmp(u32),
    JmpBack(u32),
    JmpCond
    {
        test: Expr,
        to: u32,
    },
    JmpSwitch
    {
        test: Expr,
        to: u32,
    },
    JmpEndswitch(Vec<String>),
}

pub struct Expr
{
    pub at: u32,
    pub kind: E,
}

pub struct Call
{
    pub at: u32,
    pub mode: Mode,
    pub kind: CallKind,
}

pub enum CallKind
{
    Function { path: String, name: String, args: Vec<Expr> },
    Pointer { func: Box<Expr>, args: Vec<Expr> },
}

pub enum E
{
    Empty,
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
    Field(Box<Expr>, String),
    Array(Box<Expr>, Box<Expr>),
    Tuple { list: Vec<Expr>, temp: Box<Expr> },
    Reference { path: String, name: String },
    IsTrue(Box<Expr>),
    IsDefined(Box<Expr>),
    AddArray(Vec<Expr>),
    Call(Call),
    Method(Box<Expr>, Call),
    Complement(Box<Expr>),
    Not(Box<Expr>),
    Binary(Bin, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign(Box<Expr>, Box<Expr>),
    Increment(Box<Expr>),
    Decrement(Box<Expr>),
    VarCreate { index: String, vars: Vec<String> },
    VarAccess(String),
}

impl Expr
{
    pub fn new(at: u32, kind: E) -> Expr
    {
        Expr { at, kind }
    }

    pub fn precedence(&self) -> u8
    {
        match &self.kind
        {
            E::Binary(op, ..) => precedence(*op),
            _ => 0,
        }
    }
}

pub fn precedence(op: Bin) -> u8
{
    match op
    {
        Bin::Or => 1,
        Bin::And => 2,
        Bin::BitOr => 3,
        Bin::BitExOr => 4,
        Bin::BitAnd => 5,
        Bin::Eq | Bin::Ne => 6,
        Bin::Lt | Bin::Gt | Bin::Le | Bin::Ge => 7,
        Bin::Shl | Bin::Shr => 8,
        Bin::Add | Bin::Sub => 9,
        Bin::Mul | Bin::Div | Bin::Mod => 10,
    }
}

impl Stmt
{
    pub fn new(at: u32, kind: S) -> Stmt
    {
        Stmt { at, kind }
    }

    pub fn is_special(&self) -> bool
    {
        matches!(
            self.kind,
            S::If { .. } | S::IfElse { .. } | S::While { .. } | S::For { .. } | S::Foreach { .. } | S::Switch { .. }
        )
    }

    pub fn is_special_noif(&self) -> bool
    {
        matches!(self.kind, S::While { .. } | S::For { .. } | S::Foreach { .. } | S::Switch { .. })
    }
}
