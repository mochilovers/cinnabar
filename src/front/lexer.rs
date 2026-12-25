use std::rc::Rc;

use crate::fault::{Done, Fault, Pos, Span};
use crate::front::token::{Kind, Spacing, Token};

const LITERAL: usize = 0x1000;

pub struct Lexer
{
    data: Rc<[u8]>,
    file: u16,
    at: usize,
    available: usize,
    last: i32,
    curr: i32,
    begin: (u32, u32),
    end: (u32, u32),
    spacing: Spacing,
    indev: u8,
    dev: bool,
    dev2: bool,
    measured: bool,
    buf: Vec<u8>,
}

fn byte(b: u8) -> i32
{
    b as i8 as i32
}

fn is_digit(c: i32) -> bool
{
    c > 47 && c < 58
}

fn is_alpha(c: i32) -> bool
{
    (c > 64 && c < 91) || (c > 96 && c < 123)
}

impl Lexer
{
    pub fn new(data: Rc<[u8]>, file: u16, dev: bool) -> Lexer
    {
        let curr = data.first().map_or(0, |b| byte(*b));
        let available = data.len();
        Lexer {
            data,
            file,
            at: 0,
            available,
            last: 0,
            curr,
            begin: (1, 1),
            end: (1, 1),
            spacing: Spacing::Null,
            indev: 0,
            dev,
            dev2: false,
            measured: false,
            buf: Vec::new(),
        }
    }

    pub fn with_dev2(mut self, dev2: bool) -> Lexer
    {
        self.dev2 = dev2;
        self
    }

    pub fn with_measured(mut self, measured: bool) -> Lexer
    {
        self.measured = measured;
        self
    }

    fn pos(&self) -> Pos
    {
        Pos {
            file: self.file,
            line: self.begin.0,
            col: self.begin.1,
        }
    }

    fn span(&self) -> Span
    {
        Span {
            begin: self.pos(),
            end: Pos {
                file: self.file,
                line: self.end.0,
                col: self.end.1,
            },
        }
    }

    fn step(&mut self)
    {
        self.begin = self.end;
    }

    fn lines(&mut self)
    {
        self.end = (self.end.0 + 1, 1);
    }

    fn ended(&self) -> bool
    {
        self.available == 0
    }

    fn fault(&self, said: impl Into<String>) -> Fault
    {
        Fault::at(self.pos(), said)
    }

    fn token(&self, kind: Kind) -> Token
    {
        Token::new(kind, self.spacing, self.span())
    }

    fn peek_at(&self, ahead: usize) -> i32
    {
        self.data.get(self.at + ahead).map_or(0, |b| byte(*b))
    }

    pub fn lex(&mut self) -> Done<Token>
    {
        self.buf.clear();
        loop
        {
            self.step();

            if self.ended()
            {
                if self.indev != 0
                {
                    return Err(self.fault(format!("unmatched devblock start ('/{}')", self.indev as char)));
                }
                if self.curr == 0 && self.last != b'\n' as i32
                {
                    self.curr = -1;
                    return Ok(self.token(Kind::Newline));
                }
                return Ok(self.token(Kind::Eos));
            }

            self.spacing = match self.last
            {
                0 | 10 => Spacing::Null,
                32 | 9 => match self.spacing
                {
                    Spacing::Null => Spacing::Empty,
                    _ => Spacing::Back,
                },
                _ => Spacing::None,
            };

            self.advance()?;

            let curr = self.curr;
            match self.last as u8
            {
                b' ' | b'\t' | b'\r' =>
                {
                    self.step();
                    continue;
                }
                b'\n' =>
                {
                    self.lines();
                    self.step();
                    return Ok(self.token(Kind::Newline));
                }
                b'\\' => return Err(self.fault("invalid token ('\\')")),
                b'/' =>
                {
                    if !b"=#@*/".iter().any(|c| curr == *c as i32) && !(self.dev2 && curr == b'$' as i32)
                    {
                        return Ok(self.token(Kind::Div));
                    }
                    self.advance()?;
                    match self.last as u8
                    {
                        b'=' => return Ok(self.token(Kind::DivEq)),
                        b'$' =>
                        {
                            if self.indev != 0
                            {
                                return Err(self.fault("cannot recurse devblock ('/$')"));
                            }
                            self.indev = b'$';
                            return Ok(Token::with(Kind::DevBegin, self.spacing, self.span(), "2".to_string()));
                        }
                        b'#' =>
                        {
                            if self.indev != 0
                            {
                                return Err(self.fault("cannot recurse devblock ('/#')"));
                            }
                            if self.dev || self.measured
                            {
                                self.indev = b'#';
                                return Ok(self.token(Kind::DevBegin));
                            }
                            self.skip_until(b'#', "unmatched devblock start ('/#')")?;
                        }
                        b'@' => self.skip_until(b'@', "unmatched script doc comment start ('/@')")?,
                        b'*' => self.skip_until(b'*', "unmatched multiline comment start ('/*')")?,
                        _ =>
                        {
                            while !self.ended() && self.curr != b'\n' as i32
                            {
                                self.advance()?;
                            }
                        }
                    }
                    continue;
                }
                b'$' if self.dev2 && curr == b'/' as i32 =>
                {
                    if self.indev != b'$'
                    {
                        return Err(self.fault("unmatched devblock end ('$/')"));
                    }
                    self.advance()?;
                    self.indev = 0;
                    return Ok(Token::with(Kind::DevEnd, self.spacing, self.span(), "2".to_string()));
                }
                b'#' =>
                {
                    if curr == b'/' as i32
                    {
                        if self.indev != b'#'
                        {
                            return Err(self.fault("unmatched devblock end ('#/')"));
                        }
                        self.advance()?;
                        self.indev = 0;
                        return Ok(self.token(Kind::DevEnd));
                    }
                    return Ok(self.token(Kind::Sharp));
                }
                b'*' =>
                {
                    if curr != b'=' as i32 && curr != b'/' as i32
                    {
                        return Ok(self.token(Kind::Star));
                    }
                    self.advance()?;
                    if self.last == b'=' as i32
                    {
                        return Ok(self.token(Kind::StarEq));
                    }
                    return Err(self.fault("unmatched multiline comment end ('*/')"));
                }
                b'"' => return self.string(false),
                b'.' =>
                {
                    if curr == b'.' as i32
                    {
                        self.advance()?;
                        if self.curr != b'.' as i32
                        {
                            return Ok(self.token(Kind::DoubleDot));
                        }
                        self.advance()?;
                        return Ok(self.token(Kind::Ellipsis));
                    }
                    if curr < b'0' as i32 || curr > b'9' as i32
                    {
                        return Ok(self.token(Kind::Dot));
                    }
                    return self.number();
                }
                b'(' => return Ok(self.token(Kind::LParen)),
                b')' => return Ok(self.token(Kind::RParen)),
                b'{' => return Ok(self.token(Kind::LBrace)),
                b'}' => return Ok(self.token(Kind::RBrace)),
                b'[' => return Ok(self.token(Kind::LBracket)),
                b']' => return Ok(self.token(Kind::RBracket)),
                b',' => return Ok(self.token(Kind::Comma)),
                b';' => return Ok(self.token(Kind::Semicolon)),
                b':' =>
                {
                    if curr != b':' as i32
                    {
                        return Ok(self.token(Kind::Colon));
                    }
                    self.advance()?;
                    return Ok(self.token(Kind::DoubleColon));
                }
                b'?' => return Ok(self.token(Kind::QMark)),
                b'=' => return self.pair(b'=', Kind::Eq, Kind::Assign),
                b'+' => return self.double(b'+', Kind::Inc, Kind::PlusEq, Kind::Plus),
                b'-' => return self.double(b'-', Kind::Dec, Kind::MinusEq, Kind::Minus),
                b'%' => return self.pair(b'=', Kind::ModEq, Kind::Mod),
                b'|' => return self.double(b'|', Kind::Or, Kind::BitOrEq, Kind::BitOr),
                b'&' =>
                {
                    if curr != b'&' as i32 && curr != b'=' as i32 && curr != b'"' as i32
                    {
                        return Ok(self.token(Kind::BitAnd));
                    }
                    self.advance()?;
                    if self.last == b'&' as i32
                    {
                        return Ok(self.token(Kind::And));
                    }
                    if self.last == b'=' as i32
                    {
                        return Ok(self.token(Kind::BitAndEq));
                    }
                    return self.string(true);
                }
                b'^' => return self.pair(b'=', Kind::BitExOrEq, Kind::BitExOr),
                b'!' => return self.pair(b'=', Kind::Ne, Kind::Bang),
                b'~' => return Ok(self.token(Kind::Tilde)),
                b'<' => return self.shift(b'<', Kind::Le, Kind::Shl, Kind::ShlEq, Kind::Lt),
                b'>' => return self.shift(b'>', Kind::Ge, Kind::Shr, Kind::ShrEq, Kind::Gt),
                _ =>
                {
                    if is_digit(self.last)
                    {
                        return self.number();
                    }
                    if self.last == b'_' as i32 || is_alpha(self.last)
                    {
                        return self.name();
                    }
                    return Err(self.fault(format!("bad token: '{}'", self.shown_last())));
                }
            }
        }
    }

    fn shown_last(&self) -> String
    {
        let from = self.at.saturating_sub(1);
        let tail = self.data.get(from..).unwrap_or(&[]);
        let cut = tail.len().min(4);
        match std::str::from_utf8(&tail[..cut]).or_else(|e| std::str::from_utf8(&tail[..e.valid_up_to()]))
        {
            Ok(s) if !s.is_empty() => s.chars().next().map(String::from).unwrap_or_default(),
            _ => format!("\\x{:02x}", self.last as u8),
        }
    }

    fn pair(&mut self, second: u8, both: Kind, one: Kind) -> Done<Token>
    {
        if self.curr != second as i32
        {
            return Ok(self.token(one));
        }
        self.advance()?;
        Ok(self.token(both))
    }

    fn double(&mut self, same: u8, twice: Kind, assign: Kind, one: Kind) -> Done<Token>
    {
        if self.curr != same as i32 && self.curr != b'=' as i32
        {
            return Ok(self.token(one));
        }
        self.advance()?;
        match self.last == same as i32
        {
            true => Ok(self.token(twice)),
            false => Ok(self.token(assign)),
        }
    }

    fn shift(&mut self, same: u8, equal: Kind, twice: Kind, twice_eq: Kind, one: Kind) -> Done<Token>
    {
        if self.curr != same as i32 && self.curr != b'=' as i32
        {
            return Ok(self.token(one));
        }
        self.advance()?;
        if self.last == b'=' as i32
        {
            return Ok(self.token(equal));
        }
        if self.curr != b'=' as i32
        {
            return Ok(self.token(twice));
        }
        self.advance()?;
        Ok(self.token(twice_eq))
    }

    fn skip_until(&mut self, mark: u8, said: &str) -> Done<()>
    {
        let mut first = true;
        loop
        {
            if self.ended()
            {
                return Err(self.fault(said));
            }
            if self.curr == b'\n' as i32
            {
                self.lines();
                self.step();
            }
            else if self.last == mark as i32 && self.curr == b'/' as i32 && !first
            {
                self.advance()?;
                return Ok(());
            }
            self.advance()?;
            first = false;
        }
    }

    fn string(&mut self, localize: bool) -> Done<Token>
    {
        if !self.ended()
        {
            let data = &self.data;
            let start = self.at;
            let mut p = start;
            while p < data.len()
            {
                let b = data[p];
                if b == b'"' || b == b'\\' || b == b'\n'
                {
                    break;
                }
                p += 1;
            }
            if p < data.len() && data[p] == b'"' && p - start <= LITERAL
            {
                let slice = &data[start..p];
                let text = match std::str::from_utf8(slice)
                {
                    Ok(s) => s.to_owned(),
                    Err(_) => String::from_utf8_lossy(slice).into_owned(),
                };
                let step = p - start;
                self.end.1 += step as u32;
                self.at = p;
                self.available = data.len() - p;
                if step > 0
                {
                    self.last = byte(data[p - 1]);
                }
                self.curr = byte(b'"');
                self.advance()?;
                let kind = match localize
                {
                    true => Kind::IStr,
                    false => Kind::Str,
                };
                return Ok(Token::with(kind, self.spacing, self.span(), text));
            }
        }
        loop
        {
            if self.ended()
            {
                return Err(self.fault("unmatched string start ('\"')"));
            }
            if self.curr == b'"' as i32
            {
                self.advance()?;
                break;
            }
            if self.curr == b'\n' as i32
            {
                return Err(self.fault("unterminated string literal"));
            }
            if self.curr == b'\\' as i32
            {
                self.advance()?;
                if self.ended()
                {
                    return Err(self.fault("invalid token ('\\')"));
                }
                let c = match self.curr as u8
                {
                    b't' => b'\t' as i32,
                    b'r' => b'\r' as i32,
                    b'n' => b'\n' as i32,
                    b'"' => b'"' as i32,
                    b'\\' => b'\\' as i32,
                    _ => self.curr,
                };
                self.push(c)?;
            }
            else
            {
                self.push(self.curr)?;
            }
            self.advance()?;
        }
        let kind = match localize
        {
            true => Kind::IStr,
            false => Kind::Str,
        };
        Ok(Token::with(kind, self.spacing, self.span(), self.text()))
    }

    fn name(&mut self) -> Done<Token>
    {
        if !self.ended() && self.at > 0 && self.data[self.at - 1] == self.last as u8
        {
            let data = &self.data;
            let start = self.at - 1;
            let mut p = self.at;
            while p < data.len()
            {
                let b = data[p];
                if b == b'_' || b.is_ascii_alphanumeric()
                {
                    p += 1;
                }
                else
                {
                    break;
                }
            }
            if (p == data.len() || data[p] != b'\\') && p - start <= LITERAL
            {
                let text = std::str::from_utf8(&data[start..p]).unwrap_or("").to_owned();
                let consumed = p - self.at;
                self.at = p;
                self.available = data.len() - p;
                self.end.1 += consumed as u32;
                self.last = byte(data[p - 1]);
                self.curr = if p < data.len() { byte(data[p]) } else { 0 };
                return Ok(Token::with(Kind::Name, self.spacing, self.span(), text));
            }
        }
        else if self.ended()
        {
            let mut s = String::with_capacity(1);
            s.push(self.last as u8 as char);
            return Ok(Token::with(Kind::Name, self.spacing, self.span(), s));
        }
        let mut path = false;
        self.push(self.last)?;
        loop
        {
            if self.ended()
            {
                break;
            }
            let c = self.curr;
            if !(c == b'\\' as i32 || c == b'_' as i32 || is_alpha(c) || is_digit(c))
            {
                break;
            }
            if c == b'\\' as i32
            {
                if self.last == b'\\' as i32
                {
                    return Err(self.fault("invalid path '\\\\'"));
                }
                path = true;
                self.push(b'/' as i32)?;
            }
            else
            {
                self.push(c)?;
            }
            self.advance()?;
        }
        if path
        {
            if self.buf.last() == Some(&b'/')
            {
                return Err(self.fault("invalid path end '\\'"));
            }
            let mut s = self.text();
            crate::front::token::canon_in_place(&mut s);
            return Ok(Token::with(Kind::Path, self.spacing, self.span(), s));
        }
        Ok(Token::with(Kind::Name, self.spacing, self.span(), self.text()))
    }

    fn number(&mut self) -> Done<Token>
    {
        let last = self.last;
        let curr = self.curr;
        let radix = curr == b'o' as i32 || curr == b'b' as i32 || curr == b'x' as i32;
        if last == b'.' as i32 || last != b'0' as i32 || !radix
        {
            self.push(last)?;
            let mut dot = (last == b'.' as i32) as u32;
            let mut flt = 0u32;
            let tick = b'\'' as i32;
            loop
            {
                if self.ended()
                {
                    break;
                }
                let c = self.curr;
                if c == tick && (self.last == tick || self.last == b'f' as i32 || self.last == b'.' as i32)
                {
                    return Err(self.fault("invalid number literal"));
                }
                if (c == b'.' as i32 || c == b'f' as i32) && self.last == tick
                {
                    return Err(self.fault("invalid number literal"));
                }
                if c == tick
                {
                    self.advance()?;
                    continue;
                }
                if c == b'f' as i32
                {
                    flt += 1;
                }
                else if c == b'.' as i32
                {
                    dot += 1;
                }
                else if !is_digit(c)
                {
                    break;
                }
                self.push(c)?;
                self.advance()?;
            }
            if self.last == tick
            {
                return Err(self.fault("invalid number literal"));
            }
            if dot > 1 || flt > 1 || (flt > 0 && self.buf.last() != Some(&b'f'))
            {
                return Err(self.fault("invalid number literal"));
            }
            let kind = match dot > 0 || flt > 0
            {
                true => Kind::Flt,
                false => Kind::Int,
            };
            return Ok(Token::with(kind, self.spacing, self.span(), self.text()));
        }

        let (letter, base, said): (u8, u32, &str) = match curr as u8
        {
            b'o' => (b'o', 8, "octal"),
            b'b' => (b'b', 2, "binary"),
            _ => (b'x', 16, "hexadecimal"),
        };
        let invalid = format!("invalid {said} literal");
        if base != 8
        {
            self.push(last)?;
            self.push(curr)?;
        }
        self.advance()?;
        let tick = b'\'' as i32;
        loop
        {
            if self.ended()
            {
                break;
            }
            let c = self.curr;
            if (c == tick && (self.last == tick || self.last == letter as i32)) || (c == letter as i32 && self.last == tick)
            {
                return Err(self.fault(invalid));
            }
            if c == tick
            {
                self.advance()?;
                continue;
            }
            let fits = match base
            {
                8 => c > 47 && c < 56,
                2 => c == b'0' as i32 || c == b'1' as i32,
                _ => is_digit(c) || (c > 64 && c < 71) || (c > 96 && c < 103),
            };
            if !fits
            {
                break;
            }
            self.push(c)?;
            self.advance()?;
        }
        let short = match base
        {
            8 => self.buf.is_empty(),
            _ => self.buf.len() < 3,
        };
        if self.last == tick || short
        {
            return Err(self.fault(invalid));
        }
        let digits = match base
        {
            8 => &self.buf[..],
            _ => &self.buf[2..],
        };
        let text = std::str::from_utf8(digits).unwrap_or("");
        match i64::from_str_radix(text, base)
        {
            Ok(value) if value <= i32::MAX as i64 => Ok(Token::with(Kind::Int, self.spacing, self.span(), value.to_string())),
            _ => Err(self.fault(format!("{said} literal out of range"))),
        }
    }

    fn push(&mut self, c: i32) -> Done<()>
    {
        if self.buf.len() >= LITERAL
        {
            return Err(self.fault("max literal size exceeded"));
        }
        self.buf.push(c as u8);
        Ok(())
    }

    fn text(&self) -> String
    {
        String::from_utf8(self.buf.clone()).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    }

    fn advance(&mut self) -> Done<()>
    {
        self.at += 1;
        match self.available
        {
            0 =>
            {
                self.last = self.curr;
                self.curr = 0;
            }
            1 =>
            {
                self.available = 0;
                self.last = self.curr;
                self.curr = 0;
            }
            _ =>
            {
                self.available -= 1;
                self.last = self.curr;
                self.curr = self.peek_at(0);
            }
        }
        self.end.1 += 1;
        if self.curr == b'\\' as i32
        {
            self.linewrap()?;
        }
        Ok(())
    }

    fn linewrap(&mut self) -> Done<()>
    {
        while self.curr == b'\\' as i32
        {
            if self.available == 1
            {
                return Err(self.fault("invalid token ('\\')"));
            }
            let next = self.peek_at(1);
            if next != b'\r' as i32 && next != b'\n' as i32
            {
                break;
            }
            if next == b'\r' as i32
            {
                if self.available <= 3 || self.peek_at(2) != b'\n' as i32
                {
                    return Err(self.fault("invalid token ('\\')"));
                }
                self.at += 3;
                self.available -= 3;
            }
            if self.peek_at(1) == b'\n' as i32
            {
                if self.available <= 2
                {
                    return Err(self.fault("invalid token ('\\')"));
                }
                self.at += 2;
                self.available -= 2;
            }
            self.curr = match self.available
            {
                0 => 0,
                _ => self.peek_at(0),
            };
            self.lines();
            self.step();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn kinds(text: &str) -> Vec<(Kind, String)>
    {
        let mut lx = Lexer::new(Rc::from(text.as_bytes()), 0, true);
        let mut out = Vec::new();
        loop
        {
            let t = lx.lex().expect("lexes");
            if t.kind == Kind::Eos
            {
                return out;
            }
            if t.kind != Kind::Newline
            {
                out.push((t.kind, t.data));
            }
        }
    }

    fn fails(text: &str) -> String
    {
        let mut lx = Lexer::new(Rc::from(text.as_bytes()), 0, true);
        loop
        {
            match lx.lex()
            {
                Err(f) => return f.said,
                Ok(t) if t.kind == Kind::Eos => panic!("{text:?} lexed"),
                Ok(_) => {}
            }
        }
    }

    #[test]
    fn numbers_turn_decimal()
    {
        assert_eq!(
            kinds("0x1F 0b101 0o17 1'000 .5 2f 3.25f"),
            vec![
                (Kind::Int, "31".into()),
                (Kind::Int, "5".into()),
                (Kind::Int, "15".into()),
                (Kind::Int, "1000".into()),
                (Kind::Flt, ".5".into()),
                (Kind::Flt, "2f".into()),
                (Kind::Flt, "3.25f".into()),
            ]
        );
        assert_eq!(fails("x = 0x80000000;"), "hexadecimal literal out of range");
        assert_eq!(fails("1.2.3"), "invalid number literal");
        assert_eq!(fails("0x"), "invalid hexadecimal literal");
    }

    #[test]
    fn strings_and_paths()
    {
        assert_eq!(
            kinds(r#""a\tb\"c" &"MENU_X" maps\mp\gametypes\_utility"#),
            vec![
                (Kind::Str, "a\tb\"c".into()),
                (Kind::IStr, "MENU_X".into()),
                (Kind::Path, "maps/mp/gametypes/_utility".into()),
            ]
        );
        assert_eq!(fails("\"abc\n\""), "unterminated string literal");
        assert_eq!(fails("a\\"), "invalid token ('\\')");
    }

    #[test]
    fn devblocks_and_comments()
    {
        assert_eq!(
            kinds("/# a #/ /* b\n */ // c\n/@ d @/ e"),
            vec![
                (Kind::DevBegin, String::new()),
                (Kind::Name, "a".into()),
                (Kind::DevEnd, String::new()),
                (Kind::Name, "e".into()),
            ]
        );
        let mut prod = Lexer::new(Rc::from(&b"/# a #/ b"[..]), 0, false);
        assert_eq!(prod.lex().unwrap().data, "b");
        assert_eq!(
            kinds("/*// a */ b /*/ c */ d /@/ e @/ f /**/ g"),
            vec![
                (Kind::Name, "b".into()),
                (Kind::Name, "d".into()),
                (Kind::Name, "f".into()),
                (Kind::Name, "g".into()),
            ]
        );
        assert_eq!(fails("/*/"), "unmatched multiline comment start ('/*')");
        assert_eq!(fails("/# /#"), "cannot recurse devblock ('/#')");
        assert_eq!(fails("#/"), "unmatched devblock end ('#/')");
    }

    #[test]
    fn places_follow_gsc_tool()
    {
        let mut lx = Lexer::new(Rc::from(&b"a\n  bb /* x\n*/ c"[..]), 0, true);
        let mut seen = Vec::new();
        loop
        {
            let t = lx.lex().unwrap();
            if t.kind == Kind::Eos
            {
                break;
            }
            if t.kind == Kind::Name
            {
                seen.push((t.data, t.span.begin.line, t.span.begin.col));
            }
        }
        assert_eq!(seen, vec![("a".into(), 1, 1), ("bb".into(), 2, 3), ("c".into(), 3, 5)]);
    }
}
