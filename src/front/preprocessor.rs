use std::collections::VecDeque;
use std::rc::Rc;

use crate::fault::{Done, Fault, Files, Pos, Span};
use crate::front::lexer::Lexer;
use crate::front::token::{Kind, Spacing, Token};
use crate::{FxMap, FxSet};

const EXPANSION: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Directive
{
    If,
    IfDef,
    IfNDef,
    Elif,
    ElifDef,
    ElifNDef,
    Else,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape
{
    Plain,
    Builtin,
    Object,
    Function,
}

#[derive(Clone)]
struct Define
{
    shape: Shape,
    args: Vec<Token>,
    body: Vec<Token>,
}

pub type Headers<'a> = &'a dyn Fn(&str) -> Option<String>;

pub struct Preprocessor<'a>
{
    lexers: Vec<Lexer>,
    indents: Vec<(Directive, bool)>,
    includes: Vec<String>,
    defines: FxMap<String, Define>,
    reject: FxSet<String>,
    has_user_defines: bool,
    tokens: VecDeque<Token>,
    expr: Vec<Token>,
    curr_expr: usize,
    expand: u32,
    skip: u32,
    stamp_cache: Option<(String, String)>,
    dev: bool,
    dev2: bool,
    measured: bool,
    headers: Headers<'a>,
    lenient: bool,
    spent: usize,
    pub files: Files,
}

impl<'a> Preprocessor<'a>
{
    pub fn with_dev2(mut self, dev2: bool) -> Preprocessor<'a>
    {
        self.dev2 = dev2;
        self.lexers = std::mem::take(&mut self.lexers)
            .into_iter()
            .map(|lexer| lexer.with_dev2(dev2))
            .collect();
        self
    }

    pub fn with_measured(mut self, measured: bool) -> Preprocessor<'a>
    {
        self.measured = measured;
        self.lexers = std::mem::take(&mut self.lexers)
            .into_iter()
            .map(|lexer| lexer.with_measured(measured))
            .collect();
        self
    }

    pub fn new(name: &str, source: &str, dev: bool, headers: Headers<'a>, lenient: bool) -> Preprocessor<'a>
    {
        let mut defines = FxMap::default();
        for name in ["__FILE__", "__LINE__", "__DATE__", "__TIME__"]
        {
            defines.insert(
                name.to_string(),
                Define {
                    shape: Shape::Builtin,
                    args: Vec::new(),
                    body: Vec::new(),
                },
            );
        }
        Preprocessor {
            lexers: vec![Lexer::new(Rc::from(source.as_bytes()), 0, dev)],
            indents: Vec::new(),
            includes: Vec::new(),
            defines,
            reject: FxSet::default(),
            has_user_defines: false,
            tokens: VecDeque::new(),
            expr: Vec::new(),
            curr_expr: 0,
            expand: 0,
            skip: 0,
            stamp_cache: None,
            dev,
            dev2: false,
            measured: false,
            headers,
            lenient,
            spent: 0,
            files: Files::new(name),
        }
    }

    pub fn process(&mut self) -> Done<Token>
    {
        loop
        {
            let tok = self.next_token()?;
            match tok.kind
            {
                Kind::MacroBegin =>
                {
                    self.reject.insert(tok.data);
                    self.expand += 1;
                    continue;
                }
                Kind::MacroEnd =>
                {
                    self.reject.remove(&tok.data);
                    self.expand = self.expand.saturating_sub(1);
                    continue;
                }
                Kind::Sharp =>
                {
                    let first = matches!(tok.space, Spacing::Null | Spacing::Empty);
                    match self.expand == 0 && first
                    {
                        true => self.read_directive(&tok)?,
                        false => self.read_hashtoken(&tok)?,
                    }
                    continue;
                }
                _ => {}
            }
            if self.skip > 0
            {
                continue;
            }
            if tok.kind == Kind::Name
                && (self.has_user_defines || tok.data.starts_with("__"))
                && let Some(def) = self.defines.get(&tok.data)
                && (self.expand == 0 || !self.reject.contains(&tok.data))
            {
                let def = def.clone();
                self.expand_define(&tok, &def)?;
                continue;
            }
            if tok.kind == Kind::Newline
            {
                continue;
            }
            return Ok(tok);
        }
    }

    pub fn push_header(&mut self, file: &str, site: Pos) -> Done<()>
    {
        let name = format!("{file}.gsh");
        let fail = |said: String| Fault::at(site, format!("parsing header file '{file}': {said}"));
        if self.includes.contains(&name)
        {
            let last = self.includes.last().cloned().unwrap_or_default();
            return Err(fail(format!("recursive header inclusion {name} at {last}")));
        }
        let text = match (self.headers)(&name)
        {
            Some(text) => text,
            None if self.lenient => return Ok(()),
            None => return Err(fail(format!("couldn't open gsh file '{name}'"))),
        };
        let index = self.files.add(&name, Some(site));
        self.includes.push(name);
        self.lexers.push(
            Lexer::new(Rc::from(text.as_bytes()), index, self.dev)
                .with_dev2(self.dev2)
                .with_measured(self.measured),
        );
        Ok(())
    }

    pub fn ban_header(&self, pos: Pos) -> Done<()>
    {
        match self.lexers.len() > 1
        {
            true => Err(Fault::at(pos, "not allowed inside a gsh file")),
            false => Ok(()),
        }
    }

    fn pop_header(&mut self)
    {
        if self.lexers.len() > 1
        {
            self.lexers.pop();
            self.includes.pop();
        }
    }

    fn skip_line(&mut self) -> Done<()>
    {
        let mut tok = self.read_token()?;
        while tok.kind != Kind::Newline
        {
            if tok.kind == Kind::Eos
            {
                return Ok(());
            }
            tok = self.read_token()?;
        }
        Ok(())
    }

    fn next_token(&mut self) -> Done<Token>
    {
        match self.tokens.pop_front()
        {
            Some(tok) => Ok(tok),
            None => self.read_token(),
        }
    }

    fn read_token(&mut self) -> Done<Token>
    {
        loop
        {
            let Some(lexer) = self.lexers.last_mut()
            else
            {
                return Err(Fault::bare("no lexer"));
            };
            let tok = lexer.lex()?;
            if tok.kind == Kind::Eos
            {
                if !self.indents.is_empty()
                {
                    self.skip = 0;
                    return Err(Fault::at(tok.span.begin, "missing #endif"));
                }
                if self.lexers.len() > 1
                {
                    self.pop_header();
                    continue;
                }
            }
            return Ok(tok);
        }
    }

    fn expect(&self, tok: &Token, kind: Kind) -> Done<()>
    {
        match tok.kind == kind
        {
            true => Ok(()),
            false => Err(Fault::at(
                tok.span.begin,
                format!("expected {} found {}", kind.name(), tok.kind.name()),
            )),
        }
    }

    fn read_directive(&mut self, hash: &Token) -> Done<()>
    {
        let next = self.read_token()?;
        if next.kind == Kind::Newline
        {
            return Ok(());
        }
        self.expect(&next, Kind::Name)?;
        match next.data.as_str()
        {
            "if" => self.directive_if(),
            "ifdef" => self.directive_ifdef(Directive::IfDef, false),
            "ifndef" => self.directive_ifdef(Directive::IfNDef, true),
            "elif" => self.directive_elif(&next),
            "elifdef" => self.directive_elifdef(&next, Directive::ElifDef, false),
            "elifndef" => self.directive_elifdef(&next, Directive::ElifNDef, true),
            "else" => self.directive_else(&next),
            "endif" => self.directive_endif(&next),
            "define" => self.directive_define(),
            "undef" => self.directive_undef(&next),
            "pragma" => Err(Fault::at(next.span.begin, "#pragma directive not supported")),
            "warning" => Err(Fault::at(next.span.begin, "#warning directive not supported")),
            "error" => Err(Fault::at(next.span.begin, "#error directive not supported")),
            "line" => Err(Fault::at(next.span.begin, "#line directive not supported")),
            "include" => self.directive_marker(hash, &next, Kind::Include),
            "inline" => self.directive_marker(hash, &next, Kind::Inline),
            "using_animtree" => self.directive_marker(hash, &next, Kind::UsingTree),
            _ => Err(Fault::at(
                next.span.begin,
                format!("invalid preprocessing directive '{}'", next.data),
            )),
        }
    }

    fn open(&mut self, kind: Directive, skip: bool)
    {
        self.indents.push((kind, skip));
        self.skip += skip as u32;
    }

    fn close(&mut self, tok: &Token, said: &str) -> Done<(Directive, bool)>
    {
        let Some(dir) = self.indents.pop()
        else
        {
            return Err(Fault::at(tok.span.begin, said.to_string()));
        };
        self.skip = self.skip.saturating_sub(dir.1 as u32);
        Ok(dir)
    }

    fn directive_if(&mut self) -> Done<()>
    {
        let skip = !self.evaluate()?;
        self.open(Directive::If, skip);
        Ok(())
    }

    fn defined_line(&mut self) -> Done<bool>
    {
        let tok = self.read_token()?;
        self.expect(&tok, Kind::Name)?;
        let next = self.read_token()?;
        self.expect(&next, Kind::Newline)?;
        Ok(self.defines.contains_key(&tok.data))
    }

    fn directive_ifdef(&mut self, kind: Directive, negate: bool) -> Done<()>
    {
        let mut skip = false;
        match self.skip > 0
        {
            true => self.skip_line()?,
            false => skip = self.defined_line()? == negate,
        }
        self.open(kind, skip);
        Ok(())
    }

    fn directive_elif(&mut self, tok: &Token) -> Done<()>
    {
        let dir = self.close(tok, "#elif without #if")?;
        if dir.0 == Directive::Else
        {
            return Err(Fault::at(tok.span.begin, "#elif after #else"));
        }
        let skip = !self.evaluate()?;
        self.open(Directive::Elif, skip);
        Ok(())
    }

    fn directive_elifdef(&mut self, tok: &Token, kind: Directive, negate: bool) -> Done<()>
    {
        let dir = self.close(tok, "#elifdef without #if")?;
        if dir.0 == Directive::Else
        {
            return Err(Fault::at(tok.span.begin, "#elifdef after #else"));
        }
        let mut skip = false;
        match self.skip > 0
        {
            true => self.skip_line()?,
            false => skip = self.defined_line()? == negate,
        }
        self.open(kind, skip);
        Ok(())
    }

    fn directive_else(&mut self, tok: &Token) -> Done<()>
    {
        let next = self.read_token()?;
        self.expect(&next, Kind::Newline)?;
        let dir = self.close(tok, "#else without #if")?;
        if dir.0 == Directive::Else
        {
            return Err(Fault::at(tok.span.begin, "#else after #else"));
        }
        self.open(Directive::Else, !dir.1);
        Ok(())
    }

    fn directive_endif(&mut self, tok: &Token) -> Done<()>
    {
        let next = self.read_token()?;
        self.expect(&next, Kind::Newline)?;
        self.close(tok, "#endif without #if")?;
        Ok(())
    }

    fn directive_define(&mut self) -> Done<()>
    {
        if self.skip > 0
        {
            return self.skip_line();
        }
        let mut next = self.read_token()?;
        self.expect(&next, Kind::Name)?;
        let name = std::mem::take(&mut next.data);
        if self.defines.contains_key(&name)
        {
            return Err(Fault::at(next.span.begin, "macro redefinition"));
        }
        next = self.read_token()?;
        if next.kind == Kind::Newline
        {
            self.has_user_defines = true;
            self.defines.insert(
                name,
                Define {
                    shape: Shape::Plain,
                    args: Vec::new(),
                    body: Vec::new(),
                },
            );
            return Ok(());
        }
        if next.kind == Kind::LParen && next.space == Spacing::None
        {
            return self.define_function(name);
        }
        if next.space != Spacing::Back
        {
            return Err(Fault::at(next.span.begin, "invalid macro definition"));
        }
        let mut body = vec![next];
        loop
        {
            let tok = self.read_token()?;
            match tok.kind
            {
                Kind::Newline => break,
                Kind::Eos =>
                {
                    return Err(Fault::at(
                        tok.span.begin,
                        format!("expected {} found {}", Kind::Newline.name(), Kind::Eos.name()),
                    ));
                }
                _ => body.push(tok),
            }
        }
        self.has_user_defines = true;
        self.defines.insert(
            name,
            Define {
                shape: Shape::Object,
                args: Vec::new(),
                body,
            },
        );
        Ok(())
    }

    fn define_function(&mut self, name: String) -> Done<()>
    {
        let mut params: Vec<Token> = Vec::new();
        let mut last_comma = true;
        loop
        {
            let next = self.read_token()?;
            match next.kind
            {
                Kind::RParen =>
                {
                    if last_comma && !params.is_empty()
                    {
                        return Err(Fault::at(next.span.begin, "misplaced comma in macro param list"));
                    }
                    break;
                }
                Kind::Name =>
                {
                    if !last_comma
                    {
                        return Err(Fault::at(next.span.begin, "misplaced name in macro param list"));
                    }
                    if params.iter().any(|p| p.data == next.data)
                    {
                        return Err(Fault::at(next.span.begin, "duplicate macro parameter name"));
                    }
                    params.push(next);
                    last_comma = false;
                }
                Kind::Ellipsis => return Err(Fault::at(next.span.begin, "variadic macros not supported")),
                Kind::Comma =>
                {
                    if last_comma
                    {
                        return Err(Fault::at(next.span.begin, "misplaced comma in macro param list"));
                    }
                    last_comma = true;
                }
                _ => return Err(Fault::at(next.span.begin, "unexpected token in macro param list")),
            }
        }

        let mut body: Vec<Token> = Vec::new();
        let mut last_sharp = false;
        let mut next = self.read_token()?;
        while next.kind != Kind::Newline
        {
            if next.kind == Kind::Eos
            {
                return Err(Fault::at(
                    next.span.begin,
                    format!("expected {} found {}", Kind::Newline.name(), Kind::Eos.name()),
                ));
            }
            match next.kind
            {
                Kind::Name =>
                {
                    if params.iter().any(|p| p.data == next.data)
                    {
                        if last_sharp && let Some(back) = body.last_mut()
                        {
                            back.kind = Kind::Stringize;
                        }
                        next.kind = Kind::MacroArg;
                        body.push(next);
                    }
                    else
                    {
                        if last_sharp
                        {
                            return Err(Fault::at(next.span.begin, "'#' is not followed by a macro parameter"));
                        }
                        body.push(next);
                    }
                }
                Kind::Sharp =>
                {
                    if !last_sharp
                    {
                        last_sharp = true;
                        body.push(next);
                    }
                    else if next.space == Spacing::None
                    {
                        if let Some(back) = body.last_mut()
                        {
                            back.kind = Kind::Paste;
                        }
                    }
                    else
                    {
                        return Err(Fault::at(next.span.begin, "'#' is not followed by a macro parameter"));
                    }
                }
                _ => body.push(next),
            }
            if body.last().is_some_and(|t| t.kind != Kind::Sharp)
            {
                last_sharp = false;
            }
            next = self.read_token()?;
        }

        if let (Some(front), Some(back)) = (body.first(), body.last())
        {
            if front.kind == Kind::Paste
            {
                return Err(Fault::at(next.span.begin, "'##' cannot appear at start of macro expansion"));
            }
            if back.kind == Kind::Paste
            {
                return Err(Fault::at(next.span.begin, "'##' cannot appear at end of macro expansion"));
            }
            if back.kind == Kind::Sharp
            {
                return Err(Fault::at(next.span.begin, "'#' is not followed by a macro parameter"));
            }
        }

        self.has_user_defines = true;
        self.defines.insert(
            name,
            Define {
                shape: Shape::Function,
                args: params,
                body,
            },
        );
        Ok(())
    }

    fn directive_undef(&mut self, tok: &Token) -> Done<()>
    {
        if self.skip > 0
        {
            return self.skip_line();
        }
        let next = self.read_token()?;
        self.expect(&next, Kind::Name)?;
        let after = self.read_token()?;
        self.expect(&after, Kind::Newline)?;
        if let Some(def) = self.defines.get(&next.data)
        {
            if def.shape == Shape::Builtin
            {
                return Err(Fault::at(tok.span.begin, "can't undefine builtin macro"));
            }
            self.defines.remove(&next.data);
        }
        Ok(())
    }

    fn directive_marker(&mut self, hash: &Token, name: &Token, kind: Kind) -> Done<()>
    {
        if self.skip > 0
        {
            return Ok(());
        }
        let span = Span {
            begin: hash.span.begin,
            end: name.span.end,
        };
        self.tokens.push_front(Token::new(kind, Spacing::None, span));
        Ok(())
    }

    fn read_hashtoken(&mut self, hash: &Token) -> Done<()>
    {
        if self.skip > 0
        {
            return Ok(());
        }
        let next = self.read_token()?;
        if next.kind == Kind::Name && next.data == "animtree" && next.space == Spacing::None
        {
            let span = Span {
                begin: hash.span.begin,
                end: next.span.end,
            };
            self.tokens.push_front(Token::new(Kind::Animtree, Spacing::None, span));
            return Ok(());
        }
        self.tokens.push_front(next);
        self.tokens.push_front(Token::new(Kind::Hash, hash.space, hash.span));
        Ok(())
    }

    fn spend(&mut self, count: usize, at: Pos) -> Done<()>
    {
        self.spent += count;
        match self.spent > EXPANSION
        {
            true => Err(Fault::at(at, "macro expansion too large")),
            false => Ok(()),
        }
    }

    fn expand_define(&mut self, tok: &Token, def: &Define) -> Done<()>
    {
        match def.shape
        {
            Shape::Plain => Ok(()),
            Shape::Builtin =>
            {
                let data = match tok.data.as_str()
                {
                    "__FILE__" => self.files.name(tok.span.begin.file).to_string(),
                    "__LINE__" => tok.span.begin.line.to_string(),
                    "__DATE__" => self.stamp_cache.get_or_insert_with(stamp).0.clone(),
                    _ => self.stamp_cache.get_or_insert_with(stamp).1.clone(),
                };
                self.tokens.push_front(Token::with(Kind::Str, tok.space, tok.span, data));
                Ok(())
            }
            Shape::Object =>
            {
                self.spend(def.body.len(), tok.span.begin)?;
                self.wrap(tok, def.body.clone());
                Ok(())
            }
            Shape::Function =>
            {
                let next = self.next_token()?;
                if next.kind != Kind::LParen
                {
                    self.tokens.push_front(next);
                    self.wrap(tok, vec![tok.clone()]);
                    return Ok(());
                }
                let args = self.expand_params(tok, def)?;
                let mut out: Vec<Token> = Vec::with_capacity(def.body.len());
                let mut i = 0;
                while i < def.body.len()
                {
                    let part = &def.body[i];
                    match part.kind
                    {
                        Kind::MacroArg =>
                        {
                            if let Some(n) = def.args.iter().position(|a| a.data == part.data)
                            {
                                out.extend(args.get(n).into_iter().flatten().cloned());
                            }
                        }
                        Kind::Stringize =>
                        {
                            let name = def.body.get(i + 1).map(|t| t.data.clone()).unwrap_or_default();
                            let mut text = String::new();
                            if let Some(n) = def.args.iter().position(|a| a.data == name)
                            {
                                for (idx, t) in args.get(n).into_iter().flatten().enumerate()
                                {
                                    if idx != 0 && t.space == Spacing::Back
                                    {
                                        text.push(' ');
                                    }
                                    text.push_str(&t.spelling());
                                }
                            }
                            out.push(Token::with(Kind::Str, part.space, part.span, text));
                            i += 1;
                        }
                        Kind::Paste =>
                        {
                            let after = def.body.get(i + 1);
                            match (out.last_mut(), after)
                            {
                                (Some(back), Some(after)) if back.kind == Kind::Name && after.kind == Kind::Name =>
                                {
                                    back.data.push_str(&after.data);
                                }
                                _ => return Err(Fault::at(part.span.begin, "paste can only be applied to identifiers")),
                            }
                            i += 1;
                        }
                        _ => out.push(part.clone()),
                    }
                    i += 1;
                }
                self.spend(out.len(), tok.span.begin)?;
                self.wrap(tok, out);
                Ok(())
            }
        }
    }

    fn wrap(&mut self, tok: &Token, body: Vec<Token>)
    {
        self.tokens
            .push_front(Token::with(Kind::MacroEnd, tok.space, tok.span, tok.data.clone()));
        for t in body.into_iter().rev()
        {
            self.tokens.push_front(t);
        }
        self.tokens
            .push_front(Token::with(Kind::MacroBegin, tok.space, tok.span, tok.data.clone()));
    }

    fn expand_params(&mut self, tok: &Token, def: &Define) -> Done<Vec<Vec<Token>>>
    {
        let mut nest = 0usize;
        let mut args: Vec<Vec<Token>> = vec![Vec::new()];
        loop
        {
            let next = self.next_token()?;
            match next.kind
            {
                Kind::Eos => return Err(Fault::at(tok.span.begin, "unterminated function-like macro invocation")),
                Kind::LParen =>
                {
                    nest += 1;
                    args.last_mut().into_iter().for_each(|a| a.push(next.clone()));
                }
                Kind::RParen if nest == 0 => break,
                Kind::RParen =>
                {
                    nest -= 1;
                    args.last_mut().into_iter().for_each(|a| a.push(next.clone()));
                }
                Kind::Comma if nest == 0 => args.push(Vec::new()),
                _ => args.last_mut().into_iter().for_each(|a| a.push(next.clone())),
            }
            self.spend(1, tok.span.begin)?;
        }
        if def.args.is_empty() && args.len() == 1 && args[0].is_empty()
        {
            args.pop();
        }
        if args.len() < def.args.len()
        {
            return Err(Fault::at(
                tok.span.begin,
                "too few arguments provided to function-like macro invocation",
            ));
        }
        if args.len() > def.args.len()
        {
            return Err(Fault::at(
                tok.span.begin,
                "too many arguments provided to function-like macro invocation",
            ));
        }
        Ok(args)
    }

    fn evaluate(&mut self) -> Done<bool>
    {
        if self.skip > 0
        {
            self.skip_line()?;
            return Ok(false);
        }

        let mut tok = self.read_token()?;
        while tok.kind != Kind::Newline
        {
            if tok.kind == Kind::Eos
            {
                return Err(Fault::at(
                    tok.span.begin,
                    format!("expected {} found {}", Kind::Newline.name(), Kind::Eos.name()),
                ));
            }
            self.tokens.push_back(tok);
            tok = self.read_token()?;
        }
        self.tokens.push_back(tok);

        let mut last_def = false;
        let mut last_paren = false;
        let mut tok = self.next_token()?;
        while tok.kind != Kind::Newline
        {
            match tok.kind
            {
                Kind::Eos => return Err(Fault::at(tok.span.begin, "expected end of line in preprocessor expression")),
                Kind::MacroBegin =>
                {
                    self.reject.insert(tok.data.clone());
                    self.expand += 1;
                }
                Kind::MacroEnd =>
                {
                    self.reject.remove(&tok.data);
                    self.expand = self.expand.saturating_sub(1);
                }
                Kind::LParen if last_def && !last_paren =>
                {
                    last_paren = true;
                    self.expr.push(tok);
                }
                Kind::Name =>
                {
                    if tok.data == "defined"
                    {
                        last_def = true;
                        tok.kind = Kind::Defined;
                        self.expr.push(tok);
                    }
                    else if last_def
                    {
                        self.expr.push(tok);
                    }
                    else
                    {
                        last_def = false;
                        last_paren = false;
                        match self.defines.get(&tok.data)
                        {
                            Some(def) if self.expand == 0 || !self.reject.contains(&tok.data) =>
                            {
                                let def = def.clone();
                                self.expand_define(&tok, &def)?;
                            }
                            _ => self.expr.push(Token::new(Kind::False, tok.space, tok.span)),
                        }
                    }
                }
                _ =>
                {
                    last_def = false;
                    last_paren = false;
                    self.expr.push(tok);
                }
            }
            tok = self.next_token()?;
        }
        self.expr.push(tok);
        self.curr_expr = 0;

        let result = self.eval_expr();
        let result = match result
        {
            Ok(value) if self.eval_peek().kind != Kind::Newline =>
            {
                let _ = value;
                Err(Fault::at(
                    self.eval_peek().span.begin,
                    "expected end of line in preprocessor expression",
                ))
            }
            other => other,
        };
        self.expr.clear();
        result.map(|v| v != 0)
    }

    fn eval_peek(&self) -> &Token
    {
        let at = self.curr_expr.min(self.expr.len().saturating_sub(1));
        &self.expr[at]
    }

    fn eval_prev(&self) -> Token
    {
        let at = self.curr_expr.saturating_sub(1).min(self.expr.len().saturating_sub(1));
        self.expr[at].clone()
    }

    fn eval_atend(&self) -> bool
    {
        self.eval_peek().kind == Kind::Newline
    }

    fn eval_match(&mut self, kind: Kind) -> bool
    {
        if !self.eval_atend() && self.eval_peek().kind == kind
        {
            self.curr_expr += 1;
            return true;
        }
        false
    }

    fn eval_consume(&mut self, kind: Kind, said: &str) -> Done<()>
    {
        match self.eval_match(kind)
        {
            true => Ok(()),
            false => Err(Fault::at(self.eval_peek().span.begin, said.to_string())),
        }
    }

    fn eval_expr(&mut self) -> Done<i32>
    {
        let mut cond = self.eval_binary(0)?;
        while self.eval_match(Kind::QMark)
        {
            let lval = self.eval_expr()?;
            self.eval_consume(Kind::Colon, "expected ':' to match '?' ")?;
            let rval = self.eval_expr()?;
            cond = match cond != 0
            {
                true => lval,
                false => rval,
            };
        }
        Ok(cond)
    }

    fn eval_binary(&mut self, level: usize) -> Done<i32>
    {
        const LEVELS: [&[Kind]; 10] = [
            &[Kind::Or],
            &[Kind::And],
            &[Kind::BitOr],
            &[Kind::BitExOr],
            &[Kind::BitAnd],
            &[Kind::Eq, Kind::Ne],
            &[Kind::Gt, Kind::Ge, Kind::Lt, Kind::Le],
            &[Kind::Shl, Kind::Shr],
            &[Kind::Plus, Kind::Minus],
            &[Kind::Star, Kind::Div, Kind::Mod],
        ];
        if level == LEVELS.len()
        {
            return self.eval_unary(0);
        }
        let mut lval = self.eval_binary(level + 1)?;
        loop
        {
            let Some(oper) = LEVELS[level].iter().copied().find(|k| self.eval_match(*k))
            else
            {
                return Ok(lval);
            };
            let at = self.eval_prev().span.begin;
            let rval = self.eval_binary(level + 1)?;
            lval = match oper
            {
                Kind::Or => (lval != 0 || rval != 0) as i32,
                Kind::And => (lval != 0 && rval != 0) as i32,
                Kind::BitOr => lval | rval,
                Kind::BitExOr => lval ^ rval,
                Kind::BitAnd => lval & rval,
                Kind::Eq => (lval == rval) as i32,
                Kind::Ne => (lval != rval) as i32,
                Kind::Gt => (lval > rval) as i32,
                Kind::Ge => (lval >= rval) as i32,
                Kind::Lt => (lval < rval) as i32,
                Kind::Le => (lval <= rval) as i32,
                Kind::Shl => lval.wrapping_shl(rval as u32),
                Kind::Shr => lval.wrapping_shr(rval as u32),
                Kind::Plus => lval.wrapping_add(rval),
                Kind::Minus => lval.wrapping_sub(rval),
                Kind::Star => lval.wrapping_mul(rval),
                Kind::Div | Kind::Mod if rval == 0 => return Err(Fault::at(at, "division by 0")),
                Kind::Div => lval.wrapping_div(rval),
                _ => lval.wrapping_rem(rval),
            };
        }
    }

    fn eval_unary(&mut self, depth: usize) -> Done<i32>
    {
        if depth > 256
        {
            return Err(Fault::at(self.eval_peek().span.begin, "preprocessor expression too deep"));
        }
        for oper in [Kind::Bang, Kind::Tilde, Kind::Plus, Kind::Minus]
        {
            if self.eval_match(oper)
            {
                let rval = self.eval_unary(depth + 1)?;
                return Ok(match oper
                {
                    Kind::Bang => (rval == 0) as i32,
                    Kind::Tilde => !rval,
                    Kind::Plus => rval,
                    _ => rval.wrapping_neg(),
                });
            }
        }
        self.eval_primary()
    }

    fn eval_primary(&mut self) -> Done<i32>
    {
        if self.eval_match(Kind::True)
        {
            return Ok(1);
        }
        if self.eval_match(Kind::False)
        {
            return Ok(0);
        }
        if self.eval_match(Kind::Flt)
        {
            let tok = self.eval_prev();
            return match stof(&tok.data)
            {
                Some(v) => Ok(v as i32),
                None => Err(Fault::at(tok.span.begin, "float literal out of range")),
            };
        }
        if self.eval_match(Kind::Int)
        {
            let tok = self.eval_prev();
            return tok
                .data
                .parse::<i32>()
                .map_err(|_| Fault::at(tok.span.begin, "integer literal out of range"));
        }
        if self.eval_match(Kind::LParen)
        {
            let val = self.eval_expr()?;
            self.eval_consume(Kind::RParen, "expect ')' after expression.")?;
            return Ok(val);
        }
        if self.eval_match(Kind::Defined)
        {
            if self.eval_match(Kind::Name) || self.eval_match(Kind::LParen)
            {
                let val = self.eval_prev();
                if val.kind == Kind::Name
                {
                    return Ok(self.defines.contains_key(&val.data) as i32);
                }
                if self.eval_match(Kind::Name)
                {
                    let val = self.eval_prev();
                    self.eval_consume(Kind::RParen, "expect ')' after defined( identifier.")?;
                    return Ok(self.defines.contains_key(&val.data) as i32);
                }
                return Err(Fault::at(self.eval_peek().span.begin, "expect identifier after defined(."));
            }
            return Err(Fault::at(self.eval_peek().span.begin, "expect identifier or '(' after defined."));
        }
        Err(Fault::at(self.eval_peek().span.begin, "invalid preprocessor expression"))
    }
}

pub fn stof(text: &str) -> Option<f32>
{
    let bytes = text.as_bytes();
    let mut end = 0;
    if bytes.first() == Some(&b'-') || bytes.first() == Some(&b'+')
    {
        end = 1;
    }
    let digits = end;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.')
    {
        end += 1;
    }
    let body = &text[..end];
    if end == digits || body[digits..] == *"."
    {
        return None;
    }
    let value: f32 = body.parse().ok()?;
    let nonzero = body.bytes().any(|b| (b'1'..=b'9').contains(&b));
    if value.is_infinite() || (nonzero && (value == 0.0 || value.is_subnormal()))
    {
        return None;
    }
    Some(value)
}

fn stamp() -> (String, String)
{
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    let date = format!("\"{} {:02} {}\"", MONTHS[(month - 1) as usize], day, year);
    let time = format!("\"{:02}:{:02}:{:02}\"", rest / 3600, rest % 3600 / 60, rest % 60);
    (date, time)
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn none(_: &str) -> Option<String>
    {
        None
    }

    fn run(text: &str) -> Result<Vec<String>, String>
    {
        let mut ppr = Preprocessor::new("t.gsc", text, true, &none, false);
        let mut out = Vec::new();
        loop
        {
            let tok = ppr.process().map_err(|f| f.said)?;
            if tok.kind == Kind::Eos
            {
                return Ok(out);
            }
            out.push(match tok.kind
            {
                Kind::Name | Kind::Int | Kind::Str | Kind::Flt => tok.data,
                kind => kind.name().to_string(),
            });
        }
    }

    #[test]
    fn defines_expand()
    {
        assert_eq!(run("#define A 5\nA").unwrap(), vec!["5"]);
        assert_eq!(run("#define F(x, y) x + y\nF(1, 2)").unwrap(), vec!["1", "+", "2"]);
        assert_eq!(run("#define S(x) #x\nS(a b)").unwrap(), vec!["a b"]);
        assert_eq!(run("#define P(x) x##_y\nP(a)").unwrap(), vec!["a_y"]);
        assert_eq!(run("#define A A\nA").unwrap(), vec!["A"]);
        assert_eq!(run("#define F(x) x\nF").unwrap(), vec!["F"]);
    }

    #[test]
    fn conditions()
    {
        assert_eq!(run("#if 1 + 1 == 2\na\n#else\nb\n#endif").unwrap(), vec!["a"]);
        assert_eq!(run("#define X\n#ifdef X\na\n#endif\n#ifndef X\nb\n#endif").unwrap(), vec!["a"]);
        assert_eq!(run("#if defined(X) || true\na\n#elif 2\nb\n#endif").unwrap(), vec!["b"]);
        assert_eq!(run("#if 1\na").unwrap_err(), "missing #endif");
        assert_eq!(run("#endif").unwrap_err(), "#endif without #if");
        assert_eq!(run("#if 1 / 0\n#endif").unwrap_err(), "division by 0");
        assert_eq!(run("#pragma once").unwrap_err(), "#pragma directive not supported");
        assert_eq!(run("#define A 1\n#define A 2").unwrap_err(), "macro redefinition");
    }

    #[test]
    fn markers_and_hashes()
    {
        assert_eq!(run("#include a;").unwrap(), vec!["#include", "a", ";"]);
        assert_eq!(run("x(#animtree);").unwrap(), vec!["x", "(", "#animtree", ")", ";"]);
        assert_eq!(run("x(# animtree);").unwrap(), vec!["x", "(", "#", "animtree", ")", ";"]);
    }

    #[test]
    fn headers_are_read_through_the_caller()
    {
        let read = |name: &str| (name == "h.gsh").then(|| "#define H 7\n".to_string());
        let mut ppr = Preprocessor::new("t.gsc", "H", true, &read, false);
        ppr.push_header("h", Pos::default()).unwrap();
        assert_eq!(ppr.process().unwrap().data, "7");
        let mut ppr = Preprocessor::new("t.gsc", "", true, &none, false);
        let said = ppr.push_header("x", Pos::default()).unwrap_err().said;
        assert_eq!(said, "parsing header file 'x': couldn't open gsh file 'x.gsh'");
    }

    #[test]
    fn stof_reads_like_c()
    {
        assert_eq!(stof("1.5f"), Some(1.5));
        assert_eq!(stof(".5"), Some(0.5));
        assert_eq!(stof("5."), Some(5.0));
        assert_eq!(stof("-2"), Some(-2.0));
        assert_eq!(stof("1e"), Some(1.0));
        assert_eq!(stof(&"9".repeat(60)), None);
    }
}
