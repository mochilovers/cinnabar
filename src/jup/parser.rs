use super::ast::*;
use super::lexer::{Said, T, Token, said};

const DEPTH: usize = 1200;
const HEIGHT: u32 = 4096;

struct Miss
{
    at: usize,
    said: Said,
}

type P<T> = Result<T, Miss>;

pub struct Parser<'a>
{
    toks: &'a [Token],
    at: usize,
    depth: usize,
    tall: std::cell::Cell<Option<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape
{
    Call,
    CallExp,
    Const,
    Paren,
    Ident,
    LValue,
}

fn is_number(kind: T) -> bool
{
    matches!(kind, T::Int10 | T::Int16 | T::Int8 | T::Int2 | T::Ident)
}

fn is_assign(kind: T) -> bool
{
    use T::*;
    matches!(
        kind,
        Assign
            | PlusAssign
            | MinusAssign
            | DivAssign
            | MulAssign
            | ModAssign
            | AndAssign
            | OrAssign
            | XorAssign
            | ShlAssign
            | ShrAssign
            | TildeAssign
    )
}

fn is_modifier(kind: T) -> bool
{
    matches!(kind, T::Thread | T::ChildThread | T::ThreadEndOn | T::BuiltinKw)
}

fn op_level(kind: T) -> Option<usize>
{
    use T::*;
    Some(match kind
    {
        Coalesce => 0,
        OrOr => 1,
        AndAnd => 2,
        Pipe => 3,
        Caret => 4,
        Amp => 5,
        NotEq | EqEq | NotEqEq | EqEqEq => 6,
        Gt | GtEq | LtEqEq | GtEqEq => 7,
        Lt | LtEq => 8,
        Shl | Shr => 9,
        Plus | Minus => 10,
        Star | Slash | Percent => 11,
        _ => return None,
    })
}

pub fn parse(toks: &[Token]) -> Result<Program, Said>
{
    let mut p = Parser {
        toks,
        at: 0,
        depth: 0,
        tall: std::cell::Cell::new(None),
    };
    p.program().map_err(|m| m.said)
}

impl<'a> Parser<'a>
{
    fn tok(&self, k: usize) -> &'a Token
    {
        let last = self.toks.len() - 1;
        &self.toks[(self.at + k).min(last)]
    }

    fn kind(&self, k: usize) -> T
    {
        self.tok(k).kind
    }

    fn pos(&self) -> crate::fault::Pos
    {
        self.tok(0).pos()
    }

    fn miss(&self, words: String) -> Miss
    {
        let t = self.tok(0);
        Miss {
            at: self.at,
            said: said(t.line as usize, t.col as usize + 1, words),
        }
    }

    fn mismatched(&self, expecting: &str) -> Miss
    {
        self.miss(format!("mismatched input '{}' expecting {expecting}", self.tok(0).text))
    }

    fn no_viable(&self) -> Miss
    {
        self.miss(format!("no viable alternative at input '{}'", self.tok(0).text))
    }

    fn eat(&mut self, kind: T) -> bool
    {
        match self.kind(0) == kind
        {
            true =>
            {
                self.at += 1;
                true
            }
            false => false,
        }
    }

    fn expect(&mut self, kind: T, shown: &str) -> P<&'a Token>
    {
        match self.kind(0) == kind
        {
            true =>
            {
                self.at += 1;
                Ok(&self.toks[self.at - 1])
            }
            false => Err(self.mismatched(&format!("'{shown}'"))),
        }
    }

    fn ident(&mut self) -> P<&'a Token>
    {
        match self.kind(0)
        {
            T::Ident =>
            {
                self.at += 1;
                Ok(&self.toks[self.at - 1])
            }
            _ => Err(self.mismatched("IDENTIFIER")),
        }
    }

    fn enter(&mut self) -> P<()>
    {
        self.depth += 1;
        match self.depth > DEPTH
        {
            true => Err(self.miss("nested too deeply".to_string())),
            false => Ok(()),
        }
    }

    fn leave(&mut self)
    {
        self.depth -= 1;
    }

    fn expr(&self, start: usize, kind: E) -> Expr
    {
        let height = kind.inner_height() + 1;
        if height > HEIGHT && self.tall.get().is_none()
        {
            self.tall.set(Some(start));
        }
        Expr {
            pos: self.toks[start].pos(),
            span: (start as u32, self.at as u32),
            height,
            kind: Box::new(kind),
        }
    }

    fn program(&mut self) -> P<Program>
    {
        let mut items = Vec::new();
        loop
        {
            let pos = self.pos();
            let item = match self.kind(0)
            {
                T::Eof => break,
                T::DevOpen =>
                {
                    self.at += 1;
                    Item::DevOpen(pos)
                }
                T::DevClose =>
                {
                    self.at += 1;
                    Item::DevClose(pos)
                }
                T::Include | T::Using =>
                {
                    self.at += 1;
                    let path = self.name_or_path()?;
                    self.expect(T::Semi, ";")?;
                    Item::Include { pos, path }
                }
                T::UsingAnimtree =>
                {
                    self.at += 1;
                    self.expect(T::LParen, "(")?;
                    let tree_pos = self.pos();
                    let tree = self.expect(T::Str, "STRING")?.text.to_string();
                    self.expect(T::RParen, ")")?;
                    self.expect(T::Semi, ";")?;
                    Item::UsingAnimtree { pos, tree, tree_pos }
                }
                T::Precache =>
                {
                    self.at += 1;
                    self.expect(T::LParen, "(")?;
                    self.expect(T::Str, "STRING")?;
                    self.expect(T::Comma, ",")?;
                    self.expect(T::Str, "STRING")?;
                    self.expect(T::RParen, ")")?;
                    self.expect(T::Semi, ";")?;
                    Item::Precache { pos }
                }
                T::Namespace =>
                {
                    self.at += 1;
                    let name = self.ident()?.text.to_string();
                    self.expect(T::Semi, ";")?;
                    Item::Namespace { pos, name }
                }
                T::File =>
                {
                    self.at += 1;
                    let name = self.name_or_path()?;
                    self.expect(T::Semi, ";")?;
                    Item::FileNamespace { pos, name }
                }
                T::Constexpr | T::Define =>
                {
                    self.at += 1;
                    let name = self.ident()?.text.to_string();
                    self.expect(T::Assign, "=")?;
                    let value = self.expression()?;
                    self.expect(T::Semi, ";")?;
                    Item::Constexpr { pos, name, value }
                }
                T::StaticAssert =>
                {
                    self.at += 1;
                    self.expect(T::LParen, "(")?;
                    let condition = self.expression()?;
                    let message = match self.eat(T::Comma)
                    {
                        true => Some(self.expect(T::Str, "STRING")?.text.to_string()),
                        false => None,
                    };
                    self.expect(T::RParen, ")")?;
                    self.expect(T::Semi, ";")?;
                    Item::StaticAssert { pos, condition, message }
                }
                T::Class => Item::Class(self.class_def()?),
                T::Function | T::Private | T::Autoexec | T::EventHandler | T::Detour | T::Ident | T::LParen =>
                {
                    Item::Function(self.function()?)
                }
                _ =>
                {
                    return Err(self.miss(format!(
                        "extraneous input '{}' expecting a function or a directive",
                        self.tok(0).text
                    )));
                }
            };
            items.push(item);
        }
        Ok(Program { items })
    }

    fn name_or_path(&mut self) -> P<String>
    {
        match self.kind(0)
        {
            T::Ident | T::Path =>
            {
                self.at += 1;
                Ok(self.toks[self.at - 1].text.to_string())
            }
            _ => Err(self.mismatched("{IDENTIFIER, PATH}")),
        }
    }

    fn class_def(&mut self) -> P<ClassDef>
    {
        let pos = self.pos();
        self.at += 1;
        let name = self.ident()?.text.to_string();
        let mut parents = false;
        if self.eat(T::Colon)
        {
            parents = true;
            self.ident()?;
            while self.eat(T::Comma)
            {
                self.ident()?;
            }
        }
        let open = self.pos();
        self.expect(T::LBrace, "{")?;
        let mut vars = Vec::new();
        loop
        {
            match self.kind(0)
            {
                T::Var =>
                {
                    self.at += 1;
                    self.ident()?;
                    if self.eat(T::Assign)
                    {
                        self.expression()?;
                    }
                    self.expect(T::Semi, ";")?;
                    vars.push(self.pos());
                }
                T::RBrace | T::Eof => break,
                _ =>
                {
                    self.function()?;
                }
            }
        }
        self.expect(T::RBrace, "}")?;
        Ok(ClassDef {
            pos,
            name,
            parents,
            open,
            vars,
        })
    }

    fn number(&mut self) -> P<Expr>
    {
        let start = self.at;
        let t = self.tok(0);
        let kind = match t.kind
        {
            T::Ident => E::Ident {
                name: t.text.to_string(),
                lvalue: false,
            },
            k if is_number(k) => E::Int
            {
                kind: k,
                text: t.text.to_string(),
            },
            _ => return Err(self.mismatched("a number")),
        };
        self.at += 1;
        Ok(self.expr(start, kind))
    }

    fn function(&mut self) -> P<Function>
    {
        self.enter()?;
        let pos = self.pos();
        let mut mods = Vec::new();
        if self.eat(T::Function)
        {
            mods.push(Modifier::Function);
        }
        if self.eat(T::Private)
        {
            mods.push(Modifier::Private);
        }
        if self.eat(T::Autoexec)
        {
            let ordered = self.kind(0) == T::LParen
                && is_number(self.kind(1))
                && self.kind(2) == T::RParen
                && matches!(self.kind(3), T::EventHandler | T::Detour | T::Ident | T::LParen);
            let order = match ordered
            {
                true =>
                {
                    self.at += 1;
                    let n = self.number()?;
                    self.at += 1;
                    Some(n)
                }
                false => None,
            };
            mods.push(Modifier::Autoexec { order });
        }
        if self.kind(0) == T::EventHandler
        {
            let at = self.pos();
            self.at += 1;
            self.expect(T::LBracket, "[")?;
            let event = self.ident()?.text.to_string();
            self.expect(T::RBracket, "]")?;
            mods.push(Modifier::EventHandler { pos: at, event });
        }
        if self.eat(T::Detour)
        {
            self.ident()?;
            if self.eat(T::Lt)
            {
                self.expect(T::Path, "PATH")?;
                self.expect(T::Gt, ">")?;
                self.expect(T::Scope, "::")?;
                self.ident()?;
            }
            mods.push(Modifier::Detour);
        }
        let name = match self.kind(0)
        {
            T::Ident =>
            {
                let t = self.tok(0);
                self.at += 1;
                Some((t.text.to_string(), t.pos()))
            }
            _ => None,
        };
        self.expect(T::LParen, "(")?;
        let mut params = Vec::new();
        if self.kind(0) != T::RParen
        {
            loop
            {
                params.push(self.param()?);
                if !self.eat(T::Comma)
                {
                    break;
                }
            }
        }
        self.expect(T::RParen, ")")?;
        self.eat(T::Arrow);
        let body = self.block()?;
        self.leave();
        Ok(Function {
            pos,
            mods,
            name,
            params,
            body,
        })
    }

    fn param(&mut self) -> P<Param>
    {
        let pos = self.pos();
        if self.eat(T::Ellipsis)
        {
            return Ok(Param::Vararg { pos });
        }
        let modifier = match self.kind(0)
        {
            T::Star | T::Amp =>
            {
                self.at += 1;
                Some(self.toks[self.at - 1].kind)
            }
            _ => None,
        };
        let t = self.ident()?;
        let default = match self.eat(T::Assign)
        {
            true => Some(self.expression()?),
            false => None,
        };
        Ok(Param::Plain {
            pos,
            modifier,
            name: t.text.to_string(),
            name_pos: t.pos(),
            default,
        })
    }

    fn block(&mut self) -> P<Block>
    {
        let pos = self.pos();
        self.expect(T::LBrace, "{")?;
        let mut stmts = Vec::new();
        while !matches!(self.kind(0), T::RBrace | T::Eof)
        {
            stmts.push(self.statement()?);
        }
        let end = self.pos();
        self.expect(T::RBrace, "}")?;
        Ok(Block { pos, stmts, end })
    }

    fn statement(&mut self) -> P<Stmt>
    {
        self.enter()?;
        let pos = self.pos();
        let label = match self.kind(0) == T::Ident && self.kind(1) == T::Colon
        {
            true =>
            {
                let name = self.tok(0).text.to_string();
                self.at += 2;
                Some(name)
            }
            false => None,
        };
        let kind = match self.kind(0)
        {
            T::LBrace => self.brace_statement()?,
            T::DevOpen =>
            {
                let open = self.pos();
                self.at += 1;
                let mut stmts = Vec::new();
                while !matches!(self.kind(0), T::DevClose | T::Eof)
                {
                    stmts.push(self.statement()?);
                }
                let end = self.pos();
                self.expect(T::DevClose, "#/")?;
                StmtKind::Dev(Block { pos: open, stmts, end })
            }
            T::For =>
            {
                self.at += 1;
                self.expect(T::LParen, "(")?;
                let init = self.optional_expression(T::Semi)?;
                self.expect(T::Semi, ";")?;
                let cond = self.optional_expression(T::Semi)?;
                self.expect(T::Semi, ";")?;
                let step = self.optional_expression(T::RParen)?;
                let close = self.pos();
                self.expect(T::RParen, ")")?;
                let body = Box::new(self.statement()?);
                StmtKind::For {
                    init,
                    cond,
                    step,
                    body,
                    close,
                }
            }
            T::While =>
            {
                self.at += 1;
                self.expect(T::LParen, "(")?;
                let cond = self.expression()?;
                self.expect(T::RParen, ")")?;
                StmtKind::While {
                    cond,
                    body: Box::new(self.statement()?),
                }
            }
            T::Foreach =>
            {
                self.at += 1;
                self.expect(T::LParen, "(")?;
                let first = self.ident()?.text.to_string();
                let (key, value) = match self.eat(T::Comma)
                {
                    true => (Some(first), self.ident()?.text.to_string()),
                    false => (None, first),
                };
                self.expect(T::In, "in")?;
                let array = self.expression()?;
                self.expect(T::RParen, ")")?;
                StmtKind::Foreach {
                    key,
                    value,
                    array,
                    body: Box::new(self.statement()?),
                }
            }
            T::If =>
            {
                self.at += 1;
                self.expect(T::LParen, "(")?;
                let cond = self.expression()?;
                self.expect(T::RParen, ")")?;
                let then = Box::new(self.statement()?);
                let otherwise = match self.kind(0)
                {
                    T::Else =>
                    {
                        let at = self.pos();
                        self.at += 1;
                        Some((at, Box::new(self.statement()?)))
                    }
                    _ => None,
                };
                StmtKind::If { cond, then, otherwise }
            }
            T::Switch => self.switch()?,
            _ => StmtKind::Inst(self.inst()?),
        };
        self.leave();
        Ok(Stmt { pos, label, kind })
    }

    fn optional_expression(&mut self, end: T) -> P<Option<Expr>>
    {
        match self.kind(0) == end
        {
            true => Ok(None),
            false => Ok(Some(self.expression()?)),
        }
    }

    fn brace_statement(&mut self) -> P<StmtKind>
    {
        let (save, depth) = (self.at, self.depth);
        match self.block()
        {
            Ok(block) if self.kind(0) != T::Semi => Ok(StmtKind::Block(block)),
            Ok(block) =>
            {
                let after = self.at;
                self.at = save;
                match self.inst()
                {
                    Ok(inst) => Ok(StmtKind::Inst(inst)),
                    Err(_) =>
                    {
                        self.at = after;
                        self.depth = depth;
                        Ok(StmtKind::Block(block))
                    }
                }
            }
            Err(missed) =>
            {
                self.at = save;
                self.depth = depth;
                match self.inst()
                {
                    Ok(inst) => Ok(StmtKind::Inst(inst)),
                    Err(other) if other.at > missed.at => Err(other),
                    Err(_) => Err(missed),
                }
            }
        }
    }

    fn switch(&mut self) -> P<StmtKind>
    {
        self.at += 1;
        self.expect(T::LParen, "(")?;
        let value = self.expression()?;
        self.expect(T::RParen, ")")?;
        self.expect(T::LBrace, "{")?;
        let mut cases = Vec::new();
        loop
        {
            let pos = self.pos();
            let value = match self.kind(0)
            {
                T::Case =>
                {
                    self.at += 1;
                    Some(self.const_expr()?)
                }
                T::Default =>
                {
                    self.at += 1;
                    None
                }
                _ => break,
            };
            self.expect(T::Colon, ":")?;
            let body = self.pos();
            let mut stmts = Vec::new();
            while !matches!(self.kind(0), T::Case | T::Default | T::RBrace | T::Eof)
            {
                stmts.push(self.statement()?);
            }
            cases.push(Case { pos, value, stmts, body });
        }
        if cases.is_empty()
        {
            return Err(self.mismatched("{'case', 'default'}"));
        }
        let close = self.pos();
        self.expect(T::RBrace, "}")?;
        Ok(StmtKind::Switch { value, cases, close })
    }

    fn unpack_ahead(&self) -> bool
    {
        let mut k = 1;
        loop
        {
            if self.kind(k) != T::Ident
            {
                return false;
            }
            k += 1;
            match self.kind(k)
            {
                T::Comma => k += 1,
                T::RBracket => return self.kind(k + 1) == T::Assign,
                _ => return false,
            }
        }
    }

    fn inst(&mut self) -> P<Inst>
    {
        let inst = match self.kind(0)
        {
            T::Builtin =>
            {
                let t = self.tok(0);
                self.at += 1;
                let arg = match self.kind(0)
                {
                    T::Semi => None,
                    T::Ident if self.kind(1) == T::Semi =>
                    {
                        let n = self.tok(0);
                        self.at += 1;
                        Some(OpArg::Ident(n.text.to_string(), n.pos()))
                    }
                    _ => Some(OpArg::Expr(self.expression()?)),
                };
                Inst::Operator {
                    word: t.text.to_string(),
                    pos: t.pos(),
                    arg,
                }
            }
            T::Do =>
            {
                self.at += 1;
                let body = Box::new(self.statement()?);
                self.expect(T::While, "while")?;
                self.expect(T::LParen, "(")?;
                let cond = self.expression()?;
                self.expect(T::RParen, ")")?;
                Inst::DoWhile { body, cond }
            }
            T::NopLower | T::NopUpper =>
            {
                self.at += 1;
                let count = match self.eat(T::LParen)
                {
                    true =>
                    {
                        let n = self.number()?;
                        self.expect(T::RParen, ")")?;
                        Some(n)
                    }
                    false => None,
                };
                Inst::Nop { count }
            }
            T::DevOpCamel | T::DevOpLower | T::DevOpTitle =>
            {
                self.at += 1;
                self.expect(T::LParen, "(")?;
                let value = self.number()?;
                self.expect(T::RParen, ")")?;
                Inst::DevOp { value }
            }
            T::LBracket if self.unpack_ahead() =>
            {
                self.at += 1;
                let mut names = Vec::new();
                loop
                {
                    let t = self.ident()?;
                    names.push((t.text.to_string(), t.pos()));
                    if !self.eat(T::Comma)
                    {
                        break;
                    }
                }
                self.expect(T::RBracket, "]")?;
                self.expect(T::Assign, "=")?;
                Inst::Unpack {
                    names,
                    value: self.expression()?,
                }
            }
            _ => Inst::Expr(self.expression()?),
        };
        self.expect(T::Semi, ";")?;
        Ok(inst)
    }

    fn expression(&mut self) -> P<Expr>
    {
        self.enter()?;
        let start = self.at;
        let e = self.binary(0)?;
        let out = if is_assign(self.kind(0))
        {
            if !e.is_left_value()
            {
                return Err(self.miss(format!("mismatched input '{}' expecting ';'", self.tok(0).text)));
            }
            let op = self.kind(0);
            self.at += 1;
            let target = left(e);
            let value = self.expression()?;
            self.expr(start, E::Set { op, target, value })
        }
        else if self.eat(T::Question)
        {
            let a = self.expression()?;
            self.expect(T::Colon, ":")?;
            let b = self.expression()?;
            self.expr(start, E::Ternary(e, a, b))
        }
        else
        {
            e
        };
        if let Some(at) = self.tall.get()
        {
            let t = &self.toks[at];
            return Err(Miss {
                at,
                said: said(t.line as usize, t.col as usize + 1, "expression nested too deeply"),
            });
        }
        self.leave();
        Ok(out)
    }

    fn binary(&mut self, min: usize) -> P<Expr>
    {
        let start = self.at;
        let mut left = self.unary()?;
        while let Some(level) = op_level(self.kind(0)).filter(|&l| l >= min)
        {
            let op = self.kind(0);
            self.at += 1;
            let right = self.binary(level + 1)?;
            left = self.expr(start, E::Binary { op, left, right });
        }
        Ok(left)
    }

    fn unary(&mut self) -> P<Expr>
    {
        let start = self.at;
        match self.kind(0)
        {
            T::Bang | T::Tilde =>
            {
                let op = self.kind(0);
                self.at += 1;
                self.enter()?;
                let operand = self.postfix()?;
                self.leave();
                return Ok(self.expr(start, E::Unary { op, operand }));
            }
            T::PlusPlus | T::MinusMinus =>
            {
                let op = self.kind(0);
                self.at += 1;
                let target = self.postfix()?;
                if !target.is_left_value()
                {
                    return Err(self.no_viable());
                }
                return Ok(self.expr(start, E::PreInc { op, target: left(target) }));
            }
            _ => {}
        }
        let e = self.postfix()?;
        match self.kind(0)
        {
            T::PlusPlus | T::MinusMinus if e.is_left_value() =>
            {
                let op = self.kind(0);
                self.at += 1;
                Ok(self.expr(start, E::PostInc { op, target: left(e) }))
            }
            T::Is =>
            {
                self.at += 1;
                let not = self.eat(T::Not);
                let type_name = match self.kind(0)
                {
                    T::Ident | T::Bool | T::Function | T::Undefined => self.tok(0).text.to_string(),
                    _ => return Err(self.mismatched("a type")),
                };
                self.at += 1;
                Ok(self.expr(start, E::Is { value: e, not, type_name }))
            }
            _ => Ok(e),
        }
    }

    fn call_ahead(&self) -> bool
    {
        match self.kind(0)
        {
            k if is_modifier(k) => true,
            T::Ident => matches!(self.kind(1), T::LParen | T::Scope),
            T::Path => self.kind(1) == T::Scope,
            _ => false,
        }
    }

    fn postfix(&mut self) -> P<Expr>
    {
        let start = self.at;
        let (mut e, mut shape) = self.primary()?;
        loop
        {
            if shape == Shape::CallExp
            {
                break;
            }
            match self.kind(0)
            {
                T::Dot | T::QuestionDot =>
                {
                    let safe = self.kind(0) == T::QuestionDot;
                    self.at += 1;
                    let field = match self.kind(0)
                    {
                        T::Ident =>
                        {
                            let t = self.tok(0);
                            self.at += 1;
                            Field::Name(t.text.to_string(), t.pos())
                        }
                        T::LParen =>
                        {
                            self.at += 1;
                            let inner = self.expression()?;
                            self.expect(T::RParen, ")")?;
                            Field::Expr(inner)
                        }
                        _ => return Err(self.mismatched("{'(', IDENTIFIER}")),
                    };
                    e = self.expr(
                        start,
                        E::Field {
                            object: left(e),
                            field,
                            safe,
                        },
                    );
                    shape = Shape::LValue;
                }
                T::LBracket =>
                {
                    if self.kind(1) == T::LBracket
                        && let Some(call) = self.pointer_call(Some(e.clone()), start)?
                    {
                        e = call;
                        shape = match shape
                        {
                            Shape::LValue => Shape::CallExp,
                            _ => Shape::Call,
                        };
                        continue;
                    }
                    self.at += 1;
                    let index = self.expression()?;
                    self.expect(T::RBracket, "]")?;
                    e = self.expr(start, E::Index { object: left(e), index });
                    shape = Shape::LValue;
                }
                _ if self.call_ahead() =>
                {
                    shape = match shape
                    {
                        Shape::LValue => Shape::CallExp,
                        _ => Shape::Call,
                    };
                    e = self.call(Some(e), start)?;
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn pointer_call(&mut self, caller: Option<Expr>, start: usize) -> P<Option<Expr>>
    {
        let (save, depth) = (self.at, self.depth);
        let probe = (|| -> P<bool> {
            self.at += 2;
            self.expression()?;
            self.expect(T::RBracket, "]")?;
            self.expect(T::RBracket, "]")?;
            Ok(matches!(self.kind(0), T::LParen | T::ClassArrow))
        })();
        self.at = save;
        self.depth = depth;
        match probe
        {
            Ok(true) => Ok(Some(self.call(caller, start)?)),
            _ => Ok(None),
        }
    }

    fn call(&mut self, caller: Option<Expr>, start: usize) -> P<Expr>
    {
        let modifier = match is_modifier(self.kind(0))
        {
            true =>
            {
                let t = self.tok(0);
                self.at += 1;
                Some((t.kind, t.pos()))
            }
            false => None,
        };
        let target_pos = self.pos();
        let target = match self.kind(0)
        {
            T::LBracket if self.kind(1) == T::LBracket =>
            {
                self.at += 2;
                let inner = self.expression()?;
                self.expect(T::RBracket, "]")?;
                self.expect(T::RBracket, "]")?;
                match self.eat(T::ClassArrow)
                {
                    true => Target::ClassPointer(inner, self.ident()?.text.to_string()),
                    false => Target::Pointer(inner),
                }
            }
            T::Ident | T::Path if self.kind(1) == T::Scope =>
            {
                let ns = self.tok(0);
                self.at += 2;
                let name = self.ident()?;
                Target::Name {
                    ns: Some((ns.text.to_string(), ns.kind == T::Path)),
                    name: name.text.to_string(),
                }
            }
            T::Ident =>
            {
                let name = self.tok(0);
                self.at += 1;
                Target::Name {
                    ns: None,
                    name: name.text.to_string(),
                }
            }
            _ => return Err(self.mismatched("{'[', IDENTIFIER, PATH}")),
        };
        self.expect(T::LParen, "(")?;
        let args_pos = self.pos();
        let mut args = Vec::new();
        if self.kind(0) != T::RParen
        {
            loop
            {
                args.push(self.expression()?);
                if !self.eat(T::Comma)
                {
                    break;
                }
            }
        }
        self.expect(T::RParen, ")")?;
        Ok(self.expr(
            start,
            E::Call(Call {
                caller,
                modifier,
                target,
                target_pos,
                args,
                args_pos,
            }),
        ))
    }

    fn lambda_ahead(&self, open: usize) -> bool
    {
        let mut depth = 0usize;
        let mut k = open;
        while k < self.toks.len()
        {
            match self.toks[k].kind
            {
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace =>
                {
                    depth = depth.saturating_sub(1);
                    if depth == 0
                    {
                        return matches!(self.toks.get(k + 1).map(|t| t.kind), Some(T::LBrace | T::Arrow));
                    }
                }
                T::Eof | T::Semi => return false,
                _ => {}
            }
            k += 1;
        }
        false
    }

    fn primary(&mut self) -> P<(Expr, Shape)>
    {
        let start = self.at;
        match self.kind(0)
        {
            k if is_modifier(k) => Ok((self.call(None, start)?, Shape::Call)),
            T::Ident => match self.kind(1)
            {
                T::LParen if self.lambda_ahead(self.at + 1) => Ok((self.lambda()?, Shape::Const)),
                T::LParen | T::Scope => Ok((self.call(None, start)?, Shape::Call)),
                _ =>
                {
                    let name = self.tok(0).text.to_string();
                    self.at += 1;
                    Ok((self.expr(start, E::Ident { name, lvalue: false }), Shape::Ident))
                }
            },
            T::Path => Ok((self.call(None, start)?, Shape::Call)),
            T::LBracket =>
            {
                if self.kind(1) == T::LBracket
                    && let Some(call) = self.pointer_call(None, start)?
                {
                    return Ok((call, Shape::Call));
                }
                Ok((self.array()?, Shape::Const))
            }
            T::LParen if self.lambda_ahead(self.at) => Ok((self.lambda()?, Shape::Const)),
            T::LParen =>
            {
                self.at += 1;
                let first = self.expression()?;
                match self.kind(0)
                {
                    T::Comma =>
                    {
                        self.at += 1;
                        let y = self.expression()?;
                        self.expect(T::Comma, ",")?;
                        let z = self.expression()?;
                        self.expect(T::RParen, ")")?;
                        Ok((self.expr(start, E::Vector(first, y, z)), Shape::Const))
                    }
                    _ =>
                    {
                        self.expect(T::RParen, ")")?;
                        Ok((self.expr(start, E::Paren(first)), Shape::Paren))
                    }
                }
            }
            _ => Ok((self.constant()?, Shape::Const)),
        }
    }

    fn constant(&mut self) -> P<Expr>
    {
        let start = self.at;
        let t = self.tok(0);
        let kind = match t.kind
        {
            T::Function | T::Private | T::Autoexec | T::EventHandler | T::Detour => return self.lambda(),
            T::LBrace => return self.structure(),
            T::Int10 | T::Int16 | T::Int8 | T::Int2 => E::Int {
                kind: t.kind,
                text: t.text.to_string(),
            },
            T::Float => E::Float(t.text.to_string()),
            T::Bool => E::Bool(&*t.text == "true"),
            T::Undefined => E::Undefined,
            T::Str => E::Str(t.text.to_string()),
            T::IStr => E::IStr(t.text.to_string()),
            T::HashStr => E::HashStr(t.text.to_string()),
            T::ScrHash => E::ScrHash(t.text.to_string()),
            T::AnimTree => E::AnimTree(t.text.to_string()),
            T::New =>
            {
                self.at += 1;
                let name = self.ident()?.text.to_string();
                self.expect(T::LParen, "(")?;
                let mut args = 0;
                if self.kind(0) != T::RParen
                {
                    loop
                    {
                        self.expression()?;
                        args += 1;
                        if !self.eat(T::Comma)
                        {
                            break;
                        }
                    }
                }
                self.expect(T::RParen, ")")?;
                return Ok(self.expr(start, E::ClassInit { name, args }));
            }
            T::Amp => return self.function_ref(),
            T::ConstexprKw =>
            {
                self.at += 1;
                self.expect(T::LParen, "(")?;
                let value = self.expression()?;
                self.expect(T::RParen, ")")?;
                return Ok(self.expr(start, E::Constexpr(value)));
            }
            T::At =>
            {
                self.at += 1;
                if self.eat(T::LBracket)
                {
                    self.ident()?;
                    self.expect(T::Comma, ",")?;
                    self.ident()?;
                    self.expect(T::RBracket, "]")?;
                    return Ok(self.expr(start, E::DataRef));
                }
                self.ident()?;
                self.expect(T::Lt, "<")?;
                self.expect(T::Path, "PATH")?;
                self.expect(T::Gt, ">")?;
                self.expect(T::Scope, "::")?;
                self.ident()?;
                return Ok(self.expr(start, E::LazyRef));
            }
            T::Percent =>
            {
                self.at += 1;
                let first = self.ident()?.text.to_string();
                let kind = match self.eat(T::Scope)
                {
                    true => E::AnimRef {
                        tree: Some(first),
                        anim: self.ident()?.text.to_string(),
                    },
                    false => E::AnimRef { tree: None, anim: first },
                };
                return Ok(self.expr(start, kind));
            }
            _ => return Err(self.no_viable()),
        };
        self.at += 1;
        Ok(self.expr(start, kind))
    }

    fn const_expr(&mut self) -> P<Expr>
    {
        let start = self.at;
        match self.kind(0)
        {
            T::Ident if self.kind(1) == T::LParen && self.lambda_ahead(self.at + 1) => self.lambda(),
            T::Ident =>
            {
                let name = self.tok(0).text.to_string();
                self.at += 1;
                Ok(self.expr(start, E::Ident { name, lvalue: false }))
            }
            T::LParen if self.lambda_ahead(self.at) => self.lambda(),
            T::LParen =>
            {
                self.at += 1;
                let x = self.expression()?;
                self.expect(T::Comma, ",")?;
                let y = self.expression()?;
                self.expect(T::Comma, ",")?;
                let z = self.expression()?;
                self.expect(T::RParen, ")")?;
                Ok(self.expr(start, E::Vector(x, y, z)))
            }
            T::LBracket => self.array(),
            _ => self.constant(),
        }
    }

    fn lambda(&mut self) -> P<Expr>
    {
        let start = self.at;
        let f = self.function()?;
        Ok(self.expr(start, E::Lambda(f)))
    }

    fn array(&mut self) -> P<Expr>
    {
        let start = self.at;
        self.expect(T::LBracket, "[")?;
        let mut entries = Vec::new();
        if self.kind(0) != T::RBracket
        {
            loop
            {
                let a = self.expression()?;
                match self.eat(T::Colon)
                {
                    true => entries.push((Some(a), self.expression()?)),
                    false => entries.push((None, a)),
                }
                if !self.eat(T::Comma) || self.kind(0) == T::RBracket
                {
                    break;
                }
            }
        }
        self.expect(T::RBracket, "]")?;
        Ok(self.expr(start, E::Array(entries)))
    }

    fn structure(&mut self) -> P<Expr>
    {
        let start = self.at;
        self.expect(T::LBrace, "{")?;
        let mut entries = Vec::new();
        if self.kind(0) != T::RBrace
        {
            loop
            {
                let key = self.expression()?;
                self.expect(T::Colon, ":")?;
                entries.push((key, self.expression()?));
                if !self.eat(T::Comma) || self.kind(0) == T::RBrace
                {
                    break;
                }
            }
        }
        self.expect(T::RBrace, "}")?;
        Ok(self.expr(start, E::Struct(entries)))
    }

    fn function_ref(&mut self) -> P<Expr>
    {
        let start = self.at;
        self.at += 1;
        if self.kind(0) == T::Ident && self.kind(1) == T::Scope && self.kind(2) == T::Ident
        {
            let ns = self.tok(0).text.to_string();
            let name = self.tok(2).text.to_string();
            self.at += 3;
            return Ok(self.expr(start, E::FuncRef { ns: Some(ns), name }));
        }
        if self.kind(0) == T::Ident && !matches!(self.kind(1), T::Dot | T::QuestionDot | T::LBracket)
        {
            let name = self.tok(0).text.to_string();
            self.at += 1;
            return Ok(self.expr(start, E::FuncRef { ns: None, name }));
        }
        let target = self.postfix()?;
        if !matches!(*target.kind, E::Field { .. } | E::Index { .. })
        {
            return Err(self.no_viable());
        }
        Ok(self.expr(start, E::VarRef(target)))
    }
}

fn left(mut e: Expr) -> Expr
{
    if let E::Ident { lvalue, .. } = e.kind.as_mut()
    {
        *lvalue = true;
    }
    e
}

#[cfg(test)]
mod tests
{
    use super::super::lexer::lex;
    use super::*;

    fn first_fn(text: &str) -> Function
    {
        let lexed = lex(text);
        let program = parse(&lexed.tokens).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        match program.items.into_iter().next()
        {
            Some(Item::Function(f)) => f,
            other => panic!("{other:?}"),
        }
    }

    fn body_expr(text: &str) -> E
    {
        let f = first_fn(&format!("f() {{ {text}; }}"));
        match f.body.stmts.into_iter().next().map(|s| s.kind)
        {
            Some(StmtKind::Inst(Inst::Expr(e))) => *e.kind,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn names_are_constants_until_they_take_a_suffix()
    {
        assert!(matches!(body_expr("x"), E::Ident { lvalue: false, .. }));
        match body_expr("x = y")
        {
            E::Set { target, value, .. } =>
            {
                assert!(matches!(*target.kind, E::Ident { lvalue: true, .. }));
                assert!(matches!(*value.kind, E::Ident { lvalue: false, .. }));
            }
            other => panic!("{other:?}"),
        }
        match body_expr("a.b[0] = 1")
        {
            E::Set { target, .. } => match *target.kind
            {
                E::Index { object, .. } => match *object.kind
                {
                    E::Field { object, .. } => assert!(matches!(*object.kind, E::Ident { lvalue: true, .. })),
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn calls_take_the_shapes_antlr_gives()
    {
        assert!(matches!(
            body_expr("self thread foo(1, 2)"),
            E::Call(Call {
                caller: Some(_),
                modifier: Some(_),
                ..
            })
        ));
        assert!(matches!(
            body_expr("[[ f ]](1)"),
            E::Call(Call {
                target: Target::Pointer(_),
                ..
            })
        ));
        assert!(matches!(body_expr("x = [[ f ]]"), E::Set { .. }));
        assert!(matches!(
            body_expr("scripts\\mp\\utility::foo()"),
            E::Call(Call {
                target: Target::Name { ns: Some((_, true)), .. },
                ..
            })
        ));
        let lexed = lex("f() { self.x foo().y = 1; }");
        assert!(parse(&lexed.tokens).is_err());
    }

    #[test]
    fn less_binds_tighter_than_greater()
    {
        match body_expr("a > b < c")
        {
            E::Binary { op: T::Gt, right, .. } => assert!(matches!(*right.kind, E::Binary { op: T::Lt, .. })),
            other => panic!("{other:?}"),
        }
        match body_expr("a < b > c")
        {
            E::Binary { op: T::Gt, left, .. } => assert!(matches!(*left.kind, E::Binary { op: T::Lt, .. })),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn autoexec_takes_an_order_only_before_a_name()
    {
        let f = first_fn("autoexec (3) main() {}");
        assert!(matches!(&f.mods[0], Modifier::Autoexec { order: Some(_) }));
        let f = first_fn("autoexec (x) {}");
        assert!(matches!(&f.mods[0], Modifier::Autoexec { order: None }));
        assert_eq!(f.params.len(), 1);
    }

    #[test]
    fn syntax_errors_sit_on_their_token()
    {
        let lexed = lex("f()\n{\n    x = a -1;\n}\n");
        let e = parse(&lexed.tokens).unwrap_err();
        assert_eq!((e.pos.line, e.pos.col), (3, 11));
        let lexed = lex("f() { ; }");
        assert!(parse(&lexed.tokens).is_err());
        let lexed = lex("f() { {}; }");
        assert!(parse(&lexed.tokens).is_ok());
    }
}
