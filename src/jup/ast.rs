use crate::fault::Pos;

use super::lexer::T;

#[derive(Clone, Debug)]
pub struct Program
{
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Item
{
    DevOpen(Pos),
    DevClose(Pos),
    Include
    {
        pos: Pos,
        path: String,
    },
    Precache
    {
        pos: Pos,
    },
    UsingAnimtree
    {
        pos: Pos,
        tree: String,
        tree_pos: Pos,
    },
    Namespace
    {
        pos: Pos,
        name: String,
    },
    FileNamespace
    {
        pos: Pos,
        name: String,
    },
    Constexpr
    {
        pos: Pos,
        name: String,
        value: Expr,
    },
    StaticAssert
    {
        pos: Pos,
        condition: Expr,
        message: Option<String>,
    },
    Class(ClassDef),
    Function(Function),
}

#[derive(Clone, Debug)]
pub struct ClassDef
{
    pub pos: Pos,
    pub name: String,
    pub parents: bool,
    pub open: Pos,
    pub vars: Vec<Pos>,
}

#[derive(Clone, Debug)]
pub enum Modifier
{
    Function,
    Private,
    Autoexec { order: Option<Expr> },
    EventHandler { pos: Pos, event: String },
    Detour,
}

#[derive(Clone, Debug)]
pub struct Function
{
    pub pos: Pos,
    pub mods: Vec<Modifier>,
    pub name: Option<(String, Pos)>,
    pub params: Vec<Param>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub enum Param
{
    Plain
    {
        pos: Pos,
        modifier: Option<T>,
        name: String,
        name_pos: Pos,
        default: Option<Expr>,
    },
    Vararg
    {
        pos: Pos,
    },
}

#[derive(Clone, Debug)]
pub struct Block
{
    pub pos: Pos,
    pub stmts: Vec<Stmt>,
    pub end: Pos,
}

#[derive(Clone, Debug)]
pub struct Stmt
{
    pub pos: Pos,
    pub label: Option<String>,
    pub kind: StmtKind,
}

#[derive(Clone, Debug)]
pub enum StmtKind
{
    Block(Block),
    Dev(Block),
    For
    {
        init: Option<Expr>,
        cond: Option<Expr>,
        step: Option<Expr>,
        body: Box<Stmt>,
        close: Pos,
    },
    While
    {
        cond: Expr,
        body: Box<Stmt>,
    },
    Foreach
    {
        key: Option<String>,
        value: String,
        array: Expr,
        body: Box<Stmt>,
    },
    If
    {
        cond: Expr,
        then: Box<Stmt>,
        otherwise: Option<(Pos, Box<Stmt>)>,
    },
    Switch
    {
        value: Expr,
        cases: Vec<Case>,
        close: Pos,
    },
    Inst(Inst),
}

#[derive(Clone, Debug)]
pub struct Case
{
    pub pos: Pos,
    pub value: Option<Expr>,
    pub stmts: Vec<Stmt>,
    pub body: Pos,
}

#[derive(Clone, Debug)]
pub enum Inst
{
    Expr(Expr),
    Operator { word: String, pos: Pos, arg: Option<OpArg> },
    DoWhile { body: Box<Stmt>, cond: Expr },
    Nop { count: Option<Expr> },
    DevOp { value: Expr },
    Unpack { names: Vec<(String, Pos)>, value: Expr },
}

#[derive(Clone, Debug)]
pub enum OpArg
{
    Ident(String, Pos),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Expr
{
    pub pos: Pos,
    pub span: (u32, u32),
    pub height: u32,
    pub kind: Box<E>,
}

#[derive(Clone, Debug)]
pub enum E
{
    Ident { name: String, lvalue: bool },
    Int { kind: T, text: String },
    Float(String),
    Bool(bool),
    Undefined,
    Str(String),
    IStr(String),
    HashStr(String),
    ScrHash(String),
    AnimTree(String),
    Vector(Expr, Expr, Expr),
    Array(Vec<(Option<Expr>, Expr)>),
    Struct(Vec<(Expr, Expr)>),
    ClassInit { name: String, args: usize },
    Lambda(Function),
    FuncRef { ns: Option<String>, name: String },
    VarRef(Expr),
    LazyRef,
    AnimRef { tree: Option<String>, anim: String },
    DataRef,
    Paren(Expr),
    Constexpr(Expr),
    Set { op: T, target: Expr, value: Expr },
    Ternary(Expr, Expr, Expr),
    Binary { op: T, left: Expr, right: Expr },
    Unary { op: T, operand: Expr },
    PreInc { op: T, target: Expr },
    PostInc { op: T, target: Expr },
    Is { value: Expr, not: bool, type_name: String },
    Call(Call),
    Field { object: Expr, field: Field, safe: bool },
    Index { object: Expr, index: Expr },
}

#[derive(Clone, Debug)]
pub enum Field
{
    Name(String, Pos),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub struct Call
{
    pub caller: Option<Expr>,
    pub modifier: Option<(T, Pos)>,
    pub target: Target,
    pub target_pos: Pos,
    pub args: Vec<Expr>,
    pub args_pos: Pos,
}

#[derive(Clone, Debug)]
pub enum Target
{
    Name { ns: Option<(String, bool)>, name: String },
    Pointer(Expr),
    ClassPointer(Expr, String),
}

impl Expr
{
    pub fn is_left_value(&self) -> bool
    {
        matches!(*self.kind, E::Ident { .. } | E::Field { .. } | E::Index { .. })
    }
}

impl E
{
    pub fn inner_height(&self) -> u32
    {
        let of = |e: &Expr| e.height;
        let most = |es: &mut dyn Iterator<Item = u32>| es.max().unwrap_or(0);
        match self
        {
            E::Vector(x, y, z) | E::Ternary(x, y, z) => of(x).max(of(y)).max(of(z)),
            E::Array(entries) => most(&mut entries.iter().map(|(k, v)| k.as_ref().map_or(0, of).max(of(v)))),
            E::Struct(entries) => most(&mut entries.iter().map(|(k, v)| of(k).max(of(v)))),
            E::VarRef(e) | E::Paren(e) => of(e),
            E::Set { target, value, .. } => of(target).max(of(value)),
            E::Binary { left, right, .. } => of(left).max(of(right)),
            E::Unary { operand: e, .. } | E::PreInc { target: e, .. } | E::PostInc { target: e, .. } | E::Is { value: e, .. } => of(e),
            E::Call(c) =>
            {
                let target = match &c.target
                {
                    Target::Pointer(p) | Target::ClassPointer(p, _) => of(p),
                    Target::Name { .. } => 0,
                };
                most(&mut c.args.iter().map(of)).max(c.caller.as_ref().map_or(0, of)).max(target)
            }
            E::Field { object, field, .. } => match field
            {
                Field::Expr(e) => of(object).max(of(e)),
                Field::Name(..) => of(object),
            },
            E::Index { object, index } => of(object).max(of(index)),
            _ => 0,
        }
    }
}
