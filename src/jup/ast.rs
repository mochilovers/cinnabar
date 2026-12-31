use std::borrow::Cow;

use crate::fault::Pos;

use super::lexer::T;

#[derive(Clone, Debug)]
pub struct Program<'a> {
    pub items: Vec<Item<'a>>,
}

#[derive(Clone, Debug)]
pub enum Item<'a> {
    DevOpen(Pos),
    DevClose(Pos),
    Include {
        pos: Pos,
        path: &'a str,
    },
    Precache {
        pos: Pos,
    },
    UsingAnimtree {
        pos: Pos,
        tree: &'a str,
        tree_pos: Pos,
    },
    Namespace {
        pos: Pos,
        name: &'a str,
    },
    FileNamespace {
        pos: Pos,
        name: &'a str,
    },
    Constexpr {
        pos: Pos,
        name: &'a str,
        value: Expr<'a>,
    },
    StaticAssert {
        pos: Pos,
        condition: Expr<'a>,
        message: Option<&'a str>,
    },
    Class(ClassDef<'a>),
    Function(Function<'a>),
}

#[derive(Clone, Debug)]
pub struct ClassDef<'a> {
    pub pos: Pos,
    pub name: &'a str,
    pub parents: bool,
    pub open: Pos,
    pub vars: Vec<Pos>,
}

#[derive(Clone, Debug)]
pub enum Modifier<'a> {
    Function,
    Private,
    Autoexec { order: Option<Expr<'a>> },
    EventHandler { pos: Pos, event: &'a str },
    Detour,
}

#[derive(Clone, Debug)]
pub struct Function<'a> {
    pub pos: Pos,
    pub mods: Vec<Modifier<'a>>,
    pub name: Option<(&'a str, Pos)>,
    pub params: Vec<Param<'a>>,
    pub body: Block<'a>,
}

#[derive(Clone, Debug)]
pub enum Param<'a> {
    Plain {
        pos: Pos,
        modifier: Option<T>,
        name: &'a str,
        name_pos: Pos,
        default: Option<Expr<'a>>,
    },
    Vararg {
        pos: Pos,
    },
}

#[derive(Clone, Debug)]
pub struct Block<'a> {
    pub pos: Pos,
    pub stmts: Vec<Stmt<'a>>,
    pub end: Pos,
}

#[derive(Clone, Debug)]
pub struct Stmt<'a> {
    pub pos: Pos,
    pub label: Option<&'a str>,
    pub kind: StmtKind<'a>,
}

#[derive(Clone, Debug)]
pub enum StmtKind<'a> {
    Block(Block<'a>),
    Dev(Block<'a>),
    For {
        init: Option<Expr<'a>>,
        cond: Option<Expr<'a>>,
        step: Option<Expr<'a>>,
        body: Box<Stmt<'a>>,
        close: Pos,
    },
    While {
        cond: Expr<'a>,
        body: Box<Stmt<'a>>,
    },
    Foreach {
        key: Option<&'a str>,
        value: &'a str,
        array: Expr<'a>,
        body: Box<Stmt<'a>>,
    },
    If {
        cond: Expr<'a>,
        then: Box<Stmt<'a>>,
        otherwise: Option<(Pos, Box<Stmt<'a>>)>,
    },
    Switch {
        value: Expr<'a>,
        cases: Vec<Case<'a>>,
        close: Pos,
    },
    Inst(Inst<'a>),
}

#[derive(Clone, Debug)]
pub struct Case<'a> {
    pub pos: Pos,
    pub value: Option<Expr<'a>>,
    pub stmts: Vec<Stmt<'a>>,
    pub body: Pos,
}

#[derive(Clone, Debug)]
pub enum Inst<'a> {
    Expr(Expr<'a>),
    Operator { word: &'a str, pos: Pos, arg: Option<OpArg<'a>> },
    DoWhile { body: Box<Stmt<'a>>, cond: Expr<'a> },
    Nop { count: Option<Expr<'a>> },
    DevOp { value: Expr<'a> },
    Unpack { names: Vec<(&'a str, Pos)>, value: Expr<'a> },
}

#[derive(Clone, Debug)]
pub enum OpArg<'a> {
    Ident(&'a str, Pos),
    Expr(Expr<'a>),
}

#[derive(Clone, Debug)]
pub struct Expr<'a> {
    pub pos: Pos,
    pub span: (u32, u32),
    pub height: u32,
    pub kind: Box<E<'a>>,
}

#[derive(Clone, Debug)]
pub enum E<'a> {
    Ident { name: &'a str, lvalue: bool },
    Int { kind: T, text: &'a str },
    Float(&'a str),
    Bool(bool),
    Undefined,
    Str(&'a str),
    IStr(&'a str),
    HashStr(&'a str),
    ScrHash(&'a str),
    AnimTree(&'a str),
    Vector(Vec<Expr<'a>>),
    Array(Vec<(Option<Expr<'a>>, Expr<'a>)>),
    Struct(Vec<(Expr<'a>, Expr<'a>)>),
    ClassInit { name: &'a str, args: usize },
    Lambda(Function<'a>),
    FuncRef { ns: Option<(&'a str, bool)>, name: &'a str },
    BuiltinRef { name: &'a str, method: Option<bool> },
    VarRef(Expr<'a>),
    LazyRef { ns: &'a str, path: &'a str, name: &'a str },
    AnimRef { tree: Option<&'a str>, anim: Cow<'a, str> },
    DataRef,
    Paren(Expr<'a>),
    Constexpr(Expr<'a>),
    Set { op: T, target: Expr<'a>, value: Expr<'a> },
    Ternary(Expr<'a>, Expr<'a>, Expr<'a>),
    Binary { op: T, left: Expr<'a>, right: Expr<'a> },
    Unary { op: T, operand: Expr<'a> },
    PreInc { op: T, target: Expr<'a> },
    PostInc { op: T, target: Expr<'a> },
    Is { value: Expr<'a>, not: bool, type_name: &'a str },
    Call(Call<'a>),
    Field { object: Expr<'a>, field: Field<'a>, safe: bool },
    Index { object: Expr<'a>, index: Expr<'a> },
}

#[derive(Clone, Debug)]
pub enum Field<'a> {
    Name(&'a str, Pos),
    Expr(Expr<'a>),
}

#[derive(Clone, Debug)]
pub struct Call<'a> {
    pub caller: Option<Expr<'a>>,
    pub modifier: Option<(T, Pos)>,
    pub target: Target<'a>,
    pub target_pos: Pos,
    pub args: Vec<Expr<'a>>,
    pub args_pos: Pos,
}

#[derive(Clone, Debug)]
pub enum Target<'a> {
    Name { ns: Option<(&'a str, bool)>, name: &'a str },
    Builtin(&'a str),
    Pointer(Expr<'a>),
    ClassPointer(Expr<'a>, &'a str),
}

impl Expr<'_> {
    pub fn is_left_value(&self) -> bool {
        matches!(*self.kind, E::Ident { .. } | E::Field { .. } | E::Index { .. })
    }
}

impl E<'_> {
    pub fn inner_height(&self) -> u32 {
        let of = |e: &Expr| e.height;
        let most = |es: &mut dyn Iterator<Item = u32>| es.max().unwrap_or(0);

        match self {
            E::Ternary(x, y, z) => of(x).max(of(y)).max(of(z)),
            E::Vector(parts) => most(&mut parts.iter().map(of)),
            E::Array(entries) => most(&mut entries.iter().map(|(k, v)| k.as_ref().map_or(0, of).max(of(v)))),
            E::Struct(entries) => most(&mut entries.iter().map(|(k, v)| of(k).max(of(v)))),
            E::VarRef(e) | E::Paren(e) => of(e),
            E::Set { target, value, .. } => of(target).max(of(value)),
            E::Binary { left, right, .. } => of(left).max(of(right)),
            E::Unary { operand: e, .. } | E::PreInc { target: e, .. } | E::PostInc { target: e, .. } | E::Is { value: e, .. } => of(e),
            E::Call(c) => {
                let target = match &c.target {
                    Target::Pointer(p) | Target::ClassPointer(p, _) => of(p),
                    Target::Name { .. } | Target::Builtin(_) => 0,
                };

                most(&mut c.args.iter().map(of)).max(c.caller.as_ref().map_or(0, of)).max(target)
            }
            E::Field { object, field, .. } => match field {
                Field::Expr(e) => of(object).max(of(e)),
                Field::Name(..) => of(object),
            },
            E::Index { object, index } => of(object).max(of(index)),
            _ => 0,
        }
    }
}
