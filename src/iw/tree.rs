use crate::front::ast::{Bin, Mode};
use crate::text::Text;

pub struct Program {
    pub decls: Vec<Decl>,
}

pub enum Decl {
    UsingTree(Text),
    Function(Function),
}

pub struct Function {
    pub name: Text,
    pub params: Vec<Text>,
    pub body: Vec<Stmt>,
}

pub struct Stmt {
    pub at: u32,
    pub kind: S,
}

pub enum S {
    Empty,
    List(Vec<Stmt>),
    Comp(Vec<Stmt>),
    Expr(Expr),
    Endon(Box<Event>),
    Notify(Box<Event>),
    Wait(Expr),
    Waittill(Box<Event>),
    Waittillmatch(Box<Event>),
    Waittillframeend,
    Waitframe,
    If {
        test: Expr,
        body: Box<Stmt>,
    },
    IfElse {
        test: Expr,
        then: Box<Stmt>,
        other: Box<Stmt>,
    },
    While {
        test: Expr,
        body: Box<Stmt>,
    },
    DoWhile {
        test: Expr,
        body: Box<Stmt>,
    },
    For {
        init: Box<Stmt>,
        test: Expr,
        iter: Box<Stmt>,
        body: Box<Stmt>,
    },
    Foreach(Box<Foreach>),
    Switch {
        test: Expr,
        body: Vec<Stmt>,
    },
    Case {
        value: Expr,
        body: Vec<Stmt>,
    },
    Default {
        body: Vec<Stmt>,
    },
    Break,
    Continue,
    Return(Expr),
    Create(Text),
    Remove(Text),
    Clear(Text),
    Jmp(u32),
    JmpBack(u32),
    JmpCond {
        test: Expr,
        to: u32,
    },
    JmpSwitch {
        test: Expr,
        to: u32,
    },
    JmpEndswitch(Vec<Text>),
}

pub struct Event {
    pub obj: Expr,
    pub event: Expr,
    pub args: Vec<Expr>,
}

pub struct Foreach {
    pub container: Expr,
    pub value: Expr,
    pub index: Expr,
    pub array: Expr,
    pub key: Expr,
    pub body: Box<Stmt>,
    pub use_key: bool,
}

pub struct Expr {
    pub at: u32,
    pub kind: E,
}

pub struct Call {
    pub at: u32,
    pub mode: Mode,
    pub kind: CallKind,
}

pub enum CallKind {
    Function { path: Text, name: Text, args: Vec<Expr> },
    Pointer { func: Box<Expr>, args: Vec<Expr> },
}

pub enum E {
    Empty,
    Integer(Text),
    Float(Text),
    Vector(Box<[Expr; 3]>),
    Str(Text),
    IStr(Text),
    Identifier(Text),
    Animtree,
    Animation(Text),
    Level,
    Anim,
    SelfKw,
    Game,
    Undefined,
    EmptyArray,
    ThisThread,
    Paren(Box<Expr>),
    Size(Box<Expr>),
    Field(Box<Expr>, Text),
    Array(Box<[Expr; 2]>),
    Tuple { list: Vec<Expr>, temp: Box<Expr> },
    Reference { path: Text, name: Text },
    IsTrue(Box<Expr>),
    IsDefined(Box<Expr>),
    AddArray(Vec<Expr>),
    Call(Call),
    Method(Box<Expr>, Call),
    Complement(Box<Expr>),
    Not(Box<Expr>),
    Binary(Bin, Box<[Expr; 2]>),
    Ternary(Box<[Expr; 3]>),
    Assign(Box<[Expr; 2]>),
    Increment(Box<Expr>),
    Decrement(Box<Expr>),
    VarCreate { index: Text, vars: Vec<Text> },
    VarAccess(Text),
}

impl Expr {
    pub fn new(at: u32, kind: E) -> Expr {
        Expr { at, kind }
    }

    pub fn precedence(&self) -> u8 {
        match &self.kind {
            E::Binary(op, ..) => precedence(*op),
            _ => 0,
        }
    }
}

pub fn precedence(op: Bin) -> u8 {
    match op {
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

impl Stmt {
    pub fn new(at: u32, kind: S) -> Stmt {
        Stmt { at, kind }
    }

    pub fn is_special(&self) -> bool {
        matches!(self.kind, S::If { .. } | S::IfElse { .. }) || self.is_special_noif()
    }

    pub fn is_special_noif(&self) -> bool {
        matches!(self.kind, S::While { .. } | S::For { .. } | S::Foreach(_) | S::Switch { .. })
    }
}
