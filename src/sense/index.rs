use std::collections::HashMap;

use super::scan::{Func, Scanned, Set, inactive, read_at, scan};

pub const TREYARCH: [&str; 6] = ["t7", "t8", "t9", "jup", "bo6", "bo6_v1"];

pub const GAMES: [&str; 21] = [
    "iw3", "iw4", "iw5", "iw6", "iw7", "iw8", "iw9", "s1", "s2", "s4", "t4", "t5", "t6", "t7", "t8", "t9", "h1", "h2", "jup", "bo6",
    "bo6_v1",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Builtin
{
    pub name: String,
    pub method: bool,
    pub min: Option<u32>,
    pub max: Option<u32>,
    pub variadic: bool,
    pub params: Vec<String>,
    pub about: String,
    pub notes: Vec<String>,
    pub target: String,
    pub seen: u32,
    pub needs: Option<u32>,
}

impl Builtin
{
    pub fn signature(&self) -> String
    {
        let must = self.needs.or(self.min).unwrap_or(0) as usize;
        let count = self.params.len().max(self.max.unwrap_or(0) as usize).max(must);
        let mut parts: Vec<String> = (0..count)
            .map(|n| {
                let name = self.params.get(n).cloned().unwrap_or_else(|| format!("arg{n}"));
                if n < must { name } else { format!("[{name}]") }
            })
            .collect();
        if self.variadic
        {
            parts.push("...".into());
        }
        format!("{}({})", self.name, parts.join(", "))
    }
}

#[derive(Clone, Debug, Default)]
pub struct File
{
    pub path: String,
    pub key: String,
    pub dump: bool,
    pub scan: Scanned,
    pub dead: Vec<(usize, usize)>,
}

impl File
{
    pub fn reads(&self, line: usize) -> bool
    {
        read_at(&self.dead, line)
    }

    pub fn func(&self, name: &str, public: bool) -> Option<&Func>
    {
        self.scan
            .funcs
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case(name) && !(public && f.private))
            .min_by_key(|f| !self.reads(f.line))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Symbol<'a>
{
    pub file: &'a File,
    pub func: &'a Func,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How
{
    Local,
    Included,
    Global,
    NotFound,
}

impl How
{
    pub fn word(self) -> &'static str
    {
        match self
        {
            How::Local => "Local",
            How::Included => "Included",
            How::Global => "Global",
            How::NotFound => "NotFound",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Resolution<'a>
{
    pub how: How,
    pub symbol: Option<Symbol<'a>>,
    pub builtin: Option<&'a Builtin>,
    pub reached: bool,
}

pub fn key_of(path: &str) -> String
{
    path.replace('\\', "/").to_lowercase()
}

fn stem(key: &str) -> &str
{
    [".gsc", ".gsh", ".csc", ".csh"]
        .iter()
        .find_map(|ext| key.strip_suffix(ext))
        .unwrap_or(key)
}

fn table(text: &str) -> impl Iterator<Item = &str>
{
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next())
}

fn names_of(game: &str) -> (&'static str, &'static str)
{
    match game
    {
        "iw5" => (include_str!("../../data/iw5_func.txt"), include_str!("../../data/iw5_meth.txt")),
        "iw6" => (include_str!("../../data/iw6_func.txt"), include_str!("../../data/iw6_meth.txt")),
        "iw7" => (include_str!("../../data/iw7_func.txt"), include_str!("../../data/iw7_meth.txt")),
        "iw8" => (include_str!("../../data/iw8_func.txt"), include_str!("../../data/iw8_meth.txt")),
        "iw9" | "jup" => (include_str!("../../data/iw9_func.txt"), include_str!("../../data/iw9_meth.txt")),
        "s1" => (include_str!("../../data/s1_func.txt"), include_str!("../../data/s1_meth.txt")),
        "s2" => (include_str!("../../data/s2_func.txt"), include_str!("../../data/s2_meth.txt")),
        "s4" => (include_str!("../../data/s4_func.txt"), include_str!("../../data/s4_meth.txt")),
        "h1" => (include_str!("../../data/h1_func.txt"), include_str!("../../data/h1_meth.txt")),
        "h2" => (include_str!("../../data/h2_func.txt"), include_str!("../../data/h2_meth.txt")),
        _ => ("", ""),
    }
}

const COD4_DOCS: &str = include_str!("../../data/iw4_docs.txt");
const IW5_DOCS: &str = include_str!("../../data/iw5_docs.txt");

fn documented(line: &str) -> Option<Builtin>
{
    let fields: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
    let [name, kind, min, max, seen, target, params, notes] = fields[..]
    else
    {
        return None;
    };
    let count = |n: &str| n.parse::<u32>().ok();
    let named: Vec<&str> = params.split(',').filter(|p| !p.is_empty()).collect();
    Some(Builtin {
        name: name.to_string(),
        method: kind == "m",
        min: count(min),
        max: count(max),
        variadic: matches!(name, "iprintln" | "iprintlnbold"),
        params: named.iter().map(|p| p.trim_end_matches('?').to_string()).collect(),
        about: String::new(),
        notes: if notes.is_empty()
        {
            Vec::new()
        }
        else
        {
            notes.split(" | ").map(str::to_string).collect()
        },
        target: target.to_string(),
        seen: count(seen).unwrap_or(0),
        needs: Some(named.iter().filter(|p| !p.ends_with('?')).count() as u32),
    })
}

fn docs(text: &str) -> impl Iterator<Item = Builtin> + '_
{
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(documented)
}

pub fn knows_engine(game: &str) -> bool
{
    !names_of(game).0.is_empty()
}

pub fn engine_builtins(game: &str) -> Vec<Builtin>
{
    let (funcs, meths) = names_of(game);
    let made = |name: &str, method: bool| Builtin {
        name: name.to_string(),
        method,
        variadic: matches!(name, "iprintln" | "iprintlnbold"),
        ..Builtin::default()
    };
    let mut out: Vec<Builtin> = table(funcs)
        .map(|n| made(n, false))
        .chain(table(meths).map(|n| made(n, true)))
        .collect();
    let own = match game
    {
        "iw3" | "iw4" => COD4_DOCS,
        "iw5" => IW5_DOCS,
        _ => "",
    };
    let by_name: HashMap<(String, bool), usize> = out
        .iter()
        .enumerate()
        .map(|(n, b)| ((b.name.to_lowercase(), b.method), n))
        .collect();
    for doc in docs(own)
    {
        match by_name.get(&(doc.name.to_lowercase(), doc.method))
        {
            Some(at) =>
            {
                out[*at] = Builtin {
                    name: out[*at].name.clone(),
                    ..doc
                }
            }
            None => out.push(doc),
        }
    }
    let lent = |doc: Builtin| Builtin {
        min: None,
        max: None,
        ..doc
    };
    match (out.is_empty(), own.is_empty())
    {
        (true, _) => out.extend(docs(COD4_DOCS).map(lent)),
        (false, true) =>
        {
            let words: HashMap<(String, bool), Builtin> = docs(COD4_DOCS).map(|d| ((d.name.to_lowercase(), d.method), d)).collect();
            for builtin in &mut out
            {
                if let Some(doc) = words.get(&(builtin.name.to_lowercase(), builtin.method))
                {
                    *builtin = Builtin {
                        name: builtin.name.clone(),
                        variadic: builtin.variadic,
                        ..lent(doc.clone())
                    };
                }
            }
        }
        (false, false) => {}
    }
    out
}

#[derive(Default)]
pub struct Index
{
    pub game: String,
    files: Vec<Option<File>>,
    by_key: HashMap<String, usize>,
    by_name: HashMap<String, Vec<(usize, usize)>>,
    stand_ins: HashMap<String, usize>,
    builtins: HashMap<String, Vec<Builtin>>,
    pub knows_engine: bool,
}

impl Index
{
    pub fn new(game: &str) -> Index
    {
        let game = game.trim().to_lowercase();
        let mut index = Index {
            game: if game.is_empty() { "iw8".into() } else { game },
            ..Index::default()
        };
        index.knows_engine = knows_engine(&index.game);
        index.add_builtins(engine_builtins(&index.game));
        index
    }

    pub fn treyarch(&self) -> bool
    {
        TREYARCH.contains(&self.game.as_str())
    }

    pub fn path_calls(&self) -> bool
    {
        !self.treyarch() || self.game == "jup"
    }

    pub fn add_builtins(&mut self, more: Vec<Builtin>)
    {
        for b in more
        {
            let list = self.builtins.entry(b.name.to_lowercase()).or_default();
            list.retain(|known| known.method != b.method);
            list.push(b);
        }
    }

    pub fn builtin(&self, name: &str, prefer_method: bool) -> Option<&Builtin>
    {
        let list = self.builtins.get(&name.to_lowercase())?;
        list.iter().find(|b| b.method == prefer_method).or_else(|| list.first())
    }

    pub fn builtins_named(&self, name: &str) -> &[Builtin]
    {
        self.builtins.get(&name.to_lowercase()).map_or(&[], Vec::as_slice)
    }

    pub fn builtins(&self) -> impl Iterator<Item = &Builtin>
    {
        self.builtins.values().flatten()
    }

    pub fn put(&mut self, path: &str, text: &str, dump: bool)
    {
        let key = key_of(path);
        self.forget(&key);
        let file = File {
            path: path.to_string(),
            key: key.clone(),
            dump,
            scan: scan(text),
            dead: inactive(text, &self.game),
        };
        let at = match self.by_key.get(&key)
        {
            Some(at) => *at,
            None =>
            {
                self.files.push(None);
                self.by_key.insert(key, self.files.len() - 1);
                self.files.len() - 1
            }
        };
        for (n, func) in file.scan.funcs.iter().enumerate()
        {
            self.by_name.entry(func.name.to_lowercase()).or_default().push((at, n));
        }
        if let (false, Some(path)) = (dump, &file.scan.stands_for)
        {
            self.stand_ins.insert(path.clone(), at);
        }
        self.files[at] = Some(file);
    }

    pub fn remove(&mut self, path: &str)
    {
        let key = key_of(path);
        self.forget(&key);
    }

    fn forget(&mut self, key: &str)
    {
        let Some(at) = self.by_key.get(key).copied() else { return };
        let Some(old) = self.files[at].take() else { return };
        for func in &old.scan.funcs
        {
            if let Some(list) = self.by_name.get_mut(&func.name.to_lowercase())
            {
                list.retain(|(file, _)| *file != at);
            }
        }
        self.stand_ins.retain(|_, file| *file != at);
    }

    pub fn file(&self, path: &str) -> Option<&File>
    {
        self.by_key.get(&key_of(path)).and_then(|at| self.files[*at].as_ref())
    }

    pub fn files(&self) -> impl Iterator<Item = &File>
    {
        self.files.iter().flatten()
    }

    pub fn counts(&self) -> (usize, usize, usize)
    {
        let count = |dump: bool| self.files().filter(|f| f.dump == dump).map(|f| f.scan.funcs.len()).sum();
        (count(false), count(true), self.builtins().count())
    }

    pub fn include(&self, wanted: &str) -> Option<&File>
    {
        let wanted = key_of(wanted);
        let bare = stem(&wanted);
        if let Some(at) = self.stand_ins.get(bare)
        {
            return self.files[*at].as_ref();
        }
        for ext in [".gsc", ".gsh", ".csc"]
        {
            let full = format!("{bare}{ext}");
            let ends = |f: &&File| f.key == full || f.key.ends_with(&format!("/{full}"));
            if let Some(found) = self
                .files()
                .filter(|f| !f.dump)
                .find(ends)
                .or_else(|| self.files().filter(|f| f.dump).find(ends))
            {
                return Some(found);
            }
        }
        None
    }

    fn symbols(&self, name: &str) -> impl Iterator<Item = Symbol<'_>>
    {
        self.by_name
            .get(&name.to_lowercase())
            .into_iter()
            .flatten()
            .filter_map(|(file, func)| {
                let file = self.files[*file].as_ref()?;
                Some(Symbol {
                    file,
                    func: file.scan.funcs.get(*func)?,
                })
            })
    }

    pub fn named(&self, name: &str) -> Vec<Symbol<'_>>
    {
        let mut out: Vec<Symbol> = self.symbols(name).collect();
        out.sort_by_key(|s| (s.file.dump, !s.file.reads(s.func.line), s.file.key.clone(), s.func.line));
        out
    }

    pub fn search(&self, query: &str) -> Vec<Symbol<'_>>
    {
        let query = query.to_lowercase();
        let mut out: Vec<Symbol> = self
            .by_name
            .iter()
            .filter(|(name, _)| name.contains(&query))
            .flat_map(|(name, _)| self.symbols(name))
            .collect();
        out.sort_by_key(|s| (s.file.dump, s.func.name.to_lowercase(), s.file.key.clone()));
        out
    }

    pub fn files_like(&self, part: &str) -> Vec<&File>
    {
        let part = key_of(part);
        let bare = stem(&part).to_string();
        let mut out: Vec<&File> = self
            .files()
            .filter(|f| f.key.contains(&part) || stem(&f.key).ends_with(&bare))
            .collect();
        out.sort_by_key(|f| (f.dump, f.key.len(), f.key.clone()));
        out
    }

    pub fn namespace_files(&self, namespace: &str, caller: Option<&File>) -> Vec<&File>
    {
        let holds = |f: &&File| f.scan.namespace.as_deref().is_some_and(|ns| ns.eq_ignore_ascii_case(namespace));
        let used: Vec<&File> = caller
            .into_iter()
            .flat_map(|c| c.scan.usings.iter())
            .filter_map(|u| self.include(u))
            .filter(holds)
            .collect();
        match used.is_empty()
        {
            false => used,
            true =>
            {
                let mut all: Vec<&File> = self.files().filter(holds).collect();
                all.sort_by_key(|f| (f.dump, f.key.clone()));
                all
            }
        }
    }

    pub fn used_namespaces(&self, file: &File) -> Vec<String>
    {
        let mut out: Vec<String> = file
            .scan
            .usings
            .iter()
            .filter_map(|u| self.include(u))
            .filter_map(|f| f.scan.namespace.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn public<'a>(&self, file: &'a File, name: &str) -> Option<Symbol<'a>>
    {
        file.func(name, true).map(|func| Symbol { file, func })
    }

    pub fn resolve(&self, calling: &str, name: &str, prefer_method: bool) -> Resolution<'_>
    {
        let name = name.trim().trim_start_matches("::").trim_start_matches('&');
        let caller = self.file(calling);
        let found = |how, symbol| Resolution {
            how,
            symbol: Some(symbol),
            builtin: None,
            reached: true,
        };
        let (qualifier, bare) = match name.rsplit_once("::")
        {
            Some((q, n)) => (Some(q), n),
            None => (None, name),
        };
        if qualifier.is_none()
        {
            if let Some(func) = caller.and_then(|c| c.func(bare, false).map(|func| Symbol { file: c, func }))
            {
                return found(How::Local, func);
            }
            if let Some(builtin) = self.builtin(bare, prefer_method)
            {
                return Resolution {
                    how: How::Global,
                    symbol: None,
                    builtin: Some(builtin),
                    reached: true,
                };
            }
        }
        if let Some(qualifier) = qualifier
        {
            let bare_qualifier = !qualifier.contains(['\\', '/']);
            if self.treyarch() && bare_qualifier
            {
                if let Some(own) = caller
                    .filter(|c| c.scan.namespace.as_deref().is_some_and(|ns| ns.eq_ignore_ascii_case(qualifier)))
                    .and_then(|c| c.func(bare, false).map(|func| Symbol { file: c, func }))
                {
                    return found(How::Local, own);
                }
                if let Some(symbol) = self
                    .namespace_files(qualifier, caller)
                    .into_iter()
                    .find_map(|f| self.public(f, bare))
                {
                    return found(How::Included, symbol);
                }
            }
            if self.path_calls()
                && let Some(symbol) = self.include(qualifier).and_then(|f| self.public(f, bare))
            {
                return found(How::Included, symbol);
            }
            return Resolution {
                how: How::NotFound,
                symbol: None,
                builtin: None,
                reached: false,
            };
        }
        if let Some(caller) = caller
        {
            let lists: &[&Vec<String>] = if self.treyarch()
            {
                &[&caller.scan.includes, &caller.scan.usings]
            }
            else
            {
                &[&caller.scan.includes]
            };
            for wanted in lists.iter().flat_map(|l| l.iter())
            {
                if let Some(symbol) = self.include(wanted).and_then(|f| self.public(f, bare))
                {
                    return found(How::Included, symbol);
                }
            }
        }
        if !self.treyarch()
            && let Some(symbol) = self.named(bare).into_iter().find(|s| !s.func.private)
        {
            return Resolution {
                how: How::Included,
                symbol: Some(symbol),
                builtin: None,
                reached: false,
            };
        }
        Resolution {
            how: How::NotFound,
            symbol: None,
            builtin: None,
            reached: false,
        }
    }

    pub fn qualifier_known(&self, qualifier: &str, caller: Option<&File>) -> bool
    {
        (self.treyarch() && !self.namespace_files(qualifier, caller).is_empty()) || (self.path_calls() && self.include(qualifier).is_some())
    }

    pub fn level_fields(&self) -> Vec<(&File, &Set)>
    {
        let mut all: Vec<(&File, &Set)> = self.files().flat_map(|f| f.scan.fields.iter().map(move |s| (f, s))).collect();
        all.sort_by_key(|(f, s)| {
            (
                s.name.to_lowercase(),
                f.dump,
                !f.reads(s.line),
                s.value.is_empty(),
                f.key.clone(),
                s.line,
            )
        });
        all.dedup_by_key(|(_, s)| s.name.to_lowercase());
        all
    }

    pub fn macros<'a>(&'a self, file: &'a File) -> Vec<(&'a File, &'a Set)>
    {
        let mut out: Vec<(&File, &Set)> = file.scan.macros.iter().map(|m| (file, m)).collect();
        for inline in &file.scan.inlines
        {
            if let Some(header) = self.include(inline)
            {
                out.extend(header.scan.macros.iter().map(|m| (header, m)));
            }
        }
        out.sort_by_key(|(f, m)| !f.reads(m.line));
        out
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn workspace(game: &str) -> Index
    {
        let mut index = Index::new(game);
        index.put("C:/ws/scripts/mp/main.gsc", "#include scripts\\mp\\util;\n#using scripts\\engine\\math;\n#inline scripts\\defs.gsh;\n\nmain()\n{\n\thelper();\n\tlevel.ready = 1;\n}\n", false);
        index.put(
            "C:/ws/scripts/mp/util.gsc",
            "#define NOT_SEEN 1\nhelper()\n{\n}\n\nprivate hidden()\n{\n}\n",
            false,
        );
        index.put("C:/ws/scripts/engine/math.gsc", "#namespace math;\n\nclamp01( v )\n{\n}\n", false);
        index.put("C:/ws/scripts/defs.gsh", "#define MAX 4\n", false);
        index.put(
            "D:/dump/scripts/mp/my_util.gsc",
            "far()\n{\n\tlevel.ready = undefined;\n\tlevel.dumped = 2;\n}\n",
            true,
        );
        index.put("C:/ws/patch/art.gsc", "// scripts\\mp\\art.gsc\nfog()\n{\n}\n", false);
        index
    }

    #[test]
    fn a_call_is_found_in_the_order_the_game_finds_it()
    {
        let index = workspace("iw8");
        let main = "C:/ws/scripts/mp/main.gsc";
        let how = |name: &str| index.resolve(main, name, false).how;
        assert_eq!(how("main"), How::Local);
        assert_eq!(how("iprintln"), How::Global, "the engine's own, from cinnabar's table");
        assert_eq!(how("helper"), How::Included);
        assert_eq!(how("scripts\\mp\\util::helper"), How::Included);
        assert_eq!(
            how("scripts\\mp\\util::hidden"),
            How::NotFound,
            "a private function is its file's alone"
        );
        assert_eq!(how("::helper"), How::Included, "a function taken as a value");
        assert_eq!(how("far"), How::Included, "the older games find any script's function");
        assert_eq!(how("nowhere_at_all"), How::NotFound);
        assert_eq!(index.resolve(main, "far", false).symbol.map(|s| s.file.dump), Some(true));
        assert_eq!(
            index.include("scripts\\mp\\util").map(|f| f.path.as_str()),
            Some("C:/ws/scripts/mp/util.gsc")
        );
        assert_eq!(
            index.include("scripts/mp/art").map(|f| f.path.as_str()),
            Some("C:/ws/patch/art.gsc")
        );
        assert!(index.include("mp\\til").is_none());
        assert_eq!(index.counts().0, 5);
    }

    #[test]
    fn the_newer_games_go_by_namespace_and_what_is_used()
    {
        let index = workspace("jup");
        let main = "C:/ws/scripts/mp/main.gsc";
        assert!(index.treyarch() && index.path_calls());
        assert_eq!(index.resolve(main, "math::clamp01", false).how, How::Included);
        assert_eq!(
            index.resolve(main, "clamp01", false).how,
            How::Included,
            "what a script uses is seen bare"
        );
        assert_eq!(
            index.resolve(main, "far", false).how,
            How::NotFound,
            "no script is found only by having the name"
        );
        assert_eq!(index.resolve(main, "math::nothing", false).how, How::NotFound);
        assert!(index.qualifier_known("math", index.file(main)) && !index.qualifier_known("maths", index.file(main)));
        assert_eq!(index.used_namespaces(index.file(main).unwrap()), ["math"]);
        let t8 = workspace("t8");
        assert!(!t8.path_calls() && !t8.knows_engine);
    }

    #[test]
    fn each_game_has_its_own_builtins_as_gsclsp_picks_them()
    {
        let named = |game: &str, name: &str, method: bool| {
            engine_builtins(game)
                .into_iter()
                .find(|b| b.name.eq_ignore_ascii_case(name) && b.method == method)
        };
        for game in ["iw5", "iw6", "iw7", "iw8", "iw9", "jup", "s1", "s2", "s4", "h1", "h2"]
        {
            assert!(knows_engine(game) && engine_builtins(game).len() > 300, "{game}");
        }
        for game in ["iw3", "iw4", "t4", "t5", "t6", "t7", "t8", "t9"]
        {
            assert!(!knows_engine(game), "{game}");
        }
        let attach = named("iw4", "attach", true).unwrap();
        assert_eq!(
            (attach.min, attach.max, attach.params.len(), attach.needs, attach.target.as_str()),
            (Some(0), Some(3), 3, Some(1), "entity")
        );
        assert!(attach.seen > 0 && attach.notes[0].contains("model name"));
        assert_eq!(attach.signature(), "attach(modelname, [tagname], [ignoreCollision])");
        assert_eq!(named("iw5", "detach", true).map(|b| (b.min, b.max)), Some((Some(2), Some(2))));
        let lent = named("iw6", "attach", true).unwrap();
        assert_eq!((lent.min, lent.params.len()), (None, 3));
        let t6 = engine_builtins("t6");
        assert!(t6.len() > 700 && t6.iter().all(|b| b.min.is_none() && b.max.is_none()));
        assert!(t6.iter().any(|b| b.name == "iprintlnbold" && b.variadic));
    }

    #[test]
    fn names_fields_and_macros_are_found_across_the_scripts()
    {
        let mut index = workspace("iw8");
        let found: Vec<&str> = index.search("el").iter().map(|s| s.func.name.as_str()).collect();
        assert_eq!(found, ["helper"]);
        let fields: Vec<(&str, &str, bool)> = index
            .level_fields()
            .iter()
            .map(|(f, s)| (s.name.as_str(), s.value.as_str(), f.dump))
            .collect();
        assert_eq!(
            fields,
            [("dumped", "2", true), ("ready", "1", false)],
            "the workspace's set before the dump's"
        );
        let main = index
            .file("c:\\ws\\scripts\\mp\\MAIN.gsc")
            .expect("found whatever its letters' case and slashes");
        let macros: Vec<&str> = index.macros(main).iter().map(|(_, m)| m.name.as_str()).collect();
        assert_eq!(macros, ["MAX"], "an inlined header's, never an included script's");
        assert_eq!((index.files_like("mp/util").len(), index.files_like("util").len()), (1, 2));
        index.put("C:/ws/scripts/mp/util.gsc", "other()\n{\n}\n", false);
        assert!(index.named("helper").is_empty() && index.named("other").len() == 1);
        index.remove("C:/ws/scripts/mp/util.gsc");
        assert!(index.named("other").is_empty() && index.file("C:/ws/scripts/mp/util.gsc").is_none());
        index.add_builtins(vec![Builtin {
            name: "MyNative".into(),
            min: Some(1),
            max: Some(2),
            params: vec!["who".into()],
            ..Builtin::default()
        }]);
        assert_eq!(
            index.builtin("mynative", false).map(Builtin::signature).as_deref(),
            Some("MyNative(who, [arg1])")
        );
    }
}
