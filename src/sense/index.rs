use std::borrow::Cow;
use std::collections::HashMap;

use super::lex::lowered;
use super::scan::{Func, Scanned, Set, inactive, read_at, scan};
use crate::Context;

pub const TREYARCH: [&str; 11] = ["t7", "t8", "t9", "jup", "jup_sp", "bo6", "bo6_v1", "bo7", "mw4", "mw4_1b", "mw4_1a"];

pub const GAMES: [&str; 27] = [
    "iw3", "iw4", "iw5", "iw6", "iw7", "iw8", "iw8_120", "iw9", "s1", "s2", "s4", "t4", "t5", "t6", "t7", "t8", "t9", "h1", "h2", "jup",
    "jup_sp", "bo6", "bo6_v1", "bo7", "mw4", "mw4_1b", "mw4_1a",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Builtin {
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

impl Builtin {
    pub fn signature(&self) -> String {
        let must = self.needs.or(self.min).unwrap_or(0) as usize;
        let count = self.params.len().max(self.max.unwrap_or(0) as usize).max(must);
        let mut parts: Vec<String> = (0..count)
            .map(|n| {
                let name = self.params.get(n).cloned().unwrap_or_else(|| format!("arg{n}"));

                if n < must { name } else { format!("[{name}]") }
            })
            .collect();

        if self.variadic {
            parts.push("...".into());
        }

        format!("{}({})", self.name, parts.join(", "))
    }

    fn key(&self) -> (String, bool) {
        (self.name.to_lowercase(), self.method)
    }
}

#[derive(Clone, Debug, Default)]
pub struct File {
    pub path: String,
    pub key: String,
    pub dump: bool,
    pub scan: Scanned,
    pub dead: Vec<(usize, usize)>,
}

impl File {
    pub fn reads(&self, line: usize) -> bool {
        read_at(&self.dead, line)
    }

    pub fn func(&self, name: &str, public: bool) -> Option<&Func> {
        self.scan
            .funcs
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case(name) && !(public && f.private))
            .min_by_key(|f| !self.reads(f.line))
    }

    fn symbol(&self, name: &str, public: bool) -> Option<Symbol<'_>> {
        self.func(name, public).map(|func| Symbol { file: self, func })
    }

    fn named(&self, namespace: &str) -> bool {
        self.scan.namespace.as_deref().is_some_and(|ns| ns.eq_ignore_ascii_case(namespace))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Symbol<'a> {
    pub file: &'a File,
    pub func: &'a Func,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Local,
    Included,
    Global,
    NotFound,
}

impl How {
    pub fn word(self) -> &'static str {
        match self {
            How::Local => "Local",
            How::Included => "Included",
            How::Global => "Global",
            How::NotFound => "NotFound",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Resolution<'a> {
    pub how: How,
    pub symbol: Option<Symbol<'a>>,
    pub builtin: Option<&'a Builtin>,
    pub reached: bool,
}

const NOWHERE: Resolution<'static> = Resolution {
    how: How::NotFound,
    symbol: None,
    builtin: None,
    reached: false,
};

pub fn key_of(path: &str) -> String {
    key(path).into_owned()
}

fn key(path: &str) -> Cow<'_, str> {
    match path.contains('\\') {
        true => Cow::Owned(lowered(&path.replace('\\', "/")).into_owned()),
        false => lowered(path),
    }
}

fn stem(key: &str) -> &str {
    [".gsc", ".gsh", ".csc", ".csh"]
        .iter()
        .find_map(|ext| key.strip_suffix(ext))
        .unwrap_or(key)
}

fn last(key: &str) -> &str {
    key.rsplit_once('/').map_or(key, |(_, name)| name)
}

fn table(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().next())
}

fn names_of(game: &str) -> (&'static str, &'static str) {
    match game {
        "iw5" => (include_str!("../../data/iw5_func.txt"), include_str!("../../data/iw5_meth.txt")),
        "iw6" => (include_str!("../../data/iw6_func.txt"), include_str!("../../data/iw6_meth.txt")),
        "iw7" => (include_str!("../../data/iw7_func.txt"), include_str!("../../data/iw7_meth.txt")),
        "iw8" => (include_str!("../../data/iw8_func.txt"), include_str!("../../data/iw8_meth.txt")),
        "iw8_120" => (
            include_str!("../../data/iw8_120_func.txt"),
            include_str!("../../data/iw8_120_meth.txt"),
        ),
        "iw9" => (include_str!("../../data/iw9_func.txt"), include_str!("../../data/iw9_meth.txt")),
        "s1" => (include_str!("../../data/s1_func.txt"), include_str!("../../data/s1_meth.txt")),
        "s2" => (include_str!("../../data/s2_func.txt"), include_str!("../../data/s2_meth.txt")),
        "s4" => (include_str!("../../data/s4_func.txt"), include_str!("../../data/s4_meth.txt")),
        "h1" => (include_str!("../../data/h1_func.txt"), include_str!("../../data/h1_meth.txt")),
        "h2" => (include_str!("../../data/h2_func.txt"), include_str!("../../data/h2_meth.txt")),
        _ => crate::jup::names::tables(game).unwrap_or_default(),
    }
}

const COD4_DOCS: &str = include_str!("../../data/iw4_docs.txt");
const IW5_DOCS: &str = include_str!("../../data/iw5_docs.txt");

fn takes_any(name: &str) -> bool {
    matches!(name, "iprintln" | "iprintlnbold")
}

fn documented(line: &str) -> Option<Builtin> {
    let fields: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
    let [name, kind, min, max, seen, target, params, notes] = fields[..] else {
        return None;
    };

    let count = |n: &str| n.parse::<u32>().ok();
    let named: Vec<&str> = params.split(',').filter(|p| !p.is_empty()).collect();

    Some(Builtin {
        name: name.to_string(),
        method: kind == "m",
        min: count(min),
        max: count(max),
        variadic: takes_any(name),
        params: named.iter().map(|p| p.trim_end_matches('?').to_string()).collect(),
        about: String::new(),
        notes: if notes.is_empty() {
            Vec::new()
        } else {
            notes.split(" | ").map(str::to_string).collect()
        },
        target: target.to_string(),
        seen: count(seen).unwrap_or(0),
        needs: Some(named.iter().filter(|p| !p.ends_with('?')).count() as u32),
    })
}

fn docs(text: &str) -> impl Iterator<Item = Builtin> + '_ {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(documented)
}

pub fn knows_engine(game: &str) -> bool {
    !matches!(game, "bo6" | "bo6_v1" | "bo7" | "mw4" | "mw4_1b" | "mw4_1a") && !names_of(game).0.is_empty()
}

pub fn engine_builtins(game: &str) -> Vec<Builtin> {
    let (funcs, meths) = names_of(game);
    let made = |name: &str, method: bool| Builtin {
        name: name.to_string(),
        method,
        variadic: takes_any(name),
        ..Builtin::default()
    };

    let mut out: Vec<Builtin> = table(funcs)
        .map(|n| made(n, false))
        .chain(table(meths).map(|n| made(n, true)))
        .collect();

    let own = match game {
        "iw3" | "iw4" => COD4_DOCS,
        "iw5" => IW5_DOCS,
        _ => "",
    };

    let by_name: HashMap<(String, bool), usize> = out.iter().enumerate().map(|(n, b)| (b.key(), n)).collect();
    for doc in docs(own) {
        match by_name.get(&doc.key()) {
            Some(at) => {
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

    match (out.is_empty(), own.is_empty()) {
        (true, _) => out.extend(docs(COD4_DOCS).map(lent)),
        (false, true) => {
            let words: HashMap<(String, bool), Builtin> = docs(COD4_DOCS).map(|d| (d.key(), d)).collect();
            for builtin in &mut out {
                if let Some(doc) = words.get(&builtin.key()) {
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
pub struct Index {
    pub game: String,
    files: Vec<Option<File>>,
    by_key: HashMap<String, usize>,
    by_stem: HashMap<String, Vec<usize>>,
    by_name: HashMap<String, Vec<(usize, usize)>>,
    stand_ins: HashMap<String, usize>,
    builtins: HashMap<String, Vec<Builtin>>,
    pub knows_engine: bool,
}

impl Index {
    pub fn new(game: &str) -> Index {
        let game = game.trim().to_lowercase();
        let mut index = Index {
            game: if game.is_empty() { "iw8".into() } else { game },
            ..Index::default()
        };

        index.knows_engine = knows_engine(&index.game);
        index.add_builtins(engine_builtins(&index.game));

        index
    }

    pub fn of(context: &Context) -> Index {
        let mut index = Index::new(context.game().name());
        for (name, method) in context.dropped() {
            index.drop_builtin(name, method);
        }

        let mut own: Vec<Builtin> = context
            .added()
            .map(|(name, method)| Builtin {
                name: name.to_string(),
                method,
                ..Builtin::default()
            })
            .collect();

        own.sort_by(|a, b| (&a.name, a.method).cmp(&(&b.name, b.method)));
        index.add_builtins(own);

        index
    }

    pub fn treyarch(&self) -> bool {
        TREYARCH.contains(&self.game.as_str())
    }

    pub fn path_calls(&self) -> bool {
        !self.treyarch() || self.mwiii()
    }

    pub fn mwiii(&self) -> bool {
        matches!(self.game.as_str(), "jup" | "jup_sp")
    }

    pub fn names_engine(&self, qualifier: &str) -> bool {
        let family = matches!(
            self.game.as_str(),
            "jup" | "jup_sp" | "bo6" | "bo6_v1" | "bo7" | "mw4" | "mw4_1b" | "mw4_1a"
        );

        family && qualifier.eq_ignore_ascii_case("builtin")
    }

    pub fn add_builtins(&mut self, more: Vec<Builtin>) {
        for b in more {
            let list = self.builtins.entry(b.name.to_lowercase()).or_default();
            list.retain(|known| known.method != b.method);
            list.push(b);
        }
    }

    pub fn drop_builtin(&mut self, name: &str, method: bool) {
        let name = name.to_lowercase();
        if let Some(list) = self.builtins.get_mut(&name) {
            list.retain(|known| known.method != method);
            if list.is_empty() {
                self.builtins.remove(&name);
            }
        }
    }

    pub fn builtin(&self, name: &str, prefer_method: bool) -> Option<&Builtin> {
        let list = self.builtins.get(lowered(name).as_ref())?;

        list.iter().find(|b| b.method == prefer_method).or_else(|| list.first())
    }

    pub fn builtins_named(&self, name: &str) -> &[Builtin] {
        self.builtins.get(lowered(name).as_ref()).map_or(&[], Vec::as_slice)
    }

    pub fn builtins(&self) -> impl Iterator<Item = &Builtin> {
        self.builtins.values().flatten()
    }

    pub fn put(&mut self, path: &str, text: &str, dump: bool) {
        let key = key_of(path);
        self.forget(&key);

        let file = File {
            path: path.to_string(),
            key: key.clone(),
            dump,
            scan: scan(text),
            dead: inactive(text, &self.game),
        };

        let at = match self.by_key.get(&key) {
            Some(at) => *at,
            None => {
                let at = self.files.len();
                self.files.push(None);
                self.by_stem.entry(last(stem(&key)).to_string()).or_default().push(at);
                self.by_key.insert(key, at);

                at
            }
        };

        for (n, func) in file.scan.funcs.iter().enumerate() {
            self.by_name.entry(func.name.to_lowercase()).or_default().push((at, n));
        }

        if let (false, Some(path)) = (dump, &file.scan.stands_for) {
            self.stand_ins.insert(path.clone(), at);
        }

        self.files[at] = Some(file);
    }

    pub fn remove(&mut self, path: &str) {
        self.forget(&key(path));
    }

    fn forget(&mut self, key: &str) {
        let Some(at) = self.by_key.get(key).copied() else { return };
        let Some(old) = self.files[at].take() else { return };
        for func in &old.scan.funcs {
            if let Some(list) = self.by_name.get_mut(lowered(&func.name).as_ref()) {
                list.retain(|(file, _)| *file != at);
            }
        }

        self.stand_ins.retain(|_, file| *file != at);
    }

    pub fn file(&self, path: &str) -> Option<&File> {
        self.by_key.get(key(path).as_ref()).and_then(|at| self.files[*at].as_ref())
    }

    pub fn files(&self) -> impl Iterator<Item = &File> {
        self.files.iter().flatten()
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let count = |dump: bool| self.files().filter(|f| f.dump == dump).map(|f| f.scan.funcs.len()).sum();

        (count(false), count(true), self.builtins().count())
    }

    pub fn include(&self, wanted: &str) -> Option<&File> {
        let wanted = key(wanted);
        let bare = stem(&wanted);
        if let Some(at) = self.stand_ins.get(bare) {
            return self.files[*at].as_ref();
        }

        let close = self.by_stem.get(last(bare))?;

        [".gsc", ".gsh", ".csc"].into_iter().find_map(|ext| {
            close
                .iter()
                .filter_map(|at| self.files[*at].as_ref())
                .filter(|f| {
                    f.key
                        .strip_suffix(ext)
                        .and_then(|key| key.strip_suffix(bare))
                        .is_some_and(|before| before.is_empty() || before.ends_with('/'))
                })
                .min_by_key(|f| f.dump)
        })
    }

    fn symbols(&self, name: &str) -> impl Iterator<Item = Symbol<'_>> {
        self.by_name
            .get(lowered(name).as_ref())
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

    pub fn named(&self, name: &str) -> Vec<Symbol<'_>> {
        let mut out: Vec<Symbol> = self.symbols(name).collect();
        out.sort_by_key(|s| (s.file.dump, !s.file.reads(s.func.line), s.file.key.as_str(), s.func.line));

        out
    }

    pub fn search(&self, query: &str) -> Vec<Symbol<'_>> {
        let query = query.to_lowercase();
        let mut out: Vec<Symbol> = self
            .by_name
            .iter()
            .filter(|(name, _)| name.contains(&query))
            .flat_map(|(name, _)| self.symbols(name))
            .collect();

        out.sort_by_cached_key(|s| (s.file.dump, lowered(&s.func.name), s.file.key.as_str()));

        out
    }

    pub fn files_like(&self, part: &str) -> Vec<&File> {
        let part = key(part);
        let bare = stem(&part);
        let mut out: Vec<&File> = self
            .files()
            .filter(|f| f.key.contains(part.as_ref()) || stem(&f.key).ends_with(bare))
            .collect();

        out.sort_by_key(|f| (f.dump, f.key.len(), f.key.as_str()));

        out
    }

    pub fn namespace_files(&self, namespace: &str, caller: Option<&File>) -> Vec<&File> {
        let holds = |f: &&File| f.named(namespace);
        let used: Vec<&File> = caller
            .into_iter()
            .flat_map(|c| c.scan.usings.iter())
            .filter_map(|u| self.include(u))
            .filter(holds)
            .collect();

        match used.is_empty() {
            false => used,
            true => {
                let mut all: Vec<&File> = self.files().filter(holds).collect();
                all.sort_by_key(|f| (f.dump, f.key.as_str()));

                all
            }
        }
    }

    pub fn used_namespaces(&self, file: &File) -> Vec<String> {
        let mut out: Vec<&String> = file
            .scan
            .usings
            .iter()
            .filter_map(|u| self.include(u))
            .filter_map(|f| f.scan.namespace.as_ref())
            .collect();

        out.sort();
        out.dedup();

        out.into_iter().cloned().collect()
    }

    pub fn resolve(&self, calling: &str, name: &str, prefer_method: bool) -> Resolution<'_> {
        let name = name.trim().trim_start_matches("::").trim_start_matches('&');
        let (qualifier, bare) = match name.rsplit_once("::") {
            Some((q, n)) => (Some(q), n),
            None => (None, name),
        };

        self.resolve_from(self.file(calling), qualifier, bare, prefer_method)
    }

    pub(super) fn resolve_from<'a>(
        &'a self,
        caller: Option<&'a File>,
        qualifier: Option<&str>,
        bare: &str,
        prefer_method: bool,
    ) -> Resolution<'a> {
        let found = |how, symbol| Resolution {
            how,
            symbol: Some(symbol),
            reached: true,
            ..NOWHERE
        };

        if qualifier.is_none()
            && let Some(own) = caller.and_then(|c| c.symbol(bare, false))
        {
            return found(How::Local, own);
        }

        if qualifier.is_none_or(|qualifier| self.names_engine(qualifier))
            && let Some(builtin) = self.builtin(bare, prefer_method)
        {
            return Resolution {
                how: How::Global,
                builtin: Some(builtin),
                reached: true,
                ..NOWHERE
            };
        }

        if let Some(qualifier) = qualifier {
            let bare_qualifier = !qualifier.contains(['\\', '/']);
            if self.treyarch() && bare_qualifier {
                if let Some(own) = caller.filter(|c| c.named(qualifier)).and_then(|c| c.symbol(bare, false)) {
                    return found(How::Local, own);
                }

                if let Some(symbol) = self
                    .namespace_files(qualifier, caller)
                    .into_iter()
                    .find_map(|f| f.symbol(bare, true))
                {
                    return found(How::Included, symbol);
                }
            }

            if self.path_calls()
                && let Some(symbol) = self.include(qualifier).and_then(|f| f.symbol(bare, true))
            {
                return found(How::Included, symbol);
            }

            return NOWHERE;
        }

        if let Some(caller) = caller {
            let lists: &[&Vec<String>] = if self.treyarch() {
                &[&caller.scan.includes, &caller.scan.usings]
            } else {
                &[&caller.scan.includes]
            };

            for wanted in lists.iter().flat_map(|l| l.iter()) {
                if let Some(symbol) = self.include(wanted).and_then(|f| f.symbol(bare, true)) {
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
                ..NOWHERE
            };
        }

        NOWHERE
    }

    pub fn qualifier_known(&self, qualifier: &str, caller: Option<&File>) -> bool {
        (self.treyarch() && !self.namespace_files(qualifier, caller).is_empty()) || (self.path_calls() && self.include(qualifier).is_some())
    }

    pub fn level_fields(&self) -> Vec<(&File, &Set)> {
        let mut all: Vec<(&File, &Set)> = self.files().flat_map(|f| f.scan.fields.iter().map(move |s| (f, s))).collect();
        all.sort_by_cached_key(|(f, s)| {
            (
                lowered(&s.name),
                f.dump,
                !f.reads(s.line),
                s.value.is_empty(),
                f.key.as_str(),
                s.line,
            )
        });

        all.dedup_by(|(_, a), (_, b)| lowered(&a.name) == lowered(&b.name));

        all
    }

    pub fn macros<'a>(&'a self, file: &'a File) -> Vec<(&'a File, &'a Set)> {
        let mut out: Vec<(&File, &Set)> = file.scan.macros.iter().map(|m| (file, m)).collect();
        for inline in &file.scan.inlines {
            if let Some(header) = self.include(inline) {
                out.extend(header.scan.macros.iter().map(|m| (header, m)));
            }
        }

        out.sort_by_key(|(f, m)| !f.reads(m.line));

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(game: &str) -> Index {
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
    fn a_call_is_found_in_the_order_the_game_finds_it() {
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
    fn the_newer_games_go_by_namespace_and_what_is_used() {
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
        assert_eq!(index.resolve(main, "builtin::iprintln", false).how, How::Global);
        assert_eq!(index.resolve(main, "&builtin::clamp01", false).how, How::NotFound);
        assert_eq!(index.used_namespaces(index.file(main).unwrap()), ["math"]);

        let t8 = workspace("t8");
        assert!(!t8.path_calls() && !t8.knows_engine);
    }

    #[test]
    fn each_game_has_its_own_builtins_as_gsclsp_picks_them() {
        let named = |game: &str, name: &str, method: bool| {
            engine_builtins(game)
                .into_iter()
                .find(|b| b.name.eq_ignore_ascii_case(name) && b.method == method)
        };

        for game in [
            "iw5", "iw6", "iw7", "iw8", "iw8_120", "iw9", "jup", "jup_sp", "s1", "s2", "s4", "h1", "h2",
        ] {
            assert!(knows_engine(game) && engine_builtins(game).len() > 300, "{game}");
        }

        for game in ["iw3", "iw4", "t4", "t5", "t6", "t7", "t8", "t9"] {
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
    fn names_fields_and_macros_are_found_across_the_scripts() {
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
