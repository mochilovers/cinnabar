use crate::fault::{Done, Fault, Files, Pos, Span};
use crate::front::ast::*;
use crate::front::preprocessor::{Headers, Preprocessor};
use crate::front::token::{Kind, Token, canon_in_place, keyword};

const DEPTH: u32 = 2048;
const TALL: u16 = 1024;

#[derive(Clone, Copy, Debug)]
pub struct Front
{
    pub dev: bool,
    pub waitframe: bool,
    pub boolfuncs: bool,
    pub foreach: bool,
    pub dev2: bool,
    pub measured: bool,
}

#[derive(Clone)]
struct Tok
{
    kind: Kind,
    data: String,
    span: Span,
}

enum Bottom
{
    Array,
    Subscript(Expr),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx
{
    Expr,
    Strict,
}

struct Mark
{
    at: usize,
    index: u32,
    depth: u32,
    last_end: Pos,
}

pub struct Parser<'a>
{
    ppr: Preprocessor<'a>,
    toks: Vec<Tok>,
    at: usize,
    marks: u32,
    front: Front,
    index: u32,
    depth: u32,
    last_end: Pos,
}

pub fn parse(name: &str, source: &str, front: Front, headers: Headers, lenient: bool) -> (Done<Program>, Files)
{
    let mut parser = Parser {
        ppr: Preprocessor::new(name, source, front.dev, headers, lenient)
            .with_dev2(front.dev2)
            .with_measured(front.measured),
        toks: Vec::new(),
        at: 0,
        marks: 0,
        front,
        index: 0,
        depth: 0,
        last_end: Pos { file: 0, line: 1, col: 1 },
    };
    let program = parser.program();
    let files = std::mem::take(&mut parser.ppr.files);
    (program, files)
}

fn level_of(start: &Tok) -> u8
{
    match start.data.as_str()
    {
        "2" => 2,
        _ => 1,
    }
}

fn main_word(kind: Kind, data: &str) -> &'static str
{
    match (kind, data)
    {
        (Kind::Str, _) => "string",
        (Kind::Newline, _) => "end of line",
        (Kind::DevBegin, "2") => "/$",
        (Kind::DevEnd, "2") => "$/",
        _ => kind.name(),
    }
}

fn is_lvalue(e: &Expr) -> bool
{
    match &e.kind
    {
        E::Identifier(_) | E::Field(..) => true,
        E::Array(..) => no_call_chain(e),
        _ => false,
    }
}

fn no_call_chain(e: &Expr) -> bool
{
    match &e.kind
    {
        E::Call(_) | E::Method(..) => false,
        E::Array(obj, _) | E::Field(obj, _) => no_call_chain(obj),
        _ => true,
    }
}

fn starts_object(kind: Kind) -> bool
{
    matches!(
        kind,
        Kind::Name
            | Kind::Size
            | Kind::Path
            | Kind::Thread
            | Kind::ChildThread
            | Kind::Call
            | Kind::LBracket
            | Kind::Game
            | Kind::SelfKw
            | Kind::Anim
            | Kind::Level
    )
}

fn binop(kind: Kind) -> Option<(u8, Bin)>
{
    let op = match kind
    {
        Kind::Or => (1, Bin::Or),
        Kind::And => (2, Bin::And),
        Kind::BitOr => (3, Bin::BitOr),
        Kind::BitExOr => (4, Bin::BitExOr),
        Kind::BitAnd => (5, Bin::BitAnd),
        Kind::Eq => (6, Bin::Eq),
        Kind::Ne => (6, Bin::Ne),
        Kind::Lt => (7, Bin::Lt),
        Kind::Gt => (7, Bin::Gt),
        Kind::Le => (7, Bin::Le),
        Kind::Ge => (7, Bin::Ge),
        Kind::Shl => (8, Bin::Shl),
        Kind::Shr => (8, Bin::Shr),
        Kind::Plus => (9, Bin::Add),
        Kind::Minus => (9, Bin::Sub),
        Kind::Star => (10, Bin::Mul),
        Kind::Div => (10, Bin::Div),
        Kind::Mod => (10, Bin::Mod),
        _ => return None,
    };
    Some(op)
}

fn assign_op(kind: Kind) -> Option<Assign>
{
    let op = match kind
    {
        Kind::Assign => Assign::Set,
        Kind::BitOrEq => Assign::BitOr,
        Kind::BitAndEq => Assign::BitAnd,
        Kind::BitExOrEq => Assign::BitExOr,
        Kind::ShlEq => Assign::Shl,
        Kind::ShrEq => Assign::Shr,
        Kind::PlusEq => Assign::Add,
        Kind::MinusEq => Assign::Sub,
        Kind::StarEq => Assign::Mul,
        Kind::DivEq => Assign::Div,
        Kind::ModEq => Assign::Mod,
        _ => return None,
    };
    Some(op)
}

impl Parser<'_>
{
    fn map(&self, mut tok: Token) -> Done<Tok>
    {
        let span = tok.span;
        match tok.kind
        {
            Kind::Name =>
            {
                canon_in_place(&mut tok.data);
                if let Some(kind) = keyword(&tok.data)
                {
                    let held = match kind
                    {
                        Kind::Waitframe => self.front.waitframe,
                        Kind::IsDefined | Kind::IsTrue => self.front.boolfuncs,
                        _ => true,
                    };
                    if held
                    {
                        return Ok(Tok {
                            kind,
                            data: String::new(),
                            span,
                        });
                    }
                }
                Ok(Tok {
                    kind: Kind::Name,
                    data: tok.data,
                    span,
                })
            }
            Kind::Sharp
            | Kind::Newline
            | Kind::Defined
            | Kind::MacroBegin
            | Kind::MacroEnd
            | Kind::MacroArg
            | Kind::Stringize
            | Kind::Paste => Err(Fault::at(span.begin, "unmapped token")),
            kind => Ok(Tok {
                kind,
                data: tok.data,
                span,
            }),
        }
    }

    fn look(&mut self, n: usize) -> Done<usize>
    {
        loop
        {
            let want = self.at + n;
            if want < self.toks.len()
            {
                return Ok(want);
            }
            if let Some(last) = self.toks.last()
                && last.kind == Kind::Eos
            {
                return Ok(self.toks.len() - 1);
            }
            let tok = self.ppr.process()?;
            let tok = self.map(tok)?;
            self.toks.push(tok);
        }
    }

    fn kind(&mut self, n: usize) -> Done<Kind>
    {
        let i = self.look(n)?;
        Ok(self.toks[i].kind)
    }

    fn pos(&mut self) -> Done<Pos>
    {
        let i = self.look(0)?;
        Ok(self.toks[i].span.begin)
    }

    fn bump(&mut self) -> Done<Tok>
    {
        let i = self.look(0)?;
        let tok = if self.marks == 0 && self.toks[i].kind != Kind::Eos
        {
            let slot = &mut self.toks[i];
            Tok {
                kind: slot.kind,
                data: std::mem::take(&mut slot.data),
                span: slot.span,
            }
        }
        else
        {
            self.toks[i].clone()
        };
        if tok.kind != Kind::Eos
        {
            self.at += 1;
        }
        self.last_end = tok.span.end;
        Ok(tok)
    }

    fn forget(&mut self)
    {
        if self.marks == 0 && self.at > 256
        {
            self.toks.drain(..self.at);
            self.at = 0;
        }
    }

    fn unexpected(&mut self, expected: &[Kind]) -> Fault
    {
        let i = match self.look(0)
        {
            Ok(i) => i,
            Err(f) => return f,
        };
        let tok = &self.toks[i];
        let mut said = format!("syntax error, unexpected {}", tok.kind.name());
        let mut list = expected.to_vec();
        list.sort();
        list.dedup();
        if (1..=4).contains(&list.len())
        {
            let names: Vec<&str> = list.iter().map(|k| k.name()).collect();
            said.push_str(", expecting ");
            said.push_str(&names.join(" or "));
        }
        Fault::at(tok.span.begin, said)
    }

    fn main_says(&mut self, said: &str) -> Fault
    {
        let i = match self.look(0)
        {
            Ok(i) => i,
            Err(f) => return f,
        };
        let tok = &self.toks[i];
        let word = match tok.kind
        {
            Kind::Name | Kind::Path | Kind::Str | Kind::IStr | Kind::Int | Kind::Flt => tok.data.as_str(),
            kind => main_word(kind, &tok.data),
        };
        Fault::at(tok.span.begin, said.replace("{}", word))
    }

    fn miss(&mut self, kind: Kind) -> Fault
    {
        match self.front.measured
        {
            true => self.main_says(&format!("expected '{}', got '{{}}'", main_word(kind, ""))),
            false => self.unexpected(&[kind]),
        }
    }

    fn no_expr(&mut self) -> Fault
    {
        match self.front.measured
        {
            true => self.main_says("unexpected token '{}'"),
            false => self.unexpected(&[]),
        }
    }

    fn expect(&mut self, kind: Kind) -> Done<Tok>
    {
        match self.kind(0)? == kind
        {
            true => self.bump(),
            false => Err(self.miss(kind)),
        }
    }

    fn close(&mut self, kind: Kind) -> Done<Tok>
    {
        match (self.kind(0)? == kind, self.front.measured)
        {
            (true, _) => self.bump(),
            (false, true) => Err(self.miss(kind)),
            (false, false) => Err(self.unexpected(&[])),
        }
    }

    fn enter(&mut self, cost: u32) -> Done<()>
    {
        self.depth += cost;
        if self.depth > DEPTH
        {
            let pos = self.pos()?;
            return Err(Fault::at(pos, "nested too deeply"));
        }
        Ok(())
    }

    fn leave(&mut self, cost: u32)
    {
        self.depth = self.depth.saturating_sub(cost);
    }

    fn node(&self, pos: Pos, kind: E) -> Done<Expr>
    {
        let e = Expr::new(pos, kind);
        match e.depth > TALL
        {
            true => Err(Fault::at(pos, "expression nested too deeply")),
            false => Ok(e),
        }
    }

    fn temp(&mut self, pos: Pos) -> Done<Expr>
    {
        self.index += 1;
        self.node(pos, E::Identifier(format!("_temp_{}", self.index)))
    }

    fn mark(&mut self) -> Mark
    {
        self.marks += 1;
        Mark {
            at: self.at,
            index: self.index,
            depth: self.depth,
            last_end: self.last_end,
        }
    }

    fn rewind(&mut self, mark: &Mark)
    {
        self.at = mark.at;
        self.index = mark.index;
        self.depth = mark.depth;
        self.last_end = mark.last_end;
    }

    fn either<T>(&mut self, first: impl FnOnce(&mut Self) -> Done<T>, second: impl FnOnce(&mut Self) -> Done<T>) -> Done<T>
    {
        let mark = self.mark();
        let one = first(self);
        let one = match one
        {
            Ok(v) =>
            {
                self.marks -= 1;
                return Ok(v);
            }
            Err(f) => (f, self.at),
        };
        self.rewind(&mark);
        let two = second(self);
        self.marks -= 1;
        match two
        {
            Ok(v) => Ok(v),
            Err(f) if self.at > one.1 => Err(f),
            Err(_) =>
            {
                self.rewind(&mark);
                Err(one.0)
            }
        }
    }

    fn program(&mut self) -> Done<Program>
    {
        let mut program = Program::default();
        loop
        {
            self.forget();
            let pos = self.pos()?;
            match self.kind(0)?
            {
                Kind::Eos => return Ok(program),
                Kind::Semicolon =>
                {
                    self.bump()?;
                }
                Kind::Inline =>
                {
                    self.bump()?;
                    let path = self.path()?;
                    self.expect(Kind::Semicolon)?;
                    self.ppr.push_header(&path, pos)?;
                }
                Kind::Include =>
                {
                    self.bump()?;
                    let path = self.path()?;
                    self.expect(Kind::Semicolon)?;
                    program.includes.push(Include { pos, path });
                }
                Kind::DevBegin =>
                {
                    let level = level_of(&self.bump()?);
                    program.decls.push(Decl::DevBegin(pos, level));
                }
                Kind::DevEnd =>
                {
                    self.bump()?;
                    program.decls.push(Decl::DevEnd(pos));
                }
                Kind::UsingTree =>
                {
                    self.bump()?;
                    self.expect(Kind::LParen)?;
                    let name = self.expect(Kind::Str)?.data;
                    self.expect(Kind::RParen)?;
                    self.expect(Kind::Semicolon)?;
                    self.ppr.ban_header(pos)?;
                    program.decls.push(Decl::UsingTree { pos, name });
                }
                Kind::Name | Kind::Size =>
                {
                    let name = self.ident()?;
                    match self.kind(0)?
                    {
                        Kind::Assign =>
                        {
                            self.bump()?;
                            let value = self.expr()?;
                            self.close(Kind::Semicolon)?;
                            self.ppr.ban_header(pos)?;
                            program.decls.push(Decl::Constant { pos, name, value });
                        }
                        Kind::LParen =>
                        {
                            self.bump()?;
                            let params = self.params()?;
                            self.expect(Kind::RParen)?;
                            if self.kind(0)? != Kind::LBrace
                            {
                                return Err(self.miss(Kind::LBrace));
                            }
                            let body_pos = self.pos()?;
                            let body = match self.comp()?
                            {
                                S::Comp(block) => block,
                                _ => Block {
                                    pos: body_pos,
                                    list: Vec::new(),
                                },
                            };
                            self.ppr.ban_header(pos)?;
                            program.decls.push(Decl::Function(Function { pos, name, params, body }));
                        }
                        _ if self.front.measured => return Err(self.miss(Kind::LParen)),
                        _ => return Err(self.unexpected(&[Kind::LParen, Kind::Assign])),
                    }
                }
                _ if self.front.measured => return Err(self.main_says("expected identifier, got '{}'")),
                _ => return Err(self.unexpected(&[])),
            }
        }
    }

    fn path(&mut self) -> Done<String>
    {
        match self.kind(0)?
        {
            Kind::Name | Kind::Path => Ok(self.bump()?.data),
            _ => Err(self.unexpected(&[Kind::Name, Kind::Path])),
        }
    }

    fn ident(&mut self) -> Done<Name>
    {
        match self.kind(0)?
        {
            Kind::Name =>
            {
                let tok = self.bump()?;
                Ok(Name {
                    pos: tok.span.begin,
                    value: tok.data,
                })
            }
            Kind::Size =>
            {
                let tok = self.bump()?;
                Ok(Name {
                    pos: tok.span.begin,
                    value: "size".to_string(),
                })
            }
            _ if self.front.measured => Err(self.main_says("expected identifier, got '{}'")),
            _ => Err(self.unexpected(&[Kind::Size, Kind::Name])),
        }
    }

    fn params(&mut self) -> Done<Vec<Name>>
    {
        let mut list = Vec::new();
        match self.kind(0)?
        {
            Kind::RParen => return Ok(list),
            Kind::Comma if !self.front.measured =>
            {
                self.bump()?;
            }
            Kind::Name | Kind::Size => {}
            _ if self.front.measured => return Err(self.main_says("expected identifier, got '{}'")),
            _ => return Err(self.unexpected(&[Kind::Size, Kind::RParen, Kind::Comma, Kind::Name])),
        }
        list.push(self.ident()?);
        loop
        {
            match self.kind(0)?
            {
                Kind::Comma =>
                {
                    self.bump()?;
                    list.push(self.ident()?);
                }
                Kind::RParen => return Ok(list),
                _ => return Err(self.miss(Kind::RParen)),
            }
        }
    }

    fn comp(&mut self) -> Done<S>
    {
        let open = self.expect(Kind::LBrace)?.span.begin;
        let block = self.items(Kind::RBrace, true, open)?;
        self.bump()?;
        Ok(S::Comp(block))
    }

    fn items(&mut self, end: Kind, dev: bool, open: Pos) -> Done<Block>
    {
        let mut first = None;
        let mut list = Vec::new();
        loop
        {
            let kind = self.kind(0)?;
            if kind == end
            {
                return Ok(Block {
                    pos: first.unwrap_or(open),
                    list,
                });
            }
            match kind
            {
                Kind::Semicolon =>
                {
                    let tok = self.bump()?;
                    first.get_or_insert(tok.span.begin);
                }
                Kind::DevBegin if dev =>
                {
                    let stmt = self.dev()?;
                    first.get_or_insert(stmt.pos);
                    list.push(stmt);
                }
                _ =>
                {
                    let stmt = self.stmt()?;
                    first.get_or_insert(stmt.pos);
                    list.push(stmt);
                }
            }
        }
    }

    fn dev(&mut self) -> Done<Stmt>
    {
        let start = self.bump()?;
        let pos = start.span.begin;
        let block = self.items(Kind::DevEnd, false, pos)?;
        self.bump()?;
        Ok(Stmt {
            pos,
            kind: S::Dev(block, level_of(&start)),
        })
    }

    fn stmt(&mut self) -> Done<Stmt>
    {
        self.enter(2)?;
        let pos = self.pos()?;
        let kind = self.stmt_kind(pos)?;
        self.leave(2);
        let pos = match (&kind, self.front.measured)
        {
            (S::Endon { obj, .. } | S::Notify { obj, .. } | S::Waittill { obj, .. } | S::Waittillmatch { obj, .. }, true) => obj.pos,
            _ => pos,
        };
        Ok(Stmt { pos, kind })
    }

    fn stmt_kind(&mut self, pos: Pos) -> Done<S>
    {
        match self.kind(0)?
        {
            Kind::LBrace => self.comp(),
            Kind::Wait => self.wait_stmt(),
            Kind::Waittillframeend => self.frame_end_stmt(),
            Kind::Waitframe => self.waitframe_stmt(),
            Kind::If => self.if_stmt(),
            Kind::While => self.while_stmt(),
            Kind::Do => self.do_stmt(),
            Kind::For => self.for_stmt(),
            Kind::Foreach => self.foreach(pos),
            Kind::Switch => self.switch_stmt(pos),
            Kind::Case => self.case_stmt(pos),
            Kind::Default => self.default_stmt(pos),
            Kind::Break | Kind::Continue | Kind::Breakpoint => self.word_stmt(),
            Kind::Return => self.return_stmt(pos),
            Kind::ProfBegin | Kind::ProfEnd | Kind::Assert | Kind::AssertEx | Kind::AssertMsg
                if !self.front.measured || self.kind(1)? == Kind::LParen =>
            {
                self.builtin_stmt()
            }
            Kind::Inc | Kind::Dec => self.step_stmt(),
            Kind::LBracket => self.bracket_stmt(pos),
            kind if starts_object(kind) => self.object_stmt(pos),
            _ if self.front.measured => self.primary_stmt(pos),
            _ => Err(self.unexpected(&[])),
        }
    }

    fn wait_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        let time = self.expr()?;
        self.close(Kind::Semicolon)?;
        Ok(S::Wait(time))
    }

    fn frame_end_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        self.expect(Kind::Semicolon)?;
        Ok(S::Waittillframeend)
    }

    fn waitframe_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        match self.kind(0)?
        {
            Kind::Semicolon =>
            {
                self.bump()?;
            }
            Kind::LParen =>
            {
                self.bump()?;
                self.expect(Kind::RParen)?;
                self.expect(Kind::Semicolon)?;
            }
            _ if self.front.measured => return Err(self.miss(Kind::Semicolon)),
            _ => return Err(self.unexpected(&[Kind::LParen, Kind::Semicolon])),
        }
        Ok(S::Waitframe)
    }

    fn if_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        let test = self.condition()?;
        let then = Box::new(self.stmt()?);
        match self.kind(0)?
        {
            Kind::Else =>
            {
                self.bump()?;
                let other = Box::new(self.stmt()?);
                Ok(S::IfElse { test, then, other })
            }
            _ => Ok(S::If { test, body: then }),
        }
    }

    fn while_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        let test = self.condition()?;
        let body = Box::new(self.stmt()?);
        Ok(S::While { test, body })
    }

    fn do_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        let body = Box::new(self.stmt()?);
        self.expect(Kind::While)?;
        let test = self.condition()?;
        self.expect(Kind::Semicolon)?;
        Ok(S::DoWhile { test, body })
    }

    fn switch_stmt(&mut self, pos: Pos) -> Done<S>
    {
        self.bump()?;
        let test = self.condition()?;
        if self.kind(0)? != Kind::LBrace
        {
            return Err(self.miss(Kind::LBrace));
        }
        let block = match self.comp()?
        {
            S::Comp(block) => block,
            _ => Block { pos, list: Vec::new() },
        };
        Ok(S::Switch {
            test,
            body: regroup(block)?,
        })
    }

    fn case_stmt(&mut self, pos: Pos) -> Done<S>
    {
        self.bump()?;
        let value = match self.kind(0)?
        {
            Kind::Int =>
            {
                let tok = self.bump()?;
                self.node(tok.span.begin, E::Integer(tok.data))?
            }
            Kind::Minus =>
            {
                let minus = self.bump()?.span.begin;
                let tok = self.expect(Kind::Int)?;
                let at = match self.front.measured
                {
                    true => tok.span.begin,
                    false => minus,
                };
                self.node(at, E::Integer(format!("-{}", tok.data)))?
            }
            Kind::Str =>
            {
                let tok = self.bump()?;
                self.node(tok.span.begin, E::Str(tok.data))?
            }
            _ if self.front.measured => return Err(self.main_says("expected integer or string for case label")),
            _ => return Err(self.unexpected(&[Kind::Minus, Kind::Str, Kind::Int])),
        };
        self.expect(Kind::Colon)?;
        Ok(S::Case {
            value,
            body: Block { pos, list: Vec::new() },
        })
    }

    fn default_stmt(&mut self, pos: Pos) -> Done<S>
    {
        self.bump()?;
        self.expect(Kind::Colon)?;
        Ok(S::Default {
            body: Block { pos, list: Vec::new() },
        })
    }

    fn word_stmt(&mut self) -> Done<S>
    {
        let kind = self.bump()?.kind;
        self.expect(Kind::Semicolon)?;
        Ok(match kind
        {
            Kind::Break => S::Break,
            Kind::Continue => S::Continue,
            _ => S::Breakpoint,
        })
    }

    fn return_stmt(&mut self, pos: Pos) -> Done<S>
    {
        self.bump()?;
        match self.kind(0)?
        {
            Kind::Semicolon =>
            {
                self.bump()?;
                Ok(S::Return(self.node(pos, E::Empty)?))
            }
            _ =>
            {
                let value = self.expr()?;
                self.close(Kind::Semicolon)?;
                Ok(S::Return(value))
            }
        }
    }

    fn builtin_stmt(&mut self) -> Done<S>
    {
        let kind = self.bump()?.kind;
        self.expect(Kind::LParen)?;
        let args = self.args(Kind::RParen)?;
        self.close(Kind::RParen)?;
        self.expect(Kind::Semicolon)?;
        Ok(match kind
        {
            Kind::ProfBegin => S::ProfBegin(args),
            Kind::ProfEnd => S::ProfEnd(args),
            Kind::Assert => S::Assert(args),
            Kind::AssertEx => S::AssertEx(args),
            _ => S::AssertMsg(args),
        })
    }

    fn step_stmt(&mut self) -> Done<S>
    {
        let e = self.prefix_step()?;
        self.close(Kind::Semicolon)?;
        Ok(S::Expr(e))
    }

    fn object_stmt(&mut self, pos: Pos) -> Done<S>
    {
        let obj = self.object_primary()?;
        let obj = self.postfix(obj, Ctx::Strict)?;
        self.stmt_tail(obj, pos)
    }

    fn primary_stmt(&mut self, pos: Pos) -> Done<S>
    {
        let obj = self.primary()?;
        let obj = self.postfix(obj, Ctx::Strict)?;
        self.stmt_tail(obj, pos)
    }

    fn condition(&mut self) -> Done<Expr>
    {
        self.expect(Kind::LParen)?;
        let test = self.expr()?;
        self.close(Kind::RParen)?;
        Ok(test)
    }

    fn stmt_tail(&mut self, obj: Expr, start: Pos) -> Done<S>
    {
        let kind = self.kind(0)?;
        let stmt = match kind
        {
            Kind::Semicolon if matches!(obj.kind, E::Call(_) | E::Method(..)) =>
            {
                self.bump()?;
                S::Expr(obj)
            }
            Kind::Inc | Kind::Dec =>
            {
                let e = self.postfix_step(obj, start)?;
                self.expect(Kind::Semicolon)?;
                S::Expr(e)
            }
            Kind::Endon =>
            {
                self.bump()?;
                self.expect(Kind::LParen)?;
                let event = self.expr()?;
                self.close(Kind::RParen)?;
                self.expect(Kind::Semicolon)?;
                S::Endon { obj, event }
            }
            Kind::Notify | Kind::Waittill | Kind::Waittillmatch =>
            {
                self.bump()?;
                self.expect(Kind::LParen)?;
                let event = self.expr()?;
                let args = match self.kind(0)?
                {
                    Kind::Comma =>
                    {
                        self.bump()?;
                        match kind == Kind::Waittill && self.front.measured
                        {
                            true => self.waittill_args()?,
                            false => self.args_some()?,
                        }
                    }
                    _ => Vec::new(),
                };
                self.close(Kind::RParen)?;
                self.expect(Kind::Semicolon)?;
                match kind
                {
                    Kind::Notify => S::Notify { obj, event, args },
                    Kind::Waittill => S::Waittill { obj, event, args },
                    _ => S::Waittillmatch { obj, event, args },
                }
            }
            kind if assign_op(kind).is_some() =>
            {
                let e = self.assign(obj, start)?;
                self.close(Kind::Semicolon)?;
                S::Expr(e)
            }
            _ if self.front.measured =>
            {
                return Err(match obj.kind
                {
                    E::Call(_) | E::Method(..) => self.miss(Kind::Semicolon),
                    _ => Fault::at(obj.pos, "expected call, method, or assignment"),
                });
            }
            _ => return Err(self.unexpected(&[])),
        };
        Ok(stmt)
    }

    fn waittill_args(&mut self) -> Done<Vec<Expr>>
    {
        let mut list = Vec::new();
        loop
        {
            let pos = self.pos()?;
            let arg = match self.kind(0)?
            {
                Kind::Name | Kind::Size =>
                {
                    let name = self.ident()?;
                    self.node(name.pos, E::Identifier(name.value))?
                }
                Kind::Undefined => self.bump_node(pos, E::Undefined)?,
                _ => return Err(self.main_says("expected identifier or 'undefined' in waittill arguments")),
            };
            list.push(arg);
            match self.kind(0)?
            {
                Kind::Comma =>
                {
                    self.bump()?;
                }
                _ => return Ok(list),
            }
        }
    }

    fn held_to_lvalue(&mut self, obj: &Expr, what: &str) -> Done<()>
    {
        match self.front.measured && !is_lvalue(obj)
        {
            true => Err(Fault::at(obj.pos, format!("expected lvalue for {what}"))),
            false => Ok(()),
        }
    }

    fn assign(&mut self, lhs: Expr, start: Pos) -> Done<Expr>
    {
        let op = match assign_op(self.kind(0)?)
        {
            Some(op) => op,
            None => return Err(self.unexpected(&[])),
        };
        self.held_to_lvalue(&lhs, "assignment")?;
        self.bump()?;
        let rhs = self.expr()?;
        let at = match self.front.measured
        {
            true => start,
            false => lhs.pos,
        };
        self.node(at, E::Assign(op, Box::new(lhs), Box::new(rhs)))
    }

    fn prefix_step(&mut self) -> Done<Expr>
    {
        let tok = self.bump()?;
        let kind = self.kind(0)?;
        if !starts_object(kind)
        {
            return Err(self.unexpected(&[]));
        }
        let obj = self.object_primary()?;
        let obj = self.postfix(obj, Ctx::Strict)?;
        match tok.kind
        {
            Kind::Inc =>
            {
                self.held_to_lvalue(&obj, "increment")?;
                self.node(tok.span.begin, E::Increment(Box::new(obj), true))
            }
            _ =>
            {
                self.held_to_lvalue(&obj, "decrement")?;
                self.node(tok.span.begin, E::Decrement(Box::new(obj), true))
            }
        }
    }

    fn postfix_step(&mut self, obj: Expr, start: Pos) -> Done<Expr>
    {
        let kind = self.kind(0)?;
        match kind
        {
            Kind::Inc => self.held_to_lvalue(&obj, "increment")?,
            _ => self.held_to_lvalue(&obj, "decrement")?,
        }
        self.bump()?;
        let at = match self.front.measured
        {
            true => start,
            false => obj.pos,
        };
        match kind
        {
            Kind::Inc => self.node(at, E::Increment(Box::new(obj), false)),
            _ => self.node(at, E::Decrement(Box::new(obj), false)),
        }
    }

    fn bracket_stmt(&mut self, start: Pos) -> Done<S>
    {
        if self.kind(1)? != Kind::LBracket
        {
            let e = self.tuple_assign(false)?;
            self.close(Kind::Semicolon)?;
            return Ok(S::Expr(e));
        }
        let pointer = |p: &mut Self, phantom: bool| -> Done<S> {
            let obj = p.pointer_expr(phantom)?;
            let obj = p.postfix(obj, Ctx::Strict)?;
            p.stmt_tail(obj, start)
        };
        if self.kind(2)? != Kind::LBracket
        {
            return pointer(self, false);
        }
        self.either(
            |p| pointer(p, true),
            |p| {
                let e = p.tuple_assign(true)?;
                p.close(Kind::Semicolon)?;
                Ok(S::Expr(e))
            },
        )
    }

    fn tuple_assign(&mut self, phantom: bool) -> Done<Expr>
    {
        let tuple = self.tuple(phantom)?;
        if self.kind(0)? != Kind::Assign
        {
            return Err(self.unexpected(&[Kind::Assign]));
        }
        let open = tuple.1;
        self.bump()?;
        let rhs = self.expr()?;
        self.node(open, E::Assign(Assign::Set, Box::new(tuple.0), Box::new(rhs)))
    }

    fn tuple(&mut self, phantom: bool) -> Done<(Expr, Pos)>
    {
        let open = self.bump()?.span.begin;
        let mut list: Vec<Expr> = Vec::new();
        loop
        {
            let kind = self.kind(0)?;
            if !starts_object(kind)
            {
                return Err(self.unexpected(&[]));
            }
            let obj = match kind
            {
                Kind::LBracket =>
                {
                    let first = phantom && list.is_empty();
                    self.pointer_expr(first)?
                }
                _ => self.object_primary()?,
            };
            let entry = self.postfix(obj, Ctx::Strict)?;
            match (self.front.measured, is_lvalue(&entry))
            {
                (true, false) => return Err(Fault::at(entry.pos, "expected lvalue in tuple")),
                (false, _) if !matches!(entry.kind, E::Array(..) | E::Field(..) | E::Identifier(_)) =>
                {
                    return Err(self.unexpected(&[]));
                }
                _ => {}
            }
            list.push(entry);
            match self.kind(0)?
            {
                Kind::Comma =>
                {
                    self.bump()?;
                }
                Kind::RBracket =>
                {
                    self.bump()?;
                    break;
                }
                _ if self.front.measured => return Err(self.miss(Kind::RBracket)),
                _ => return Err(self.unexpected(&[])),
            }
        }
        let pos = match self.front.measured
        {
            true => open,
            false => list[0].pos,
        };
        let temp = Box::new(self.temp(pos)?);
        Ok((self.node(pos, E::Tuple { list, temp })?, open))
    }

    fn for_stmt(&mut self) -> Done<S>
    {
        self.bump()?;
        self.expect(Kind::LParen)?;
        let init = Box::new(self.for_part(Kind::Semicolon)?);
        self.for_end(&init, Kind::Semicolon)?;
        let test = match (self.kind(0)?, self.front.measured)
        {
            (Kind::Semicolon, true) =>
            {
                let at = self.pos()?;
                self.node(at, E::Empty)?
            }
            (Kind::Semicolon, false) => self.node(self.last_end, E::Empty)?,
            _ => self.expr()?,
        };
        self.close(Kind::Semicolon)?;
        let iter = Box::new(self.for_part(Kind::RParen)?);
        self.for_end(&iter, Kind::RParen)?;
        let body = Box::new(self.stmt()?);
        Ok(S::For { init, test, iter, body })
    }

    fn for_end(&mut self, part: &Stmt, end: Kind) -> Done<Tok>
    {
        match &part.kind
        {
            S::Expr(Expr {
                kind: E::Increment(_, false) | E::Decrement(_, false),
                ..
            }) => self.expect(end),
            _ => self.close(end),
        }
    }

    fn for_part(&mut self, end: Kind) -> Done<Stmt>
    {
        let kind = self.kind(0)?;
        let measured = self.front.measured;
        if kind == end || (measured && matches!(kind, Kind::Semicolon | Kind::RParen))
        {
            let pos = match measured
            {
                true => self.pos()?,
                false => self.last_end,
            };
            return Ok(Stmt {
                pos,
                kind: S::Expr(self.node(pos, E::Empty)?),
            });
        }
        let pos = self.pos()?;
        match (kind, measured)
        {
            (Kind::Wait, true) =>
            {
                self.bump()?;
                let time = self.expr()?;
                return Ok(Stmt { pos, kind: S::Wait(time) });
            }
            (Kind::Waitframe, true) =>
            {
                self.bump()?;
                if self.kind(0)? == Kind::LParen
                {
                    self.bump()?;
                    self.expect(Kind::RParen)?;
                }
                return Ok(Stmt { pos, kind: S::Waitframe });
            }
            _ => {}
        }
        let assign = |p: &mut Self, obj: Expr| -> Done<Expr> {
            match p.kind(0)?
            {
                Kind::Inc | Kind::Dec => p.postfix_step(obj, pos),
                kind if assign_op(kind).is_some() => p.assign(obj, pos),
                _ if p.front.measured && matches!(obj.kind, E::Call(_) | E::Method(..)) => Ok(obj),
                _ if p.front.measured => Err(p.main_says("expected assignment, increment/decrement, call or wait in for-loop")),
                _ => Err(p.unexpected(&[])),
            }
        };
        let e = match kind
        {
            Kind::Inc | Kind::Dec => self.prefix_step()?,
            Kind::LBracket if self.kind(1)? != Kind::LBracket => self.tuple_assign(false)?,
            Kind::LBracket if self.kind(2)? != Kind::LBracket =>
            {
                let obj = self.pointer_expr(false)?;
                let obj = self.postfix(obj, Ctx::Strict)?;
                assign(self, obj)?
            }
            Kind::LBracket => self.either(
                |p| {
                    let obj = p.pointer_expr(true)?;
                    let obj = p.postfix(obj, Ctx::Strict)?;
                    assign(p, obj)
                },
                |p| p.tuple_assign(true),
            )?,
            kind if starts_object(kind) =>
            {
                let obj = self.object_primary()?;
                let obj = self.postfix(obj, Ctx::Strict)?;
                assign(self, obj)?
            }
            _ if measured =>
            {
                let obj = self.primary()?;
                let obj = self.postfix(obj, Ctx::Strict)?;
                assign(self, obj)?
            }
            _ => return Err(self.unexpected(&[])),
        };
        Ok(Stmt { pos, kind: S::Expr(e) })
    }

    fn foreach(&mut self, pos: Pos) -> Done<S>
    {
        self.bump()?;
        self.expect(Kind::LParen)?;
        let first = self.ident()?;
        let second = match self.kind(0)?
        {
            Kind::In => None,
            Kind::Comma =>
            {
                self.bump()?;
                let second = self.ident()?;
                if self.kind(0)? != Kind::In
                {
                    return Err(self.unexpected(&[Kind::In]));
                }
                Some(second)
            }
            _ => return Err(self.unexpected(&[Kind::In, Kind::Comma])),
        };
        self.bump()?;
        let container = self.expr()?;
        self.close(Kind::RParen)?;
        let body = Box::new(self.stmt()?);
        let ident = |p: &Self, name: Name| p.node(name.pos, E::Identifier(name.value));
        let stmt = match second
        {
            None =>
            {
                let array = self.temp(pos)?;
                let key = self.temp(pos)?;
                let value = ident(self, first)?;
                let index = self.node(pos, E::Empty)?;
                S::Foreach {
                    container,
                    value,
                    index,
                    array,
                    key,
                    body,
                    use_key: false,
                }
            }
            Some(second) =>
            {
                let array = self.temp(pos)?;
                let value = ident(self, second)?;
                let (key, index) = match self.front.foreach
                {
                    true => (self.temp(pos)?, ident(self, first)?),
                    false => (ident(self, first)?, self.node(pos, E::Empty)?),
                };
                S::Foreach {
                    container,
                    value,
                    index,
                    array,
                    key,
                    body,
                    use_key: true,
                }
            }
        };
        Ok(stmt)
    }

    pub fn expr(&mut self) -> Done<Expr>
    {
        self.expr_from(None)
    }

    fn expr_from(&mut self, first: Option<Expr>) -> Done<Expr>
    {
        self.enter(1)?;
        let start = match &first
        {
            Some(e) => e.pos,
            None => self.pos()?,
        };
        let test = self.binary(1, first)?;
        let out = match self.kind(0)?
        {
            Kind::QMark =>
            {
                self.bump()?;
                let yes = self.expr()?;
                self.close(Kind::Colon)?;
                let no = self.expr()?;
                let at = match self.front.measured
                {
                    true => start,
                    false => test.pos,
                };
                self.node(at, E::Ternary(Box::new(test), Box::new(yes), Box::new(no)))?
            }
            _ => test,
        };
        self.leave(1);
        Ok(out)
    }

    fn binary(&mut self, min: u8, first: Option<Expr>) -> Done<Expr>
    {
        let mut lhs = self.unary(first)?;
        loop
        {
            let Some((prec, op)) = binop(self.kind(0)?)
            else
            {
                return Ok(lhs);
            };
            if prec < min
            {
                return Ok(lhs);
            }
            let sign = self.bump()?.span.begin;
            let rhs = self.binary(prec + 1, None)?;
            let at = match self.front.measured
            {
                true => sign,
                false => lhs.pos,
            };
            lhs = self.node(at, E::Binary(op, Box::new(lhs), Box::new(rhs)))?;
        }
    }

    fn unary(&mut self, first: Option<Expr>) -> Done<Expr>
    {
        if let Some(p) = first
        {
            return self.postfix(p, Ctx::Expr);
        }
        self.enter(1)?;
        let out = match self.kind(0)?
        {
            Kind::Bang =>
            {
                let pos = self.bump()?.span.begin;
                let rhs = self.unary(None)?;
                self.node(pos, E::Not(Box::new(rhs)))?
            }
            Kind::Tilde =>
            {
                let pos = self.bump()?.span.begin;
                let rhs = self.unary(None)?;
                self.node(pos, E::Complement(Box::new(rhs)))?
            }
            Kind::Minus => self.negate()?,
            _ =>
            {
                let p = self.primary()?;
                self.postfix(p, Ctx::Expr)?
            }
        };
        self.leave(1);
        Ok(out)
    }

    fn negate(&mut self) -> Done<Expr>
    {
        if self.front.measured
        {
            return self.negate_main();
        }
        let pos = self.bump()?.span.begin;
        match self.kind(0)?
        {
            Kind::Int =>
            {
                let tok = self.bump()?;
                self.node(pos, E::Integer(format!("-{}", tok.data)))
            }
            Kind::Flt =>
            {
                let tok = self.bump()?;
                self.node(pos, E::Float(format!("-{}", tok.data)))
            }
            Kind::LParen =>
            {
                let open = self.bump()?.span.begin;
                let inner = self.expr()?;
                self.close(Kind::RParen)?;
                let paren = self.node(open, E::Paren(Box::new(inner)))?;
                self.node(pos, E::Negate(Box::new(paren)))
            }
            kind if starts_object(kind) =>
            {
                let obj = self.object_primary()?;
                let obj = self.postfix(obj, Ctx::Strict)?;
                match obj.kind
                {
                    E::Identifier(_) | E::Array(..) | E::Field(..) => self.node(pos, E::Negate(Box::new(obj))),
                    _ => Err(self.unexpected(&[])),
                }
            }
            _ => Err(self.unexpected(&[])),
        }
    }

    fn negate_main(&mut self) -> Done<Expr>
    {
        let pos = self.bump()?.span.begin;
        match self.kind(0)?
        {
            Kind::Int =>
            {
                let tok = self.bump()?;
                self.node(tok.span.begin, E::Integer(format!("-{}", tok.data)))
            }
            Kind::Flt =>
            {
                let tok = self.bump()?;
                self.node(tok.span.begin, E::Float(format!("-{}", tok.data)))
            }
            Kind::LParen =>
            {
                let paren = self.primary()?;
                self.node(pos, E::Negate(Box::new(paren)))
            }
            Kind::Name | Kind::Game | Kind::SelfKw | Kind::Anim | Kind::Level =>
            {
                let obj = self.object_primary()?;
                let obj = self.postfix(obj, Ctx::Strict)?;
                self.node(pos, E::Negate(Box::new(obj)))
            }
            _ => Err(self.main_says("expected expression after '-'")),
        }
    }

    fn primary(&mut self) -> Done<Expr>
    {
        let pos = self.pos()?;
        let simple = |p: &mut Self, kind: E| -> Done<Expr> {
            p.bump()?;
            p.node(pos, kind)
        };
        match self.kind(0)?
        {
            Kind::LParen => self.paren(pos),
            Kind::LBracket if self.front.measured => self.array_main(pos),
            Kind::LBracket => self.bracket_run(Bottom::Array, false),
            Kind::DoubleColon =>
            {
                self.bump()?;
                let name = self.ident()?;
                self.node(pos, E::Reference { path: String::new(), name })
            }
            Kind::Name => match self.kind(1)?
            {
                Kind::DoubleColon => self.path_expr(),
                Kind::LParen =>
                {
                    let call = self.function(Mode::Normal, pos)?;
                    self.node(pos, E::Call(call))
                }
                _ =>
                {
                    let tok = self.bump()?;
                    self.node(pos, E::Identifier(tok.data))
                }
            },
            Kind::Size => match self.kind(1)?
            {
                Kind::LParen =>
                {
                    let call = self.function(Mode::Normal, pos)?;
                    self.node(pos, E::Call(call))
                }
                _ => simple(self, E::Identifier("size".to_string())),
            },
            Kind::Path => self.path_expr(),
            Kind::Thread | Kind::ChildThread | Kind::Call =>
            {
                let call = self.call_head()?;
                self.node(pos, E::Call(call))
            }
            Kind::IsDefined | Kind::IsTrue =>
            {
                let kind = self.bump()?.kind;
                self.expect(Kind::LParen)?;
                let value = Box::new(self.expr()?);
                self.close(Kind::RParen)?;
                match kind
                {
                    Kind::IsDefined => self.node(pos, E::IsDefined(value)),
                    _ => self.node(pos, E::IsTrue(value)),
                }
            }
            Kind::ThisThread => simple(self, E::ThisThread),
            Kind::Undefined => simple(self, E::Undefined),
            Kind::Game => simple(self, E::Game),
            Kind::SelfKw => simple(self, E::SelfKw),
            Kind::Anim => simple(self, E::Anim),
            Kind::Level => simple(self, E::Level),
            Kind::True => simple(self, E::True),
            Kind::False => simple(self, E::False),
            Kind::Animtree => simple(self, E::Animtree),
            Kind::Mod =>
            {
                self.bump()?;
                let tok = self.expect(Kind::Name)?;
                self.node(pos, E::Animation(tok.data))
            }
            Kind::IStr | Kind::Str => self.text(pos),
            Kind::ProfBegin | Kind::ProfEnd | Kind::Assert | Kind::AssertEx | Kind::AssertMsg if self.front.measured =>
            {
                let kind = self.bump()?.kind;
                self.node(pos, E::Identifier(kind.name().to_string()))
            }
            Kind::Int =>
            {
                let tok = self.bump()?;
                self.node(pos, E::Integer(tok.data))
            }
            Kind::Flt =>
            {
                let tok = self.bump()?;
                self.node(pos, E::Float(tok.data))
            }
            _ => Err(self.no_expr()),
        }
    }

    fn array_main(&mut self, pos: Pos) -> Done<Expr>
    {
        self.bump()?;
        if self.kind(0)? == Kind::RBracket
        {
            self.bump()?;
            return self.node(pos, E::EmptyArray);
        }
        self.enter(1)?;
        let mut list = vec![self.expr()?];
        while self.kind(0)? == Kind::Comma
        {
            self.bump()?;
            list.push(self.expr()?);
        }
        self.expect(Kind::RBracket)?;
        self.leave(1);
        let pointer = self.kind(0)? == Kind::LParen && list.len() == 1 && matches!(&list[0].kind, E::AddArray(inner) if inner.len() == 1);
        if !pointer
        {
            return self.node(pos, E::AddArray(list));
        }
        let Some(E::AddArray(mut inner)) = list.pop().map(|e| e.kind)
        else
        {
            return Err(Fault::at(pos, "internal parser error"));
        };
        let func = inner.pop().ok_or_else(|| Fault::at(pos, "internal parser error"))?;
        self.bump()?;
        let args = self.args(Kind::RParen)?;
        self.expect(Kind::RParen)?;
        let call = Call {
            pos,
            mode: Mode::Normal,
            kind: CallKind::Pointer {
                func: Box::new(func),
                args,
            },
        };
        let e = self.node(pos, E::Call(call))?;
        self.chain(e)
    }

    fn paren(&mut self, pos: Pos) -> Done<Expr>
    {
        self.bump()?;
        let x = self.expr()?;
        match self.kind(0)?
        {
            Kind::RParen =>
            {
                self.bump()?;
                match self.front.measured && self.steps(&x)?
                {
                    true => self.chain(x),
                    false => self.node(pos, E::Paren(Box::new(x))),
                }
            }
            Kind::Comma =>
            {
                self.bump()?;
                let y = self.expr()?;
                self.close(Kind::Comma)?;
                let z = self.expr()?;
                self.close(Kind::RParen)?;
                let v = self.node(pos, E::Vector(Box::new(x), Box::new(y), Box::new(z)))?;
                match self.front.measured
                {
                    true => self.chain(v),
                    false => Ok(v),
                }
            }
            _ => Err(self.miss(Kind::RParen)),
        }
    }

    fn text(&mut self, pos: Pos) -> Done<Expr>
    {
        let tok = self.bump()?;
        let text = match tok.kind
        {
            Kind::IStr => self.node(pos, E::IStr(tok.data))?,
            _ => self.node(pos, E::Str(tok.data))?,
        };
        match (self.front.measured, tok.kind, self.kind(0)?)
        {
            (true, _, Kind::Dot) if self.kind(1)? == Kind::Size =>
            {
                let dot = self.bump()?.span.begin;
                self.bump()?;
                self.node(dot, E::Size(Box::new(text)))
            }
            (false, Kind::Str, Kind::Dot) =>
            {
                self.bump()?;
                self.expect(Kind::Size)?;
                self.node(pos, E::Size(Box::new(text)))
            }
            _ => Ok(text),
        }
    }

    fn object_primary(&mut self) -> Done<Expr>
    {
        let pos = self.pos()?;
        match self.kind(0)?
        {
            Kind::Name => match self.kind(1)?
            {
                Kind::DoubleColon | Kind::LParen =>
                {
                    let call = self.function(Mode::Normal, pos)?;
                    self.node(pos, E::Call(call))
                }
                _ =>
                {
                    let tok = self.bump()?;
                    self.node(pos, E::Identifier(tok.data))
                }
            },
            Kind::Size => match self.kind(1)?
            {
                Kind::LParen =>
                {
                    let call = self.function(Mode::Normal, pos)?;
                    self.node(pos, E::Call(call))
                }
                _ =>
                {
                    self.bump()?;
                    self.node(pos, E::Identifier("size".to_string()))
                }
            },
            Kind::Path | Kind::Thread | Kind::ChildThread | Kind::Call =>
            {
                let call = self.call_head()?;
                self.node(pos, E::Call(call))
            }
            Kind::LBracket => self.pointer_expr(false),
            Kind::Game => self.bump_node(pos, E::Game),
            Kind::SelfKw => self.bump_node(pos, E::SelfKw),
            Kind::Anim => self.bump_node(pos, E::Anim),
            Kind::Level => self.bump_node(pos, E::Level),
            _ => Err(self.unexpected(&[])),
        }
    }

    fn bump_node(&mut self, pos: Pos, kind: E) -> Done<Expr>
    {
        self.bump()?;
        self.node(pos, kind)
    }

    fn path_expr(&mut self) -> Done<Expr>
    {
        let tok = self.bump()?;
        let pos = tok.span.begin;
        self.expect(Kind::DoubleColon)?;
        let name = self.ident()?;
        if self.kind(0)? != Kind::LParen
        {
            return self.node(pos, E::Reference { path: tok.data, name });
        }
        self.bump()?;
        let args = self.args(Kind::RParen)?;
        self.close(Kind::RParen)?;
        let call = Call {
            pos,
            mode: Mode::Normal,
            kind: CallKind::Function {
                path: tok.data,
                name,
                args,
            },
        };
        self.node(pos, E::Call(call))
    }

    fn call_head(&mut self) -> Done<Call>
    {
        let pos = self.pos()?;
        match self.kind(0)?
        {
            Kind::Thread | Kind::ChildThread =>
            {
                let mode = match self.bump()?.kind
                {
                    Kind::Thread => Mode::Thread,
                    _ => Mode::ChildThread,
                };
                match self.kind(0)?
                {
                    Kind::Name | Kind::Size | Kind::Path => self.function(mode, pos),
                    Kind::LBracket => self.pointer(mode, pos, false),
                    _ => Err(self.unexpected(&[Kind::Size, Kind::LBracket, Kind::Path, Kind::Name])),
                }
            }
            Kind::Call =>
            {
                self.bump()?;
                if self.kind(0)? != Kind::LBracket
                {
                    return Err(self.unexpected(&[Kind::LBracket]));
                }
                self.pointer(Mode::Builtin, pos, false)
            }
            Kind::Name | Kind::Size | Kind::Path => self.function(Mode::Normal, pos),
            _ => Err(self.unexpected(&[])),
        }
    }

    fn function(&mut self, mode: Mode, pos: Pos) -> Done<Call>
    {
        let (path, name) = match self.kind(0)?
        {
            Kind::Path =>
            {
                let path = self.bump()?.data;
                self.expect(Kind::DoubleColon)?;
                (path, self.ident()?)
            }
            Kind::Name if self.kind(1)? == Kind::DoubleColon =>
            {
                let path = self.bump()?.data;
                self.bump()?;
                (path, self.ident()?)
            }
            Kind::Name =>
            {
                let name = self.ident()?;
                if self.kind(0)? != Kind::LParen
                {
                    return Err(self.unexpected(&[Kind::LParen, Kind::DoubleColon]));
                }
                (String::new(), name)
            }
            _ => (String::new(), self.ident()?),
        };
        self.expect(Kind::LParen)?;
        let args = self.args(Kind::RParen)?;
        self.close(Kind::RParen)?;
        Ok(Call {
            pos,
            mode,
            kind: CallKind::Function { path, name, args },
        })
    }

    fn pointer(&mut self, mode: Mode, pos: Pos, phantom: bool) -> Done<Call>
    {
        self.expect(Kind::LBracket)?;
        self.expect(Kind::LBracket)?;
        let func = match self.kind(0)?
        {
            Kind::LBracket =>
            {
                let first = self.bracket_run(Bottom::Array, phantom)?;
                self.expr_from(Some(first))?
            }
            _ => self.expr()?,
        };
        self.close(Kind::RBracket)?;
        self.expect(Kind::RBracket)?;
        self.expect(Kind::LParen)?;
        let args = self.args(Kind::RParen)?;
        self.close(Kind::RParen)?;
        Ok(Call {
            pos,
            mode,
            kind: CallKind::Pointer {
                func: Box::new(func),
                args,
            },
        })
    }

    fn pointer_expr(&mut self, phantom: bool) -> Done<Expr>
    {
        let pos = self.pos()?;
        let call = self.pointer(Mode::Normal, pos, phantom)?;
        self.node(pos, E::Call(call))
    }

    fn postfix(&mut self, mut e: Expr, ctx: Ctx) -> Done<Expr>
    {
        if self.front.measured
        {
            return match e.is_object()
            {
                true => self.chain(e),
                false => Ok(e),
            };
        }
        loop
        {
            if !e.is_object()
            {
                return Ok(e);
            }
            match self.kind(0)?
            {
                Kind::Dot =>
                {
                    self.bump()?;
                    match self.kind(0)?
                    {
                        Kind::Name =>
                        {
                            let field = self.ident()?;
                            e = self.node(e.pos, E::Field(Box::new(e), field))?;
                        }
                        Kind::Size if ctx == Ctx::Expr =>
                        {
                            self.bump()?;
                            return self.node(e.pos, E::Size(Box::new(e)));
                        }
                        _ =>
                        {
                            return Err(match ctx
                            {
                                Ctx::Expr => self.unexpected(&[Kind::Size, Kind::Name]),
                                Ctx::Strict => self.unexpected(&[Kind::Name]),
                            });
                        }
                    }
                }
                Kind::LBracket => e = self.bracket_run(Bottom::Subscript(e), false)?,
                Kind::Name | Kind::Size | Kind::Path | Kind::Thread | Kind::ChildThread | Kind::Call =>
                {
                    let call = self.call_head()?;
                    e = self.method(e, call)?;
                }
                _ => return Ok(e),
            }
        }
    }

    fn method(&mut self, obj: Expr, call: Call) -> Done<Expr>
    {
        if obj.pos.line != call.pos.line
        {
            return Err(Fault::at(call.pos, "missing ';' ?"));
        }
        let at = match self.front.measured
        {
            true => call.pos,
            false => obj.pos,
        };
        self.node(at, E::Method(Box::new(obj), call))
    }

    fn call_starts(&mut self) -> Done<bool>
    {
        Ok(match self.kind(0)?
        {
            Kind::Thread | Kind::ChildThread | Kind::Call => true,
            Kind::Name => matches!(self.kind(1)?, Kind::LParen | Kind::DoubleColon),
            Kind::Path => self.kind(1)? == Kind::DoubleColon,
            _ => false,
        })
    }

    fn steps(&mut self, base: &Expr) -> Done<bool>
    {
        Ok(match self.kind(0)?
        {
            Kind::LBracket | Kind::Dot => true,
            _ => self.call_starts()? && self.pos()?.line == base.pos.line,
        })
    }

    fn chain(&mut self, mut e: Expr) -> Done<Expr>
    {
        let mut first = true;
        loop
        {
            let at = self.pos()?;
            match self.kind(0)?
            {
                Kind::LBracket if self.kind(1)? == Kind::LBracket && at.line == e.pos.line =>
                {
                    let call = self.pointer(Mode::Normal, at, false)?;
                    e = self.method(e, call)?;
                }
                Kind::LBracket =>
                {
                    if first && matches!(e.kind, E::Anim | E::Level)
                    {
                        let name = match e.kind
                        {
                            E::Anim => "anim",
                            _ => "level",
                        };
                        return Err(Fault::at(at, format!("expected '.' after '{name}'")));
                    }
                    self.bump()?;
                    let key = self.expr()?;
                    self.expect(Kind::RBracket)?;
                    e = self.node(at, E::Array(Box::new(e), Box::new(key)))?;
                }
                Kind::Dot =>
                {
                    if first && matches!(e.kind, E::Game)
                    {
                        return Err(Fault::at(at, "expected '[' after 'game'"));
                    }
                    self.bump()?;
                    e = match self.kind(0)?
                    {
                        Kind::Size =>
                        {
                            self.bump()?;
                            self.node(at, E::Size(Box::new(e)))?
                        }
                        Kind::Name =>
                        {
                            let field = self.ident()?;
                            self.node(at, E::Field(Box::new(e), field))?
                        }
                        Kind::Wait =>
                        {
                            let tok = self.bump()?;
                            let field = Name {
                                pos: tok.span.begin,
                                value: "wait".to_string(),
                            };
                            self.node(at, E::Field(Box::new(e), field))?
                        }
                        _ => return Err(self.main_says("expected identifier, got '{}'")),
                    };
                }
                _ if self.call_starts()? && at.line == e.pos.line =>
                {
                    let call = self.call_head()?;
                    e = self.method(e, call)?;
                }
                _ => return Ok(e),
            }
            first = false;
        }
    }

    fn bracket_run(&mut self, bottom: Bottom, phantom: bool) -> Done<Expr>
    {
        self.enter(1)?;
        let mut open: Vec<Pos> = Vec::new();
        while self.kind(0)? == Kind::LBracket
        {
            open.push(self.bump()?.span.begin);
            if open.len() as u32 > DEPTH
            {
                let pos = self.pos()?;
                return Err(Fault::at(pos, "nested too deeply"));
            }
        }
        let mut bottom = Some(bottom);
        let mut pending: Option<Expr> = None;
        let out = loop
        {
            let n = open.len();
            let subscript = n == 1 && matches!(bottom, Some(Bottom::Subscript(_)));
            let w = match pending.take()
            {
                Some(p) => self.expr_from(Some(p))?,
                None => match self.kind(0)?
                {
                    Kind::RBracket if !subscript =>
                    {
                        self.bump()?;
                        let at = open.pop().unwrap_or_default();
                        let e = self.node(at, E::EmptyArray)?;
                        if open.is_empty()
                        {
                            break e;
                        }
                        pending = Some(e);
                        continue;
                    }
                    Kind::Comma if !subscript && !self.front.measured =>
                    {
                        self.bump()?;
                        let first = self.expr()?;
                        let at = open.pop().unwrap_or_default();
                        let e = self.array_rest(at, first)?;
                        if open.is_empty()
                        {
                            break e;
                        }
                        pending = Some(e);
                        continue;
                    }
                    _ => self.expr()?,
                },
            };

            if self.kind(0)? == Kind::RBracket && (n >= 2 || phantom)
            {
                if n < 2
                {
                    return Err(self.unexpected(&[]));
                }
                let at = open[n - 2];
                open.truncate(n - 2);
                self.bump()?;
                self.expect(Kind::RBracket)?;
                self.expect(Kind::LParen)?;
                let args = self.args(Kind::RParen)?;
                self.close(Kind::RParen)?;
                let call = Call {
                    pos: at,
                    mode: Mode::Normal,
                    kind: CallKind::Pointer { func: Box::new(w), args },
                };
                if open.is_empty()
                {
                    break match bottom.take()
                    {
                        Some(Bottom::Subscript(obj)) => self.method(obj, call)?,
                        _ => self.node(at, E::Call(call))?,
                    };
                }
                pending = Some(self.node(at, E::Call(call))?);
                continue;
            }

            let at = open.pop().unwrap_or_default();
            if open.is_empty()
                && let Some(Bottom::Subscript(obj)) = bottom.take()
            {
                self.close(Kind::RBracket)?;
                break self.node(obj.pos, E::Array(Box::new(obj), Box::new(w)))?;
            }
            let e = self.array_rest(at, w)?;
            if open.is_empty()
            {
                break e;
            }
            pending = Some(e);
        };
        self.leave(1);
        Ok(out)
    }

    fn array_rest(&mut self, pos: Pos, first: Expr) -> Done<Expr>
    {
        let mut list = vec![first];
        while self.kind(0)? == Kind::Comma
        {
            self.bump()?;
            list.push(self.expr()?);
        }
        self.close(Kind::RBracket)?;
        self.node(pos, E::AddArray(list))
    }

    fn args(&mut self, close: Kind) -> Done<Vec<Expr>>
    {
        match self.kind(0)? == close
        {
            true => Ok(Vec::new()),
            false => self.args_some(),
        }
    }

    fn args_some(&mut self) -> Done<Vec<Expr>>
    {
        if self.kind(0)? == Kind::Comma && !self.front.measured
        {
            self.bump()?;
        }
        let mut list = vec![self.expr()?];
        while self.kind(0)? == Kind::Comma
        {
            self.bump()?;
            list.push(self.expr()?);
        }
        Ok(list)
    }
}

fn regroup(block: Block) -> Done<Block>
{
    let mut body = Block {
        pos: block.pos,
        list: Vec::new(),
    };
    let mut curr: Option<Stmt> = None;
    for entry in block.list
    {
        match entry.kind
        {
            S::Case { .. } | S::Default { .. } =>
            {
                if let Some(done) = curr.take()
                {
                    body.list.push(done);
                }
                curr = Some(entry);
            }
            _ => match &mut curr
            {
                Some(Stmt {
                    kind: S::Case { body, .. } | S::Default { body },
                    ..
                }) => body.list.push(entry),
                _ => return Err(Fault::at(entry.pos, "missing case statement")),
            },
        }
    }
    if let Some(done) = curr
    {
        body.list.push(done);
    }
    Ok(body)
}

#[cfg(test)]
mod tests
{
    use super::*;

    const FRONT: Front = Front
    {
        dev: true,
        waitframe: true,
        boolfuncs: true,
        foreach: false,
        dev2: false,
        measured: false,
    };

    fn none(_: &str) -> Option<String>
    {
        None
    }

    fn program(text: &str) -> Program
    {
        match parse("t.gsc", text, FRONT, &none, false).0
        {
            Ok(p) => p,
            Err(f) => panic!("{text:?}: {} at {:?}", f.said, f.pos),
        }
    }

    fn fails(text: &str) -> (u32, u32, String)
    {
        match parse("t.gsc", text, FRONT, &none, false).0
        {
            Ok(_) => panic!("{text:?} parsed"),
            Err(f) =>
            {
                let pos = f.pos.unwrap_or_default();
                (pos.line, pos.col, f.said)
            }
        }
    }

    fn body(text: &str) -> Vec<Stmt>
    {
        let mut p = program(&format!("f()\n{{\n{text}\n}}\n"));
        match p.decls.pop()
        {
            Some(Decl::Function(f)) => f.body.list,
            _ => panic!("no function"),
        }
    }

    fn only_expr(text: &str) -> Expr
    {
        match body(&format!("x = {text};")).pop().map(|s| s.kind)
        {
            Some(S::Expr(Expr {
                kind: E::Assign(_, _, rhs),
                ..
            })) => *rhs,
            _ => panic!("no assignment"),
        }
    }

    #[test]
    fn precedence_matches_bison()
    {
        let e = only_expr("a + b * c");
        assert!(matches!(e.kind, E::Binary(Bin::Add, _, ref r) if matches!(r.kind, E::Binary(Bin::Mul, ..))));
        let e = only_expr("!a + b");
        assert!(matches!(e.kind, E::Binary(Bin::Add, ref l, _) if matches!(l.kind, E::Not(_))));
        let e = only_expr("a || b ? c : d ? e : f");
        match e.kind
        {
            E::Ternary(t, _, f) =>
            {
                assert!(matches!(t.kind, E::Binary(Bin::Or, ..)));
                assert!(matches!(f.kind, E::Ternary(..)));
            }
            _ => panic!("no ternary"),
        }
        assert!(matches!(only_expr("-1").kind, E::Integer(ref v) if v == "-1"));
        assert!(matches!(only_expr("-a.b").kind, E::Negate(ref v) if matches!(v.kind, E::Field(..))));
        assert!(matches!(only_expr("a - -2").kind, E::Binary(Bin::Sub, ..)));
    }

    #[test]
    fn brackets_read_as_bison_reads_them()
    {
        assert!(matches!(only_expr("[]").kind, E::EmptyArray));
        assert!(matches!(only_expr("[1, 2]").kind, E::AddArray(ref l) if l.len() == 2));
        assert!(matches!(
            only_expr("[[f]]()").kind,
            E::Call(Call {
                kind: CallKind::Pointer { .. },
                ..
            })
        ));
        assert!(matches!(only_expr("[[1, 2]]").kind, E::AddArray(ref l) if matches!(l[0].kind, E::AddArray(_))));
        assert!(matches!(only_expr("[[[f]]()]").kind, E::AddArray(ref l) if matches!(l[0].kind, E::Call(_))));
        assert!(matches!(only_expr("[, a]").kind, E::AddArray(ref l) if l.len() == 1));
        assert!(matches!(only_expr("a[[b]](1)").kind, E::Method(..)));
        assert!(matches!(only_expr("a[b[0]]").kind, E::Array(..)));
        assert_eq!(fails("f()\n{\nx = [[a]];\n}").2, "syntax error, unexpected ;, expecting (");
    }

    #[test]
    fn statements()
    {
        let list = body(
            "self endon(\"death\");\nself waittill(\"x\", a, b);\nlevel notify(\"y\", 1);\nwait 0.05;\nwaitframe();\n\
             foreach (k, v in a) {}\nfor (i = 0; i < 3; i++) {}\nswitch (a) { case 1: case \"b\": break; default: break; }\n\
             [a, b] = f();\nthread g(1);\nself thread g();\n[[h]]();\nx.y[1] += 2;\n++i;\n/# x = 1; #/",
        );
        assert_eq!(list.len(), 15);
        assert!(matches!(list[5].kind, S::Foreach { use_key: true, .. }));
        match &list[7].kind
        {
            S::Switch { body, .. } => assert_eq!(body.list.len(), 3),
            _ => panic!("no switch"),
        }
        assert!(matches!(list[8].kind, S::Expr(Expr { kind: E::Assign(_, ref l, _), .. }) if matches!(l.kind, E::Tuple { .. })));
        assert!(matches!(list[14].kind, S::Dev(_, 1)));
    }

    #[test]
    fn temporaries_are_named_when_bison_reduces()
    {
        let list = body("foreach (a in b) { foreach (c in d) {} }\n[x, y] = z;");
        match &list[0].kind
        {
            S::Foreach { array, body, .. } =>
            {
                assert_eq!(array.identifier(), Some("_temp_3"));
                match &body.kind
                {
                    S::Comp(b) => assert!(matches!(&b.list[0].kind, S::Foreach { array, .. } if array.identifier() == Some("_temp_1"))),
                    _ => panic!(),
                }
            }
            _ => panic!(),
        }
    }

    #[test]
    fn errors_carry_bison_words_and_places()
    {
        assert_eq!(fails("f()\n{\n    x = ;\n}"), (3, 9, "syntax error, unexpected ;".to_string()));
        assert_eq!(
            fails("f(\n"),
            (
                2,
                1,
                "syntax error, unexpected end of file, expecting size or ) or , or identifier".to_string()
            )
        );
        assert_eq!(
            fails("f()\n{\n    if x\n}"),
            (3, 8, "syntax error, unexpected identifier, expecting (".to_string())
        );
        assert_eq!(fails("f()\n{\n    foo()\n    bar();\n}"), (4, 5, "missing ';' ?".to_string()));
        assert_eq!(fails("f()\n{\n    x = 1\n}"), (4, 1, "syntax error, unexpected }".to_string()));
        assert_eq!(fails("f()\n{\n    a;\n    b c;\n}").2, "syntax error, unexpected ;");
        assert_eq!(
            fails("f()\n{\n    a.size = 1;\n}").2,
            "syntax error, unexpected size, expecting identifier"
        );
        assert_eq!(fails("f()\n{\n    1;\n}").2, "syntax error, unexpected integer");
        assert_eq!(fails("f()\n{\n    if (1);\n}").2, "syntax error, unexpected ;");
        assert_eq!(fails("f()\n{\n    x = -foo();\n}").2, "syntax error, unexpected ;");
        assert_eq!(
            fails("f()\n{\n    switch (a)\n    {\n        x = 1;\n    case 1:\n    }\n}"),
            (5, 9, "missing case statement".to_string())
        );
    }

    #[test]
    fn deep_input_is_refused_not_overflowed()
    {
        let worker = std::thread::Builder::new().stack_size(crate::STACK).spawn(|| {
            let deep = format!("f()\n{{\nx = {}1{};\n}}", "(".repeat(5000), ")".repeat(5000));
            assert!(fails(&deep).2.contains("nested too deeply"));
            let long = format!("f()\n{{\nx = 1{};\n}}", " + 1".repeat(5000));
            assert!(fails(&long).2.contains("nested too deeply"));
            let blocks = format!("f()\n{}\n{}", "{".repeat(5000), "}".repeat(5000));
            assert!(fails(&blocks).2.contains("nested too deeply"));
        });
        worker.unwrap().join().unwrap();
    }
}
