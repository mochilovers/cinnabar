use super::index::{Builtin, File, How, Index, Symbol};
use super::scan::{Func, Local, Scanned, Set, code_of, inactive, locals, read_at, scan};

#[derive(Clone, Debug, PartialEq)]
pub struct Place
{
    pub path: String,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tip
{
    pub head: String,
    pub about: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferKind
{
    Function,
    Builtin,
    Method,
    Keyword,
    Macro,
    Variable,
    Field,
    Namespace,
    Path,
    Directive,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer
{
    pub label: String,
    pub kind: OfferKind,
    pub about: String,
    pub insert: String,
}

pub const DIRECTIVES: [&str; 20] = [
    "#include",
    "#using",
    "#inline",
    "#define",
    "#undef",
    "#ifdef",
    "#ifndef",
    "#if",
    "#elif",
    "#elifdef",
    "#elifndef",
    "#else",
    "#endif",
    "#pragma",
    "#warning",
    "#error",
    "#line",
    "#namespace",
    "#using_animtree",
    "#animtree",
];

const ROOTS: [&str; 12] = [
    "scripts/",
    "maps/",
    "common_scripts/",
    "codescripts/",
    "animscripts/",
    "character/",
    "xmodelalias/",
    "mptype/",
    "aitype/",
    "vehicle_scripts/",
    "destructible_scripts/",
    "soundscripts/",
];

pub fn include_path(file: &File) -> String
{
    if let Some(path) = &file.scan.stands_for
    {
        return path.replace('/', "\\");
    }
    let from = ROOTS
        .iter()
        .filter_map(|root| {
            file.key
                .rfind(&format!("/{root}"))
                .map(|at| at + 1)
                .or_else(|| file.key.starts_with(root).then_some(0))
        })
        .min();
    let tail = match from
    {
        Some(at) => &file.path[at..],
        None => file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path),
    };
    let bare = tail.rsplit_once('.').map_or(tail, |(stem, _)| stem);
    bare.replace('/', "\\")
}

fn part_of_name(c: char) -> bool
{
    c.is_ascii_alphanumeric() || matches!(c, '_' | '\\' | ':')
}

fn name_start(before: &str) -> usize
{
    before.len()
        - before
            .chars()
            .rev()
            .take_while(|c| part_of_name(*c))
            .map(char::len_utf8)
            .sum::<usize>()
}

pub fn word_at(text: &str, at: usize) -> Option<(usize, usize)>
{
    let at = at.min(text.len());
    if !text.is_char_boundary(at)
    {
        return None;
    }
    let start = text[..at]
        .rfind(|c: char| !part_of_name(c))
        .map_or(0, |n| n + text[n..].chars().next().map_or(1, char::len_utf8));
    let end = text[at..].find(|c: char| !part_of_name(c)).map_or(text.len(), |n| at + n);
    let word = text[start..end].trim_end_matches(':');
    let lead = word.len() - word.trim_start_matches(|c| c == ':' && !word.starts_with("::")).len();
    (!word.trim_matches(':').is_empty()).then_some((start + lead, start + word.len()))
}

enum Found<'a>
{
    Include(&'a File),
    Macro(&'a File, &'a Set),
    Field(Option<&'a File>, Set),
    Global(Set),
    Local(Local, String),
    Function(Symbol<'a>, How),
    Engine(&'a Builtin),
    Namespace(String, Vec<&'a File>),
}

fn line_of(text: &str, at: usize) -> (usize, &str, usize)
{
    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
    (text[..start].matches('\n').count(), &text[start..end], at - start)
}

fn func_at(scanned: &Scanned, line: usize) -> Option<&Func>
{
    scanned.funcs.iter().find(|f| line >= f.line && line <= f.end)
}

fn meant<'s>(sets: &[&'s Set], here: usize, live: &dyn Fn(usize) -> bool) -> Option<&'s Set>
{
    let first = |keep: &dyn Fn(&Set) -> bool| sets.iter().copied().find(|s| keep(s));
    first(&|s| s.line == here && live(s.line))
        .or_else(|| first(&|s| live(s.line) && !s.value.is_empty()))
        .or_else(|| first(&|s| live(s.line)))
        .or_else(|| first(&|s| s.line == here))
        .or_else(|| first(&|s| !s.value.is_empty()))
        .or_else(|| sets.first().copied())
}

fn said(doc: &str, whence: String) -> String
{
    match doc.is_empty()
    {
        true => whence,
        false => format!("{doc}\n\n{whence}"),
    }
}

fn find<'a>(index: &'a Index, path: &str, text: &str, at: usize) -> Option<Found<'a>>
{
    let (line_no, line, col) = line_of(text, at.min(text.len()));
    let code = code_of(line).trim();
    for directive in ["#include", "#using", "#inline"]
    {
        if let Some(rest) = code.strip_prefix(directive).filter(|r| r.starts_with(char::is_whitespace))
        {
            let wanted: String = rest
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '\\' | '/' | '.'))
                .collect();
            return index.include(&wanted).map(Found::Include);
        }
    }
    let (start, end) = word_at(text, at)?;
    let word = &text[start..end];
    let scanned = scan(text);
    let caller = index.file(path);
    let dead = inactive(text, &index.game);
    let live = |line: usize| read_at(&dead, line);
    if !word.contains("::")
    {
        if let Some(file) = caller
            && let Some((owner, set)) = index.macros(file).into_iter().find(|(_, m)| m.name == word)
        {
            return Some(Found::Macro(owner, set));
        }
        let before = &text[..start];
        if before.ends_with("level.")
            && !before[..before.len() - 6].ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        {
            let own: Vec<&Set> = scanned.fields.iter().filter(|f| f.name.eq_ignore_ascii_case(word)).collect();
            if let Some(set) = meant(&own, line_no + 1, &live)
            {
                return Some(Found::Field(None, set.clone()));
            }
            return index
                .level_fields()
                .into_iter()
                .find(|(_, f)| f.name.eq_ignore_ascii_case(word))
                .map(|(file, set)| Found::Field(Some(file), set.clone()));
        }
        if before.ends_with('.')
        {
            return None;
        }
        let called = text[end..].trim_start().starts_with('(');
        if !called
        {
            if let Some(func) = func_at(&scanned, line_no + 1)
                && let Some(local) = locals(text, func, &dead).into_iter().find(|l| l.name == word)
            {
                return Some(Found::Local(local, func.name.clone()));
            }
            let globals: Vec<&Set> = scanned.globals.iter().filter(|g| g.name == word).collect();
            if let Some(global) = meant(&globals, line_no + 1, &live)
            {
                return Some(Found::Global(global.clone()));
            }
        }
    }
    if let Some((qualifier, _)) = word.rsplit_once("::").filter(|(q, _)| !q.is_empty() && !q.contains(['\\', '/']))
        && index.treyarch()
        && col <= (start - (at - col)) + qualifier.len()
    {
        let files = index.namespace_files(qualifier, caller);
        if !files.is_empty()
        {
            return Some(Found::Namespace(qualifier.to_string(), files));
        }
    }
    let on_something = text[..start]
        .trim_end()
        .ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ')' | ']'));
    let found = index.resolve(path, word, on_something);
    match (found.symbol, found.builtin)
    {
        (Some(symbol), _) => Some(Found::Function(symbol, found.how)),
        (None, Some(builtin)) => Some(Found::Engine(builtin)),
        (None, None) => None,
    }
}

pub fn definition(index: &Index, path: &str, text: &str, at: usize) -> Option<Place>
{
    let here = |line: usize| Place {
        path: path.to_string(),
        line,
    };
    Some(match find(index, path, text, at)?
    {
        Found::Include(file) => Place {
            path: file.path.clone(),
            line: 1,
        },
        Found::Macro(file, set) => Place {
            path: file.path.clone(),
            line: set.line,
        },
        Found::Field(None, set) | Found::Global(set) => here(set.line),
        Found::Field(Some(file), set) => Place {
            path: file.path.clone(),
            line: set.line,
        },
        Found::Local(local, _) => here(local.line),
        Found::Function(symbol, _) => Place {
            path: symbol.file.path.clone(),
            line: symbol.func.line,
        },
        Found::Namespace(_, files) => Place {
            path: files[0].path.clone(),
            line: 1,
        },
        Found::Engine(_) => return None,
    })
}

pub fn hover(index: &Index, path: &str, text: &str, at: usize) -> Option<Tip>
{
    Some(match find(index, path, text, at)?
    {
        Found::Include(file) => Tip {
            head: format!("#include {}", include_path(file)),
            about: format!("{}, {} functions", file.path, file.scan.funcs.len()),
        },
        Found::Macro(file, set) => Tip {
            head: format!("#define {} {}", set.name, set.value).trim_end().to_string(),
            about: said(&set.doc, format!("macro, {} line {}", file.path, set.line)),
        },
        Found::Field(file, set) => Tip {
            head: if set.value.is_empty()
            {
                format!("level.{}", set.name)
            }
            else
            {
                format!("level.{} = {}", set.name, set.value)
            },
            about: said(
                &set.doc,
                match file
                {
                    Some(file) => format!("level field, set in {} line {}", file.path, set.line),
                    None => format!("level field, set on line {}", set.line),
                },
            ),
        },
        Found::Global(set) => Tip {
            head: format!("{} = {}", set.name, set.value),
            about: said(&set.doc, format!("set outside any function, line {}", set.line)),
        },
        Found::Local(local, func) =>
        {
            let what = match (local.param, local.constant)
            {
                (true, _) => format!("parameter of {func}"),
                (false, true) => format!("constant in {func}, line {}", local.line),
                (false, false) => format!("variable in {func}, first set on line {}", local.line),
            };
            let again = match local.again.is_empty()
            {
                true => String::new(),
                false => format!(
                    "\nset again on line {}",
                    local.again.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
                ),
            };
            Tip {
                head: if local.param
                {
                    local.name.clone()
                }
                else
                {
                    format!("{}{} = {}", if local.constant { "const " } else { "" }, local.name, local.value)
                },
                about: said(&local.doc, format!("{what}{again}")),
            }
        }
        Found::Function(symbol, how) =>
        {
            let whence = match how
            {
                How::Local => format!("line {}", symbol.func.line),
                _ => format!(
                    "{} line {}{}",
                    symbol.file.path,
                    symbol.func.line,
                    if symbol.file.dump { ", the game's own" } else { "" }
                ),
            };
            Tip {
                head: symbol.func.signature(),
                about: said(&symbol.func.doc, whence),
            }
        }
        Found::Engine(builtin) =>
        {
            let mut about = String::new();
            if !builtin.about.is_empty()
            {
                about.push_str(&format!("{}\n\n", builtin.about));
            }
            let said: Vec<String> = builtin
                .params
                .iter()
                .zip(&builtin.notes)
                .filter(|(_, n)| !n.is_empty())
                .map(|(p, n)| format!("- `{p}` {n}"))
                .collect();
            if !said.is_empty()
            {
                about.push_str(&format!("{}\n\n", said.join("\n")));
            }
            let on = match (builtin.method, builtin.target.is_empty())
            {
                (true, false) => format!(" on {}", builtin.target),
                _ => String::new(),
            };
            Tip {
                head: builtin.signature(),
                about: format!("{about}engine built-in {}{on}", if builtin.method { "method" } else { "function" }),
            }
        }
        Found::Namespace(name, files) => Tip {
            head: format!("#namespace {name};"),
            about: format!(
                "declared in {}",
                files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ")
            ),
        },
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Use
{
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub call: bool,
}

pub fn uses(index: &Index, target: Option<&File>, name: &str, dump: bool, read: &dyn Fn(&File) -> Option<String>) -> Vec<Use>
{
    use super::lex::{Kind, lex};
    let low = name.to_lowercase();
    let mut out = Vec::new();
    let mut files: Vec<&File> = index.files().filter(|f| dump || !f.dump).collect();
    files.sort_by_key(|f| (f.dump, f.key.clone()));
    for file in files
    {
        let Some(text) = read(file) else { continue };
        if !text.to_lowercase().contains(&low)
        {
            continue;
        }
        let all = lex(&text);
        let tokens: Vec<_> = all.iter().filter(|t| t.kind != Kind::Comment).collect();
        for (n, token) in tokens.iter().enumerate()
        {
            if token.kind != Kind::Name || !token.text(&text).eq_ignore_ascii_case(name)
            {
                continue;
            }
            let prev = n.checked_sub(1).map(|p| tokens[p]);
            let call = tokens.get(n + 1).is_some_and(|t| t.is(&text, "("));
            let valued = prev.is_some_and(|p| p.is(&text, "::") || p.is(&text, "&"));
            if !call && !valued
            {
                continue;
            }
            if call
                && file
                    .scan
                    .funcs
                    .iter()
                    .any(|f| f.line == token.line + 1 && f.name.eq_ignore_ascii_case(name))
                && target.is_some_and(|t| t.key == file.key)
            {
                continue;
            }
            let qualifier = match (prev, n.checked_sub(2).map(|p| tokens[p]))
            {
                (Some(colons), Some(q)) if colons.is(&text, "::") && q.kind == Kind::Name && q.line == token.line => Some(q.text(&text)),
                _ => None,
            };
            let full = match qualifier
            {
                Some(q) => format!("{q}::{name}"),
                None => name.to_string(),
            };
            let found = index.resolve(&file.path, &full, false);
            let same = match (target, found.symbol)
            {
                (Some(target), Some(symbol)) => symbol.file.key == target.key,
                (None, None) => found.how == How::Global,
                _ => false,
            };
            if same
            {
                out.push(Use {
                    path: file.path.clone(),
                    line: token.line + 1,
                    col: token.col + 1,
                    call,
                });
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called
{
    On,
    Threaded,
}

const SAID_ON: [&str; 6] = ["endon", "notify", "waittill", "waittillmatch", "thread", "childthread"];

const ENTITY_WORDS: [&str; 22] = [
    "player",
    "players",
    "attacker",
    "victim",
    "owner",
    "zombie",
    "bot",
    "ent",
    "entity",
    "trigger",
    "vehicle",
    "inflictor",
    "target",
    "enemy",
    "actor",
    "ai",
    "guy",
    "who",
    "model",
    "turret",
    "dog",
    "client",
];

const NEVER_ON: [&str; 22] = [
    "return",
    "wait",
    "waitframe",
    "if",
    "else",
    "for",
    "foreach",
    "while",
    "do",
    "switch",
    "case",
    "default",
    "break",
    "continue",
    "true",
    "false",
    "undefined",
    "const",
    "var",
    "function",
    "in",
    "waittillframeend",
];

pub fn called_on(text: &str, at: usize) -> Option<Called>
{
    let at = at.min(text.len());
    if !text.is_char_boundary(at)
    {
        return None;
    }
    let (line_no, line, col) = line_of(text, at);
    let before = &line[..col.min(line.len())];
    let word_start = name_start(before);
    let head = &before[..word_start];
    let spoken = head.trim_end();
    if spoken.len() == head.len() || spoken.is_empty() || code_of(line).len() < spoken.len() || spoken.matches('"').count() % 2 == 1
    {
        return None;
    }
    let last_word = spoken.rsplit(|c: char| !part_of_name(c)).next().unwrap_or("");
    if last_word.eq_ignore_ascii_case("thread") || last_word.eq_ignore_ascii_case("childthread")
    {
        return Some(Called::Threaded);
    }
    let start = chain_start(spoken)?;
    let thing = &spoken[start..];
    let rest = spoken[..start].trim_end();
    let opens = match rest.chars().next_back()
    {
        None => true,
        Some(c) if part_of_name(c) => rest
            .rsplit(|c: char| !part_of_name(c))
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case("return")),
        Some(c) => matches!(
            c,
            ';' | '{' | '}' | '=' | '(' | ',' | '?' | ':' | '!' | '&' | '|' | '+' | '-' | '*' | '/' | '<' | '>' | '['
        ),
    };
    if !opens
    {
        return None;
    }
    let low = thing.to_ascii_lowercase();
    if NEVER_ON.contains(&low.as_str()) || low.starts_with(|c: char| c.is_ascii_digit()) || low.starts_with("::")
    {
        return None;
    }
    let bare = thing.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let entity = !bare
        || matches!(low.as_str(), "self" | "level" | "game" | "anim")
        || entity_named(&low)
        || target_in_function(text, line_no + 1, thing);
    entity.then_some(Called::On)
}

fn chain_start(spoken: &str) -> Option<usize>
{
    let bytes = spoken.as_bytes();
    let mut i = bytes.len();
    loop
    {
        let last = *bytes.get(i.checked_sub(1)?)?;
        match last
        {
            b']' | b')' =>
            {
                let (open, close) = if last == b']' { (b'[', b']') } else { (b'(', b')') };
                let mut depth = 0i32;
                let mut j = i;
                loop
                {
                    j = j.checked_sub(1)?;
                    match bytes[j]
                    {
                        c if c == close => depth += 1,
                        c if c == open =>
                        {
                            depth -= 1;
                            if depth == 0
                            {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                i = j;
                if !bytes
                    .get(i.wrapping_sub(1))
                    .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b']' | b')'))
                {
                    return (i < bytes.len()).then_some(i);
                }
            }
            c if c.is_ascii_alphanumeric() || c == b'_' =>
            {
                while i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
                {
                    i -= 1;
                }
                match i.checked_sub(1).map(|p| bytes[p])
                {
                    Some(b'.') => i -= 1,
                    _ => return Some(i),
                }
            }
            _ => return None,
        }
    }
}

fn entity_named(low: &str) -> bool
{
    let low = low.trim_end_matches(|c: char| c.is_ascii_digit());
    ENTITY_WORDS
        .iter()
        .any(|word| low == *word || (word.len() >= 4 && (low.ends_with(word) || low.split('_').any(|part| part == *word))))
}

fn target_in_function(text: &str, line: usize, name: &str) -> bool
{
    use super::lex::{Kind, lex};
    let scanned = scan(text);
    let Some(func) = func_at(&scanned, line) else { return false };
    let all = lex(text);
    let tokens: Vec<_> = all
        .iter()
        .filter(|t| t.kind != Kind::Comment && t.line + 1 >= func.line && t.line < func.end)
        .collect();
    tokens.windows(3).any(|w| {
        w[0].kind == Kind::Name
            && w[0].text(text).eq_ignore_ascii_case(name)
            && w[0].line == w[1].line
            && match w[1].kind
            {
                Kind::Keyword => SAID_ON.contains(&w[1].text(text).to_ascii_lowercase().as_str()),
                Kind::Name => w[2].is(text, "(") && w[2].line == w[1].line,
                _ => false,
            }
    })
}

pub fn offers(index: &Index, path: &str, text: &str, at: usize) -> Vec<Offer>
{
    const MOST: usize = 400;
    let at = at.min(text.len());
    let (line_no, line, col) = line_of(text, at);
    let before = &line[..col.min(line.len())];
    let lead = before.trim_start();
    let offer = |label: &str, kind: OfferKind, about: String| Offer {
        label: label.to_string(),
        kind,
        about,
        insert: label.to_string(),
    };
    if lead.starts_with('#') && !lead.contains(char::is_whitespace)
    {
        return DIRECTIVES
            .iter()
            .filter(|d| d.starts_with(lead))
            .map(|d| Offer {
                label: d.to_string(),
                kind: OfferKind::Directive,
                about: String::new(),
                insert: format!("{d} "),
            })
            .collect();
    }
    for (directive, headers) in [("#include", false), ("#using", false), ("#inline", true)]
    {
        let Some(typed) = lead
            .strip_prefix(directive)
            .filter(|r| r.starts_with(char::is_whitespace))
            .map(str::trim_start)
        else
        {
            continue;
        };
        let typed = typed.to_lowercase().replace('/', "\\");
        let mut seen = std::collections::BTreeSet::new();
        for file in index
            .files()
            .filter(|f| f.key.ends_with(".gsh") == headers && f.key != super::index::key_of(path))
        {
            let named = include_path(file);
            if named.to_lowercase().contains(&typed)
            {
                seen.insert((file.dump, if headers { format!("{named}.gsh") } else { named }));
            }
        }
        return seen
            .into_iter()
            .take(MOST)
            .map(|(dump, named)| {
                offer(
                    &named,
                    OfferKind::Path,
                    if dump { "the game's own".into() } else { "this workspace".into() },
                )
            })
            .collect();
    }
    if lead.starts_with('#')
    {
        return Vec::new();
    }
    let word_start = name_start(before);
    let typed = &before[word_start..];
    let scanned = scan(text);
    let caller = index.file(path);
    let mut out: Vec<Offer> = Vec::new();
    if before[..word_start].ends_with("level.")
    {
        let mut seen = std::collections::BTreeSet::new();
        for set in &scanned.fields
        {
            if seen.insert(set.name.to_lowercase())
            {
                out.push(offer(
                    &set.name,
                    OfferKind::Field,
                    if set.value.is_empty()
                    {
                        format!("line {}", set.line)
                    }
                    else
                    {
                        format!("= {}", set.value)
                    },
                ));
            }
        }
        for (file, set) in index.level_fields()
        {
            if seen.insert(set.name.to_lowercase())
            {
                out.push(offer(
                    &set.name,
                    OfferKind::Field,
                    format!(
                        "{}{}",
                        if set.value.is_empty()
                        {
                            String::new()
                        }
                        else
                        {
                            format!("= {}, ", set.value)
                        },
                        include_path(file)
                    ),
                ));
            }
        }
        out.truncate(MOST);
        return out;
    }
    if before[..word_start].ends_with('.')
    {
        return Vec::new();
    }
    let function = |symbol: Symbol, whence: &str| Offer {
        label: symbol.func.name.clone(),
        kind: OfferKind::Function,
        about: format!("({}) {whence}", symbol.func.params),
        insert: symbol.func.name.clone(),
    };
    if let Some((qualifier, _)) = typed.rsplit_once("::").filter(|(q, _)| !q.is_empty())
    {
        let files: Vec<&File> = match index.treyarch() && !qualifier.contains('\\')
        {
            true => index.namespace_files(qualifier, caller),
            false => index.include(qualifier).into_iter().collect(),
        };
        for file in files
        {
            out.extend(
                file.scan
                    .funcs
                    .iter()
                    .filter(|f| !f.private)
                    .map(|func| function(Symbol { file, func }, &include_path(file))),
            );
        }
        out.truncate(MOST);
        return out;
    }
    let low = typed.to_lowercase();
    let fits = |name: &str| low.is_empty() || name.to_lowercase().contains(&low);
    let engine = |b: &Builtin| Offer {
        label: b.name.clone(),
        kind: if b.method { OfferKind::Method } else { OfferKind::Builtin },
        about: b.signature(),
        insert: b.name.clone(),
    };
    let script_function = |f: &Func| Offer {
        label: f.name.clone(),
        kind: OfferKind::Function,
        about: format!("({}) this script", f.params),
        insert: f.name.clone(),
    };
    if let Some(called) = called_on(text, at)
    {
        if called == Called::On
        {
            out.extend(SAID_ON.iter().filter(|w| fits(w)).map(|w| Offer {
                label: w.to_string(),
                kind: OfferKind::Keyword,
                about: String::new(),
                insert: w.to_string(),
            }));
            let mut methods: Vec<&Builtin> = index.builtins().filter(|b| b.method && fits(&b.name)).collect();
            methods.sort_by_key(|b| {
                (
                    !b.name.to_lowercase().starts_with(&low),
                    std::cmp::Reverse(b.seen),
                    b.name.to_lowercase(),
                )
            });
            out.extend(methods.into_iter().take(MOST / 2).map(engine));
        }
        out.extend(scanned.funcs.iter().filter(|f| fits(&f.name)).map(script_function));
        if let Some(file) = caller
        {
            for (list, how) in [(&file.scan.includes, "via #include"), (&file.scan.usings, "via #using")]
            {
                for other in list.iter().filter_map(|wanted| index.include(wanted))
                {
                    out.extend(
                        other
                            .scan
                            .funcs
                            .iter()
                            .filter(|f| !f.private && fits(&f.name))
                            .map(|func| function(Symbol { file: other, func }, how)),
                    );
                }
            }
        }
        if !low.is_empty() && !index.treyarch()
        {
            out.extend(
                index
                    .search(typed)
                    .into_iter()
                    .filter(|s| !s.func.private)
                    .take(MOST)
                    .map(|s| function(s, if s.file.dump { "the game's own" } else { "this workspace" })),
            );
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|o| seen.insert(o.label.to_lowercase()));
        out.truncate(MOST);
        return out;
    }
    if let Some(func) = func_at(&scanned, line_no + 1)
    {
        let dead = inactive(text, &index.game);
        out.extend(
            locals(text, func, &dead)
                .into_iter()
                .filter(|l| fits(&l.name))
                .map(|l| offer(&l.name, OfferKind::Variable, if l.param { "parameter".into() } else { l.value })),
        );
    }
    out.extend(scanned.funcs.iter().filter(|f| fits(&f.name)).map(script_function));
    out.extend(
        scanned
            .globals
            .iter()
            .filter(|g| fits(&g.name))
            .map(|g| offer(&g.name, OfferKind::Variable, format!("= {}", g.value))),
    );
    if let Some(file) = caller
    {
        out.extend(
            index
                .macros(file)
                .into_iter()
                .filter(|(_, m)| fits(&m.name))
                .map(|(_, m)| offer(&m.name, OfferKind::Macro, m.value.clone())),
        );
        for (list, how) in [(&file.scan.includes, "via #include"), (&file.scan.usings, "via #using")]
        {
            for other in list.iter().filter_map(|wanted| index.include(wanted))
            {
                out.extend(
                    other
                        .scan
                        .funcs
                        .iter()
                        .filter(|f| !f.private && fits(&f.name))
                        .map(|func| function(Symbol { file: other, func }, how)),
                );
            }
        }
        if index.treyarch()
        {
            out.extend(index.used_namespaces(file).into_iter().filter(|ns| fits(ns)).map(|ns| Offer {
                label: format!("{ns}::"),
                kind: OfferKind::Namespace,
                about: "a namespace this script uses".into(),
                insert: format!("{ns}::"),
            }));
        }
    }
    if !low.is_empty()
    {
        if !index.treyarch()
        {
            out.extend(
                index
                    .search(typed)
                    .into_iter()
                    .filter(|s| !s.func.private)
                    .take(MOST)
                    .map(|s| function(s, if s.file.dump { "the game's own" } else { "this workspace" })),
            );
        }
        let mut builtins: Vec<&Builtin> = index.builtins().filter(|b| b.name.to_lowercase().contains(&low)).collect();
        builtins.sort_by_key(|b| {
            (
                !b.name.to_lowercase().starts_with(&low),
                std::cmp::Reverse(b.seen),
                b.name.len(),
                b.method,
            )
        });
        out.extend(builtins.into_iter().take(MOST / 2).map(engine));
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|o| seen.insert(o.label.to_lowercase()));
    out.truncate(MOST);
    out
}

#[cfg(test)]
mod tests
{
    use super::*;

    const MAIN: &str = "#include scripts\\mp\\util;\n#using scripts\\engine\\math;\n#inline scripts\\defs.gsh;\n\nmain( who )\n{\n\tcount = MAX;\n\tlevel.ready = 1;\n\thelper( who, count );\n\tx = math::clamp01( level.dumped );\n\tself setorigin( x );\n\tcount = 2;\n}\n";

    fn workspace(game: &str) -> Index
    {
        let mut index = Index::new(game);
        index.put("C:/ws/scripts/mp/main.gsc", MAIN, false);
        index.put("C:/ws/scripts/mp/util.gsc", "// gives a hand\nhelper( a, b )\n{\n}\n", false);
        index.put("C:/ws/scripts/engine/math.gsc", "#namespace math;\n\nclamp01( v )\n{\n}\n", false);
        index.put("C:/ws/scripts/defs.gsh", "#define MAX 4\n", false);
        index.put("D:/dump/scripts/mp/far.gsc", "far()\n{\n\tlevel.dumped = 2;\n}\n", true);
        index
    }

    fn at(needle: &str) -> usize
    {
        MAIN.find(needle).unwrap_or_else(|| panic!("{needle}")) + 1
    }

    #[test]
    fn a_place_leads_to_where_it_is_defined()
    {
        let index = workspace("jup");
        let go = |needle: &str| definition(&index, "C:/ws/scripts/mp/main.gsc", MAIN, at(needle)).map(|p| (p.path, p.line));
        assert_eq!(go("scripts\\mp\\util;"), Some(("C:/ws/scripts/mp/util.gsc".to_string(), 1)));
        assert_eq!(go("MAX"), Some(("C:/ws/scripts/defs.gsh".to_string(), 1)));
        assert_eq!(go("ready"), Some(("C:/ws/scripts/mp/main.gsc".to_string(), 8)));
        assert_eq!(go("dumped"), Some(("D:/dump/scripts/mp/far.gsc".to_string(), 3)));
        assert_eq!(go("helper("), Some(("C:/ws/scripts/mp/util.gsc".to_string(), 2)));
        assert_eq!(go("clamp01"), Some(("C:/ws/scripts/engine/math.gsc".to_string(), 3)));
        assert_eq!(
            go("math::"),
            Some(("C:/ws/scripts/engine/math.gsc".to_string(), 1)),
            "the namespace's own part"
        );
        assert_eq!(go("who, count"), Some(("C:/ws/scripts/mp/main.gsc".to_string(), 5)), "a parameter");
        assert_eq!(
            go("count );"),
            Some(("C:/ws/scripts/mp/main.gsc".to_string(), 7)),
            "where a variable is first set"
        );
        assert_eq!(go("setorigin"), None, "the engine's own is in no script");
    }

    #[test]
    fn a_place_says_what_it_is()
    {
        let index = workspace("jup");
        let say = |needle: &str| hover(&index, "C:/ws/scripts/mp/main.gsc", MAIN, at(needle)).map(|t| (t.head, t.about));
        assert_eq!(
            say("helper("),
            Some((
                "helper(a, b)".to_string(),
                "gives a hand\n\nC:/ws/scripts/mp/util.gsc line 2".to_string()
            ))
        );
        assert_eq!(
            say("MAX"),
            Some(("#define MAX 4".to_string(), "macro, C:/ws/scripts/defs.gsh line 1".to_string()))
        );
        assert_eq!(say("ready").map(|t| t.0), Some("level.ready = 1".to_string()));
        assert_eq!(
            say("setorigin"),
            Some((
                "setorigin(player_origin)".to_string(),
                "- `player_origin` The player's origin (a point)\n\nengine built-in method on entity".to_string()
            ))
        );
        let count = say("count );").unwrap();
        assert_eq!(
            (count.0.as_str(), count.1.as_str()),
            ("count = MAX", "variable in main, first set on line 7\nset again on line 12")
        );
        assert_eq!(say("who, count").map(|t| t.1), Some("parameter of main".to_string()));
        assert_eq!(say("math::").map(|t| t.0), Some("#namespace math;".to_string()));
        assert_eq!(include_path(index.file("D:/dump/scripts/mp/far.gsc").unwrap()), "scripts\\mp\\far");
    }

    #[test]
    fn a_name_set_in_each_branch_of_an_ifdef_means_the_one_the_game_reads()
    {
        let text = "init()\n{\n#ifdef S4\n    level._client = \"s4\";\n    const tag = 1;\n#elifdef IW9\n    level._client = \"iw9\";\n    const tag = 2;\n#else\n    level._client = \"iw8\";\n    const tag = 3;\n#endif\n    if ( level._client == \"iw8\" )\n        wait tag;\n}\n\n#ifdef S4\nwho()\n{\n    return \"s4\";\n}\n#else\nwho()\n{\n    return \"another\";\n}\n#endif\n\nmain()\n{\n    who();\n}\n\npick()\n{\n#ifdef S4\n    return 1;\n#else\n    return 2;\n#endif\n}\n";
        let path = "C:/ws/scripts/mp/client.gsc";
        let index = |game: &str| {
            let mut index = Index::new(game);
            index.put(path, text, false);
            index
        };
        let byte = |needle: &str, nth: usize| text.match_indices(needle).nth(nth).map(|(b, _)| b + 7).unwrap();
        let tip = |game: &str, at: usize| hover(&index(game), path, text, at).map(|t| (t.head, t.about));
        let used = byte("level._client == ", 0);
        assert_eq!(
            tip("iw8", used),
            Some(("level._client = \"iw8\"".into(), "level field, set on line 10".into()))
        );
        assert_eq!(tip("iw9", used).map(|t| t.0), Some("level._client = \"iw9\"".into()));
        assert_eq!(tip("s4", used).map(|t| t.0), Some("level._client = \"s4\"".into()));
        assert_eq!(
            tip("iw8", byte("level._client = \"iw8", 0)).map(|t| t.1),
            Some("level field, set on line 10".into())
        );
        assert_eq!(
            tip("iw8", byte("level._client = \"s4", 0)).map(|t| t.0),
            Some("level._client = \"iw8\"".into())
        );
        let tag = text.find("wait tag").unwrap() + 6;
        assert_eq!(tip("iw8", tag), Some(("const tag = 3".into(), "constant in init, line 11".into())));
        for game in ["iw8", "s4"]
        {
            let said = crate::sense::problems(&index(game), path, text);
            assert!(
                said.iter()
                    .all(|p| p.code != crate::sense::problems::CONST && p.code != crate::sense::problems::EARLY_RETURN),
                "{game}: {said:?}"
            );
        }
        let call = text.rfind("who()").unwrap();
        assert_eq!(definition(&index("iw8"), path, text, call).map(|p| p.line), Some(23));
        assert_eq!(definition(&index("s4"), path, text, call).map(|p| p.line), Some(18));
    }

    #[test]
    fn a_comment_by_a_name_is_said_with_it()
    {
        let text = "// the game the scripts run on\n#define CLIENT \"iw8\"\n\ninit()\n{\n    /* how many rounds,\n       counted from one */\n    rounds = 3;\n    level.mode = \"dm\"; // the mode picked\n    /@\n    [DESCRIPTION]: when it began;\n    @/\n    level.began = gettime();\n    wait rounds;\n    say( level.mode, level.began, CLIENT );\n}\n\nsay( a, b, c ) // says all three\n{\n}\n";
        let path = "C:/ws/scripts/mp/docs.gsc";
        let mut index = Index::new("iw8");
        index.put(path, text, false);
        let about = |needle: &str| {
            hover(&index, path, text, text.rfind(needle).unwrap() + 1)
                .map(|t| t.about)
                .unwrap_or_default()
        };
        assert_eq!(
            about("rounds;"),
            "how many rounds,\ncounted from one\n\nvariable in init, first set on line 8"
        );
        assert_eq!(about("mode, level"), "the mode picked\n\nlevel field, set on line 9");
        assert_eq!(about("began, CLIENT"), "when it began\n\nlevel field, set on line 13");
        assert_eq!(about("CLIENT )"), format!("the game the scripts run on\n\nmacro, {path} line 2"));
        assert_eq!(about("say( level"), "says all three\n\nline 18");
    }

    #[test]
    fn a_name_after_an_entity_and_a_room_is_called_on_it()
    {
        let on = |text: &str| called_on(text, text.len());
        let body = |line: &str| format!("f( player )\n{{\n\t{line}");
        assert_eq!(on(&body("self ")), Some(Called::On));
        assert_eq!(on(&body("self se")), Some(Called::On));
        assert_eq!(on(&body("level.players[ i ] ")), Some(Called::On));
        assert_eq!(on(&body("getplayers()[ 0 ] ")), Some(Called::On));
        assert_eq!(on(&body("origin = self ")), Some(Called::On));
        assert_eq!(on(&body("player ")), Some(Called::On), "its name says it");
        assert_eq!(on(&body("eattacker ")), Some(Called::On));
        assert_eq!(on(&body("self thread ")), Some(Called::Threaded));
        assert_eq!(on(&body("thread ")), Some(Called::Threaded));
        assert_eq!(on(&body("count ")), None);
        assert_eq!(on(&body("wait ")), None);
        assert_eq!(on(&body("return ")), None);
        assert_eq!(on(&body("x = 2 ")), None);
        assert_eq!(on(&body("self")), None, "no room yet");
        assert_eq!(on(&body("// self ")), None);
        assert_eq!(on(&body("iprintln( \"self ")), None);
        assert_eq!(on("f()\n{\n\tthing setmodel( \"x\" );\n\tthing "), Some(Called::On));
    }

    #[test]
    fn an_entity_is_offered_its_methods_and_the_words_said_on_one()
    {
        let index = workspace("iw4");
        let ask = |text: &str| -> Vec<(String, OfferKind)> {
            offers(&index, "C:/ws/scripts/mp/main.gsc", text, text.len())
                .into_iter()
                .map(|o| (o.label, o.kind))
                .collect()
        };
        let after = ask(&format!("{MAIN}\nf()\n{{\n\tself "));
        assert_eq!(
            after[..2],
            [
                ("endon".to_string(), OfferKind::Keyword),
                ("notify".to_string(), OfferKind::Keyword)
            ]
        );
        assert!(after.iter().any(|(l, k)| l == "setorigin" && *k == OfferKind::Method), "{after:?}");
        assert!(
            after.iter().any(|(l, k)| l == "helper" && *k == OfferKind::Function),
            "an included function"
        );
        let typed = ask(&format!("{MAIN}\nf()\n{{\n\tself set"));
        let methods: Vec<&String> = typed
            .iter()
            .filter(|(l, k)| *k == OfferKind::Method && l.starts_with("set"))
            .map(|(l, _)| l)
            .collect();
        let seen = |name: &str| index.builtin(name, true).map_or(0, |b| b.seen);
        assert!(methods.windows(2).all(|w| seen(w[0]) >= seen(w[1])), "{methods:?}");
        let threaded = ask(&format!("{MAIN}\nf()\n{{\n\tself thread "));
        assert!(
            threaded.iter().all(|(_, k)| *k == OfferKind::Function) && !threaded.is_empty(),
            "{threaded:?}"
        );
    }

    #[test]
    fn a_sign_wider_than_a_byte_before_a_name_is_never_cut_inside()
    {
        let index = workspace("iw6");
        for sign in ["\u{FFFD}", "é", "—", "🌸", "\u{A0}"]
        {
            let text = format!("{MAIN}\nf()\n{{\n\tlevel.name = \"Ant{sign}help\";\n\tself {sign}setorig");
            for at in (0..=text.len()).filter(|at| text.is_char_boundary(*at))
            {
                let _ = offers(&index, "C:/ws/scripts/mp/main.gsc", &text, at);
                let _ = called_on(&text, at);
            }
            let typed: Vec<String> = offers(&index, "C:/ws/scripts/mp/main.gsc", &text, text.len())
                .into_iter()
                .map(|o| o.label)
                .collect();
            assert!(typed.contains(&"setorigin".to_string()), "{sign}: {typed:?}");
        }
    }

    #[test]
    fn what_fits_the_caret_is_offered()
    {
        let index = workspace("jup");
        let ask = |text: &str| -> Vec<String> {
            offers(&index, "C:/ws/scripts/mp/main.gsc", text, text.len())
                .into_iter()
                .map(|o| o.label)
                .collect()
        };
        assert_eq!(ask("#inc"), ["#include"]);
        assert_eq!(
            ask("#include scripts\\mp\\"),
            ["scripts\\mp\\util", "scripts\\mp\\far"],
            "the workspace's before the game's, never itself"
        );
        assert_eq!(ask("#inline "), ["scripts\\defs.gsh"]);
        let fields = ask(&format!("{MAIN}\nf()\n{{\n\tlevel."));
        assert_eq!(fields, ["ready", "dumped"]);
        assert_eq!(ask(&format!("{MAIN}\nf()\n{{\n\tmath::")), ["clamp01"]);
        let general = ask(&format!("{MAIN}\nf( arg )\n{{\n\the"));
        assert!(
            general.contains(&"helper".to_string()) && !general.contains(&"far".to_string()),
            "{general:?}"
        );
        let bare = ask(&format!("{MAIN}\nf( arg )\n{{\n\t"));
        assert!(
            bare.starts_with(&["arg".to_string()]) && bare.contains(&"math::".to_string()) && bare.contains(&"MAX".to_string()),
            "{bare:?}"
        );
        let engine = ask(&format!("{MAIN}\nf()\n{{\n\tsetorig"));
        assert!(engine.contains(&"setorigin".to_string()), "{engine:?}");
        let old = workspace("iw8");
        let got: Vec<String> = offers(&old, "C:/ws/scripts/mp/main.gsc", "f()\n{\n\tfa", 10)
            .into_iter()
            .map(|o| o.label)
            .collect();
        assert!(got.contains(&"far".to_string()), "{got:?}");
        assert_eq!(word_at("x = maps\\mp\\_utility::waitfor( 1 );", 26), Some((4, 29)));
    }

    #[test]
    fn a_functions_uses_are_the_ones_that_end_up_at_it()
    {
        let mut index = workspace("iw8");
        let other = "helper( a )\n{\n}\n\nrun()\n{\n\thelper( 1 );\n\tcb = scripts\\mp\\util::helper;\n}\n";
        index.put("C:/ws/scripts/mp/other.gsc", other, false);
        let texts: Vec<(String, String)> = vec![
            ("c:/ws/scripts/mp/main.gsc".into(), MAIN.into()),
            ("c:/ws/scripts/mp/other.gsc".into(), other.into()),
            ("c:/ws/scripts/mp/util.gsc".into(), "// gives a hand\nhelper( a, b )\n{\n}\n".into()),
        ];
        let read = |file: &File| texts.iter().find(|(key, _)| *key == file.key).map(|(_, text)| text.clone());
        let util = index.file("C:/ws/scripts/mp/util.gsc").unwrap();
        let found: Vec<(String, usize, bool)> = uses(&index, Some(util), "helper", false, &read)
            .into_iter()
            .map(|u| (u.path, u.line, u.call))
            .collect();
        assert_eq!(
            found,
            [
                ("C:/ws/scripts/mp/main.gsc".to_string(), 9, true),
                ("C:/ws/scripts/mp/other.gsc".to_string(), 8, false)
            ],
            "the other script's own call is its own function's"
        );
        let engine = uses(&index, None, "setorigin", false, &read);
        assert_eq!(engine.iter().map(|u| u.line).collect::<Vec<_>>(), [11]);
        assert_eq!(word_at("case foo:", 6), Some((5, 8)));
    }
}
