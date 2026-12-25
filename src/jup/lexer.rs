use std::borrow::Cow;

use crate::FxMap;
use crate::fault::Pos;

#[derive(Clone, Debug)]
pub struct Said
{
    pub pos: Pos,
    pub said: String,
}

pub fn said(line: usize, col: usize, said: impl Into<String>) -> Said
{
    Said {
        pos: Pos {
            file: 0,
            line: line as u32,
            col: col as u32,
        },
        said: said.into(),
    }
}

fn space(c: u8) -> bool
{
    matches!(c, b' ' | b'\t'..=b'\r')
}

fn blank(c: &mut u8)
{
    if !space(*c)
    {
        *c = b' ';
    }
}

fn ident_char(c: u8) -> bool
{
    c == b'_' || c.is_ascii_alphanumeric()
}

fn idf_size(s: &[u8], from: usize) -> usize
{
    s[from..].iter().take_while(|&&c| ident_char(c)).count()
}

fn line_of(s: &[u8], at: usize) -> usize
{
    1 + s[..at.min(s.len())].iter().filter(|&&c| c == b'\n').count()
}

pub struct Preprocessor<'a>
{
    pub defines: FxMap<Vec<u8>, Vec<u8>>,
    pub dev_as_comment: bool,
    depth: usize,
    read: &'a dyn Fn(&str) -> Option<String>,
    lenient: bool,
}

impl<'a> Preprocessor<'a>
{
    pub fn new(names: &[&str], read: &'a dyn Fn(&str) -> Option<String>, lenient: bool, dev_as_comment: bool) -> Self
    {
        let mut defines = FxMap::default();
        for name in names
        {
            defines.insert(name.as_bytes().to_vec(), Vec::new());
        }
        Preprocessor {
            defines,
            dev_as_comment,
            depth: 0,
            read,
            lenient,
        }
    }

    fn comments(&self, s: &mut [u8], errors: &mut Vec<Said>) -> bool
    {
        let n = s.len();
        let at = |s: &[u8], i: usize| s.get(i).copied().unwrap_or(0);
        let mut i = 0;
        while i < n && s[i] != 0
        {
            let c = s[i];
            if c == b'"'
            {
                i += 1;
                while i != n
                {
                    if s[i] == b'\\'
                    {
                        i += 1;
                        if i == n
                        {
                            break;
                        }
                    }
                    else if s[i] == b'"'
                    {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            else if c == b'/' && at(s, i + 1) == b'/'
            {
                blank(&mut s[i]);
                i += 1;
                loop
                {
                    blank(&mut s[i]);
                    i += 1;
                    if i == n || s[i] == b'\n'
                    {
                        break;
                    }
                }
            }
            else if c == b'/' && (at(s, i + 1) == b'*' || (self.dev_as_comment && at(s, i + 1) == b'#'))
            {
                let close = match at(s, i + 1)
                {
                    b'*' => b'*',
                    _ => b'#',
                };
                let start = i;
                blank(&mut s[i]);
                i += 1;
                loop
                {
                    blank(&mut s[i]);
                    i += 1;
                    if i == n || (s[i] == close && at(s, i + 1) == b'/')
                    {
                        break;
                    }
                }
                if i == n
                {
                    let words = match close
                    {
                        b'*' => "no end for multiline comments",
                        _ => "no end for dev block",
                    };
                    errors.push(said(line_of(s, start), 1, words));
                    return false;
                }
                blank(&mut s[i]);
                i += 1;
                blank(&mut s[i]);
                i += 1;
            }
            else
            {
                i += 1;
            }
        }
        true
    }

    fn replace(&self, s: &mut Vec<u8>, start: usize, end: &mut usize)
    {
        if self.defines.is_empty()
        {
            return;
        }
        let mut first_byte = [false; 128];
        for k in self.defines.keys()
        {
            if let Some(&b) = k.first()
                && b < 128
            {
                first_byte[b as usize] = true;
            }
        }
        let mut i = start;
        while i < *end
        {
            let b = s[i];
            if !ident_char(b)
            {
                i += 1;
                continue;
            }
            let len = idf_size(s, i);
            if b >= 128 || !first_byte[b as usize]
            {
                i += len + 1;
                continue;
            }
            let Some(with) = self.defines.get(&s[i..i + len])
            else
            {
                i += len + 1;
                continue;
            };
            if with.len() <= len
            {
                s[i..i + with.len()].copy_from_slice(with);
                for j in with.len()..len
                {
                    blank(&mut s[i + j]);
                }
                i += len + 1;
                continue;
            }
            s[i..i + len].copy_from_slice(&with[..len]);
            let rest = with[len..].to_vec();
            s.splice(i + len..i + len, rest);
            *end = s.len();
            i += with.len() + 1;
        }
    }

    pub fn run(&mut self, s: &mut Vec<u8>, errors: &mut Vec<Said>) -> bool
    {
        if !self.comments(s, errors)
        {
            return false;
        }
        self.depth += 1;
        let ok = self.lines(s, errors);
        self.depth -= 1;
        ok
    }

    fn lines(&mut self, s: &mut Vec<u8>, errors: &mut Vec<Said>) -> bool
    {
        if self.depth == 10
        {
            errors.push(said(1, 1, "preprocessor depth too high, cyclic #insert?"));
            return false;
        }
        let mut start = 0usize;
        let mut index = 0usize;
        let mut err = false;
        let mut erase: Vec<bool> = Vec::new();
        let fail = |errors: &mut Vec<Said>, line: usize, words: String| errors.push(said(line, 1, words));
        while start < s.len()
        {
            index += 1;
            let mut next = s[start..].iter().position(|&c| c == b'\n').map_or(s.len(), |p| start + p);
            while start < next && space(s[start])
            {
                start += 1;
            }
            let kept = erase.last().is_none_or(|&e| !e);
            if start == next || s[start] != b'#'
            {
                if kept
                {
                    if start < next
                    {
                        self.replace(s, start, &mut next);
                    }
                    start = next + 1;
                    continue;
                }
                for c in &mut s[start..next]
                {
                    blank(c);
                }
                start = next + 1;
                continue;
            }
            let cut = usize::from(start < next && s[next - 1] == b'\r');
            let line: Vec<u8> = s[start..next - cut].to_vec();
            let only_space_after = |at: usize| line.get(at..).is_none_or(|rest| rest.iter().all(|&c| space(c)));
            if line.starts_with(b"#ifdef") || line.starts_with(b"#ifndef")
            {
                let not = line.starts_with(b"#ifndef");
                let (word, rest) = match not
                {
                    true => ("#ifndef", &line[7..]),
                    false => ("#ifdef", &line[6..]),
                };
                match trim_define(rest, false)
                {
                    _ if rest.first().is_none_or(|&c| !space(c)) =>
                    {
                        fail(errors, index, format!("{word} should be used with a parameter"));
                        err = true;
                    }
                    None =>
                    {
                        fail(errors, index, format!("{word} should be used with one valid parameter"));
                        err = true;
                    }
                    Some(name) =>
                    {
                        let forced = erase.last().copied().unwrap_or(false);
                        let held = self.defines.contains_key(name);
                        erase.push(forced || (held == not));
                    }
                }
            }
            else if line.starts_with(b"#else")
            {
                if !only_space_after(5)
                {
                    fail(errors, index, "#else can't have parameters".to_string());
                    err = true;
                }
                else if let Some(current) = erase.pop()
                {
                    let parent_erased = erase.last().copied().unwrap_or(false);
                    erase.push(parent_erased || !current);
                }
                else
                {
                    fail(errors, index, "usage of #else without start if".to_string());
                    err = true;
                }
            }
            else if line.starts_with(b"#endif")
            {
                if !only_space_after(6)
                {
                    fail(errors, index, "#endif can't have parameters".to_string());
                    err = true;
                }
                else if erase.pop().is_none()
                {
                    fail(errors, index, "usage of #endif without start if".to_string());
                    err = true;
                }
            }
            else if kept
            {
                if line.starts_with(b"#define")
                {
                    let mut at = 7;
                    while at < line.len() && space(line[at])
                    {
                        at += 1;
                    }
                    if at == line.len() || at == 7
                    {
                        fail(errors, index, "#define should be used with a parameter".to_string());
                        err = true;
                    }
                    else
                    {
                        let define = &line[at..];
                        let len = idf_size(define, 0);
                        let value: Vec<u8> = define[len..].iter().copied().take_while(|&c| c != 0).collect();
                        self.defines.insert(define[..len].to_vec(), value);
                    }
                }
                else if line.starts_with(b"#error")
                {
                    let from = if line.len() > 6 { 7 } else { 6 };
                    fail(errors, index, String::from_utf8_lossy(&line[from..]).into_owned());
                    err = true;
                }
                else if line.starts_with(b"#warning")
                {
                }
                else if line.starts_with(b"#insert")
                {
                    match self.insert(&line[7..], index, errors)
                    {
                        Err(()) => err = true,
                        Ok(None) => {}
                        Ok(Some(text)) =>
                        {
                            let flat: Vec<u8> = text.into_iter().map(|c| if c == b'\r' || c == b'\n' { b' ' } else { c }).collect();
                            let len = flat.len();
                            s.splice(start..next, flat);
                            start += len + 1;
                            continue;
                        }
                    }
                }
                else if !line.starts_with(b"#region") && !line.starts_with(b"#endregion")
                {
                    self.replace(s, start, &mut next);
                    start = next + 1;
                    continue;
                }
            }
            for c in &mut s[start..next]
            {
                blank(c);
            }
            start = next + 1;
        }
        if !erase.is_empty()
        {
            fail(errors, index.max(1), "end of file before the end of all the if".to_string());
            return false;
        }
        !err
    }

    fn insert(&mut self, rest: &[u8], line: usize, errors: &mut Vec<Said>) -> Result<Option<Vec<u8>>, ()>
    {
        if rest.first().is_none_or(|&c| !space(c))
        {
            errors.push(said(line, 1, "#insert should be used with a parameter"));
            return Err(());
        }
        let Some(name) = trim_define(rest, true)
        else
        {
            errors.push(said(line, 1, "#insert should be used with one valid parameter"));
            return Err(());
        };
        let mut end = name.len();
        while end > 0 && (name[end - 1] == b';' || space(name[end - 1])) {
            end -= 1;
        }
        let name = String::from_utf8_lossy(&name[..end]).into_owned();
        let text = match (self.read)(&name)
        {
            Some(text) => text,
            None if self.lenient => return Ok(None),
            None =>
            {
                errors.push(said(line, 1, format!("can't read insert '{name}'")));
                return Err(());
            }
        };
        let mut data = text.into_bytes();
        let mut inner = Vec::new();
        if !self.run(&mut data, &mut inner)
        {
            for e in inner
            {
                errors.push(said(line, 1, format!("[{name}:{}] {}", e.pos.line, e.said)));
            }
            errors.push(said(line, 1, format!("can't parse insert '{name}'")));
            return Err(());
        }
        Ok(Some(data))
    }
}

fn trim_define(text: &[u8], inner: bool) -> Option<&[u8]>
{
    let start = text.iter().position(|&c| !space(c))?;
    let end = text.iter().rposition(|&c| !space(c))? + 1;
    let value = &text[start..end];
    match !inner && value.iter().any(|&c| space(c))
    {
        true => None,
        false => Some(value),
    }
}

macro_rules! literals {
    ($($kind:ident = $text:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum T {
            $($kind,)*
            Int10,
            Int16,
            Int8,
            Int2,
            Float,
            Builtin,
            Bool,
            Undefined,
            Ident,
            ScrHash,
            AnimTree,
            Path,
            Str,
            IStr,
            HashStr,
            Eof,
        }

        const LITERALS: &[(T, &str)] = &[$((T::$kind, $text),)*];
    };
}

literals! {
    DevOpen = "/#",
    DevClose = "#/",
    Include = "#include",
    Using = "#using",
    Semi = ";",
    UsingAnimtree = "#using_animtree",
    LParen = "(",
    RParen = ")",
    Precache = "#precache",
    Comma = ",",
    Namespace = "#namespace",
    File = "#file",
    Constexpr = "#constexpr",
    Define = "#define",
    Assign = "=",
    StaticAssert = "#static_assert",
    Class = "class",
    Colon = ":",
    LBrace = "{",
    RBrace = "}",
    Var = "var",
    Function = "function",
    Private = "private",
    Autoexec = "autoexec",
    EventHandler = "event_handler",
    LBracket = "[",
    RBracket = "]",
    Arrow = "=>",
    Detour = "detour",
    Lt = "<",
    Gt = ">",
    Scope = "::",
    Star = "*",
    Amp = "&",
    Ellipsis = "...",
    For = "for",
    While = "while",
    Do = "do",
    Foreach = "foreach",
    In = "in",
    If = "if",
    Else = "else",
    Switch = "switch",
    Case = "case",
    Default = "default",
    NopLower = "nop",
    NopUpper = "Nop",
    DevOpCamel = "DevOp",
    DevOpLower = "devop",
    DevOpTitle = "Devop",
    ClassArrow = "->",
    Question = "?",
    PlusAssign = "+=",
    MinusAssign = "-=",
    DivAssign = "/=",
    MulAssign = "*=",
    ModAssign = "%=",
    AndAssign = "&=",
    OrAssign = "|=",
    XorAssign = "^=",
    ShlAssign = "<<=",
    ShrAssign = ">>=",
    TildeAssign = "~=",
    Coalesce = "??",
    OrOr = "||",
    AndAnd = "&&",
    Pipe = "|",
    Caret = "^",
    NotEq = "!=",
    EqEq = "==",
    NotEqEq = "!==",
    EqEqEq = "===",
    LtEq = "<=",
    GtEq = ">=",
    LtEqEq = "<==",
    GtEqEq = ">==",
    Shl = "<<",
    Shr = ">>",
    Plus = "+",
    Minus = "-",
    Slash = "/",
    Percent = "%",
    Bang = "!",
    Tilde = "~",
    PlusPlus = "++",
    MinusMinus = "--",
    Is = "is",
    Not = "not",
    Thread = "thread",
    ChildThread = "childthread",
    ThreadEndOn = "threadendon",
    BuiltinKw = "builtin",
    Dot = ".",
    QuestionDot = "?.",
    ConstexprKw = "constexpr",
    At = "@",
    New = "new",
}

#[derive(Clone, Debug)]
pub struct Token
{
    pub kind: T,
    pub text: Cow<'static, str>,
    pub line: u32,
    pub col: u32,
}

impl Token
{
    pub fn pos(&self) -> Pos
    {
        Pos {
            file: 0,
            line: self.line,
            col: self.col + 1,
        }
    }
}

#[inline]
fn alpha_b(c: u8) -> bool
{
    c == b'_' || c.is_ascii_alphabetic()
}

#[inline]
fn alnum_b(c: u8) -> bool
{
    c == b'_' || c.is_ascii_alphanumeric()
}

#[derive(Clone, Copy, Default)]
struct Reach
{
    accept: Option<usize>,
    viable: usize,
}

#[inline]
fn digits_b(s: &[u8], at: usize, ok: impl Fn(u8) -> bool) -> usize
{
    let mut i = at;
    while i < s.len() && ok(s[i])
    {
        i += 1;
    }
    i - at
}

#[inline]
fn int10_b(s: &[u8], at: usize) -> Reach
{
    let i = at + usize::from(s.get(at) == Some(&b'-'));
    match s.get(i)
    {
        Some(&c) if (b'1'..=b'9').contains(&c) =>
        {
            let n = i + 1 + digits_b(s, i + 1, |c| c.is_ascii_digit()) - at;
            Reach {
                accept: Some(n),
                viable: n,
            }
        }
        _ => Reach {
            accept: None,
            viable: i - at,
        },
    }
}

#[inline]
fn int_radix_b(s: &[u8], at: usize, kind: T) -> Reach
{
    let i = at + usize::from(s.get(at) == Some(&b'-'));
    if s.get(i) != Some(&b'0')
    {
        return Reach {
            accept: None,
            viable: i - at,
        };
    }
    let i = i + 1;
    match kind
    {
        T::Int8 =>
        {
            let n = i + digits_b(s, i, |c| (b'0'..=b'7').contains(&c)) - at;
            Reach {
                accept: Some(n),
                viable: n,
            }
        }
        T::Int16 =>
        {
            if !matches!(s.get(i), Some(b'x' | b'X'))
            {
                return Reach {
                    accept: None,
                    viable: i - at,
                };
            }
            let d = digits_b(s, i + 1, |c| c.is_ascii_hexdigit());
            let n = i + 1 + d - at;
            match d
            {
                0 => Reach { accept: None, viable: n },
                _ => Reach {
                    accept: Some(n),
                    viable: n,
                },
            }
        }
        _ =>
        {
            if !matches!(s.get(i), Some(b'b' | b'B'))
            {
                return Reach {
                    accept: None,
                    viable: i - at,
                };
            }
            let d = digits_b(s, i + 1, |c| c == b'0' || c == b'1');
            let n = i + 1 + d - at;
            Reach {
                accept: Some(n),
                viable: n,
            }
        }
    }
}

#[inline]
fn float_b(s: &[u8], at: usize) -> Reach
{
    let mut i = at + usize::from(s.get(at) == Some(&b'-'));
    let whole = digits_b(s, i, |c| c.is_ascii_digit());
    i += whole;
    let exponent = |i: usize| -> (Option<usize>, usize) {
        if !matches!(s.get(i), Some(b'e' | b'E'))
        {
            return (None, i);
        }
        let mut j = i + 1;
        if matches!(s.get(j), Some(b'+' | b'-'))
        {
            j += 1;
        }
        let d = digits_b(s, j, |c| c.is_ascii_digit());
        match d
        {
            0 => (None, j),
            _ => (Some(j + d), j + d),
        }
    };
    if s.get(i) == Some(&b'.')
    {
        let frac = digits_b(s, i + 1, |c| c.is_ascii_digit());
        if whole == 0 && frac == 0
        {
            return Reach {
                accept: None,
                viable: i + 1 - at,
            };
        }
        let mantissa = i + 1 + frac;
        let (end, read) = exponent(mantissa);
        let accept = end.unwrap_or(mantissa) - at;
        return Reach {
            accept: Some(accept),
            viable: read.max(mantissa) - at,
        };
    }
    if whole == 0
    {
        return Reach {
            accept: None,
            viable: i - at,
        };
    }
    let (end, read) = exponent(i);
    Reach {
        accept: end.map(|e| e - at),
        viable: read - at,
    }
}

#[inline]
fn string_b(s: &[u8], at: usize) -> Reach
{
    if s.get(at) != Some(&b'"')
    {
        return Reach::default();
    }
    let mut i = at + 1;
    while i < s.len()
    {
        match s[i]
        {
            b'"' =>
            {
                return Reach {
                    accept: Some(i + 1 - at),
                    viable: i + 1 - at,
                };
            }
            b'\\' =>
            {
                i += 1;
                if i >= s.len()
                {
                    return Reach {
                        accept: None,
                        viable: s.len() - at,
                    };
                }
                i += 1;
                while i < s.len() && (s[i] & 0xC0) == 0x80
                {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    Reach {
        accept: None,
        viable: s.len() - at,
    }
}

#[inline]
fn keyword_exact(word: &str) -> Option<(T, &'static str)>
{
    Some(match word
    {
        "class" => (T::Class, "class"),
        "var" => (T::Var, "var"),
        "function" => (T::Function, "function"),
        "private" => (T::Private, "private"),
        "autoexec" => (T::Autoexec, "autoexec"),
        "event_handler" => (T::EventHandler, "event_handler"),
        "detour" => (T::Detour, "detour"),
        "for" => (T::For, "for"),
        "while" => (T::While, "while"),
        "do" => (T::Do, "do"),
        "foreach" => (T::Foreach, "foreach"),
        "in" => (T::In, "in"),
        "if" => (T::If, "if"),
        "else" => (T::Else, "else"),
        "switch" => (T::Switch, "switch"),
        "case" => (T::Case, "case"),
        "default" => (T::Default, "default"),
        "nop" => (T::NopLower, "nop"),
        "Nop" => (T::NopUpper, "Nop"),
        "DevOp" => (T::DevOpCamel, "DevOp"),
        "devop" => (T::DevOpLower, "devop"),
        "Devop" => (T::DevOpTitle, "Devop"),
        "is" => (T::Is, "is"),
        "not" => (T::Not, "not"),
        "thread" => (T::Thread, "thread"),
        "childthread" => (T::ChildThread, "childthread"),
        "threadendon" => (T::ThreadEndOn, "threadendon"),
        "builtin" => (T::BuiltinKw, "builtin"),
        "constexpr" => (T::ConstexprKw, "constexpr"),
        "new" => (T::New, "new"),
        "break" => (T::Builtin, "break"),
        "continue" => (T::Builtin, "continue"),
        "goto" => (T::Builtin, "goto"),
        "return" => (T::Builtin, "return"),
        "wait" => (T::Builtin, "wait"),
        "jumpdev" => (T::Builtin, "jumpdev"),
        "true" => (T::Bool, "true"),
        "false" => (T::Bool, "false"),
        "undefined" => (T::Undefined, "undefined"),
        _ => return None,
    })
}

const HASH_DIRECTIVES: &[(T, &str)] = &[
    (T::DevClose, "#/"),
    (T::Include, "#include"),
    (T::Using, "#using"),
    (T::UsingAnimtree, "#using_animtree"),
    (T::Precache, "#precache"),
    (T::Namespace, "#namespace"),
    (T::File, "#file"),
    (T::Constexpr, "#constexpr"),
    (T::Define, "#define"),
    (T::StaticAssert, "#static_assert"),
];

pub struct Lexed
{
    pub tokens: Vec<Token>,
    pub errors: Vec<Said>,
}

#[inline]
fn advance_str(slice: &str, line: &mut u32, col: &mut u32)
{
    for b in slice.bytes()
    {
        if b == b'\n'
        {
            *line += 1;
            *col = 0;
        }
        else if (b & 0xC0) != 0x80
        {
            *col += 1;
        }
    }
}

pub fn lex(text: &str) -> Lexed
{
    let s = text.as_bytes();
    let len = s.len();
    let mut tokens = Vec::with_capacity(len / 5 + 8);
    let mut errors = Vec::new();
    let (mut at, mut line, mut col) = (0usize, 1u32, 0u32);
    let _ = LITERALS;

    while at < len
    {
        let c = s[at];
        match c
        {
            b' ' | b'\t' =>
            {
                let start = at;
                at += 1;
                while at < len && (s[at] == b' ' || s[at] == b'\t')
                {
                    at += 1;
                }
                col += (at - start) as u32;
                continue;
            }
            b'\n' =>
            {
                line += 1;
                col = 0;
                at += 1;
                continue;
            }
            b'\r' =>
            {
                if at + 1 < len && s[at + 1] == b'\n'
                {
                    line += 1;
                    col = 0;
                    at += 2;
                }
                else
                {
                    col += 1;
                    at += 1;
                }
                continue;
            }
            b';' =>
            {
                tokens.push(Token {
                    kind: T::Semi,
                    text: Cow::Borrowed(";"),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b'(' =>
            {
                tokens.push(Token {
                    kind: T::LParen,
                    text: Cow::Borrowed("("),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b')' =>
            {
                tokens.push(Token {
                    kind: T::RParen,
                    text: Cow::Borrowed(")"),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b',' =>
            {
                tokens.push(Token {
                    kind: T::Comma,
                    text: Cow::Borrowed(","),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b'{' =>
            {
                tokens.push(Token {
                    kind: T::LBrace,
                    text: Cow::Borrowed("{"),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b'}' =>
            {
                tokens.push(Token {
                    kind: T::RBrace,
                    text: Cow::Borrowed("}"),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b'[' =>
            {
                tokens.push(Token {
                    kind: T::LBracket,
                    text: Cow::Borrowed("["),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b']' =>
            {
                tokens.push(Token {
                    kind: T::RBracket,
                    text: Cow::Borrowed("]"),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' =>
            {
                if matches!(c, b's' | b'r' | b't' | b'o') && s.get(at + 1) == Some(&b'"')
                {
                    let r = string_b(s, at + 1);
                    if let Some(n) = r.accept
                    {
                        let total = 1 + n;
                        let slice = &text[at..at + total];
                        tokens.push(Token {
                            kind: T::HashStr,
                            text: Cow::Owned(slice.to_owned()),
                            line,
                            col,
                        });
                        advance_str(slice, &mut line, &mut col);
                        at += total;
                        continue;
                    }
                }
                let mut end = at + 1;
                while end < len && alnum_b(s[end])
                {
                    end += 1;
                }
                let mut path_end = end;
                while path_end < len && (alnum_b(s[path_end]) || s[path_end] == b'/' || s[path_end] == b'\\')
                {
                    path_end += 1;
                }
                if path_end > at + 1
                {
                    let rest = &s[path_end..];
                    if rest.starts_with(b".gsc") || rest.starts_with(b".csc")
                    {
                        path_end += 4;
                    }
                }
                if path_end > end
                {
                    let n = path_end - at;
                    tokens.push(Token {
                        kind: T::Path,
                        text: Cow::Owned(text[at..path_end].to_owned()),
                        line,
                        col,
                    });
                    at = path_end;
                    col += n as u32;
                    continue;
                }
                let word = &text[at..end];
                let n = end - at;
                match keyword_exact(word)
                {
                    Some((kind, lit)) => tokens.push(Token {
                        kind,
                        text: Cow::Borrowed(lit),
                        line,
                        col,
                    }),
                    None => tokens.push(Token {
                        kind: T::Ident,
                        text: Cow::Owned(word.to_owned()),
                        line,
                        col,
                    }),
                }
                at = end;
                col += n as u32;
                continue;
            }
            b'0'..=b'9' =>
            {
                let mut best: Option<(usize, T)> = None;
                let mut offer = |r: Reach, k: T| {
                    if let Some(n) = r.accept
                        && best.is_none_or(|(b, _)| n > b)
                    {
                        best = Some((n, k));
                    }
                };
                offer(int10_b(s, at), T::Int10);
                offer(int_radix_b(s, at, T::Int16), T::Int16);
                offer(int_radix_b(s, at, T::Int8), T::Int8);
                offer(int_radix_b(s, at, T::Int2), T::Int2);
                offer(float_b(s, at), T::Float);
                if let Some((n, kind)) = best
                {
                    tokens.push(Token {
                        kind,
                        text: Cow::Owned(text[at..at + n].to_owned()),
                        line,
                        col,
                    });
                    at += n;
                    col += n as u32;
                    continue;
                }
            }
            b'"' =>
            {
                let r = string_b(s, at);
                if let Some(n) = r.accept
                {
                    let slice = &text[at..at + n];
                    tokens.push(Token {
                        kind: T::Str,
                        text: Cow::Owned(slice.to_owned()),
                        line,
                        col,
                    });
                    advance_str(slice, &mut line, &mut col);
                    at += n;
                    continue;
                }
                let end = (at + r.viable).min(len);
                let shown = text[at..end].escape_debug().to_string();
                errors.push(said(
                    line as usize,
                    col as usize + 1,
                    format!("token recognition error at: '{shown}'"),
                ));
                advance_str(&text[at..end], &mut line, &mut col);
                at = end.max(at + 1);
                continue;
            }
            b'=' =>
            {
                let (kind, lit) = match (s.get(at + 1), s.get(at + 2))
                {
                    (Some(b'='), Some(b'=')) => (T::EqEqEq, "==="),
                    (Some(b'='), _) => (T::EqEq, "=="),
                    (Some(b'>'), _) => (T::Arrow, "=>"),
                    _ => (T::Assign, "="),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'+' =>
            {
                let (kind, lit) = match s.get(at + 1)
                {
                    Some(b'+') => (T::PlusPlus, "++"),
                    Some(b'=') => (T::PlusAssign, "+="),
                    _ => (T::Plus, "+"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'-' =>
            {
                let mut best: (usize, T, Option<&'static str>) = match s.get(at + 1)
                {
                    Some(b'-') => (2, T::MinusMinus, Some("--")),
                    Some(b'=') => (2, T::MinusAssign, Some("-=")),
                    Some(b'>') => (2, T::ClassArrow, Some("->")),
                    _ => (1, T::Minus, Some("-")),
                };
                if s.get(at + 1).is_some_and(|&b| b.is_ascii_digit() || b == b'.')
                {
                    for (r, k) in [
                        (int10_b(s, at), T::Int10),
                        (int_radix_b(s, at, T::Int16), T::Int16),
                        (int_radix_b(s, at, T::Int8), T::Int8),
                        (int_radix_b(s, at, T::Int2), T::Int2),
                        (float_b(s, at), T::Float),
                    ]
                    {
                        if let Some(n) = r.accept
                            && n > best.0
                        {
                            best = (n, k, None);
                        }
                    }
                }
                let (n, kind, lit) = best;
                let t = match lit
                {
                    Some(l) => Cow::Borrowed(l),
                    None => Cow::Owned(text[at..at + n].to_owned()),
                };
                tokens.push(Token { kind, text: t, line, col });
                at += n;
                col += n as u32;
                continue;
            }
            b'*' =>
            {
                let (kind, lit) = if s.get(at + 1) == Some(&b'=')
                {
                    (T::MulAssign, "*=")
                }
                else
                {
                    (T::Star, "*")
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'/' =>
            {
                let (kind, lit) = match s.get(at + 1)
                {
                    Some(b'#') => (T::DevOpen, "/#"),
                    Some(b'=') => (T::DivAssign, "/="),
                    _ => (T::Slash, "/"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'%' =>
            {
                if s.get(at + 1) == Some(&b'"')
                {
                    if let Some(n) = string_b(s, at + 1).accept
                    {
                        let total = 1 + n;
                        let slice = &text[at..at + total];
                        tokens.push(Token {
                            kind: T::HashStr,
                            text: Cow::Owned(slice.to_owned()),
                            line,
                            col,
                        });
                        advance_str(slice, &mut line, &mut col);
                        at += total;
                        continue;
                    }
                }
                let (kind, lit) = if s.get(at + 1) == Some(&b'=')
                {
                    (T::ModAssign, "%=")
                }
                else
                {
                    (T::Percent, "%")
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'&' =>
            {
                if s.get(at + 1) == Some(&b'"')
                {
                    if let Some(n) = string_b(s, at + 1).accept
                    {
                        let total = 1 + n;
                        let slice = &text[at..at + total];
                        tokens.push(Token {
                            kind: T::IStr,
                            text: Cow::Owned(slice.to_owned()),
                            line,
                            col,
                        });
                        advance_str(slice, &mut line, &mut col);
                        at += total;
                        continue;
                    }
                }
                let (kind, lit) = match s.get(at + 1)
                {
                    Some(b'&') => (T::AndAnd, "&&"),
                    Some(b'=') => (T::AndAssign, "&="),
                    _ => (T::Amp, "&"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'|' =>
            {
                let (kind, lit) = match s.get(at + 1)
                {
                    Some(b'|') => (T::OrOr, "||"),
                    Some(b'=') => (T::OrAssign, "|="),
                    _ => (T::Pipe, "|"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'^' =>
            {
                let (kind, lit) = if s.get(at + 1) == Some(&b'=')
                {
                    (T::XorAssign, "^=")
                }
                else
                {
                    (T::Caret, "^")
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'!' =>
            {
                let (kind, lit) = match (s.get(at + 1), s.get(at + 2))
                {
                    (Some(b'='), Some(b'=')) => (T::NotEqEq, "!=="),
                    (Some(b'='), _) => (T::NotEq, "!="),
                    _ => (T::Bang, "!"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'~' =>
            {
                let (kind, lit) = if s.get(at + 1) == Some(&b'=')
                {
                    (T::TildeAssign, "~=")
                }
                else
                {
                    (T::Tilde, "~")
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'<' =>
            {
                let (kind, lit) = match (s.get(at + 1), s.get(at + 2))
                {
                    (Some(b'<'), Some(b'=')) => (T::ShlAssign, "<<="),
                    (Some(b'<'), _) => (T::Shl, "<<"),
                    (Some(b'='), Some(b'=')) => (T::LtEqEq, "<=="),
                    (Some(b'='), _) => (T::LtEq, "<="),
                    _ => (T::Lt, "<"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'>' =>
            {
                let (kind, lit) = match (s.get(at + 1), s.get(at + 2))
                {
                    (Some(b'>'), Some(b'=')) => (T::ShrAssign, ">>="),
                    (Some(b'>'), _) => (T::Shr, ">>"),
                    (Some(b'='), Some(b'=')) => (T::GtEqEq, ">=="),
                    (Some(b'='), _) => (T::GtEq, ">="),
                    _ => (T::Gt, ">"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b':' =>
            {
                let (kind, lit) = if s.get(at + 1) == Some(&b':')
                {
                    (T::Scope, "::")
                }
                else
                {
                    (T::Colon, ":")
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'?' =>
            {
                let (kind, lit) = match s.get(at + 1)
                {
                    Some(b'?') => (T::Coalesce, "??"),
                    Some(b'.') => (T::QuestionDot, "?."),
                    _ => (T::Question, "?"),
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'.' =>
            {
                if s.get(at + 1).is_some_and(|b| b.is_ascii_digit())
                {
                    if let Some(n) = float_b(s, at).accept
                    {
                        tokens.push(Token {
                            kind: T::Float,
                            text: Cow::Owned(text[at..at + n].to_owned()),
                            line,
                            col,
                        });
                        at += n;
                        col += n as u32;
                        continue;
                    }
                }
                let (kind, lit) = if s.get(at + 1) == Some(&b'.') && s.get(at + 2) == Some(&b'.')
                {
                    (T::Ellipsis, "...")
                }
                else
                {
                    (T::Dot, ".")
                };
                let n = lit.len();
                tokens.push(Token {
                    kind,
                    text: Cow::Borrowed(lit),
                    line,
                    col,
                });
                at += n;
                col += n as u32;
                continue;
            }
            b'@' =>
            {
                if s.get(at + 1) == Some(&b'"')
                {
                    if let Some(n) = string_b(s, at + 1).accept
                    {
                        let total = 1 + n;
                        let slice = &text[at..at + total];
                        tokens.push(Token {
                            kind: T::HashStr,
                            text: Cow::Owned(slice.to_owned()),
                            line,
                            col,
                        });
                        advance_str(slice, &mut line, &mut col);
                        at += total;
                        continue;
                    }
                }
                tokens.push(Token {
                    kind: T::At,
                    text: Cow::Borrowed("@"),
                    line,
                    col,
                });
                at += 1;
                col += 1;
                continue;
            }
            b'$' =>
            {
                if s.get(at + 1).is_some_and(|&b| alpha_b(b))
                {
                    let n = 2 + digits_b(s, at + 2, alnum_b);
                    tokens.push(Token {
                        kind: T::AnimTree,
                        text: Cow::Owned(text[at..at + n].to_owned()),
                        line,
                        col,
                    });
                    at += n;
                    col += n as u32;
                    continue;
                }
            }
            b'#' =>
            {
                let mut best: Option<(usize, T, Option<&'static str>)> = None;
                let rest = &s[at..];
                for &(kind, word) in HASH_DIRECTIVES
                {
                    if rest.starts_with(word.as_bytes()) && best.is_none_or(|(b, ..)| word.len() > b)
                    {
                        best = Some((word.len(), kind, Some(word)));
                    }
                }
                if s.get(at + 1).is_some_and(|&b| alpha_b(b))
                {
                    let n = 2 + digits_b(s, at + 2, alnum_b);
                    if best.is_none_or(|(b, ..)| n > b)
                    {
                        best = Some((n, T::ScrHash, None));
                    }
                }
                let pfx = 1 + digits_b(s, at + 1, |b| b.is_ascii_alphanumeric());
                if s.get(at + pfx) == Some(&b'"')
                {
                    if let Some(sn) = string_b(s, at + pfx).accept
                    {
                        let total = pfx + sn;
                        if best.is_none_or(|(b, ..)| total > b)
                        {
                            best = Some((total, T::HashStr, None));
                        }
                    }
                }
                if let Some((n, kind, lit)) = best
                {
                    let slice = &text[at..at + n];
                    let t = match lit
                    {
                        Some(l) => Cow::Borrowed(l),
                        None => Cow::Owned(slice.to_owned()),
                    };
                    tokens.push(Token { kind, text: t, line, col });
                    if kind == T::HashStr
                    {
                        advance_str(slice, &mut line, &mut col);
                    }
                    else
                    {
                        col += n as u32;
                    }
                    at += n;
                    continue;
                }
            }
            _ => {}
        }

        let mut viable = 0usize;
        if c == b'$'
        {
            viable = 1;
        }
        else if c == b'#'
        {
            viable = 1;
            let rest = &s[at..];
            for &(_, word) in HASH_DIRECTIVES
            {
                let mut n = 0;
                for (i, &wb) in word.as_bytes().iter().enumerate()
                {
                    if rest.get(i) == Some(&wb)
                    {
                        n = i + 1;
                    }
                    else
                    {
                        break;
                    }
                }
                viable = viable.max(n);
            }
            let pfx = 1 + digits_b(s, at + 1, |b| b.is_ascii_alphanumeric());
            let r = string_b(s, at + pfx);
            viable = viable.max(pfx + r.viable);
        }
        let next_char_end = |pos: usize| -> usize {
            if pos >= len
            {
                return len;
            }
            let mut p = pos + 1;
            while p < len && (s[p] & 0xC0) == 0x80
            {
                p += 1;
            }
            p
        };
        let end = next_char_end((at + viable).min(len));
        let shown = text[at..end].escape_debug().to_string();
        errors.push(said(
            line as usize,
            col as usize + 1,
            format!("token recognition error at: '{shown}'"),
        ));
        let to = end.max(next_char_end(at));
        advance_str(&text[at..to], &mut line, &mut col);
        at = to;
    }
    tokens.push(Token {
        kind: T::Eof,
        text: Cow::Borrowed("<EOF>"),
        line,
        col,
    });
    Lexed { tokens, errors }
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn kinds(text: &str) -> Vec<(T, String)>
    {
        lex(text)
            .tokens
            .into_iter()
            .filter(|t| t.kind != T::Eof)
            .map(|t| (t.kind, t.text.into_owned()))
            .collect()
    }

    fn pre(text: &str) -> (String, Vec<Said>)
    {
        let none = |_: &str| None;
        let mut p = Preprocessor::new(crate::jup::vm::MWIII.defines, &none, false, false);
        let mut data = format!("{text}\n").into_bytes();
        let mut errors = Vec::new();
        p.run(&mut data, &mut errors);
        (String::from_utf8(data).unwrap(), errors)
    }

    #[test]
    fn longest_match_as_antlr()
    {
        assert_eq!(kinds("x-1"), vec![(T::Ident, "x".into()), (T::Int10, "-1".into())]);
        assert_eq!(
            kinds("x - 1"),
            vec![(T::Ident, "x".into()), (T::Minus, "-".into()), (T::Int10, "1".into())]
        );
        assert_eq!(kinds("a/b"), vec![(T::Path, "a/b".into())]);
        assert_eq!(kinds("in index"), vec![(T::In, "in".into()), (T::Ident, "index".into())]);
        assert_eq!(kinds("#include"), vec![(T::Include, "#include".into())]);
        assert_eq!(kinds("#includes"), vec![(T::ScrHash, "#includes".into())]);
        assert_eq!(kinds("0x"), vec![(T::Int8, "0".into()), (T::Ident, "x".into())]);
        assert_eq!(kinds("0b"), vec![(T::Int2, "0b".into())]);
        assert_eq!(
            kinds("1.5e3 .5 1."),
            vec![(T::Float, "1.5e3".into()), (T::Float, ".5".into()), (T::Float, "1.".into())]
        );
        assert_eq!(
            kinds("s\"x\" &\"y\" #\"z\""),
            vec![
                (T::HashStr, "s\"x\"".into()),
                (T::IStr, "&\"y\"".into()),
                (T::HashStr, "#\"z\"".into())
            ]
        );
        assert_eq!(
            kinds("wait waittill"),
            vec![(T::Builtin, "wait".into()), (T::Ident, "waittill".into())]
        );
        assert_eq!(kinds("level.gscx")[0], (T::Path, "level.gsc".into()));
    }

    #[test]
    fn unknown_text_is_skipped_with_the_next_character()
    {
        let lexed = lex("a $; b");
        assert_eq!(lexed.errors.len(), 1);
        let texts: Vec<&str> = lexed.tokens.iter().map(|t| &*t.text).collect();
        assert_eq!(texts, vec!["a", "b", "<EOF>"]);
        let lexed = lex("x = \"abc;\ny();");
        assert_eq!(lexed.tokens.len(), 3);
    }

    #[test]
    fn preprocessor_keeps_acts_rules()
    {
        let (out, errors) = pre("#define AB 5\nx = AB;\n// note\n#ifdef _JUP\ny = 1;\n#else\ny = 2;\n#endif");
        assert!(errors.is_empty(), "{errors:?}");
        let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
        assert_eq!(lines[1], "x =  5;");
        assert_eq!(lines[2], "");
        assert_eq!(lines[4], "y = 1;");
        assert_eq!(lines[6], "");
        let (out, _) = pre("#define LONG 123456\nx = LONG;\n#define B 2\nB;");
        assert!(out.contains("#define B 2"), "{out}");
        let (_, errors) = pre("#ifdef X\n");
        assert_eq!(errors[0].said, "end of file before the end of all the if");
        let (_, errors) = pre("a /* b");
        assert_eq!(errors[0].said, "no end for multiline comments");
    }
}
