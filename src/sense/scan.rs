#[derive(Clone, Debug, Default, PartialEq)]
pub struct Func
{
    pub name: String,
    pub line: usize,
    pub end: usize,
    pub params: String,
    pub doc: String,
    pub private: bool,
    pub autoexec: bool,
}

impl Func
{
    pub fn signature(&self) -> String
    {
        format!(
            "{}{}{}({})",
            if self.private { "private " } else { "" },
            if self.autoexec { "autoexec " } else { "" },
            self.name,
            self.params
        )
    }

    pub fn params(&self) -> Vec<&str>
    {
        self.params.split(',').map(str::trim).filter(|p| !p.is_empty()).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set
{
    pub name: String,
    pub line: usize,
    pub value: String,
    pub doc: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scanned
{
    pub namespace: Option<String>,
    pub stands_for: Option<String>,
    pub includes: Vec<String>,
    pub usings: Vec<String>,
    pub inlines: Vec<String>,
    pub funcs: Vec<Func>,
    pub fields: Vec<Set>,
    pub macros: Vec<Set>,
    pub globals: Vec<Set>,
    pub animtrees: Vec<(usize, String)>,
    pub notifies: Vec<String>,
}

pub fn is_compiled(bytes: &[u8]) -> bool
{
    let head = &bytes[..bytes.len().min(512)];
    head.starts_with(b"\x80GSC") || head.contains(&0)
}

pub fn code_of(line: &str) -> &str
{
    let bytes = line.as_bytes();
    let mut in_string = false;
    let mut i = 0;
    while i + 1 < bytes.len()
    {
        match bytes[i]
        {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes[i + 1] == b'/' => return line[..i].trim_end(),
            _ => {}
        }
        i += 1;
    }
    line
}

pub fn notified(code: &str) -> Vec<String>
{
    let low = code.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = low[from..].find("notify")
    {
        let start = from + at;
        from = start + "notify".len();
        let whole = !low[..start].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && !low[from..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let rest = low[from..].trim_start();
        if let Some(name) = rest
            .strip_prefix('(')
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('"'))
            .and_then(|r| r.split('"').next())
            .filter(|_| whole)
        {
            out.push(name.to_string());
        }
    }
    out
}

fn is_name(word: &str) -> bool
{
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn first_word(text: &str) -> (&str, &str)
{
    let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(text.len());
    (&text[..end], &text[end..])
}

fn header(code: &str) -> Option<(String, String, bool, bool, &str)>
{
    if code.is_empty() || code.starts_with(char::is_whitespace) || code.contains(';') {
        return None;
    }
    let (mut private, mut autoexec) = (false, false);
    let mut rest = code;
    loop
    {
        let (word, after) = first_word(rest);
        match word.to_ascii_lowercase().as_str()
        {
            "function" => {}
            "private" => private = true,
            "autoexec" => autoexec = true,
            _ => break,
        }
        if !after.starts_with(char::is_whitespace)
        {
            break;
        }
        rest = after.trim_start();
    }
    let (name, after) = first_word(rest);
    if !is_name(name) || super::lex::reserved(name)
    {
        return None;
    }
    let after = after.trim_start().strip_prefix('(')?;
    let close = after.find(')')?;
    let params: String = strip_block_comments(&after[..close])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    Some((
        name.to_string(),
        params.replace(" ,", ","),
        private,
        autoexec,
        after[close + 1..].trim(),
    ))
}

fn strip_block_comments(text: &str) -> String
{
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("/*")
    {
        out.push_str(&rest[..open]);
        rest = rest[open + 2..].find("*/").map_or("", |close| &rest[open + 2 + close + 2..]);
    }
    out.push_str(rest);
    out
}

fn operand(line: &str, directive: &str) -> Option<String>
{
    let rest = line.strip_prefix(directive)?;
    if !rest.starts_with(char::is_whitespace)
    {
        return None;
    }
    let path: String = rest
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\\' | '/' | '.'))
        .collect();
    (!path.is_empty()).then(|| path.replace('\\', "/"))
}

fn doc_block(lines: &[&str]) -> String
{
    let text = lines.join("\n");
    let inner = text.trim().trim_start_matches("/@").trim_end_matches("@/");
    let mut out: Vec<String> = Vec::new();
    for part in inner.split(';') {
        let part = part.trim();
        let Some((tag, value)) = part.strip_prefix('[').and_then(|p| p.split_once("]:"))
        else
        {
            if !part.is_empty()
            {
                out.push(part.to_string());
            }
            continue;
        };
        let value = value.trim().lines().map(str::trim).collect::<Vec<_>>().join("  \n");
        if value.is_empty()
        {
            continue;
        }
        match tag.trim().to_ascii_uppercase().as_str()
        {
            "DESCRIPTION" => out.push(value),
            "USAGE" => out.push(format!("```gsc\n{value}\n```")),
            other =>
            {
                let title = other.replace('_', " ").to_lowercase();
                out.push(format!("**{title}:** {value}"));
            }
        }
    }
    out.join("\n\n")
}

fn doc_above(lines: &[&str], header: usize) -> String
{
    let Some(last) = header.checked_sub(1) else { return String::new() };
    let end = lines[last].trim();
    if end.ends_with("@/")
    {
        let start = (0..=last).rev().find(|n| lines[*n].contains("/@")).unwrap_or(last);
        return doc_block(&lines[start..=last]);
    }
    let mut out: Vec<String> = Vec::new();
    let clean = |text: &str| {
        let t = text.trim().trim_matches('"').trim();
        (!t.is_empty()
            && !t.contains("ScriptDocBegin")
            && !t.contains("ScriptDocEnd")
            && !t.chars().all(|c| matches!(c, '=' | '-' | '*' | '/' | ' ')))
        .then(|| t.to_string())
    };
    if end.ends_with("*/")
    {
        let start = (0..=last).rev().find(|n| lines[*n].contains("/*")).unwrap_or(last);
        for line in &lines[start..=last]
        {
            let t = line
                .trim()
                .trim_start_matches("/*")
                .trim_end_matches("*/")
                .trim()
                .trim_start_matches('*');
            out.extend(clean(t));
        }
        return out.join("\n");
    }
    let mut n = last as isize;
    while n >= 0 && lines[n as usize].trim_start().starts_with("//")
    {
        out.extend(clean(lines[n as usize].trim_start().trim_start_matches('/')));
        n -= 1;
    }
    out.reverse();
    out.join("\n")
}

fn doc_of(lines: &[&str], n: usize) -> String
{
    let above = doc_above(lines, n);
    if !above.is_empty()
    {
        return above;
    }
    let raw = lines.get(n).copied().unwrap_or("");
    raw[code_of(raw).len()..]
        .trim_start()
        .strip_prefix("//")
        .map(|after| after.trim_start_matches('/').trim().to_string())
        .unwrap_or_default()
}

pub fn read_at(dead: &[(usize, usize)], line: usize) -> bool
{
    !dead.iter().any(|(from, to)| (*from..=*to).contains(&line))
}

fn level_sets(code: &str) -> Vec<(String, String)>
{
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find("level.")
    {
        let start = from + at;
        from = start + 6;
        if code[..start].ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        {
            continue;
        }
        let (name, after) = first_word(&code[from..]);
        if !is_name(name)
        {
            continue;
        }
        let after = after.trim_start();
        let value = match after.strip_prefix('=').filter(|v| !v.starts_with('='))
        {
            Some(v) => v.trim().trim_end_matches(';').trim().to_string(),
            None => String::new(),
        };
        let set = !value.is_empty()
            || ["+=", "-=", "*=", "/=", "|=", "&=", "++", "--", "["]
                .iter()
                .any(|op| after.starts_with(op));
        if set
        {
            out.push((name.to_string(), value));
        }
    }
    out
}

pub fn scan(text: &str) -> Scanned
{
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Scanned::default();
    if let Some(first) = lines.first().and_then(|l| l.trim().strip_prefix("//"))
    {
        let path = first.trim();
        let bare = path
            .strip_suffix(".gsc")
            .or_else(|| path.strip_suffix(".gsh"))
            .or_else(|| path.strip_suffix(".csc"))
            .unwrap_or(path);
        if !bare.is_empty()
            && bare.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\\' | '/'))
            && (bare.contains(['\\', '/']) || bare.starts_with("script_"))
        {
            out.stands_for = Some(bare.replace('\\', "/").to_lowercase());
        }
    }
    let plain = super::lex::uncommented(text);
    let codes: Vec<&str> = plain.lines().collect();
    let mut depth = 0i32;
    let mut open: Option<usize> = None;
    for (n, raw) in codes.iter().enumerate()
    {
        let code = code_of(raw);
        let at_start = !code.is_empty() && !code.starts_with(char::is_whitespace);
        if let Some(directive) = code
            .trim_start()
            .strip_prefix('#')
            .filter(|_| at_start || code.trim_start().starts_with('#'))
        {
            let line = format!("#{directive}");
            if let Some(ns) = operand(&line, "#namespace")
            {
                out.namespace = Some(ns);
            }
            else if let Some(path) = operand(&line, "#include")
            {
                out.includes.push(path);
            }
            else if let Some(path) = operand(&line, "#using")
            {
                out.usings.push(path);
            }
            else if let Some(path) = operand(&line, "#inline")
            {
                out.inlines.push(path);
            }
            else if let Some(rest) = line.strip_prefix("#define").filter(|r| r.starts_with(char::is_whitespace))
            {
                let (name, value) = first_word(rest.trim_start());
                if is_name(name)
                {
                    out.macros.push(Set {
                        name: name.to_string(),
                        line: n + 1,
                        value: value.trim().to_string(),
                        doc: doc_of(&lines, n),
                    });
                }
            }
            else if let Some(rest) = line.strip_prefix("#using_animtree")
            {
                let tree = rest.split('"').nth(1).unwrap_or("").to_string();
                out.animtrees.push((n + 1, tree));
            }
            continue;
        }
        for (name, value) in level_sets(code)
        {
            out.fields.push(Set {
                name,
                line: n + 1,
                value,
                doc: doc_of(&lines, n),
            });
        }
        for name in notified(code)
        {
            if !out.notifies.contains(&name)
            {
                out.notifies.push(name);
            }
        }
        if depth == 0 && at_start
        {
            if let Some((name, params, private, autoexec, trailing)) = header(code)
                && (trailing.is_empty() || trailing.starts_with('{'))
            {
                let braced = code.contains('{')
                    || codes[n + 1..]
                        .iter()
                        .map(|l| l.trim())
                        .find(|l| !l.is_empty())
                        .is_some_and(|l| l.starts_with('{'));
                if braced
                {
                    open = Some(out.funcs.len());
                    out.funcs.push(Func {
                        name,
                        line: n + 1,
                        end: n + 1,
                        params,
                        doc: doc_of(&lines, n),
                        private,
                        autoexec,
                    });
                }
            }
            else if let Some((name, value)) = code
                .split_once('=')
                .filter(|(_, v)| !v.starts_with('=') && code.trim_end().ends_with(';'))
            {
                let name = name.trim().trim_start_matches("const ").trim();
                if is_name(name) && !super::lex::reserved(name)
                {
                    out.globals.push(Set {
                        name: name.to_string(),
                        line: n + 1,
                        value: value.trim().trim_end_matches(';').trim().to_string(),
                        doc: doc_of(&lines, n),
                    });
                }
            }
        }
        let mut in_string = false;
        let mut prev = '\0';
        for c in code.chars()
        {
            match c
            {
                '"' if prev != '\\' => in_string = !in_string,
                '{' if !in_string => depth += 1,
                '}' if !in_string =>
                {
                    depth = (depth - 1).max(0);
                    if depth == 0
                        && let Some(f) = open.take()
                    {
                        out.funcs[f].end = n + 1;
                    }
                }
                _ => {}
            }
            prev = c;
        }
    }
    if let Some(f) = open
    {
        out.funcs[f].end = lines.len();
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Local
{
    pub name: String,
    pub line: usize,
    pub value: String,
    pub constant: bool,
    pub param: bool,
    pub again: Vec<usize>,
    pub doc: String,
}

pub fn locals(text: &str, func: &Func, dead: &[(usize, usize)]) -> Vec<Local>
{
    let mut out: Vec<Local> = func
        .params()
        .iter()
        .map(|p| Local {
            name: p.trim_start_matches('&').split('=').next().unwrap_or("").trim().to_string(),
            line: func.line,
            value: "parameter".into(),
            constant: false,
            param: true,
            again: Vec::new(),
            doc: String::new(),
        })
        .filter(|l| is_name(&l.name))
        .collect();
    let start: usize = text.split_inclusive('\n').take(func.line).map(str::len).sum();
    let len: usize = text[start..]
        .split_inclusive('\n')
        .take(func.end.saturating_sub(func.line))
        .map(str::len)
        .sum();
    let written: Vec<&str> = text[start..start + len].lines().collect();
    let mut add = |name: &str, k: usize, value: &str, constant: bool| {
        if !is_name(name) || super::lex::reserved(name)
        {
            return;
        }
        let line = func.line + k + 1;
        match out.iter_mut().find(|l| l.name == name)
        {
            Some(known) => known.again.push(line),
            None => out.push(Local {
                name: name.to_string(),
                line,
                value: value.to_string(),
                constant,
                param: false,
                again: Vec::new(),
                doc: doc_of(&written, k),
            }),
        }
    };
    let body = super::lex::uncommented(&text[start..start + len]);
    for (k, raw) in body.lines().enumerate().filter(|(k, _)| read_at(dead, func.line + k + 1))
    {
        let code = code_of(raw).trim();
        if let Some(inner) = code.strip_prefix("foreach").map(str::trim_start).and_then(|c| c.strip_prefix('('))
        {
            let names = inner.split(" in ").next().unwrap_or("");
            for name in names.split(',')
            {
                add(name.trim(), k, "foreach variable", false);
            }
            continue;
        }
        let (constant, rest) = match code.strip_prefix("const ")
        {
            Some(rest) => (true, rest.trim_start()),
            None => (false, code),
        };
        let (name, after) = first_word(rest);
        let after = after.trim_start();
        if let Some(value) = after.strip_prefix('=').filter(|v| !v.starts_with('='))
        {
            add(name, k, value.trim().trim_end_matches(';').trim(), constant);
        }
    }
    out
}

fn defined_for(name: &str, game: &str) -> bool
{
    let name = name.trim();
    name.eq_ignore_ascii_case(game) || (game.eq_ignore_ascii_case("bo6_v1") && name.eq_ignore_ascii_case("bo6"))
}

pub fn inactive(text: &str, game: &str) -> Vec<(usize, usize)>
{
    let mut stack: Vec<(bool, bool, bool)> = Vec::new();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut dead_from: Option<usize> = None;
    let holds = |name: &str| defined_for(name, game);
    let plain = super::lex::uncommented(text);
    for (n, raw) in plain.lines().enumerate()
    {
        let line = code_of(raw).trim();
        let was = stack.last().is_none_or(|s| s.0 && s.2);
        let word = line.split_whitespace().next().unwrap_or("");
        let rest = line[word.len()..].trim();
        match word
        {
            "#ifdef" | "#ifndef" =>
            {
                let read = holds(rest) == (word == "#ifdef");
                stack.push((read, read, was));
            }
            "#if" => stack.push((true, true, was)),
            "#elifdef" | "#elifndef" | "#else" | "#elif" =>
            {
                if let Some(top) = stack.last_mut()
                {
                    let read = !top.1
                        && match word
                        {
                            "#elifdef" => holds(rest),
                            "#elifndef" => !holds(rest),
                            _ => true,
                        };
                    top.0 = read;
                    top.1 |= read;
                }
            }
            "#endif" =>
            {
                stack.pop();
            }
            _ => {}
        }
        let now = stack.last().is_none_or(|s| s.0 && s.2);
        let dead = !now && !word.starts_with("#e") && !(word.starts_with("#if") && was);
        match (dead, dead_from)
        {
            (true, None) => dead_from = Some(n + 1),
            (false, Some(from)) =>
            {
                out.push((from, n));
                dead_from = None;
            }
            _ => {}
        }
    }
    if let Some(from) = dead_from
    {
        out.push((from, text.lines().count()));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch
{
    pub head: usize,
    pub from: usize,
    pub to: usize,
    pub read: bool,
}

pub fn branches(text: &str, game: &str) -> Vec<Branch>
{
    let holds = |name: &str| defined_for(name, game);
    let plain = super::lex::uncommented(text);
    let lines: Vec<&str> = plain.lines().collect();
    let mut out: Vec<Branch> = Vec::new();
    let mut open: Vec<(usize, bool, bool)> = Vec::new();
    for (n, raw) in lines.iter().enumerate()
    {
        let line = code_of(raw).trim();
        let word = line.split_whitespace().next().unwrap_or("");
        let rest = line[word.len()..].trim();
        let room = open.last().is_none_or(|(at, _, _)| out[*at].read);
        let fresh = |read: bool| Branch {
            head: n + 1,
            from: n + 2,
            to: n + 1,
            read,
        };
        match word
        {
            "#ifdef" | "#ifndef" | "#if" =>
            {
                let read = match word
                {
                    "#ifdef" => holds(rest),
                    "#ifndef" => !holds(rest),
                    _ => true,
                };
                out.push(fresh(read && room));
                open.push((out.len() - 1, read, room));
            }
            "#elifdef" | "#elifndef" | "#elif" | "#else" =>
            {
                if let Some((at, any, outer)) = open.last_mut()
                {
                    out[*at].to = n;
                    let read = !*any
                        && match word
                        {
                            "#elifdef" => holds(rest),
                            "#elifndef" => !holds(rest),
                            _ => true,
                        };
                    *any |= read;
                    out.push(fresh(read && *outer));
                    *at = out.len() - 1;
                }
            }
            "#endif" =>
            {
                if let Some((at, _, _)) = open.pop()
                {
                    out[at].to = n;
                }
            }
            _ => {}
        }
    }
    for (at, _, _) in open
    {
        out[at].to = lines.len();
    }
    out.retain(|b| b.to >= b.from);
    out
}

pub fn dev_lines(text: &str) -> Vec<bool>
{
    let mut inside = false;
    super::lex::uncommented(text)
        .lines()
        .map(|raw| {
            let line = raw.trim();
            if line.starts_with("/#")
            {
                inside = !line.contains("#/");
                return true;
            }
            if line.starts_with("#/") || line.ends_with("#/")
            {
                inside = false;
                return true;
            }
            inside
        })
        .collect()
}

#[cfg(test)]
mod tests
{
    use super::*;

    const SCRIPT: &str = "// scripts\\mp\\art.gsc\n#include maps\\mp\\_utility;\n#using scripts\\engine\\utils;\n#inline defs.gsh;\n#namespace art;\n#define MAX_FOG 800\n\ncount = 3;\n\n/@\n[DESCRIPTION]: sets the fog;\n[USAGE]: set_fog( dist );\n[RETURNS]: nothing;\n@/\nfunction private autoexec set_fog( dist, /* far */ color )\n{\n\tlevel.fog = dist;\n\tif ( dist > MAX_FOG ) { level.far += 1; }\n}\n\n// says hello\n// twice\nhello()\n{\n\tsay( \"}\" ); // }\n}\n\nnot_one( a );\n\tindented( a ) {}\nwait( 1 )\n{\n}\n";

    #[test]
    fn a_script_says_what_it_declares()
    {
        let got = scan(SCRIPT);
        assert_eq!(got.stands_for.as_deref(), Some("scripts/mp/art"));
        assert_eq!(
            (got.includes.as_slice(), got.usings.as_slice(), got.inlines.as_slice()),
            (
                ["maps/mp/_utility".to_string()].as_slice(),
                ["scripts/engine/utils".to_string()].as_slice(),
                ["defs.gsh".to_string()].as_slice()
            )
        );
        assert_eq!(got.namespace.as_deref(), Some("art"));
        assert_eq!(
            got.macros,
            [Set {
                name: "MAX_FOG".into(),
                line: 6,
                value: "800".into(),
                doc: String::new()
            }]
        );
        assert_eq!(
            got.globals,
            [Set {
                name: "count".into(),
                line: 8,
                value: "3".into(),
                doc: String::new()
            }]
        );
        let names: Vec<&str> = got.funcs.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            ["set_fog", "hello"],
            "a call, an indented line and a keyword are no functions"
        );
        let fog = &got.funcs[0];
        assert_eq!(
            (fog.line, fog.end, fog.params.as_str(), fog.private, fog.autoexec),
            (15, 19, "dist, color", true, true)
        );
        assert_eq!(fog.signature(), "private autoexec set_fog(dist, color)");
        assert!(
            fog.doc.starts_with("sets the fog")
                && fog.doc.contains("```gsc\nset_fog( dist )\n```")
                && fog.doc.contains("**returns:** nothing"),
            "{}",
            fog.doc
        );
        let hello = &got.funcs[1];
        assert_eq!(
            (hello.line, hello.end, hello.doc.as_str()),
            (23, 26, "says hello\ntwice"),
            "a brace in a string or a comment closes nothing"
        );
        assert_eq!(
            got.fields,
            [
                Set {
                    name: "fog".into(),
                    line: 17,
                    value: "dist".into(),
                    doc: String::new()
                },
                Set {
                    name: "far".into(),
                    line: 18,
                    value: String::new(),
                    doc: String::new()
                }
            ]
        );
    }

    #[test]
    fn a_function_holds_its_parameters_and_what_it_sets()
    {
        let text =
            "f( a, b )\n{\n\tx = a + 1;\n\tconst y = 2;\n\tx = 3;\n\tforeach ( k, v in b )\n\t\tx += v;\n\tif ( x == 2 ) return;\n}\n";
        let scanned = scan(text);
        let got = locals(text, &scanned.funcs[0], &[]);
        let names: Vec<(&str, bool, bool)> = got.iter().map(|l| (l.name.as_str(), l.param, l.constant)).collect();
        assert_eq!(
            names,
            [
                ("a", true, false),
                ("b", true, false),
                ("x", false, false),
                ("y", false, true),
                ("k", false, false),
                ("v", false, false)
            ]
        );
        assert_eq!(got[2].again, [5], "set again on line 5");
    }

    #[test]
    fn a_comment_declares_nothing_and_sets_nothing()
    {
        let text = "init() { level.a = 1; } /* old:\nold_func()\n{\n\tlevel.b = 2;\n}\n*/\nf()\n{\n\t/* x = 1; */ y = 2;\n\t/*\n\tz = 3;\n\t*/\n}\n";
        let got = scan(text);
        assert_eq!(
            got.funcs.iter().map(|f| (f.name.as_str(), f.line, f.end)).collect::<Vec<_>>(),
            [("f", 7, 13)]
        );
        assert_eq!(got.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a"]);
        let names: Vec<String> = locals(text, &got.funcs[0], &[]).into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["y"]);
        let branches = "#ifdef S4 // s4 alone\na();\n#else\nb();\n#endif\n/*\n#ifdef IW8\n*/\nc();\n";
        assert_eq!(inactive(branches, "s4"), [(4, 4)]);
        assert_eq!(inactive(branches, "iw8"), [(2, 2)]);
        assert!(!dev_lines("/* /# */\nx();\n")[1]);
    }

    #[test]
    fn a_branch_holds_what_is_under_it_to_its_next_directive()
    {
        let text = "init()\n{\n#ifdef S4\n    a();\n    b();\n#elifdef IW9\n    c();\n#else\n#ifdef IW8\n    d();\n#endif\n    e();\n#endif\n#ifdef S4\n#endif\n}\n";
        let got = |game: &str| {
            branches(text, game)
                .into_iter()
                .map(|b| (b.head, b.from, b.to, b.read))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            got("iw8"),
            [(3, 4, 5, false), (6, 7, 7, false), (8, 9, 12, true), (9, 10, 10, true)]
        );
        assert_eq!(
            got("s4"),
            [(3, 4, 5, true), (6, 7, 7, false), (8, 9, 12, false), (9, 10, 10, false)]
        );
        assert_eq!(
            branches("#ifdef S4\na();\nb();\n", "iw8"),
            [Branch {
                head: 1,
                from: 2,
                to: 3,
                read: false
            }]
        );
    }

    #[test]
    fn a_games_dead_branches_and_dev_blocks_are_told_by_the_line()
    {
        let text = "#ifdef IW8\na();\n#else\nb();\nc();\n#endif\n#ifndef IW8\nd();\n#endif\n/#\ne();\n#/\nf();\n";
        assert_eq!(inactive(text, "iw8"), [(4, 5), (8, 8)]);
        assert_eq!(inactive(text, "jup"), [(2, 2)]);
        let bo6 = "#ifdef BO6\nf();\n#else\ng();\n#endif\n";
        assert_eq!(inactive(bo6, "bo6"), [(4, 4)]);
        assert_eq!(inactive(bo6, "bo6_v1"), [(4, 4)]);
        assert_eq!(inactive(bo6, "jup"), [(2, 2)]);
        let dev = dev_lines(text);
        assert_eq!(&dev[9..13], [true, true, true, false]);
        assert!(is_compiled(b"\x80GSC\x00") && is_compiled(b"ab\0c") && !is_compiled(b"main()\n{\n}\n"));
        assert_eq!(code_of("say( \"a//b\" ); // c"), "say( \"a//b\" );");
    }
}
