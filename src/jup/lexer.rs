use crate::fault::Pos;

#[derive(Clone, Debug)]
pub struct Said {
    pub pos: Pos,
    pub said: String,
}

impl Said {
    pub fn at(pos: Pos, said: impl Into<String>) -> Said {
        Said { pos, said: said.into() }
    }
}

pub fn said(line: usize, col: usize, said: impl Into<String>) -> Said {
    let (line, col) = (line as u32, col as u32);

    Said::at(Pos { file: 0, line, col }, said)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum T {
    DevOpen,
    DevClose,
    Include,
    Using,
    Semi,
    UsingAnimtree,
    LParen,
    RParen,
    Precache,
    Comma,
    Namespace,
    File,
    Constexpr,
    Define,
    Assign,
    StaticAssert,
    Class,
    Colon,
    LBrace,
    RBrace,
    Var,
    Function,
    Private,
    Autoexec,
    EventHandler,
    LBracket,
    RBracket,
    Arrow,
    Detour,
    Lt,
    Gt,
    Scope,
    Star,
    Amp,
    Ellipsis,
    For,
    While,
    Do,
    Foreach,
    In,
    If,
    Else,
    Switch,
    Case,
    Default,
    NopLower,
    NopUpper,
    DevOpCamel,
    DevOpLower,
    DevOpTitle,
    ClassArrow,
    Question,
    PlusAssign,
    MinusAssign,
    DivAssign,
    MulAssign,
    ModAssign,
    AndAssign,
    OrAssign,
    XorAssign,
    ShlAssign,
    ShrAssign,
    TildeAssign,
    Coalesce,
    OrOr,
    AndAnd,
    Pipe,
    Caret,
    NotEq,
    EqEq,
    NotEqEq,
    EqEqEq,
    LtEq,
    GtEq,
    LtEqEq,
    GtEqEq,
    Shl,
    Shr,
    Plus,
    Minus,
    Slash,
    Percent,
    Bang,
    Tilde,
    PlusPlus,
    MinusMinus,
    Is,
    Not,
    Thread,
    ChildThread,
    ThreadEndOn,
    BuiltinKw,
    Dot,
    QuestionDot,
    ConstexprKw,
    At,
    New,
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

#[derive(Clone, Debug)]
pub struct Token<'a> {
    pub kind: T,
    pub text: &'a str,
    pub line: u32,
    pub col: u32,
}

impl Token<'_> {
    pub fn pos(&self) -> Pos {
        Pos {
            file: 0,
            line: self.line,
            col: self.col + 1,
        }
    }
}

#[inline]
fn alpha_b(c: u8) -> bool {
    c == b'_' || c.is_ascii_alphabetic()
}

#[inline]
pub fn alnum_b(c: u8) -> bool {
    c == b'_' || c.is_ascii_alphanumeric()
}

#[derive(Clone, Copy, Default)]
struct Reach {
    accept: Option<usize>,
    viable: usize,
}

#[inline]
fn run_b(s: &[u8], at: usize, ok: impl Fn(u8) -> bool) -> usize {
    let mut i = at;
    while i < s.len() && ok(s[i]) {
        i += 1;
    }

    i - at
}

#[inline]
fn int10_b(s: &[u8], at: usize) -> Reach {
    let i = at + usize::from(s.get(at) == Some(&b'-'));

    match s.get(i) {
        Some(&c) if (b'1'..=b'9').contains(&c) => {
            let n = i + 1 + run_b(s, i + 1, |c| c.is_ascii_digit()) - at;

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
fn int_radix_b(s: &[u8], at: usize, kind: T) -> Reach {
    let i = at + usize::from(s.get(at) == Some(&b'-'));
    if s.get(i) != Some(&b'0') {
        return Reach {
            accept: None,
            viable: i - at,
        };
    }

    let i = i + 1;

    match kind {
        T::Int8 => {
            let n = i + run_b(s, i, |c| (b'0'..=b'7').contains(&c)) - at;

            Reach {
                accept: Some(n),
                viable: n,
            }
        }
        T::Int16 => {
            if !matches!(s.get(i), Some(b'x' | b'X')) {
                return Reach {
                    accept: None,
                    viable: i - at,
                };
            }

            let d = run_b(s, i + 1, |c| c.is_ascii_hexdigit());
            let n = i + 1 + d - at;

            match d {
                0 => Reach { accept: None, viable: n },
                _ => Reach {
                    accept: Some(n),
                    viable: n,
                },
            }
        }
        _ => {
            if !matches!(s.get(i), Some(b'b' | b'B')) {
                return Reach {
                    accept: None,
                    viable: i - at,
                };
            }

            let d = run_b(s, i + 1, |c| c == b'0' || c == b'1');
            let n = i + 1 + d - at;

            Reach {
                accept: Some(n),
                viable: n,
            }
        }
    }
}

#[inline]
fn float_b(s: &[u8], at: usize) -> Reach {
    let mut i = at + usize::from(s.get(at) == Some(&b'-'));
    let whole = run_b(s, i, |c| c.is_ascii_digit());
    i += whole;

    let exponent = |i: usize| -> (Option<usize>, usize) {
        if !matches!(s.get(i), Some(b'e' | b'E')) {
            return (None, i);
        }

        let mut j = i + 1;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1;
        }

        let d = run_b(s, j, |c| c.is_ascii_digit());

        match d {
            0 => (None, j),
            _ => (Some(j + d), j + d),
        }
    };

    if s.get(i) == Some(&b'.') {
        let frac = run_b(s, i + 1, |c| c.is_ascii_digit());
        if whole == 0 && frac == 0 {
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

    if whole == 0 {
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
fn string_b(s: &[u8], at: usize) -> Reach {
    if s.get(at) != Some(&b'"') {
        return Reach::default();
    }

    let mut i = at + 1;
    while i < s.len() {
        match s[i] {
            b'"' => {
                return Reach {
                    accept: Some(i + 1 - at),
                    viable: i + 1 - at,
                };
            }
            b'\\' => {
                i += 1;
                if i >= s.len() {
                    return Reach {
                        accept: None,
                        viable: s.len() - at,
                    };
                }

                i += 1;
                while i < s.len() && (s[i] & 0xC0) == 0x80 {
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
fn keyword_exact(word: &str) -> Option<T> {
    Some(match word {
        "class" => T::Class,
        "var" => T::Var,
        "function" => T::Function,
        "private" => T::Private,
        "autoexec" => T::Autoexec,
        "event_handler" => T::EventHandler,
        "detour" => T::Detour,
        "for" => T::For,
        "while" => T::While,
        "do" => T::Do,
        "foreach" => T::Foreach,
        "in" => T::In,
        "if" => T::If,
        "else" => T::Else,
        "switch" => T::Switch,
        "case" => T::Case,
        "default" => T::Default,
        "nop" => T::NopLower,
        "Nop" => T::NopUpper,
        "DevOp" => T::DevOpCamel,
        "devop" => T::DevOpLower,
        "Devop" => T::DevOpTitle,
        "is" => T::Is,
        "not" => T::Not,
        "thread" => T::Thread,
        "childthread" => T::ChildThread,
        "threadendon" => T::ThreadEndOn,
        "builtin" => T::BuiltinKw,
        "constexpr" => T::ConstexprKw,
        "new" => T::New,
        "break" => T::Builtin,
        "continue" => T::Builtin,
        "goto" => T::Builtin,
        "return" => T::Builtin,
        "wait" => T::Builtin,
        "jumpdev" => T::Builtin,
        "true" => T::Bool,
        "false" => T::Bool,
        "undefined" => T::Undefined,
        _ => return None,
    })
}

pub fn word(name: &str) -> bool {
    crate::names::identifier(name) && keyword_exact(name).is_none() && super::hash::pattern(name.as_bytes()).is_none()
}

pub fn plain_word(name: &str) -> bool {
    word(name)
        && !name.starts_with("gsc")
        && !name.starts_with("csc")
        && !(name.starts_with('_') && !name.bytes().any(|b| b.is_ascii_lowercase()))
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

pub struct Lexed<'a> {
    pub tokens: Vec<Token<'a>>,
    pub errors: Vec<Said>,
}

#[inline]
fn advance_str(slice: &str, line: &mut u32, col: &mut u32) {
    for b in slice.bytes() {
        if b == b'\n' {
            *line += 1;
            *col = 0;
        } else if (b & 0xC0) != 0x80 {
            *col += 1;
        }
    }
}

#[inline]
fn number_b(s: &[u8], at: usize) -> Option<(T, usize)> {
    let mut best: Option<(T, usize)> = None;
    for (r, kind) in [
        (int10_b(s, at), T::Int10),
        (int_radix_b(s, at, T::Int16), T::Int16),
        (int_radix_b(s, at, T::Int8), T::Int8),
        (int_radix_b(s, at, T::Int2), T::Int2),
        (float_b(s, at), T::Float),
    ] {
        if let Some(n) = r.accept
            && best.is_none_or(|(_, b)| n > b)
        {
            best = Some((kind, n));
        }
    }

    best
}

#[inline]
fn word_b(text: &str, at: usize) -> (T, usize) {
    let s = text.as_bytes();
    if matches!(s[at], b's' | b'r' | b't' | b'o')
        && let Some(n) = string_b(s, at + 1).accept
    {
        return (T::HashStr, 1 + n);
    }

    let end = at + 1 + run_b(s, at + 1, alnum_b);
    let mut path_end = end + run_b(s, end, |c| alnum_b(c) || c == b'/' || c == b'\\');
    if path_end > at + 1 && (s[path_end..].starts_with(b".gsc") || s[path_end..].starts_with(b".csc")) {
        path_end += 4;
    }

    match path_end > end {
        true => (T::Path, path_end - at),
        false => (keyword_exact(&text[at..end]).unwrap_or(T::Ident), end - at),
    }
}

#[inline]
fn hash_b(s: &[u8], at: usize) -> Option<(T, usize)> {
    let rest = &s[at..];
    let mut best: Option<(T, usize)> = None;
    for &(kind, word) in HASH_DIRECTIVES {
        if rest.starts_with(word.as_bytes()) && best.is_none_or(|(_, b)| word.len() > b) {
            best = Some((kind, word.len()));
        }
    }

    if s.get(at + 1).is_some_and(|&b| alpha_b(b)) {
        let n = 2 + run_b(s, at + 2, alnum_b);
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((T::ScrHash, n));
        }
    }

    let pfx = 1 + run_b(s, at + 1, |b| b.is_ascii_alphanumeric());
    if let Some(n) = string_b(s, at + pfx).accept
        && best.is_none_or(|(_, b)| pfx + n > b)
    {
        best = Some((T::HashStr, pfx + n));
    }

    best
}

fn viable_b(s: &[u8], at: usize) -> usize {
    match s[at] {
        b'"' => string_b(s, at).viable,
        b'$' => 1,
        b'#' => {
            let same = |word: &str| word.bytes().zip(&s[at..]).take_while(|(a, b)| a == *b).count();
            let word = HASH_DIRECTIVES.iter().map(|(_, word)| same(word)).max().unwrap_or(0);
            let pfx = 1 + run_b(s, at + 1, |b| b.is_ascii_alphanumeric());

            word.max(pfx + string_b(s, at + pfx).viable)
        }
        _ => 0,
    }
}

pub fn lex(text: &str) -> Lexed<'_> {
    let s = text.as_bytes();
    let len = s.len();
    let mut tokens = Vec::with_capacity(len / 5 + 8);
    let mut errors = Vec::new();
    let (mut at, mut line, mut col) = (0usize, 1u32, 0u32);

    while at < len {
        let c = s[at];
        let (next, after) = (s.get(at + 1).copied(), s.get(at + 2).copied());
        let quoted = || string_b(s, at + 1).accept.map(|n| 1 + n);
        let found = match c {
            b' ' | b'\t' => {
                let start = at;
                at += 1;

                while at < len && (s[at] == b' ' || s[at] == b'\t') {
                    at += 1;
                }

                col += (at - start) as u32;
                continue;
            }
            b'\n' => {
                line += 1;
                col = 0;
                at += 1;
                continue;
            }
            b'\r' => {
                if next == Some(b'\n') {
                    line += 1;
                    col = 0;
                    at += 2;
                } else {
                    col += 1;
                    at += 1;
                }

                continue;
            }
            b';' => Some((T::Semi, 1)),
            b'(' => Some((T::LParen, 1)),
            b')' => Some((T::RParen, 1)),
            b',' => Some((T::Comma, 1)),
            b'{' => Some((T::LBrace, 1)),
            b'}' => Some((T::RBrace, 1)),
            b'[' => Some((T::LBracket, 1)),
            b']' => Some((T::RBracket, 1)),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => Some(word_b(text, at)),
            b'0'..=b'9' => number_b(s, at),
            b'"' => string_b(s, at).accept.map(|n| (T::Str, n)),
            b'=' => Some(match (next, after) {
                (Some(b'='), Some(b'=')) => (T::EqEqEq, 3),
                (Some(b'='), _) => (T::EqEq, 2),
                (Some(b'>'), _) => (T::Arrow, 2),
                _ => (T::Assign, 1),
            }),
            b'+' => Some(match next {
                Some(b'+') => (T::PlusPlus, 2),
                Some(b'=') => (T::PlusAssign, 2),
                _ => (T::Plus, 1),
            }),
            b'-' => Some(match next {
                Some(b'-') => (T::MinusMinus, 2),
                Some(b'=') => (T::MinusAssign, 2),
                Some(b'>') => (T::ClassArrow, 2),
                Some(b'0'..=b'9' | b'.') => number_b(s, at).unwrap_or((T::Minus, 1)),
                _ => (T::Minus, 1),
            }),
            b'*' => Some(match next {
                Some(b'=') => (T::MulAssign, 2),
                _ => (T::Star, 1),
            }),
            b'/' => Some(match next {
                Some(b'#') => (T::DevOpen, 2),
                Some(b'=') => (T::DivAssign, 2),
                _ => (T::Slash, 1),
            }),
            b'%' => Some(match (quoted(), next) {
                (Some(n), _) => (T::HashStr, n),
                (_, Some(b'=')) => (T::ModAssign, 2),
                _ => (T::Percent, 1),
            }),
            b'&' => Some(match (quoted(), next) {
                (Some(n), _) => (T::IStr, n),
                (_, Some(b'&')) => (T::AndAnd, 2),
                (_, Some(b'=')) => (T::AndAssign, 2),
                _ => (T::Amp, 1),
            }),
            b'|' => Some(match next {
                Some(b'|') => (T::OrOr, 2),
                Some(b'=') => (T::OrAssign, 2),
                _ => (T::Pipe, 1),
            }),
            b'^' => Some(match next {
                Some(b'=') => (T::XorAssign, 2),
                _ => (T::Caret, 1),
            }),
            b'!' => Some(match (next, after) {
                (Some(b'='), Some(b'=')) => (T::NotEqEq, 3),
                (Some(b'='), _) => (T::NotEq, 2),
                _ => (T::Bang, 1),
            }),
            b'~' => Some(match next {
                Some(b'=') => (T::TildeAssign, 2),
                _ => (T::Tilde, 1),
            }),
            b'<' => Some(match (next, after) {
                (Some(b'<'), Some(b'=')) => (T::ShlAssign, 3),
                (Some(b'<'), _) => (T::Shl, 2),
                (Some(b'='), Some(b'=')) => (T::LtEqEq, 3),
                (Some(b'='), _) => (T::LtEq, 2),
                _ => (T::Lt, 1),
            }),
            b'>' => Some(match (next, after) {
                (Some(b'>'), Some(b'=')) => (T::ShrAssign, 3),
                (Some(b'>'), _) => (T::Shr, 2),
                (Some(b'='), Some(b'=')) => (T::GtEqEq, 3),
                (Some(b'='), _) => (T::GtEq, 2),
                _ => (T::Gt, 1),
            }),
            b':' => Some(match next {
                Some(b':') => (T::Scope, 2),
                _ => (T::Colon, 1),
            }),
            b'?' => Some(match next {
                Some(b'?') => (T::Coalesce, 2),
                Some(b'.') => (T::QuestionDot, 2),
                _ => (T::Question, 1),
            }),
            b'.' => Some(match (next, after) {
                (Some(b'0'..=b'9'), _) => (T::Float, float_b(s, at).accept.unwrap_or(1)),
                (Some(b'.'), Some(b'.')) => (T::Ellipsis, 3),
                _ => (T::Dot, 1),
            }),
            b'@' => Some(quoted().map_or((T::At, 1), |n| (T::HashStr, n))),
            b'$' if next.is_some_and(alpha_b) => Some((T::AnimTree, 2 + run_b(s, at + 2, alnum_b))),
            b'#' => hash_b(s, at),
            _ => None,
        };

        if let Some((kind, n)) = found {
            let slice = &text[at..at + n];
            tokens.push(Token {
                kind,
                text: slice,
                line,
                col,
            });

            match kind {
                T::Str | T::IStr | T::HashStr => advance_str(slice, &mut line, &mut col),
                _ => col += n as u32,
            }

            at += n;
            continue;
        }

        let next_char_end = |pos: usize| match pos >= len {
            true => len,
            false => pos + 1 + run_b(s, pos + 1, |c| c & 0xC0 == 0x80),
        };

        let end = next_char_end((at + viable_b(s, at)).min(len));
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
        text: "<EOF>",
        line,
        col,
    });

    Lexed { tokens, errors }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(T, String)> {
        lex(text)
            .tokens
            .into_iter()
            .filter(|t| t.kind != T::Eof)
            .map(|t| (t.kind, t.text.to_owned()))
            .collect()
    }

    #[test]
    fn longest_match_as_antlr() {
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
    fn unknown_text_is_skipped_with_the_next_character() {
        let lexed = lex("a $; b");
        assert_eq!(lexed.errors.len(), 1);

        let texts: Vec<&str> = lexed.tokens.iter().map(|t| t.text).collect();
        assert_eq!(texts, vec!["a", "b", "<EOF>"]);

        let lexed = lex("x = \"abc;\ny();");
        assert_eq!(lexed.tokens.len(), 3);
    }
}
