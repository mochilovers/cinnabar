use super::index::{How, Index};
use super::lex::{Kind, Token, lex, reserved, uncommented};
use super::scan::{Func, dev_lines, inactive, locals, scan};

pub const UNRESOLVED: &str = "gsclsp.unresolvedFunction";
pub const ARG_COUNT: &str = "gsclsp.invalidBuiltinArgCount";
pub const RECURSIVE: &str = "gsclsp.recursiveFunction";
pub const EARLY_RETURN: &str = "gsclsp.earlyReturn";
pub const ANIMTREE: &str = "gsclsp.missingAnimtree";
pub const INDENTATION: &str = "gsclsp.misleadingIndentation";
pub const CONST: &str = "gsclsp.constReassignment";
pub const SHADOWS: &str = "gsclsp.variableShadowsNamespace";
pub const ENTITY_THREAD: &str = "cinnabar.entityThread";
pub const OUT_OF_REACH: &str = "cinnabar.outOfReach";
pub const LOOP_WAIT: &str = "cinnabar.loopWait";
pub const THREAD_LEAK: &str = "cinnabar.threadLeak";
pub const PLAYER_THREAD: &str = "cinnabar.playerThread";
pub const TOO_MANY: &str = "cinnabar.tooManyArgs";
pub const NEVER_SET: &str = "cinnabar.neverSet";

#[derive(Clone, Debug, PartialEq)]
pub struct Problem
{
    pub line: usize,
    pub col: usize,
    pub len: usize,
    pub code: &'static str,
    pub warn: bool,
    pub said: String,
    pub name: String,
}

const MUTES: [(&str, &str); 26] = [
    ("loop-wait", LOOP_WAIT),
    ("infinite-loop", LOOP_WAIT),
    ("thread-leak", THREAD_LEAK),
    ("no-endon", THREAD_LEAK),
    ("player-thread", PLAYER_THREAD),
    ("disconnect", PLAYER_THREAD),
    ("too-many-args", TOO_MANY),
    ("never-set", NEVER_SET),
    ("undefined", NEVER_SET),
    ("out-of-reach", OUT_OF_REACH),
    ("not-included", OUT_OF_REACH),
    ("recursive", RECURSIVE),
    ("recursive-function", RECURSIVE),
    ("builtin-arg-count", ARG_COUNT),
    ("builtin-args", ARG_COUNT),
    ("arity", ARG_COUNT),
    ("early-return", EARLY_RETURN),
    ("early-returns", EARLY_RETURN),
    ("unreachable", EARLY_RETURN),
    ("variable-shadows-namespace", SHADOWS),
    ("namespace-shadow", SHADOWS),
    ("shadowed-namespace", SHADOWS),
    ("misleading-indentation", INDENTATION),
    ("missing-braces", INDENTATION),
    ("const-reassignment", CONST),
    ("entity-thread", ENTITY_THREAD),
];

#[derive(Default)]
struct Mutes
{
    file: Vec<Option<&'static str>>,
    lines: Vec<(usize, Option<&'static str>)>,
}

impl Mutes
{
    fn read(text: &str) -> Mutes
    {
        let mut out = Mutes::default();
        let mut header = true;
        for (n, raw) in text.lines().enumerate()
        {
            let line = raw.trim();
            if !line.is_empty() && !line.starts_with("//")
            {
                header = false;
            }
            let Some(at) = line.find("gsclsp-disable").filter(|at| line[..*at].trim_end().ends_with("//"))
            else
            {
                continue;
            };
            let keys = line[at + "gsclsp-disable".len()..].trim_start_matches(':').trim();
            for key in keys.split([',', ' ']).map(str::trim).filter(|k| !k.is_empty())
            {
                let code = match key
                {
                    "all" | "warnings" => None,
                    "braces" => Some(INDENTATION),
                    "const" => Some(CONST),
                    other => match MUTES.iter().find(|(word, _)| *word == other)
                    {
                        Some((_, code)) => Some(*code),
                        None => continue,
                    },
                };
                match header
                {
                    true => out.file.push(code),
                    false => out.lines.push((n + 2, code)),
                }
            }
        }
        out
    }

    fn quiets(&self, problem: &Problem) -> bool
    {
        if matches!(problem.code, UNRESOLVED | ANIMTREE)
        {
            return false;
        }
        let hits = |code: &Option<&str>| code.is_none_or(|c| c == problem.code);
        self.file.iter().any(hits) || self.lines.iter().any(|(line, code)| *line == problem.line && hits(code))
    }
}

fn count_args(source: &str, tokens: &[&Token], open: usize) -> Option<u32>
{
    let mut depth = 0i32;
    let mut commas = 0u32;
    let mut any = false;
    for token in &tokens[open + 1..]
    {
        match token.text(source)
        {
            "(" | "[" | "{" | "[[" if token.kind == Kind::Sign => depth += 1,
            ")" if token.kind == Kind::Sign && depth == 0 => return Some(if any { commas + 1 } else { 0 }),
            ")" | "]" | "}" if token.kind == Kind::Sign => depth -= 1,
            "," if token.kind == Kind::Sign && depth == 0 => commas += 1,
            _ => {}
        }
        any = true;
    }
    None
}

pub fn problems(index: &Index, path: &str, text: &str) -> Vec<Problem>
{
    let scanned = scan(text);
    let all = lex(text);
    let tokens: Vec<&Token> = all.iter().filter(|t| t.kind != Kind::Comment).collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut skipped = dev_lines(text);
    skipped.resize(lines.len() + 1, false);
    let dead = inactive(text, &index.game);
    for (from, to) in dead.iter().copied()
    {
        for line in from..=to.min(lines.len())
        {
            skipped[line - 1] = true;
        }
    }
    let caller = index.file(path);
    let macros: Vec<String> = match caller
    {
        Some(file) => index.macros(file).iter().map(|(_, m)| m.name.clone()).collect(),
        None => scanned.macros.iter().map(|m| m.name.clone()).collect(),
    };
    let imports = scanned.includes.iter().chain(&scanned.usings);
    let blind = imports.clone().any(|wanted| index.include(wanted).is_none());
    let has_dump = index.files().any(|f| f.dump);
    let func_at = |line: usize| scanned.funcs.iter().find(|f| line >= f.line && line <= f.end);
    let mut out: Vec<Problem> = Vec::new();
    let at = |token: &Token, code: &'static str, warn: bool, said: String, name: &str| Problem {
        line: token.line + 1,
        col: token.col + 1,
        len: token.len,
        code,
        warn,
        said,
        name: name.to_string(),
    };

    for (n, token) in tokens.iter().enumerate()
    {
        if skipped.get(token.line).copied().unwrap_or(false)
        {
            continue;
        }
        let word = token.text(text);
        let next = tokens.get(n + 1);
        let prev = n.checked_sub(1).map(|p| tokens[p]);
        if token.kind == Kind::Name
            && word == "animtree"
            && prev.is_some_and(|p| p.is(text, "#"))
            && !scanned.animtrees.iter().any(|(line, _)| *line <= token.line + 1)
        {
            out.push(at(
                token,
                ANIMTREE,
                false,
                "#animtree requires a preceding #using_animtree(\"...\") declaration.".into(),
                "",
            ));
            continue;
        }
        if index.game == "jup"
            && token.kind == Kind::Keyword
            && matches!(word.to_ascii_lowercase().as_str(), "thread" | "childthread")
            && prev.is_some_and(|p| {
                p.line == token.line
                    && (p.kind == Kind::Name
                        || p.is(text, ")")
                        || p.is(text, "]")
                        || (p.kind == Kind::Keyword && matches!(p.text(text).to_ascii_lowercase().as_str(), "self" | "level")))
            })
            && let Some(name) = next.filter(|t| t.kind == Kind::Name)
        {
            let last = (n + 1..tokens.len())
                .take_while(|k| tokens[*k].kind == Kind::Name || tokens[*k].is(text, "::"))
                .last()
                .unwrap_or(n + 1);
            if tokens.get(last + 1).is_some_and(|t| t.is(text, "("))
            {
                let whole: String = tokens[n + 1..=last].iter().map(|t| t.text(text)).collect();
                out.push(Problem {
                    line: name.line + 1,
                    col: name.col + 1,
                    len: whole.len(),
                    code: ENTITY_THREAD,
                    warn: true,
                    said: format!(
                        "On mwiii a threaded call on an entity by name misbehaves in the game: write '{word} [[ &{whole} ]]( ... )'."
                    ),
                    name: whole,
                });
            }
        }
        let called = token.kind == Kind::Name && next.is_some_and(|t| t.is(text, "(") && t.line == token.line);
        if !called || reserved(word)
        {
            continue;
        }
        if func_at(token.line + 1).is_some_and(|f| f.line == token.line + 1 && f.name == word)
        {
            continue;
        }
        let qualifier = match (prev, n.checked_sub(2).map(|p| tokens[p]))
        {
            (Some(colons), Some(name)) if colons.is(text, "::") && name.kind == Kind::Name && name.line == token.line =>
            {
                Some(name.text(text))
            }
            (Some(colons), _) if colons.is(text, "::") => continue,
            _ => None,
        };
        let before = if qualifier.is_some()
        {
            n.checked_sub(3).map(|p| tokens[p])
        }
        else
        {
            prev
        };
        let on_something = before
            .is_some_and(|b| b.line == token.line && (matches!(b.kind, Kind::Name | Kind::Keyword) || b.is(text, ")") || b.is(text, "]")));
        let full = match qualifier
        {
            Some(q) => format!("{q}::{word}"),
            None => word.to_string(),
        };
        if qualifier.is_none()
            && let Some(own) = scanned.funcs.iter().find(|f| f.name.eq_ignore_ascii_case(word))
        {
            too_many(text, own, &tokens, n + 1, token, &mut out);
            continue;
        }
        if qualifier.is_none() && macros.iter().any(|m| m == word)
        {
            continue;
        }
        let found = index.resolve(path, &full, on_something);
        if let (How::Global, Some(builtin)) = (found.how, found.builtin)
        {
            if let (Some(min), Some(given)) = (builtin.min, count_args(text, &tokens, n + 1))
            {
                let too_few = given < min;
                let too_many = !builtin.variadic && builtin.max.is_some_and(|max| given > max);
                if too_few || too_many
                {
                    let expected = match (builtin.variadic, builtin.max)
                    {
                        (true, _) | (false, None) => format!("at least {min}"),
                        (false, Some(max)) if max != min => format!("{min} to {max}"),
                        (false, Some(_)) => min.to_string(),
                    };
                    out.push(at(
                        token,
                        ARG_COUNT,
                        true,
                        format!("Built-in '{word}' expects {expected} argument(s), but got {given}."),
                        word,
                    ));
                }
            }
            continue;
        }
        if let Some(symbol) = found.symbol
        {
            too_many(text, symbol.func, &tokens, n + 1, token, &mut out);
        }
        if found.how != How::NotFound
        {
            if let (false, Some(symbol), None) = (found.reached, found.symbol, qualifier)
                && index.knows_engine
                && !blind
            {
                let from = super::ask::include_path(symbol.file);
                out.push(at(
                    token,
                    OUT_OF_REACH,
                    true,
                    format!("Function '{word}' is defined in {from}, which this script does not include."),
                    word,
                ));
            }
            continue;
        }
        let sure = match qualifier
        {
            Some(q) => index.qualifier_known(q, caller) || has_dump,
            None => index.knows_engine && !blind,
        };
        if sure
        {
            let warn = qualifier.is_none() && index.game == "jup";
            out.push(at(
                token,
                UNRESOLVED,
                warn,
                format!("Function '{full}' is not defined in this file or its included files."),
                word,
            ));
        }
    }

    for func in &scanned.funcs
    {
        let body: Vec<&&Token> = tokens
            .iter()
            .filter(|t| t.line + 1 > func.line && t.line < func.end && !skipped.get(t.line).copied().unwrap_or(false))
            .collect();
        let own = body.iter().enumerate().find(|(n, t)| {
            t.kind == Kind::Name
                && t.text(text) == func.name
                && body.get(n + 1).is_some_and(|next| next.is(text, "("))
                && !n.checked_sub(1).is_some_and(|p| body[p].is(text, "::"))
        });
        if own.is_some()
        {
            let col = lines.get(func.line - 1).and_then(|l| l.find(&func.name)).unwrap_or(0);
            out.push(Problem {
                line: func.line,
                col: col + 1,
                len: func.name.len(),
                code: RECURSIVE,
                warn: true,
                said: format!("Function '{}' is recursive.", func.name),
                name: func.name.clone(),
            });
        }
        let read: Vec<&Token> = tokens
            .iter()
            .copied()
            .filter(|t| !skipped.get(t.line).copied().unwrap_or(false))
            .collect();
        early_return(text, func, &read, &mut out);
        constants(text, func, &read, &dead, &mut out);
        let body = body_of(text, &tokens, func).filter(|(open, _)| !skipped.get(tokens[*open].line).copied().unwrap_or(false));
        if let Some(body) = body
        {
            let threads = Threads {
                index,
                path,
                text,
                tokens: &tokens,
                funcs: &scanned.funcs,
                notifies: &scanned.notifies,
            };
            threads.check(func, body, &mut out);
            let known: Vec<String> = macros
                .iter()
                .chain(scanned.globals.iter().map(|g| &g.name))
                .map(|m| m.to_lowercase())
                .collect();
            never_set(text, func, &tokens, body, &known, &scanned.funcs, &skipped, &mut out);
        }
    }
    shadows(
        index,
        text,
        &scanned.funcs,
        caller.map(|c| index.used_namespaces(c)).unwrap_or_default(),
        &tokens,
        &dead,
        &mut out,
    );
    let plain = uncommented(text);
    indentation(&plain.lines().collect::<Vec<_>>(), &skipped, &mut out);
    let mutes = Mutes::read(text);
    out.retain(|p| !mutes.quiets(p));
    out.sort_by_key(|p| (p.line, p.col));
    out.dedup();
    out
}

fn early_return(source: &str, func: &Func, tokens: &[&Token], out: &mut Vec<Problem>)
{
    let mut depth = 0i32;
    let mut returned: Option<&Token> = None;
    let mut ended = false;
    let mut before = "";
    for token in tokens
        .iter()
        .filter(|t| t.line + 1 >= func.line && t.line < func.end && t.kind != Kind::Directive)
    {
        let word = token.text(source);
        let own = !matches!(before, ")" | "else" | "do");
        before = word;
        if token.kind == Kind::Sign
        {
            match word
            {
                "{" => depth += 1,
                "}" => depth -= 1,
                _ => {}
            }
        }
        match (returned, ended)
        {
            (None, _) if depth == 1 && own && token.kind == Kind::Keyword && word.eq_ignore_ascii_case("return") => returned = Some(token),
            (Some(_), false) if depth == 1 && token.is(source, ";") => ended = true,
            (Some(first), true) if !(depth == 0 && token.is(source, "}")) && token.kind != Kind::Dev =>
            {
                out.push(Problem {
                    line: first.line + 1,
                    col: first.col + 1,
                    len: first.len,
                    code: EARLY_RETURN,
                    warn: true,
                    said: "Early return leaves unreachable code below.".into(),
                    name: String::new(),
                });
                return;
            }
            _ => {}
        }
    }
}

fn constants(source: &str, func: &Func, tokens: &[&Token], dead: &[(usize, usize)], out: &mut Vec<Problem>)
{
    let held = locals(source, func, dead);
    for constant in held.iter().filter(|l| l.constant)
    {
        let body: Vec<&&Token> = tokens.iter().filter(|t| t.line + 1 >= constant.line && t.line < func.end).collect();
        for (n, token) in body.iter().enumerate()
        {
            if token.kind != Kind::Name || token.text(source) != constant.name
            {
                continue;
            }
            let next = body.get(n + 1).map(|t| t.text(source)).unwrap_or("");
            let prev = n.checked_sub(1).map(|p| body[p].text(source)).unwrap_or("");
            let declared = token.line + 1 == constant.line && prev == "const";
            let member = prev == "." || prev == "::";
            let set = matches!(next, "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "|=" | "&=" | "^=" | "++" | "--")
                || matches!(prev, "++" | "--")
                || (prev == "const" && !declared);
            if set && !declared && !member
            {
                out.push(Problem {
                    line: token.line + 1,
                    col: token.col + 1,
                    len: token.len,
                    code: CONST,
                    warn: false,
                    said: format!(
                        "Cannot reassign '{}': it was declared as const (line {}).",
                        constant.name, constant.line
                    ),
                    name: constant.name.clone(),
                });
            }
        }
    }
}

fn shadows(
    index: &Index,
    source: &str,
    funcs: &[Func],
    used: Vec<String>,
    tokens: &[&Token],
    dead: &[(usize, usize)],
    out: &mut Vec<Problem>,
)
{
    if !index.treyarch() || used.is_empty()
    {
        return;
    }
    let written: Vec<&String> = used
        .iter()
        .filter(|ns| {
            tokens
                .windows(2)
                .any(|w| w[0].kind == Kind::Name && w[0].text(source).eq_ignore_ascii_case(ns) && w[1].is(source, "::"))
        })
        .collect();
    for func in funcs
    {
        for local in locals(source, func, dead)
        {
            let Some(namespace) = written.iter().find(|ns| ns.eq_ignore_ascii_case(&local.name))
            else
            {
                continue;
            };
            let col = source.lines().nth(local.line - 1).and_then(|l| l.find(&local.name)).unwrap_or(0);
            out.push(Problem {
                line: local.line,
                col: col + 1,
                len: local.name.len(),
                code: SHADOWS,
                warn: true,
                said: format!(
                    "Variable '{}' should be named differently: it conflicts with the namespace '{namespace}' used by this file.",
                    local.name
                ),
                name: local.name.clone(),
            });
        }
    }
}

fn indentation(lines: &[&str], skipped: &[bool], out: &mut Vec<Problem>)
{
    let indent = |line: &str| {
        line.chars()
            .take_while(|c| c.is_whitespace())
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum::<usize>()
    };
    let code = |n: usize| super::scan::code_of(lines[n]).trim();
    let said = |n: usize| !code(n).is_empty() && !skipped.get(n).copied().unwrap_or(false);
    for n in 0..lines.len()
    {
        if !said(n)
        {
            continue;
        }
        let header = code(n);
        let keyword = ["if", "else if", "for", "foreach", "while", "else"].into_iter().find(|kw| {
            let rest = header.strip_prefix(kw);
            match *kw
            {
                "else" => header == "else",
                _ => rest.is_some_and(|r| r.trim_start().starts_with('(')) && header.ends_with(')'),
            }
        });
        let Some(keyword) = keyword else { continue };
        let Some(body) = (n + 1..lines.len()).find(|k| said(*k))
        else
        {
            continue;
        };
        if !code(body).ends_with(';') || code(body).starts_with('{') || indent(lines[body]) <= indent(lines[n]) {
            continue;
        }
        let Some(after) = (body + 1..lines.len()).find(|k| said(*k))
        else
        {
            continue;
        };
        let next = code(after);
        let exempt = next.starts_with('}')
            || next.starts_with("else")
            || next.starts_with("case ")
            || next.starts_with("default")
            || next.starts_with('#')
            || next.starts_with('{');
        if !exempt && indent(lines[after]) > indent(lines[n])
        {
            let kw = if keyword == "else if" { "if" } else { keyword };
            let col = lines[after].len() - lines[after].trim_start().len();
            out.push(Problem {
                line: after + 1,
                col: col + 1,
                len: next.len(),
                code: INDENTATION,
                warn: false,
                said: format!("Statement is not part of the '{kw}' body. A brace-less '{kw}' controls only the next single statement — add '{{' and '}}' around the block or fix the indentation."),
                name: String::new(),
            });
        }
    }
}

fn too_many(source: &str, func: &Func, tokens: &[&Token], open: usize, at: &Token, out: &mut Vec<Problem>)
{
    let params = func.params();
    if params.iter().any(|p| p.contains("...") || p.eq_ignore_ascii_case("vararg"))
    {
        return;
    }
    if let Some(given) = count_args(source, tokens, open).filter(|given| *given as usize > params.len())
    {
        let said = format!(
            "Function '{}' takes {} argument(s), but got {given}: the game stops a call given more than it takes.",
            func.name,
            params.len()
        );
        out.push(Problem {
            line: at.line + 1,
            col: at.col + 1,
            len: at.len,
            code: TOO_MANY,
            warn: true,
            said,
            name: func.name.clone(),
        });
    }
}

const GAME_ENDS: [&str; 5] = ["game_ended", "end_game", "shutdowngame_called", "exitlevel_called", "intermission"];
const ENTITY_ENDS: [&str; 4] = ["disconnect", "death", "entityshutdown", "deleted"];
const WAITS: [&str; 5] = ["wait", "waitframe", "waittill", "waittillmatch", "waittillframeend"];
const PLAYER_NOTIFIES: [&str; 6] = [
    "spawned_player",
    "player_spawned",
    "weapon_fired",
    "weapon_change",
    "grenade_fire",
    "joined_team",
];

fn word(source: &str, token: &Token) -> String
{
    token.text(source).to_ascii_lowercase()
}

fn deeper(source: &str, token: &Token) -> i32
{
    match token.kind == Kind::Sign
    {
        true => match token.text(source)
        {
            "(" | "[" | "{" => 1,
            "[[" => 2,
            ")" | "]" | "}" => -1,
            _ => 0,
        },
        false => 0,
    }
}

fn closing(source: &str, tokens: &[&Token], open: usize) -> Option<usize>
{
    let mut depth = 0;
    for (k, token) in tokens.iter().enumerate().skip(open)
    {
        depth += deeper(source, token);
        if depth <= 0
        {
            return Some(k);
        }
    }
    None
}

fn statement(source: &str, tokens: &[&Token], start: usize) -> Option<(usize, usize)>
{
    let first = tokens.get(start)?;
    if first.is(source, "{")
    {
        return closing(source, tokens, start).map(|end| (start, end));
    }
    let mut depth = 0;
    for (k, token) in tokens.iter().enumerate().skip(start)
    {
        depth += deeper(source, token);
        if depth == 0 && token.is(source, ";")
        {
            return Some((start, k));
        }
        if depth < 0
        {
            return None;
        }
    }
    None
}

fn body_of(source: &str, tokens: &[&Token], func: &Func) -> Option<(usize, usize)>
{
    let open = tokens.iter().position(|t| t.line + 1 >= func.line && t.is(source, "{"))?;
    closing(source, tokens, open).map(|close| (open, close))
}

fn always(source: &str, tokens: &[&Token], open: usize, close: usize) -> bool
{
    let inner: Vec<&&Token> = tokens[open + 1..close]
        .iter()
        .filter(|t| !t.is(source, "(") && !t.is(source, ")"))
        .collect();
    match inner.as_slice()
    {
        [one] if one.kind == Kind::Number => one.text(source).parse::<f64>().is_ok_and(|n| n != 0.0),
        [one] if one.kind == Kind::Keyword => word(source, one) == "true",
        _ => false,
    }
}

struct Loop
{
    at: usize,
    body: (usize, usize),
    endless: bool,
}

fn loops_in(source: &str, tokens: &[&Token], from: usize, to: usize) -> (Vec<Loop>, Vec<(usize, usize)>)
{
    let (mut loops, mut switches) = (Vec::new(), Vec::new());
    let mut tails = Vec::new();
    for k in from..to
    {
        let token = tokens[k];
        if token.kind != Kind::Keyword || tails.contains(&k)
        {
            continue;
        }
        let what = word(source, token);
        let opens = tokens.get(k + 1).is_some_and(|t| t.is(source, "("));
        match what.as_str()
        {
            "for" | "while" | "foreach" | "switch" if opens =>
            {
                let Some(close) = closing(source, tokens, k + 1) else { continue };
                let Some(body) = statement(source, tokens, close + 1)
                else
                {
                    continue;
                };
                let endless = match what.as_str()
                {
                    "for" =>
                    {
                        let stops: Vec<usize> = (k + 2..close).filter(|i| tokens[*i].is(source, ";")).collect();
                        match stops.as_slice()
                        {
                            [first, second] => second - first == 1 || always(source, tokens, *first, *second),
                            _ => false,
                        }
                    }
                    "while" => always(source, tokens, k + 1, close),
                    _ => false,
                };
                match what.as_str()
                {
                    "switch" => switches.push(body),
                    _ => loops.push(Loop { at: k, body, endless }),
                }
            }
            "do" =>
            {
                let Some(body) = statement(source, tokens, k + 1) else { continue };
                let tail = body.1 + 1;
                let endless = match (tokens.get(tail), tokens.get(tail + 1))
                {
                    (Some(w), Some(open)) if w.kind == Kind::Keyword && word(source, w) == "while" && open.is(source, "(") =>
                    {
                        tails.push(tail);
                        closing(source, tokens, tail + 1).is_some_and(|close| always(source, tokens, tail + 1, close))
                    }
                    _ => false,
                };
                loops.push(Loop { at: k, body, endless });
            }
            _ => {}
        }
    }
    (loops, switches)
}

struct Threads<'a>
{
    index: &'a Index,
    path: &'a str,
    text: &'a str,
    tokens: &'a [&'a Token],
    funcs: &'a [Func],
    notifies: &'a [String],
}

impl Threads<'_>
{
    fn waits(&self, from: usize, to: usize, seen: &mut Vec<String>) -> bool
    {
        let (text, tokens) = (self.text, self.tokens);
        for k in from..=to.min(tokens.len().saturating_sub(1))
        {
            let token = tokens[k];
            if token.kind == Kind::Keyword && WAITS.contains(&word(text, token).as_str())
            {
                return true;
            }
            if token.is(text, "[[")
            {
                return true;
            }
            if token.kind != Kind::Name || !tokens.get(k + 1).is_some_and(|t| t.is(text, "("))
            {
                continue;
            }
            let name = word(text, token);
            if name.contains("wait")
            {
                return true;
            }
            if let Some(func) = self.funcs.iter().find(|f| f.name.eq_ignore_ascii_case(&name))
            {
                if !seen.contains(&name)
                {
                    seen.push(name);
                    if body_of(text, tokens, func).is_some_and(|(a, z)| self.waits(a, z, seen))
                    {
                        return true;
                    }
                }
                continue;
            }
            let qualified = k >= 2 && tokens[k - 1].is(text, "::");
            let found = self.index.resolve(self.path, &name, false);
            if qualified || found.how != How::Global
            {
                return true;
            }
        }
        false
    }

    fn endons(&self, from: usize, to: usize) -> Vec<(String, Option<String>)>
    {
        let (text, tokens) = (self.text, self.tokens);
        (from..to)
            .filter(|k| {
                tokens[*k].kind == Kind::Keyword && word(text, tokens[*k]) == "endon" && tokens.get(k + 1).is_some_and(|t| t.is(text, "("))
            })
            .map(|k| {
                let target = k.checked_sub(1).map(|p| word(text, tokens[p])).unwrap_or_default();
                let named = tokens
                    .get(k + 2)
                    .filter(|t| t.kind == Kind::Str)
                    .map(|t| t.text(text).trim_start_matches(['#', '&']).trim_matches('"').to_ascii_lowercase());
                (target, named)
            })
            .collect()
    }

    fn sent(&self, notify: &Option<String>) -> bool
    {
        match notify
        {
            None => true,
            Some(name) =>
            {
                GAME_ENDS.contains(&name.as_str())
                    || ENTITY_ENDS.contains(&name.as_str())
                    || self.notifies.contains(name)
                    || self.index.files().any(|f| f.scan.notifies.contains(name))
            }
        }
    }

    fn started(&self, func: &Func) -> (bool, bool, bool)
    {
        let (text, tokens) = (self.text, self.tokens);
        let (mut threaded, mut straight, mut child) = (false, false, false);
        for (k, token) in tokens.iter().enumerate()
        {
            if token.kind != Kind::Name || !token.text(text).eq_ignore_ascii_case(&func.name) || token.line + 1 == func.line
            {
                continue;
            }
            let mut before = k.checked_sub(1).map(|p| tokens[p]);
            if before.is_some_and(|b| b.is(text, "::")) && k >= 2 && tokens[k - 2].kind == Kind::Name
            {
                before = k.checked_sub(3).map(|p| tokens[p]);
            }
            let called = tokens.get(k + 1).is_some_and(|t| t.is(text, "("));
            match (before.map(|b| (b.kind, word(text, b))), called)
            {
                (Some((Kind::Sign, sign)), _) if sign == "::" || sign == "&" => threaded = true,
                (Some((Kind::Keyword, kw)), true) if kw == "thread" => threaded = true,
                (Some((Kind::Keyword, kw)), true) if kw == "childthread" => child = true,
                (_, true) => straight = true,
                _ => {}
            }
        }
        (threaded, straight, child)
    }

    fn players(&self, func: &Func, body: (usize, usize)) -> bool
    {
        let (text, tokens) = (self.text, self.tokens);
        let waits_on_player = (body.0..body.1).any(|k| {
            word(text, tokens[k]) == "waittill"
                && k >= 1
                && word(text, tokens[k - 1]) == "self"
                && tokens.get(k + 2).is_some_and(|t| {
                    t.kind == Kind::Str && PLAYER_NOTIFIES.contains(&t.text(text).trim_matches('"').to_ascii_lowercase().as_str())
                })
        });
        let started_on_player = tokens.windows(3).any(|w| {
            (w[0].kind == Kind::Name && word(text, w[0]).contains("player") || w[0].is(text, "]"))
                && word(text, w[1]) == "thread"
                && w[2].text(text).eq_ignore_ascii_case(&func.name)
        });
        waits_on_player || started_on_player
    }

    fn check(&self, func: &Func, body: (usize, usize), out: &mut Vec<Problem>)
    {
        let (text, tokens) = (self.text, self.tokens);
        let (loops, switches) = loops_in(text, tokens, body.0 + 1, body.1);
        let (threaded, straight, child) = self.started(func);
        let own_thread = threaded || !(straight || child);
        let zombies = ["zm_", "_zm", "/zm/", "\\zm\\", "zombie"]
            .iter()
            .any(|z| self.path.to_ascii_lowercase().contains(z));
        let end = if zombies
        {
            "level endon( \"end_game\" );"
        }
        else
        {
            "level endon( \"game_ended\" );"
        };
        let at = |k: usize, code: &'static str, warn: bool, said: String| {
            let t = tokens[k];
            Problem {
                line: t.line + 1,
                col: t.col + 1,
                len: t.len,
                code,
                warn,
                said,
                name: func.name.clone(),
            }
        };
        let mut thread_like = false;
        for l in &loops
        {
            if !l.endless
            {
                continue;
            }
            thread_like = true;
            let inner: Vec<(usize, usize)> = loops
                .iter()
                .filter(|o| o.at > l.body.0 && o.at < l.body.1)
                .map(|o| o.body)
                .chain(switches.iter().copied().filter(|s| s.0 > l.body.0 && s.1 < l.body.1))
                .collect();
            let ends_itself = (l.body.0..=l.body.1).any(|k| {
                let w = word(text, tokens[k]);
                tokens[k].kind == Kind::Keyword && (w == "return" || (w == "break" && !inner.iter().any(|(a, z)| k > *a && k < *z)))
            });
            if ends_itself
            {
                continue;
            }
            if !self.waits(l.body.0, l.body.1, &mut vec![func.name.to_ascii_lowercase()])
            {
                out.push(at(l.at, LOOP_WAIT, false, "This loop never waits: with nothing in it that waits a frame, the game stops it as an infinite loop. Add 'wait 0.05;' or a waittill.".into()));
                continue;
            }
            if !own_thread
            {
                continue;
            }
            let ends = self.endons(body.0, l.at);
            if ends.is_empty()
            {
                out.push(at(l.at, THREAD_LEAK, true, format!("Nothing ends this loop's thread: it runs on past the game's end and leaks the vm's variables. Add '{end}' at the top of '{}'.", func.name)));
            }
            else if !ends.iter().any(|(_, notify)| self.sent(notify))
            {
                let named: Vec<String> = ends.iter().filter_map(|(_, n)| n.clone()).collect();
                out.push(at(
                    l.at,
                    THREAD_LEAK,
                    true,
                    format!(
                        "No script read notifies '{}': nothing ends this loop's thread. Add '{end}'.",
                        named.join("', '")
                    ),
                ));
            }
        }
        let lone = (body.0..body.1).find(|k| {
            let t = tokens[*k];
            t.kind == Kind::Keyword
                && word(text, t) == "waittill"
                && !loops.iter().any(|l| *k > l.body.0 && *k < l.body.1)
                && !tokens.get(k + 2).is_some_and(|n| {
                    n.kind == Kind::Str && GAME_ENDS.contains(&n.text(text).trim_matches('"').to_ascii_lowercase().as_str())
                })
        });
        if let Some(k) = lone
        {
            thread_like = true;
            if own_thread && self.endons(body.0, body.1).is_empty()
            {
                out.push(at(
                    k,
                    THREAD_LEAK,
                    true,
                    format!("This waittill has no endon: if its notify never comes, the thread waits on past the game's end. Add '{end}'."),
                ));
            }
        }
        if thread_like
            && own_thread
            && self.players(func, body)
            && !self
                .endons(body.0, body.1)
                .iter()
                .any(|(target, notify)| target == "self" && notify.as_deref() == Some("disconnect"))
        {
            let header = tokens
                .iter()
                .position(|t| t.line + 1 == func.line && t.text(text) == func.name)
                .unwrap_or(body.0);
            out.push(at(header, PLAYER_THREAD, true, format!("'{}' runs on a player with no 'self endon( \"disconnect\" );': it goes on after the player leaves, on a removed entity.", func.name)));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn never_set(
    source: &str,
    func: &Func,
    tokens: &[&Token],
    body: (usize, usize),
    known: &[String],
    funcs: &[Func],
    skipped: &[bool],
    out: &mut Vec<Problem>,
)
{
    let mut set: Vec<String> = func
        .params()
        .iter()
        .map(|p| {
            p.trim_start_matches('&')
                .split('=')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .collect();
    let range = body.0 + 1..body.1;
    let text_of = |k: usize| tokens.get(k).map(|t| t.text(source)).unwrap_or("");
    for k in range.clone()
    {
        let token = tokens[k];
        let low = word(source, token);
        match token.kind
        {
            Kind::Name =>
            {
                let next = text_of(k + 1);
                let prev = k.checked_sub(1).map_or("", |p| text_of(p));
                let assigned = matches!(next, "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "|=" | "&=" | "^=" | "++" | "--")
                    || matches!(prev, "++" | "--" | "var" | "const");
                if assigned && !matches!(prev, "." | "::")
                {
                    set.push(low);
                }
            }
            Kind::Keyword if low == "foreach" && text_of(k + 1) == "(" =>
            {
                for j in k + 2..body.1
                {
                    match tokens[j].kind
                    {
                        Kind::Name if word(source, tokens[j]) == "in" => break,
                        Kind::Name => set.push(word(source, tokens[j])),
                        _ => {}
                    }
                }
            }
            Kind::Keyword if low == "waittill" && text_of(k + 1) == "(" =>
            {
                let Some(close) = closing(source, tokens, k + 1) else { continue };
                let mut past_first = false;
                for j in k + 2..close
                {
                    match (tokens[j].kind, tokens[j].text(source))
                    {
                        (Kind::Sign, ",") => past_first = true,
                        (Kind::Name, name) if past_first => set.push(name.to_ascii_lowercase()),
                        _ => {}
                    }
                }
            }
            Kind::Sign if token.text(source) == "[" =>
            {
                if let Some(close) = closing(source, tokens, k)
                    && text_of(close + 1) == "="
                    && text_of(close + 2) != "="
                {
                    set.extend(
                        (k + 1..close)
                            .filter(|j| tokens[*j].kind == Kind::Name)
                            .map(|j| word(source, tokens[j])),
                    );
                }
            }
            _ => {}
        }
    }
    let mut said: Vec<String> = Vec::new();
    for k in range
    {
        let token = tokens[k];
        if token.kind != Kind::Name || skipped.get(token.line).copied().unwrap_or(false)
        {
            continue;
        }
        let low = word(source, token);
        let next = text_of(k + 1);
        let prev = k.checked_sub(1).map_or("", |p| text_of(p));
        let asked_after =
            prev == "(" && k >= 2 && matches!(word(source, tokens[k - 2]).as_str(), "isdefined" | "istrue" | "is_defined") && next == ")";
        let not_a_read = reserved(&low)
            || matches!(prev, "." | "::" | "%" | "&" | "#")
            || matches!(next, "(" | "::")
            || (k >= 1 && tokens[k - 1].kind == Kind::Keyword && word(source, tokens[k - 1]) == "case")
            || asked_after
            || low.contains('\\');
        if not_a_read
            || set.contains(&low)
            || known.contains(&low)
            || said.contains(&low)
            || funcs.iter().any(|f| f.name.eq_ignore_ascii_case(&low))
        {
            continue;
        }
        said.push(low);
        let name = token.text(source).to_string();
        out.push(Problem {
            line: token.line + 1,
            col: token.col + 1,
            len: token.len,
            code: NEVER_SET,
            warn: true,
            said: format!(
                "'{name}' is never set in '{}': it is undefined wherever it is read here.",
                func.name
            ),
            name,
        });
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::sense::index::Builtin;

    fn codes(index: &Index, path: &str, text: &str) -> Vec<(usize, &'static str)>
    {
        problems(index, path, text).into_iter().map(|p| (p.line, p.code)).collect()
    }

    fn index(game: &str, main: &str) -> Index
    {
        let mut index = Index::new(game);
        index.put("ws/scripts/util.gsc", "#namespace util;\nhelper( a )\n{\n}\n", false);
        index.put("ws/scripts/main.gsc", main, false);
        index
    }

    #[test]
    fn a_call_nothing_answers_is_said_only_where_it_can_be_known()
    {
        let main = "#include scripts\\util;\nmain()\n{\n\thelper( 1 );\n\tiprintln( \"hi\" );\n\tnowhere( 2 );\n\tscripts\\util::gone();\n\tself [[ self.fn ]]();\n\t/#\n\tdev_only();\n\t#/\n}\n";
        let got = index("iw8", main);
        assert_eq!(codes(&got, "ws/scripts/main.gsc", main), [(6, UNRESOLVED), (7, UNRESOLVED)]);
        let said = &problems(&got, "ws/scripts/main.gsc", main)[0];
        assert_eq!(
            (said.said.as_str(), said.col, said.name.as_str(), said.warn),
            (
                "Function 'nowhere' is not defined in this file or its included files.",
                2,
                "nowhere",
                false
            )
        );
        let blind = main.replace("#include scripts\\util;", "#include scripts\\util;\n#include maps\\mp\\_unread;");
        let got = index("iw8", &blind);
        assert_eq!(
            codes(&got, "ws/scripts/main.gsc", &blind),
            [(8, UNRESOLVED)],
            "the qualified one names a script that is there"
        );
        let got = index("t8", main);
        assert!(codes(&got, "ws/scripts/main.gsc", main).is_empty());
        let jup = "#using scripts\\util;\nmain()\n{\n\tutil::helper( 1 );\n\tutil::gone();\n\tnot_known();\n}\n";
        let got = index("jup", jup);
        let found = problems(&got, "ws/scripts/main.gsc", jup);
        assert_eq!(found.iter().map(|p| (p.line, p.warn)).collect::<Vec<_>>(), [(5, false), (6, true)]);
        let threaded = "#using scripts\\util;\nmain()\n{\n\tself thread util::helper( 1 );\n\tlevel thread [[ &util::helper ]]( 1 );\n\tthread util::helper( 1 );\n\tself util::helper( 1 );\n}\n";
        let got = index("jup", threaded);
        let found = problems(&got, "ws/scripts/main.gsc", threaded);
        assert_eq!(found.iter().map(|p| (p.line, p.code)).collect::<Vec<_>>(), [(4, ENTITY_THREAD)]);
        assert!(found[0].said.contains("thread [[ &util::helper ]]"), "{}", found[0].said);
        assert!(
            problems(&index("iw8", threaded), "ws/scripts/main.gsc", threaded)
                .iter()
                .all(|p| p.code != ENTITY_THREAD),
            "only that game"
        );
    }

    #[test]
    fn loops_and_threads_are_held_to_an_end_and_a_wait()
    {
        let main = "#include scripts\\util;\n\ninit()\n{\n\tlevel thread on_connect();\n\tlevel thread counted( 1 );\n\tlevel thread watch();\n\tlevel thread quiet();\n}\n\non_connect()\n{\n\tfor ( ;; )\n\t{\n\t\tlevel waittill( \"connected\", player );\n\t\tplayer thread on_spawn();\n\t}\n}\n\non_spawn()\n{\n\tlevel endon( \"game_ended\" );\n\tfor ( ;; )\n\t{\n\t\tself waittill( \"spawned_player\" );\n\t\tself iprintln( \"hi\" );\n\t}\n}\n\nspin()\n{\n\twhile ( 1 )\n\t{\n\t\tx = 1;\n\t}\n}\n\ncounted( a )\n{\n\thelper( a, a, a );\n\tif ( undone )\n\t\treturn;\n\tself endon( \"stop_counting\" );\n\tfor ( ;; )\n\t\twait 1;\n}\n\nwatch()\n{\n\tlevel endon( \"game_ended\" );\n\ttick();\n}\n\ntick()\n{\n\tfor ( ;; )\n\t\twait 1;\n}\n\nquiet()\n{\n\tself endon( \"hush\" );\n\twhile ( true )\n\t{\n\t\tif ( isdefined( level.done ) )\n\t\t\tbreak;\n\t\twait 0.05;\n\t}\n\tfor ( ;; )\n\t{\n\t\tself waittill( \"ping\" );\n\t}\n}\n\nhush()\n{\n\tlevel notify( \"hush\" );\n}\n";
        let line = |needle: &str| {
            main.lines()
                .position(|l| l.contains(needle))
                .map(|n| n + 1)
                .unwrap_or_else(|| panic!("{needle}"))
        };
        let got = index("iw8", main);
        let found = problems(&got, "ws/scripts/main.gsc", main);
        let codes: Vec<(usize, &str)> = found.iter().map(|p| (p.line, p.code)).collect();
        let on_connect_loop = main
            .lines()
            .enumerate()
            .filter(|(_, l)| l.contains("for ( ;; )"))
            .map(|(n, _)| n + 1)
            .next()
            .unwrap();
        assert_eq!(
            codes,
            [
                (on_connect_loop, THREAD_LEAK),
                (main.lines().position(|l| l == "on_spawn()").unwrap() + 1, PLAYER_THREAD),
                (line("while ( 1 )"), LOOP_WAIT),
                (line("helper( a, a, a )"), TOO_MANY),
                (line("if ( undone )"), NEVER_SET),
                (line("self endon( \"stop_counting\" )") + 1, THREAD_LEAK),
            ],
            "{found:#?}"
        );
        let said = |code: &str| found.iter().find(|p| p.code == code).map(|p| p.said.clone()).unwrap();
        assert!(
            said(THREAD_LEAK).contains("level endon( \"game_ended\" );"),
            "{}",
            said(THREAD_LEAK)
        );
        assert!(said(LOOP_WAIT).contains("wait 0.05;") && !found.iter().find(|p| p.code == LOOP_WAIT).unwrap().warn);
        assert_eq!(
            said(TOO_MANY),
            "Function 'helper' takes 1 argument(s), but got 3: the game stops a call given more than it takes."
        );
        assert!(
            found
                .iter()
                .filter(|p| p.code == THREAD_LEAK)
                .nth(1)
                .unwrap()
                .said
                .contains("'stop_counting'")
        );
        let zm = problems(&index("t6", main), "ws/scripts/zm/zm_main.gsc", main);
        assert!(zm.iter().any(|p| p.code == THREAD_LEAK && p.said.contains("end_game")), "{zm:#?}");
        let muted = format!("// gsclsp-disable: thread-leak, player-thread, loop-wait, too-many-args, never-set\n{main}");
        assert!(problems(&got, "ws/scripts/main.gsc", &muted).is_empty());
    }

    #[test]
    fn the_rest_is_said_each_under_its_code()
    {
        let main = "#using scripts\\util;\n\nmain( util )\n{\n\tconst limit = 3;\n\tlimit = 4;\n\tlimit++;\n\tx = %idle;\n\tif ( limit )\n\t\ta = 1;\n\t\tb = 2;\n\tmain( util::helper( 1 ) );\n\tnative( 1, 2, 3 );\n\treturn;\n\tb = 3;\n}\n\nfine()\n{\n\ty = #animtree;\n\tif ( y )\n\t\treturn;\n\treturn;\n}\n";
        let mut got = index("jup", main);
        got.add_builtins(vec![Builtin {
            name: "native".into(),
            min: Some(1),
            max: Some(2),
            ..Builtin::default()
        }]);
        let found = codes(&got, "ws/scripts/main.gsc", main);
        assert_eq!(
            found,
            [
                (3, RECURSIVE),
                (3, SHADOWS),
                (6, CONST),
                (7, CONST),
                (11, INDENTATION),
                (13, ARG_COUNT),
                (14, EARLY_RETURN),
                (20, ANIMTREE)
            ]
        );
        let all = problems(&got, "ws/scripts/main.gsc", main);
        assert_eq!(
            all.iter().find(|p| p.code == ARG_COUNT).map(|p| p.said.as_str()),
            Some("Built-in 'native' expects 1 to 2 argument(s), but got 3.")
        );
        assert_eq!(
            all.iter().find(|p| p.code == CONST).map(|p| p.said.as_str()),
            Some("Cannot reassign 'limit': it was declared as const (line 5).")
        );
        let muted = main.replace("\tlimit = 4;", "\t// gsclsp-disable: const\n\tlimit = 4;");
        let muted = format!("// gsclsp-disable: recursive, early-return, braces, arity, shadowed-namespace\n{muted}");
        let got2 = {
            let mut i = index("jup", &muted);
            i.add_builtins(vec![Builtin {
                name: "native".into(),
                min: Some(1),
                max: Some(2),
                ..Builtin::default()
            }]);
            i
        };
        assert_eq!(codes(&got2, "ws/scripts/main.gsc", &muted), [(9, CONST), (22, ANIMTREE)]);
        let all_off = format!("// gsclsp-disable: all\n{main}");
        assert_eq!(codes(&got, "ws/scripts/main.gsc", &all_off), [(21, ANIMTREE)]);
    }

    #[test]
    fn what_a_comment_holds_is_never_code()
    {
        let main = "init()\n{\n\tx = 1;\n/*\n    if (self.pers[\"pers\"] > 0)\n        self iprintln(\"^:\" + self.pers[\"pers\"] + \" ^7things loaded..\");\n        */\n\t/@ if ( x )\n\t\tx = 2;\n\t\tx = 3; @/\n\tlevel.y = x; /* if ( x )\n\t\tx = 4;\n\t\tx = 5;\n\t*/\n}\n";
        let got = index("iw8", main);
        assert_eq!(codes(&got, "ws/scripts/main.gsc", main), []);
        let open = main.replace("/*\n", "").replace("        */\n", "        x = 9;\n");
        assert_eq!(codes(&index("iw8", &open), "ws/scripts/main.gsc", &open), [(6, INDENTATION)]);
    }
}
