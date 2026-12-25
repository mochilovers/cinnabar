#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind
{
    Name,
    Keyword,
    Number,
    Str,
    Comment,
    Directive,
    Dev,
    Sign,
    Bad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token
{
    pub kind: Kind,
    pub at: usize,
    pub len: usize,
    pub line: usize,
    pub col: usize,
}

impl Token
{
    pub fn text<'a>(&self, source: &'a str) -> &'a str
    {
        &source[self.at..self.at + self.len]
    }

    pub fn is(&self, source: &str, sign: &str) -> bool
    {
        self.kind == Kind::Sign && self.text(source) == sign
    }
}

pub const KEYWORDS: [&str; 30] = [
    "if",
    "else",
    "for",
    "foreach",
    "while",
    "do",
    "switch",
    "return",
    "wait",
    "waitframe",
    "waittill",
    "waittillmatch",
    "waittillframeend",
    "notify",
    "endon",
    "thread",
    "childthread",
    "break",
    "continue",
    "case",
    "default",
    "true",
    "false",
    "undefined",
    "self",
    "level",
    "game",
    "function",
    "private",
    "autoexec",
];

pub const RESERVED: [&str; 17] = [
    "in",
    "thisthread",
    "call",
    "breakpoint",
    "prof_begin",
    "prof_end",
    "assert",
    "assertex",
    "assertmsg",
    "size",
    "anim",
    "isdefined",
    "istrue",
    "const",
    "var",
    "animtree",
    "is_defined",
];

pub fn reserved(word: &str) -> bool
{
    let low = word.to_ascii_lowercase();
    KEYWORDS.contains(&low.as_str()) || RESERVED.contains(&low.as_str())
}

const TWO: [&str; 21] = [
    "::", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "^=", "->", "<<", ">>", "[[",
];

pub fn lex(source: &str) -> Vec<Token>
{
    let bytes = source.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 4);
    let (mut i, mut line, mut line_start) = (0usize, 0usize, 0usize);
    let mut fresh = true;
    while i < bytes.len()
    {
        let c = bytes[i];
        let begin = i;
        let col = i - line_start;
        let mut push = |kind: Kind, len: usize, line: usize| {
            out.push(Token {
                kind,
                at: begin,
                len,
                line,
                col,
            })
        };
        match c
        {
            b'\n' =>
            {
                i += 1;
                line += 1;
                line_start = i;
                fresh = true;
                continue;
            }
            b' ' | b'\t' | b'\r' =>
            {
                i += 1;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') =>
            {
                while i < bytes.len() && bytes[i] != b'\n'
                {
                    i += 1;
                }
                push(Kind::Comment, i - begin, line);
            }
            b'/' if matches!(bytes.get(i + 1), Some(b'*') | Some(b'@')) =>
            {
                let close = if bytes[i + 1] == b'*' { b'*' } else { b'@' };
                let started = line;
                i += 2;
                while i < bytes.len() && !(bytes[i] == close && bytes.get(i + 1) == Some(&b'/'))
                {
                    if bytes[i] == b'\n'
                    {
                        line += 1;
                        line_start = i + 1;
                    }
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                push(Kind::Comment, i - begin, started);
            }
            b'/' if bytes.get(i + 1) == Some(&b'#') =>
            {
                i += 2;
                push(Kind::Dev, 2, line);
            }
            b'#' if bytes.get(i + 1) == Some(&b'/') =>
            {
                i += 2;
                push(Kind::Dev, 2, line);
            }
            b'#' if bytes.get(i + 1) == Some(&b'"') =>
            {
                i = string_end(bytes, i + 1);
                push(Kind::Str, i - begin, line);
            }
            b'#' if fresh =>
            {
                while i < bytes.len() && bytes[i] != b'\n'
                {
                    i += 1;
                }
                let len = source[begin..i].trim_end().len();
                push(Kind::Directive, len, line);
            }
            b'"' =>
            {
                i = string_end(bytes, i);
                push(Kind::Str, i - begin, line);
            }
            b'&' if bytes.get(i + 1) == Some(&b'"') =>
            {
                i = string_end(bytes, i + 1);
                push(Kind::Str, i - begin, line);
            }
            b'0'..=b'9' =>
            {
                if c == b'0' && matches!(bytes.get(i + 1), Some(b'x') | Some(b'X'))
                {
                    i += 2;
                    while i < bytes.len() && bytes[i].is_ascii_hexdigit()
                    {
                        i += 1;
                    }
                }
                else
                {
                    while i < bytes.len()
                        && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)))
                    {
                        i += 1;
                    }
                }
                push(Kind::Number, i - begin, line);
            }
            b'.' if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) =>
            {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit()
                {
                    i += 1;
                }
                push(Kind::Number, i - begin, line);
            }
            c if c.is_ascii_alphabetic() || c == b'_' =>
            {
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric()
                        || bytes[i] == b'_'
                        || (bytes[i] == b'\\' && bytes.get(i + 1).is_some_and(|n| n.is_ascii_alphanumeric() || *n == b'_')))
                {
                    i += 1;
                }
                let word = &source[begin..i];
                let kind = if KEYWORDS.iter().any(|k| word.eq_ignore_ascii_case(k))
                {
                    Kind::Keyword
                }
                else
                {
                    Kind::Name
                };
                push(kind, i - begin, line);
            }
            c if c.is_ascii() =>
            {
                let two = source.get(i..i + 2).filter(|t| TWO.contains(t));
                let len = two.map_or(1, |_| 2);
                i += len;
                let known = two.is_some() || b"(){}[],.:;?+-*/%&|^!~=<>#$@\\'".contains(&c);
                push(if known { Kind::Sign } else { Kind::Bad }, len, line);
            }
            _ =>
            {
                let len = source[i..].chars().next().map_or(1, char::len_utf8);
                i += len;
                push(Kind::Bad, len, line);
            }
        }
        fresh = false;
    }
    out
}

fn string_end(bytes: &[u8], mut i: usize) -> usize
{
    i += 1;
    while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\n'
    {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] != b'\n'
        {
            i += 1;
        }
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'"' { i + 1 } else { i }
}

pub fn code(tokens: &[Token]) -> impl Iterator<Item = &Token>
{
    tokens.iter().filter(|t| t.kind != Kind::Comment)
}

pub fn uncommented(source: &str) -> String
{
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let blank = |out: &mut [u8], from: usize, to: usize| {
        for b in &mut out[from..to]
        {
            if !matches!(*b, b'\n' | b'\r')
            {
                *b = b' ';
            }
        }
    };
    let (mut i, mut fresh) = (0usize, true);
    while i < bytes.len()
    {
        let begin = i;
        match bytes[i]
        {
            b'\n' =>
            {
                i += 1;
                fresh = true;
                continue;
            }
            b' ' | b'\t' | b'\r' =>
            {
                i += 1;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') =>
            {
                while i < bytes.len() && bytes[i] != b'\n'
                {
                    i += 1;
                }
                blank(&mut out, begin, i);
            }
            b'/' if matches!(bytes.get(i + 1), Some(b'*') | Some(b'@')) =>
            {
                let close = if bytes[i + 1] == b'*' { b'*' } else { b'@' };
                i += 2;
                while i < bytes.len() && !(bytes[i] == close && bytes.get(i + 1) == Some(&b'/'))
                {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                blank(&mut out, begin, i);
            }
            b'/' if bytes.get(i + 1) == Some(&b'#') => i += 2,
            b'#' if bytes.get(i + 1) == Some(&b'/') => i += 2,
            b'#' | b'&' if bytes.get(i + 1) == Some(&b'"') => i = string_end(bytes, i + 1),
            b'#' if fresh =>
            {
                while i < bytes.len() && bytes[i] != b'\n'
                {
                    i += 1;
                }
            }
            b'"' => i = string_end(bytes, i),
            _ => i += 1,
        }
        fresh = false;
    }
    String::from_utf8(out).unwrap_or_else(|_| source.to_string())
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn kinds(source: &str) -> Vec<(Kind, &str)>
    {
        lex(source).iter().map(|t| (t.kind, t.text(source))).collect()
    }

    #[test]
    fn a_script_is_read_into_tokens_with_their_places()
    {
        let source = "#include maps\\mp\\_utility;\nmain()\n{\n\tself thread maps\\mp\\_utility::waitfor( 0.5, \"go\" ); // go\n\t/# iprintln( &\"HI\" ); #/\n}\n";
        let got = kinds(source);
        assert_eq!(got[0], (Kind::Directive, "#include maps\\mp\\_utility;"));
        assert_eq!(got[1], (Kind::Name, "main"));
        assert!(
            got.contains(&(Kind::Keyword, "thread"))
                && got.contains(&(Kind::Name, "maps\\mp\\_utility"))
                && got.contains(&(Kind::Sign, "::"))
        );
        assert!(got.contains(&(Kind::Number, "0.5")) && got.contains(&(Kind::Str, "\"go\"")) && got.contains(&(Kind::Comment, "// go")));
        assert!(got.contains(&(Kind::Dev, "/#")) && got.contains(&(Kind::Dev, "#/")) && got.contains(&(Kind::Str, "&\"HI\"")));
        let tokens = lex(source);
        let waitfor = tokens.iter().find(|t| t.text(source) == "waitfor").unwrap();
        assert_eq!((waitfor.line, waitfor.col), (3, 31));
    }

    #[test]
    fn what_is_broken_is_read_all_the_same()
    {
        assert_eq!(
            kinds("x = \"no end\ny = #\"hash\";"),
            vec![
                (Kind::Name, "x"),
                (Kind::Sign, "="),
                (Kind::Str, "\"no end"),
                (Kind::Name, "y"),
                (Kind::Sign, "="),
                (Kind::Str, "#\"hash\""),
                (Kind::Sign, ";")
            ]
        );
        assert_eq!(kinds("/* never closed\nstill"), vec![(Kind::Comment, "/* never closed\nstill")]);
        assert_eq!(
            kinds("/@ doc @/ a\\b ß").iter().map(|k| k.0).collect::<Vec<_>>(),
            [Kind::Comment, Kind::Name, Kind::Bad]
        );
        assert!(lex("").is_empty());
        assert!(reserved("IsDefined") && reserved("self") && !reserved("main"));
        assert_eq!(kinds("a #b"), vec![(Kind::Name, "a"), (Kind::Sign, "#"), (Kind::Name, "b")]);
    }

    fn blanked_by_lex(source: &str) -> String
    {
        let mut bytes = source.as_bytes().to_vec();
        for token in lex(source).iter().filter(|t| t.kind == Kind::Comment)
        {
            for b in &mut bytes[token.at..token.at + token.len]
            {
                if !matches!(*b, b'\n' | b'\r')
                {
                    *b = b' ';
                }
            }
        }
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_comment_blanked_keeps_every_line_and_byte_where_it_was()
    {
        let source = "init()\r\n{\n    /*\n    if (self.pers[\"pers\"] > 0)\n        self iprintln(\"^:\" + self.pers[\"pers\"] + \" ^7loaded..\");\n        */\n    x = \"/* not one */\"; // gone\n    /@ doc ß @/ y = &\"a // b\";\n#define Z 1 // a directive keeps its line\n/# dev(); #/\n}\n/* never closed\nstill";
        let plain = uncommented(source);
        assert_eq!(plain.len(), source.len());
        assert_eq!(plain.lines().count(), source.lines().count());
        let lines: Vec<&str> = plain.lines().collect();
        assert!(lines[2..6].iter().all(|l| l.trim().is_empty()), "{plain}");
        assert_eq!(lines[6].trim_end(), "    x = \"/* not one */\";");
        assert_eq!(lines[7].trim(), "y = &\"a // b\";");
        assert_eq!(lines[8], "#define Z 1 // a directive keeps its line");
        assert_eq!(lines[9], "/# dev(); #/");
        assert!(lines[11..].iter().all(|l| l.trim().is_empty()));
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        let mut texts: Vec<String> = ["corpus", "corpus_jup"]
            .iter()
            .flat_map(|d| std::fs::read_dir(corpus.join(d)).into_iter().flatten().flatten())
            .filter_map(|e| std::fs::read_to_string(e.path()).ok())
            .collect();
        texts.extend(
            [
                source,
                "a /# b \" c #/ d",
                "#\"x /* y\" /* z */",
                "x = \"no end /* a\ny */ z",
                "/*/ a */ b",
                "/@@/ c",
            ]
            .map(String::from),
        );
        assert!(texts.len() > 10);
        for text in &texts
        {
            assert_eq!(uncommented(text), blanked_by_lex(text), "{text}");
        }
    }
}
