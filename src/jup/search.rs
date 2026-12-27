use std::collections::{HashMap, HashSet};

use crate::{FxMap, FxSet};

use super::compiler::u64_hash;
use super::disassembler::{Refs, Script, owners};
use super::hash;
use super::order::{Numbered, Ordered, width};

#[derive(Clone, Copy, Debug)]
enum Use {
    Str(usize),
    Dev(usize),
    Tree(usize),
    Anim(usize),
    Import(usize),
}

struct Model<'a> {
    script: &'a Script,
    uses: Vec<Vec<(u32, Use)>>,
    dev_text: Vec<Vec<u8>>,
    dev_keys: Vec<(u32, u64)>,
    crc_name: u64,
    crc_ref: Option<u32>,
    crc_string: Option<usize>,
    prepared: Prepared,
}

#[derive(PartialEq, Debug, Default)]
struct Walk {
    exports: Vec<u64>,
    strings: Vec<(usize, Vec<u32>)>,
    dev: Vec<Vec<u32>>,
    names: Vec<u32>,
    trees: Vec<(u32, Vec<u32>)>,
    anims: Vec<(u32, u32, Vec<u32>)>,
    imports: Vec<(usize, Vec<u32>)>,
}

const WORK: usize = 2_000_000;

const PATIENCE: usize = 30_000;

#[cfg(test)]
type StringUse = (Vec<u32>, Option<usize>, bool);
#[cfg(test)]
type ImportUses = Vec<(usize, Vec<u32>)>;

impl<'a> Model<'a> {
    fn cost(&self) -> usize {
        1 + self.uses.len() + self.uses.iter().map(Vec::len).sum::<usize>()
    }

    fn new(script: &'a Script, crc_name: u64) -> Model<'a> {
        let t = &script.tables;
        let mut uses: Vec<Vec<(u32, Use)>> = vec![Vec::new(); script.functions.len()];
        let owner = owners(script);
        let mut crc_ref = None;
        let mut crc_string = None;
        let crc_fn = script.functions.iter().position(|f| f.export.name == crc_name);
        let mut put = |refs: &Refs, u: Use| {
            for &at in &script.refs[refs.clone()] {
                match (owner(at), u) {
                    (Some(f), Use::Str(i)) if Some(f) == crc_fn && crc_ref != Some(at) => (crc_ref, crc_string) = (Some(at), Some(i)),
                    (Some(f), _) if Some(f) == crc_fn => crc_ref = Some(at),
                    (Some(f), _) => uses[f].push((at, u)),
                    (None, _) => {}
                }
            }
        };

        t.strings.iter().enumerate().for_each(|(i, (_, refs))| put(refs, Use::Str(i)));
        t.dev.iter().enumerate().for_each(|(i, refs)| put(refs, Use::Dev(i)));
        t.trees.iter().enumerate().for_each(|(i, (_, refs))| put(refs, Use::Tree(i)));
        t.anims.iter().enumerate().for_each(|(i, (_, _, refs))| put(refs, Use::Anim(i)));

        script
            .imports
            .iter()
            .enumerate()
            .for_each(|(i, imp)| put(&imp.refs, Use::Import(i)));

        for u in &mut uses {
            u.sort_by_key(|(at, _)| *at);
        }

        let dev_text = (0..t.dev.len()).map(|i| stand_in(i, 0)).collect();
        let prepared = Prepared::new(script, crc_name);
        let mut model = Model {
            script,
            uses,
            dev_text,
            dev_keys: Vec::new(),
            crc_name,
            crc_ref,
            crc_string,
            prepared,
        };

        model.dev_keys = model.keys_of_dev();

        model
    }

    fn strings_fittable(&self) -> bool {
        let (t, p) = (&self.script.tables, &self.prepared);
        let texts: HashSet<&[u8]> = t.strings.iter().map(|(text, _)| &**text).collect();
        if texts.len() == t.strings.len() {
            if p.crc_key.is_some() != self.crc_string.is_some() {
                return false;
            }

            let mut keys: HashSet<u32> = p.crc_key.iter().map(|(id, _)| *id).collect();
            for (_, u) in self.uses.iter().flatten() {
                match u {
                    Use::Str(i) => _ = keys.insert(p.string[*i].0),
                    Use::Dev(i) => _ = keys.insert(self.dev_keys[*i].0),
                    _ => {}
                }
            }

            let crc = p.crc_key.zip(self.crc_string);
            let hashes = (0..t.strings.len()).map(|i| match crc {
                Some(((_, hash), at)) if at == i => hash,
                _ => p.string[i].1,
            });

            if !together(hashes, keys.len()) {
                return false;
            }
        }

        true
    }

    fn keys_of_dev(&self) -> Vec<(u32, u64)> {
        let p = &self.prepared;

        self.dev_text
            .iter()
            .enumerate()
            .map(|(i, text)| (p.ids.get(text).copied().unwrap_or((p.texts.len() + i) as u32), hash::std_hash(text)))
            .collect()
    }

    fn target(&self) -> Walk {
        let t = &self.script.tables;
        let held = |refs: &Refs| &self.script.refs[refs.clone()];
        let mut walk = Walk {
            exports: self.script.functions.iter().map(|f| f.export.name).collect(),
            ..Walk::default()
        };

        for (i, (_, refs)) in t.strings.iter().enumerate() {
            push_merged(&mut walk.strings, i, held(refs));
        }

        walk.dev = t.dev.iter().map(|refs| held(refs).to_vec()).collect();
        let id = |text: &[u8]| {
            self.prepared
                .ids
                .get(text)
                .copied()
                .unwrap_or(u32::MAX - (hash::std_hash(text) as u32 >> 1))
        };

        walk.names = t.names.iter().map(|(_, n)| id(n)).collect();
        for (name, refs) in &t.trees {
            match walk.trees.last_mut() {
                Some((n, r)) if *n == id(name) => r.extend(held(refs)),
                _ => walk.trees.push((id(name), held(refs).to_vec())),
            }
        }

        for (tree, anim, refs) in &t.anims {
            match walk.anims.last_mut() {
                Some((tr, an, r)) if *tr == id(tree) && *an == id(anim) => r.extend(held(refs)),
                _ => walk.anims.push((id(tree), id(anim), held(refs).to_vec())),
            }
        }

        for (i, imp) in self.script.imports.iter().enumerate() {
            walk.imports.push((i, held(&imp.refs).to_vec()));
        }

        walk
    }

    #[cfg(test)]
    fn walk(&self, order: &[usize], first_trees: &[Option<usize>]) -> Walk {
        let p = &self.prepared;
        let dev = &self.dev_keys;
        let mut exports: Ordered<u64, ()> = Ordered::new();
        let mut strings: Ordered<u32, StringUse> = Ordered::new();
        let mut trees: Ordered<u32, Tree> = Ordered::new();
        let mut imports: Ordered<(u64, u64), ImportUses> = Ordered::new();
        let mut current_tree: Option<usize> = None;
        for &f in order {
            exports.entry(self.script.functions[f].export.name, p.export_hash[f], || ());
            if let Some(tree) = first_trees[f]
                && current_tree != Some(tree)
            {
                let (id, hash) = p.tree.get(tree).copied().unwrap_or(p.empty);
                trees.entry(id, hash, Tree::default);
                current_tree = Some(tree);
            }

            for &(at, u) in &self.uses[f] {
                match u {
                    Use::Str(i) => {
                        let (id, hash) = p.string[i];
                        let (s, _) = strings.entry(id, hash, || (Vec::new(), None, false));
                        let entry = strings.at_mut(s);
                        entry.0.push(at);
                        entry.1 = Some(i);
                    }
                    Use::Dev(i) => {
                        let (id, hash) = dev[i];
                        let (s, _) = strings.entry(id, hash, || (Vec::new(), None, true));
                        let entry = strings.at_mut(s);
                        entry.0.push(at);
                        entry.1 = None;
                    }
                    Use::Tree(i) => {
                        let (id, hash) = p.tree[i];
                        let (s, _) = trees.entry(id, hash, Tree::default);
                        trees.at_mut(s).refs.push(at);
                    }
                    Use::Anim(i) => {
                        let ((tree, tree_hash), (anim, anim_hash)) = p.anim[i];
                        let (s, _) = trees.entry(tree, tree_hash, Tree::default);
                        let anims = &mut trees.at_mut(s).anims;
                        let (a, _) = anims.entry(anim, anim_hash, Vec::new);
                        anims.at_mut(a).push(at);
                    }
                    Use::Import(i) => {
                        let (key, hash) = p.import[i];
                        let (k, _) = imports.entry(key, hash, Vec::new);
                        let list = imports.at_mut(k);
                        match list.iter_mut().find(|(e, _)| *e == i) {
                            Some((_, refs)) => refs.push(at),
                            None => list.push((i, vec![at])),
                        }
                    }
                }
            }
        }

        if self.script.vm.notifies_checksum() {
            exports.entry(self.crc_name, p.crc_hash, || ());
        }

        if let Some((id, hash)) = p.crc_key {
            let (s, made) = strings.entry(id, hash, || (Vec::new(), self.crc_string, false));
            let entry = strings.at_mut(s);
            if made || entry.2 {
                entry.2 = false;
                entry.1 = self.crc_string;
            }

            entry.0.extend(self.crc_ref);
        }

        let mut walk = Walk::default();
        let walked: Vec<u64> = exports.order().into_iter().map(|i| *exports.key(i)).collect();
        walk.exports = p.autos.iter().copied().filter(|n| exports.contains(n)).collect();

        walk.exports
            .extend(walked.iter().filter(|n| p.by_name.get(n).is_none_or(|&i| !p.autoexec[i])));

        for i in strings.order() {
            let (refs, entry, dev) = strings.at_mut(i);
            match (*dev, *entry) {
                (false, Some(e)) => push_merged(&mut walk.strings, e, refs),
                (false, None) => push_merged(&mut walk.strings, usize::MAX, refs),
                (true, _) => walk.dev.push(std::mem::take(refs)),
            }
        }

        let tree_order = trees.order();
        for &ti in &tree_order {
            walk.names.push(*trees.key(ti));
            let tree = trees.at(ti);
            for a in tree.anims.order() {
                walk.names.push(*tree.anims.key(a));
            }

            if !tree.refs.is_empty() {
                walk.trees.push((*trees.key(ti), tree.refs.clone()));
            }
        }

        for &ti in &tree_order {
            let name = *trees.key(ti);
            let anims = &mut trees.at_mut(ti).anims;
            for a in anims.order() {
                let refs = std::mem::take(anims.at_mut(a));
                walk.anims.push((name, *anims.key(a), refs));
            }
        }

        for k in imports.order() {
            for (e, refs) in imports.at_mut(k).drain(..) {
                walk.imports.push((e, refs));
            }
        }

        walk
    }
}

#[cfg(test)]
#[derive(Default)]
struct Tree {
    refs: Vec<u32>,
    anims: Ordered<u32, Vec<u32>>,
}

struct Prepared {
    texts: Vec<Vec<u8>>,
    ids: HashMap<Vec<u8>, u32>,
    string: Vec<(u32, u64)>,
    tree: Vec<(u32, u64)>,
    anim: Vec<((u32, u64), (u32, u64))>,
    import: Vec<((u64, u64), u64)>,
    empty: (u32, u64),
    crc_key: Option<(u32, u64)>,
    export_hash: Vec<u64>,
    crc_hash: u64,
    autoexec: Vec<bool>,
    autos: Vec<u64>,
    by_name: HashMap<u64, usize>,
}

impl Prepared {
    fn new(script: &Script, crc_name: u64) -> Prepared {
        let t = &script.tables;
        let mut texts: Vec<Vec<u8>> = Vec::new();
        let mut ids: HashMap<Vec<u8>, u32> = HashMap::new();
        let mut id = |text: &[u8]| -> (u32, u64) {
            let n = *ids.entry(text.to_vec()).or_insert_with(|| {
                texts.push(text.to_vec());

                (texts.len() - 1) as u32
            });

            (n, hash::std_hash(text))
        };

        let string = t.strings.iter().map(|(text, _)| id(text)).collect();
        let tree = t.trees.iter().map(|(name, _)| id(name)).collect();
        let anim = t.anims.iter().map(|(tree, anim, _)| (id(tree), id(anim))).collect();
        let empty = id(b"");
        let notified = script.vm.notifies_checksum() && !script.vm.checksum_hashed;
        let crc_key = notified.then(|| {
            let mut key = (script.vm.default_checksum as i32).to_string().into_bytes();
            let hash = hash::std_hash(&key);
            if t.strings.iter().any(|(text, _)| **text == *key) {
                key.push(0);
            }

            (id(&key).0, hash)
        });

        let import = script
            .imports
            .iter()
            .map(|imp| ((imp.ns, imp.name), super::compiler::located_hash((imp.ns, imp.name))))
            .collect();

        let autoexec: Vec<bool> = script.functions.iter().map(|f| f.export.autoexec()).collect();

        Prepared {
            texts,
            ids,
            string,
            tree,
            anim,
            import,
            empty,
            crc_key,
            export_hash: script.functions.iter().map(|f| u64_hash(f.export.name)).collect(),
            crc_hash: u64_hash(crc_name),
            autos: script
                .functions
                .iter()
                .zip(&autoexec)
                .filter(|(_, a)| **a)
                .map(|(f, _)| f.export.name)
                .collect(),
            autoexec,
            by_name: script.functions.iter().enumerate().map(|(i, f)| (f.export.name, i)).collect(),
        }
    }
}

fn together(hashes: impl IntoIterator<Item = u64>, keys: usize) -> bool {
    let w = width(keys);
    let mask = w as u64 - 1;
    let mut done = vec![false; w];
    let mut last: Option<usize> = None;
    for bucket in hashes.into_iter().map(|hash| (hash & mask) as usize) {
        if last != Some(bucket) {
            if let Some(prev) = last {
                done[prev] = true;
            }

            last = Some(bucket);
            if done[bucket] {
                return false;
            }
        }
    }

    true
}

fn inversions_below(v: &[usize], met: &mut Vec<usize>, limit: usize) -> usize {
    met.clear();
    met.resize(v.len() + 1, 0);

    let mut wrong = 0;
    for (j, &place) in v.iter().enumerate() {
        let (mut at, mut before) = (place + 1, 0);
        while at > 0 {
            before += met[at];
            at &= at - 1;
        }

        wrong += j - before;
        if wrong >= limit {
            return wrong;
        }

        let mut at = place + 1;
        while at < met.len() {
            met[at] += 1;
            at += at.isolate_lowest_one();
        }
    }

    wrong
}

fn far_off(
    places: impl Iterator<Item = Option<usize>>,
    many: usize,
    place: &mut Vec<usize>,
    met: &mut Vec<usize>,
    limit: usize,
) -> Option<usize> {
    place.clear();
    let (mut prev, mut sorted) = (0, true);
    for at in places {
        let at = at?;
        sorted &= at >= prev;
        prev = at;
        place.push(at);
    }

    (place.len() == many).then(|| match sorted {
        true => 0,
        false => inversions_below(place, met, limit),
    })
}

fn push_merged(out: &mut Vec<(usize, Vec<u32>)>, entry: usize, refs: &[u32]) {
    match out.last_mut() {
        Some((e, r)) if *e == entry => r.extend(refs),
        _ => out.push((entry, refs.to_vec())),
    }
}

struct Places<T> {
    entries: Vec<T>,
    first: FxMap<T, usize>,
}

impl<T: Eq + std::hash::Hash + Clone> Places<T> {
    fn of(entries: Vec<T>) -> Self {
        let mut first: FxMap<T, usize> = FxMap::with_capacity_and_hasher(entries.len(), Default::default());
        for (i, e) in entries.iter().enumerate() {
            first.entry(e.clone()).or_insert(i);
        }

        Places { entries, first }
    }

    #[cfg(test)]
    #[inline]
    fn off(&self, x: &[T], place: &mut Vec<usize>, met: &mut Vec<usize>) -> usize {
        self.off_below(x, place, met, usize::MAX)
    }

    fn off_below(&self, x: &[T], place: &mut Vec<usize>, met: &mut Vec<usize>, limit: usize) -> usize {
        let y = &self.entries;
        let places = x.iter().map(|e| self.first.get(e).copied());

        far_off(places, y.len(), place, met, limit)
            .unwrap_or_else(|| (x.iter().zip(y).filter(|(p, q)| p != q).count() + x.len().abs_diff(y.len())) * 64)
    }
}

#[cfg(test)]
struct Target {
    exports: Places<u64>,
    strings: Places<(usize, Vec<u32>)>,
    dev: Places<Vec<u32>>,
    names: Places<u32>,
    trees: Places<(u32, Vec<u32>)>,
    anims: Places<(u32, u32, Vec<u32>)>,
    imports: Places<(usize, Vec<u32>)>,
}

#[cfg(test)]
impl Target {
    fn of(w: Walk) -> Self {
        Target {
            exports: Places::of(w.exports),
            strings: Places::of(w.strings),
            dev: Places::of(w.dev),
            names: Places::of(w.names),
            trees: Places::of(w.trees),
            anims: Places::of(w.anims),
            imports: Places::of(w.imports),
        }
    }

    fn from(&self, a: &Walk) -> usize {
        let (mut place, mut met) = (Vec::new(), Vec::new());

        self.exports.off(&a.exports, &mut place, &mut met)
            + self.strings.off(&a.strings, &mut place, &mut met)
            + self.dev.off(&a.dev, &mut place, &mut met)
            + self.names.off(&a.names, &mut place, &mut met)
            + self.trees.off(&a.trees, &mut place, &mut met)
            + self.anims.off(&a.anims, &mut place, &mut met)
            + self.imports.off(&a.imports, &mut place, &mut met)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
struct Run {
    a: u64,
    b: u64,
    len: u32,
}

const RUN_A: u64 = 0x9e37_79b9_7f4a_7c15;
const RUN_B: u64 = 0x0b4f_2d6e_1a39_c587;
const P61: u64 = (1 << 61) - 1;

fn mul61(x: u64, y: u64) -> u64 {
    let full = x as u128 * y as u128;

    add61((full as u64) & P61, (full >> 61) as u64)
}

fn add61(x: u64, y: u64) -> u64 {
    let sum = x + y;

    match sum >= P61 {
        true => sum - P61,
        false => sum,
    }
}

fn pow61(mut base: u64, mut exp: u32) -> u64 {
    let mut out = 1;
    while exp > 0 {
        if exp & 1 == 1 {
            out = mul61(out, base);
        }

        base = mul61(base, base);
        exp >>= 1;
    }

    out
}

impl Run {
    fn of(refs: &[u32]) -> Run {
        let mut run = Run::default();
        for &at in refs {
            run.push(at);
        }

        run
    }

    fn push(&mut self, at: u32) {
        self.a = self.a.wrapping_mul(RUN_A).wrapping_add(at as u64 + 1);
        self.b = add61(mul61(self.b, RUN_B), at as u64 + 1);
        self.len += 1;
    }

    #[inline]
    fn join(self, more: Run) -> Run {
        if self.len == 0 {
            return more;
        }

        if more.len == 0 {
            return self;
        }

        Run {
            a: self.a.wrapping_mul(RUN_A.wrapping_pow(more.len)).wrapping_add(more.a),
            b: add61(mul61(self.b, pow61(RUN_B, more.len)), more.b),
            len: self.len + more.len,
        }
    }

    #[inline]
    fn join_part(self, more: &Part) -> Run {
        if self.len == 0 {
            return more.run;
        }

        Run {
            a: self.a.wrapping_mul(more.pow_a).wrapping_add(more.run.a),
            b: add61(mul61(self.b, more.pow_b), more.run.b),
            len: self.len + more.run.len,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Part {
    run: Run,
    pow_a: u64,
    pow_b: u64,
}

impl Part {
    fn end(&mut self) {
        self.pow_a = RUN_A.wrapping_pow(self.run.len);
        self.pow_b = pow61(RUN_B, self.run.len);
    }
}

#[derive(Clone, Copy)]
struct Word {
    run: Run,
    entry: Option<usize>,
    dev: bool,
}

struct FnImport {
    key: usize,
    hash: u64,
    entry: usize,
    part: Part,
}

struct FnStr {
    id: u32,
    hash: u64,
    entry: usize,
    part: Part,
}

#[derive(Clone, Copy)]
struct FnTree {
    of: Use,
    part: Part,
}

fn slot<'a, K: Eq + std::hash::Hash, T>(slots: &mut FxMap<K, usize>, key: K, list: &'a mut Vec<T>, made: T) -> &'a mut T {
    let slot = *slots.entry(key).or_insert(list.len());
    if slot == list.len() {
        list.push(made);
    }

    &mut list[slot]
}

struct Measure {
    exports: Places<u64>,
    strings: Places<(usize, Run)>,
    dev: Places<Run>,
    names: Places<u32>,
    trees: Places<(u32, Run)>,
    anims: Places<(u32, u32, Run)>,
    imports: Places<(usize, Run)>,
    name_key: Vec<usize>,
    crc_name_key: usize,
    key_names: Vec<u64>,
    export_pos: Vec<usize>,
    string_target: Option<Vec<(Run, usize)>>,
    import_target: Option<Vec<(Run, usize)>>,
    fn_imports: Vec<Vec<FnImport>>,
    fn_strings: Vec<Vec<FnStr>>,
    fn_trees: Vec<Vec<FnTree>>,
    has_trees: bool,
    auto_keys: Vec<usize>,
    walked: Vec<bool>,
    met_exports: Numbered,
    met_strings: Numbered,
    texts: Vec<Word>,
    met_trees: Numbered,
    tree_runs: Vec<Run>,
    tree_anims: Vec<Ordered<u32, Run>>,
    met_imports: Numbered,
    import_ends: Vec<(usize, usize)>,
    import_uses: Vec<(usize, Run, usize)>,
    x_exports: Vec<u64>,
    x_strings: Vec<(usize, Run)>,
    x_dev: Vec<Run>,
    x_names: Vec<u32>,
    x_trees: Vec<(u32, Run)>,
    x_anims: Vec<(u32, u32, Run)>,
    x_imports: Vec<(usize, Run)>,
    place: Vec<usize>,
    met: Vec<usize>,
}

const GONE: usize = usize::MAX;

fn build_run_target(entries: &[(usize, Run)], max_entry: usize) -> Option<Vec<(Run, usize)>> {
    let mut target = vec![(Run::default(), GONE); max_entry];
    for (pos, &(entry, run)) in entries.iter().enumerate() {
        if entry >= max_entry || target[entry].1 != GONE {
            return None;
        }

        target[entry] = (run, pos);
    }

    Some(target)
}

#[inline]
fn place_of(target: &[(Run, usize)], entry: usize, run: Run) -> Option<usize> {
    let &(expected, pos) = target.get(entry)?;

    (pos != GONE && expected == run).then_some(pos)
}

impl Measure {
    fn new(model: &Model) -> Measure {
        let (script, p) = (model.script, &model.prepared);
        let file = model.target();
        let runs = |table: &[(usize, Vec<u32>)]| table.iter().map(|(e, refs)| (*e, Run::of(refs))).collect();
        let mut keys: FxMap<u64, usize> = FxMap::default();
        let mut key_names = Vec::new();
        let mut key = |name: u64| {
            *keys.entry(name).or_insert_with(|| {
                key_names.push(name);

                key_names.len() - 1
            })
        };

        let name_key: Vec<usize> = script.functions.iter().map(|f| key(f.export.name)).collect();
        let crc_name_key = key(model.crc_name);
        let auto_keys = p.autos.iter().map(|&name| key(name)).collect();
        let walked = key_names
            .iter()
            .map(|name| p.by_name.get(name).is_none_or(|&i| !p.autoexec[i]))
            .collect();

        let mut imports: FxMap<(u64, u64), usize> = FxMap::default();
        let import_key: Vec<usize> = p
            .import
            .iter()
            .map(|(k, _)| {
                let n = imports.len();

                *imports.entry(*k).or_insert(n)
            })
            .collect();

        let exports_places = Places::of(file.exports);
        let export_pos: Vec<usize> = key_names
            .iter()
            .map(|name| exports_places.first.get(name).copied().unwrap_or(GONE))
            .collect();

        let string_runs: Vec<(usize, Run)> = runs(&file.strings);
        let import_runs: Vec<(usize, Run)> = runs(&file.imports);
        let string_target = build_run_target(&string_runs, script.tables.strings.len());
        let import_target = build_run_target(&import_runs, script.imports.len());

        let mut fn_imports = Vec::with_capacity(model.uses.len());
        let mut fn_strings = Vec::with_capacity(model.uses.len());
        let mut fn_trees = Vec::with_capacity(model.uses.len());
        let mut has_trees = !script.tables.trees.is_empty() || !script.tables.anims.is_empty() || !script.tables.names.is_empty();
        let no_dev = model.dev_text.is_empty();
        let mut imp_slot: FxMap<usize, usize> = FxMap::default();
        let mut str_slot: FxMap<u32, usize> = FxMap::default();
        let mut tree_slot: FxMap<(bool, usize), usize> = FxMap::default();
        for uses in &model.uses {
            imp_slot.clear();
            str_slot.clear();
            tree_slot.clear();

            let mut fi: Vec<FnImport> = Vec::new();
            let mut fs: Vec<FnStr> = Vec::new();
            let mut ft: Vec<FnTree> = Vec::new();
            for &(at, u) in uses {
                let part = Part::default();
                match u {
                    Use::Import(i) => {
                        let made = FnImport {
                            key: import_key[i],
                            hash: p.import[i].1,
                            entry: i,
                            part,
                        };

                        slot(&mut imp_slot, i, &mut fi, made).part.run.push(at);
                    }
                    Use::Str(i) if no_dev => {
                        let (id, hash) = p.string[i];
                        let made = FnStr { id, hash, entry: i, part };
                        let item = slot(&mut str_slot, id, &mut fs, made);
                        item.part.run.push(at);
                        item.entry = i;
                    }
                    Use::Tree(i) | Use::Anim(i) => {
                        has_trees = true;
                        let key = (matches!(u, Use::Anim(_)), i);
                        slot(&mut tree_slot, key, &mut ft, FnTree { of: u, part }).part.run.push(at);
                    }
                    _ => {}
                }
            }

            fi.iter_mut().for_each(|item| item.part.end());
            fs.iter_mut().for_each(|item| item.part.end());
            ft.iter_mut().for_each(|item| item.part.end());
            fn_imports.push(fi);
            fn_strings.push(fs);
            fn_trees.push(ft);
        }

        Measure {
            exports: exports_places,
            strings: Places::of(string_runs),
            dev: Places::of(file.dev.iter().map(|refs| Run::of(refs)).collect()),
            names: Places::of(file.names),
            trees: Places::of(file.trees.iter().map(|(n, refs)| (*n, Run::of(refs))).collect()),
            anims: Places::of(file.anims.iter().map(|(t, a, refs)| (*t, *a, Run::of(refs))).collect()),
            imports: Places::of(import_runs),
            met_exports: Numbered::new(key_names.len()),
            name_key,
            crc_name_key,
            key_names,
            export_pos,
            string_target,
            import_target,
            fn_imports,
            fn_strings,
            fn_trees,
            has_trees,
            auto_keys,
            walked,
            met_imports: Numbered::new(imports.len()),
            met_strings: Numbered::new(p.texts.len() + model.dev_text.len() + 1),
            texts: Vec::new(),
            met_trees: Numbered::new(p.texts.len() + 1),
            tree_runs: Vec::new(),
            tree_anims: Vec::new(),
            import_ends: Vec::new(),
            import_uses: Vec::new(),
            x_exports: Vec::new(),
            x_strings: Vec::new(),
            x_dev: Vec::new(),
            x_names: Vec::new(),
            x_trees: Vec::new(),
            x_anims: Vec::new(),
            x_imports: Vec::new(),
            place: Vec::new(),
            met: Vec::new(),
        }
    }

    fn far(&mut self, model: &Model, order: &[usize], first_trees: &[Option<usize>]) -> usize {
        self.far_below(model, order, first_trees, usize::MAX)
    }

    fn far_below(&mut self, model: &Model, order: &[usize], first_trees: &[Option<usize>], limit: usize) -> usize {
        let mut total = self.walk_exports_off(model, order, limit);
        if total >= limit {
            return total;
        }

        total += self.walk_imports_off(order, limit - total);
        if total >= limit {
            return total;
        }

        total += self.walk_strings_off(model, order, limit - total);
        if total >= limit || !self.has_trees {
            return total;
        }

        total + self.walk_trees_off(model, order, first_trees, limit - total)
    }

    fn walk_exports_off(&mut self, model: &Model, order: &[usize], limit: usize) -> usize {
        let p = &model.prepared;
        let met = &mut self.met_exports;
        met.clear();

        for &f in order {
            met.entry(self.name_key[f], p.export_hash[f]);
        }

        if model.script.vm.notifies_checksum() {
            met.entry(self.crc_name_key, p.crc_hash);
        }

        let met = &self.met_exports;
        let autos = self.auto_keys.iter().copied().filter(|&k| met.contains(k));
        let keys = autos.chain(met.each().map(|at| met.key(at)).filter(|&k| self.walked[k]));
        let places = keys.clone().map(|k| Some(self.export_pos[k]).filter(|&pos| pos != GONE));
        if let Some(off) = far_off(places, self.exports.entries.len(), &mut self.place, &mut self.met, limit) {
            return off;
        }

        self.x_exports.clear();
        self.x_exports.extend(keys.map(|k| self.key_names[k]));

        self.exports.off_below(&self.x_exports, &mut self.place, &mut self.met, limit)
    }

    fn walk_imports_off(&mut self, order: &[usize], limit: usize) -> usize {
        self.met_imports.clear();
        self.import_ends.clear();
        self.import_uses.clear();

        for &f in order {
            for item in &self.fn_imports[f] {
                let (k, made) = self.met_imports.entry(item.key, item.hash);
                if made {
                    self.import_ends.push((GONE, GONE));
                }

                let (first, last) = self.import_ends[k];
                let mut at = first;
                let mut merged = false;
                while at != GONE {
                    let (e, run, next) = &mut self.import_uses[at];
                    if *e == item.entry {
                        *run = run.join_part(&item.part);
                        merged = true;
                        break;
                    }

                    at = *next;
                }

                if !merged {
                    let made = self.import_uses.len();
                    self.import_uses.push((item.entry, item.part.run, GONE));

                    match last {
                        GONE => self.import_ends[k] = (made, made),
                        _ => {
                            self.import_uses[last].2 = made;
                            self.import_ends[k] = (first, made);
                        }
                    }
                }
            }
        }

        let held = |k: usize| {
            let from = |at: usize| (at != GONE).then(|| self.import_uses[at]);

            std::iter::successors(from(self.import_ends[k].0), move |&(_, _, next)| from(next)).map(|(e, run, _)| (e, run))
        };

        let runs = self.met_imports.each().flat_map(held);
        if let Some(target) = &self.import_target {
            let places = runs.clone().map(|(e, run)| place_of(target, e, run));
            if let Some(off) = far_off(places, self.imports.entries.len(), &mut self.place, &mut self.met, limit) {
                return off;
            }
        }

        self.x_imports.clear();
        self.x_imports.extend(runs);

        self.imports.off_below(&self.x_imports, &mut self.place, &mut self.met, limit)
    }

    fn text(&mut self, (id, hash): (u32, u64), entry: Option<usize>, dev: bool) -> (&mut Word, bool) {
        let (at, made) = self.met_strings.entry(id as usize, hash);
        if made {
            let run = Run::default();
            self.texts.push(Word { run, entry, dev });
        }

        (&mut self.texts[at], made)
    }

    fn walk_strings_off(&mut self, model: &Model, order: &[usize], limit: usize) -> usize {
        let p = &model.prepared;
        self.met_strings.clear();
        self.texts.clear();

        if model.dev_text.is_empty() {
            for &f in order {
                for item in &self.fn_strings[f] {
                    let (at, made) = self.met_strings.entry(item.id as usize, item.hash);
                    let entry = Some(item.entry);
                    if made {
                        let run = item.part.run;
                        self.texts.push(Word { run, entry, dev: false });
                        continue;
                    }

                    let word = &mut self.texts[at];
                    word.run = word.run.join_part(&item.part);
                    word.entry = entry;
                }
            }
        } else {
            for &f in order {
                for &(at, u) in &model.uses[f] {
                    let (key, entry, dev) = match u {
                        Use::Str(i) => (p.string[i], Some(i), false),
                        Use::Dev(i) => (model.dev_keys[i], None, true),
                        _ => continue,
                    };

                    let (word, _) = self.text(key, entry, dev);
                    word.run.push(at);
                    word.entry = entry;
                }
            }
        }

        if let Some(key) = p.crc_key {
            let (text, _) = self.text(key, model.crc_string, false);
            if text.dev {
                text.dev = false;
                text.entry = model.crc_string;
            }

            if let Some(at) = model.crc_ref {
                text.run.push(at);
            }
        }

        if model.dev_text.is_empty()
            && self.dev.entries.is_empty()
            && let Some(target) = &self.string_target
        {
            let mut last = GONE;
            let places = self.met_strings.each().map(|at| {
                let text = self.texts[at];
                let entry = text.entry?;

                match std::mem::replace(&mut last, entry) == entry {
                    true => None,
                    false => place_of(target, entry, text.run),
                }
            });

            if let Some(off) = far_off(places, self.strings.entries.len(), &mut self.place, &mut self.met, limit) {
                return off;
            }
        }

        self.x_strings.clear();
        self.x_dev.clear();

        for at in self.met_strings.each() {
            let text = self.texts[at];
            match (text.dev, text.entry) {
                (true, _) => self.x_dev.push(text.run),
                (false, entry) => {
                    let entry = entry.unwrap_or(usize::MAX);
                    match self.x_strings.last_mut() {
                        Some((e, run)) if *e == entry => *run = run.join(text.run),
                        _ => self.x_strings.push((entry, text.run)),
                    }
                }
            }
        }

        let str_d = self.strings.off_below(&self.x_strings, &mut self.place, &mut self.met, limit);
        if str_d >= limit {
            return str_d;
        }

        str_d + self.dev.off_below(&self.x_dev, &mut self.place, &mut self.met, limit - str_d)
    }

    fn tree(&mut self, (id, hash): (u32, u64)) -> usize {
        let (at, made) = self.met_trees.entry(id as usize, hash);
        if made {
            self.tree_runs.push(Run::default());
            match self.tree_anims.get_mut(at) {
                Some(anims) => anims.clear(),
                None => self.tree_anims.push(Ordered::new()),
            }
        }

        at
    }

    fn walk_trees_off(&mut self, model: &Model, order: &[usize], first_trees: &[Option<usize>], limit: usize) -> usize {
        let p = &model.prepared;
        self.met_trees.clear();
        self.tree_runs.clear();

        let mut current_tree: Option<usize> = None;
        for &f in order {
            if let Some(tree) = first_trees[f]
                && current_tree != Some(tree)
            {
                self.tree(p.tree.get(tree).copied().unwrap_or(p.empty));
                current_tree = Some(tree);
            }

            for idx in 0..self.fn_trees[f].len() {
                let FnTree { of, part } = self.fn_trees[f][idx];
                match of {
                    Use::Tree(i) => {
                        let t = self.tree(p.tree[i]);
                        self.tree_runs[t] = self.tree_runs[t].join_part(&part);
                    }
                    Use::Anim(i) => {
                        let (tree, (anim, anim_hash)) = p.anim[i];
                        let t = self.tree(tree);
                        let anims = &mut self.tree_anims[t];
                        let (a, _) = anims.entry(anim, anim_hash, Run::default);
                        let cur = anims.at_mut(a);
                        *cur = cur.join_part(&part);
                    }
                    _ => {}
                }
            }
        }

        self.x_names.clear();
        self.x_trees.clear();
        self.x_anims.clear();

        for at in self.met_trees.each() {
            let (name, anims) = (self.met_trees.key(at) as u32, &self.tree_anims[at]);
            self.x_names.push(name);
            self.x_names.extend(anims.each().map(|a| *anims.key(a)));

            if self.tree_runs[at].len > 0 {
                self.x_trees.push((name, self.tree_runs[at]));
            }
        }

        for at in self.met_trees.each() {
            let (name, anims) = (self.met_trees.key(at) as u32, &self.tree_anims[at]);
            self.x_anims.extend(anims.each().map(|a| (name, *anims.key(a), *anims.at(a))));
        }

        let mut d = self.names.off_below(&self.x_names, &mut self.place, &mut self.met, limit);
        if d >= limit {
            return d;
        }

        d += self.trees.off_below(&self.x_trees, &mut self.place, &mut self.met, limit - d);
        if d >= limit {
            return d;
        }

        d + self.anims.off_below(&self.x_anims, &mut self.place, &mut self.met, limit - d)
    }
}

fn xorshift(state: &mut u64) {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
}

fn order(model: &Model, user: &[usize], first_trees: &[Option<usize>], walks: &mut usize) -> Vec<usize> {
    let mut measure = Measure::new(model);
    let mut best = user.to_vec();
    let mut best_far = measure.far(model, &best, first_trees);
    let mut current = best.clone();
    let mut next = best.clone();
    let mut far = best_far;

    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let start = (50 * user.len() * user.len()).clamp(200, 40_000).min(*walks);
    let mut budget = start;
    let patience = (PATIENCE / model.cost()).max(1);
    let mut nearer = 0usize;
    let waited = |budget: usize, nearer: usize| start - budget - nearer >= patience.max(nearer / 10);

    let n = user.len();
    let moves = || (1..n).flat_map(|gap| (0..n - gap).flat_map(move |a| [(a, a + gap), (a + gap, a)]));

    while best_far > 0 && budget > 0 && n > 1 && !waited(budget, nearer) {
        let mut moved = false;
        for (from, to) in moves() {
            if budget == 0 || waited(budget, nearer) {
                break;
            }

            budget -= 1;
            next.clone_from(&current);
            let f = next.remove(from);
            next.insert(to, f);

            let d = measure.far_below(model, &next, first_trees, far);
            if d < far {
                std::mem::swap(&mut current, &mut next);
                far = d;
                moved = true;
                break;
            }
        }

        if far < best_far {
            best.clone_from(&current);
            best_far = far;
            nearer = start - budget;
        }

        if !moved {
            budget = budget.saturating_sub(1);
            current.clone_from(&best);

            for _ in 0..1 + current.len() / 3 {
                xorshift(&mut state);
                let n = current.len().max(1);
                let (a, b) = ((state % n as u64) as usize, ((state >> 32) % n as u64) as usize);
                current.swap(a, b);
            }

            far = measure.far(model, &current, first_trees);
        }
    }

    *walks -= start - budget;

    best
}

fn first_trees(script: &Script, model: &Model) -> Vec<Option<usize>> {
    let t = &script.tables;

    model
        .uses
        .iter()
        .map(|uses| {
            uses.iter().find_map(|(_, u)| match u {
                Use::Tree(i) => Some(*i),
                Use::Anim(i) => t.trees.iter().position(|(n, _)| *n == t.anims[*i].0).or(Some(usize::MAX)),
                _ => None,
            })
        })
        .map(|t| t.filter(|&i| i != usize::MAX))
        .collect()
}

fn stand_ins(model: &mut Model, order: &[usize], trees: &[Option<usize>], walks: &mut usize) {
    let mut measure = Measure::new(model);
    let t = &model.script.tables;
    let buckets = width(t.strings.len() + t.dev.len() + 1);
    let taken: HashSet<&[u8]> = t.strings.iter().map(|(t, _)| &**t).collect();
    let mut choices: Vec<Vec<(usize, u64)>> = Vec::new();
    for i in 0..model.dev_text.len() {
        let mut by_bucket: Vec<Option<(usize, u64)>> = vec![None; buckets];
        let prefix = hash::std_hash(format!("<dev string:{i}").as_bytes());
        let mut left = buckets;
        let mut k = 0usize;
        while left > 0 && k < (buckets * 64).min(1 << 16) {
            let hash = stand_in_hash(prefix, k);
            let b = (hash as usize) & (buckets - 1);
            if by_bucket[b].is_none() && !taken.contains(stand_in(i, k).as_slice()) {
                by_bucket[b] = Some((k, hash));
                left -= 1;
            }

            k += 1;
        }

        choices.push(by_bucket.into_iter().flatten().collect());
    }

    let n = choices.len();
    let key = |model: &Model, i: usize, c: usize| {
        let (k, hash) = choices[i][c];
        let p = &model.prepared;

        (p.ids.get(&stand_in(i, k)).copied().unwrap_or((p.texts.len() + i) as u32), hash)
    };

    let set = |model: &mut Model, pick: &[usize]| {
        for (i, &c) in pick.iter().enumerate() {
            model.dev_text[i] = stand_in(i, choices[i][c].0);
        }

        model.dev_keys = model.keys_of_dev();
    };

    let mut pick: Vec<usize> = vec![0; n];
    set(model, &pick);

    let mut best = measure.far(model, order, trees);
    let combos = choices
        .iter()
        .map(|c| c.len())
        .try_fold(1usize, |acc, c| acc.checked_mul(c))
        .unwrap_or(usize::MAX);

    if combos <= (1 << 15).min(*walks) {
        *walks -= combos;
        let mut current = vec![0usize; n];
        'every: loop {
            for (i, &c) in current.iter().enumerate() {
                model.dev_keys[i] = key(model, i, c);
            }

            let d = measure.far(model, order, trees);
            if d < best {
                best = d;
                pick.clone_from(&current);

                if d == 0 {
                    break;
                }
            }

            for i in 0..n {
                current[i] += 1;
                if current[i] < choices[i].len() {
                    continue 'every;
                }

                current[i] = 0;
            }

            break;
        }

        set(model, &pick);

        return;
    }

    for _ in 0..4 {
        for i in 0..n {
            if best == 0 || *walks == 0 {
                set(model, &pick);

                return;
            }

            for c in 0..choices[i].len().min(*walks) {
                *walks -= 1;
                model.dev_keys[i] = key(model, i, c);

                let d = measure.far(model, order, trees);
                if d <= best && c != pick[i] {
                    best = d;
                    pick[i] = c;
                }
            }

            model.dev_keys[i] = key(model, i, pick[i]);
        }
    }

    set(model, &pick);
}

fn stand_in(i: usize, k: usize) -> Vec<u8> {
    match k {
        0 => format!("<dev string:{i}>").into_bytes(),
        _ => format!("<dev string:{i}:{k}>").into_bytes(),
    }
}

fn stand_in_hash(prefix: u64, k: usize) -> u64 {
    if k == 0 {
        return hash::std_hash_on(prefix, b">");
    }

    let mut text = [0u8; 24];
    let mut at = text.len() - 1;
    text[at] = b'>';

    let mut rest = k;
    while rest > 0 {
        at -= 1;
        text[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
    }

    at -= 1;
    text[at] = b':';

    hash::std_hash_on(prefix, &text[at..])
}

fn exports_fittable(script: &Script, crc_name: u64) -> bool {
    let n = script.functions.len();
    let mut names: FxSet<u64> = FxSet::with_capacity_and_hasher(n, Default::default());
    let mut has_crc = false;
    for f in &script.functions {
        if f.export.name == crc_name {
            has_crc = true;
        }

        names.insert(f.export.name);
    }

    if has_crc != script.vm.notifies_checksum() {
        return false;
    }

    if names.len() != n {
        return true;
    }

    let autos = script.functions.iter().take_while(|f| f.export.autoexec()).count();
    if script.functions[autos..].iter().any(|f| f.export.autoexec()) {
        return false;
    }

    together(script.functions[autos..].iter().map(|f| u64_hash(f.export.name)), n)
}

pub struct Found {
    pub order: Vec<usize>,
    pub dev_text: Vec<Vec<u8>>,
}

pub fn search(script: &Script, crc_name: u64, user: Vec<usize>) -> Found {
    if !exports_fittable(script, crc_name) {
        return Found {
            order: user,
            dev_text: (0..script.tables.dev.len()).map(|i| stand_in(i, 0)).collect(),
        };
    }

    let mut model = Model::new(script, crc_name);
    let trees = first_trees(script, &model);
    let mut walks = WORK / model.cost();
    if !model.strings_fittable() {
        return Found {
            order: user,
            dev_text: model.dev_text,
        };
    }

    let mut found = order(&model, &user, &trees, &mut walks);
    if !model.dev_text.is_empty() && Measure::new(&model).far(&model, &found, &trees) > 0 {
        stand_ins(&mut model, &found, &trees, &mut walks);
        found = order(&model, &found, &trees, &mut walks);
    }

    Found {
        order: found,
        dev_text: model.dev_text,
    }
}

#[cfg(test)]
mod tests {
    use super::super::disassembler;
    use super::*;
    use crate::{Build, Game, compile_build};

    fn shuffle(order: &mut [usize], state: &mut u64) {
        for i in (1..order.len()).rev() {
            xorshift(state);
            order.swap(i, (*state % (i as u64 + 1)) as usize);
        }
    }

    #[test]
    fn a_stand_in_hashes_on_from_all_before_its_number() {
        for i in [0usize, 7, 123] {
            let prefix = hash::std_hash(format!("<dev string:{i}").as_bytes());
            for k in (0..3000).chain([65_535]) {
                assert_eq!(stand_in_hash(prefix, k), hash::std_hash(&stand_in(i, k)), "{i} {k}");
            }
        }
    }

    #[test]
    fn a_joined_run_is_the_run_of_both() {
        let (a, b) = ([7u32, 1, 900, 3], [5u32, 5, 2]);
        let both: Vec<u32> = a.iter().chain(&b).copied().collect();
        assert_eq!(Run::of(&a).join(Run::of(&b)), Run::of(&both));
        assert_eq!(Run::default().join(Run::of(&b)), Run::of(&b));
        assert_ne!(Run::of(&[1, 2]), Run::of(&[2, 1]));
    }

    #[test]
    fn the_measure_is_the_whole_walk_measured() {
        let (mut state, mut checked) = (0x2545_f491_4f6c_dd1du64, 0);
        for (folder, game) in [
            ("corpus_jup", Game::Jup),
            ("corpus_jup", Game::JupSp),
            ("corpus_bo6", Game::Bo6),
            ("corpus_bo6", Game::Bo6V1),
            ("corpus_bo6", Game::Bo7),
            ("corpus_bo6", Game::Mw4),
        ] {
            let corpus = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(folder);
            let read = |file: &str| std::fs::read_to_string(corpus.join(file)).ok();
            let mut files: Vec<String> = std::fs::read_dir(&corpus)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|f| f.ends_with(".gsc"))
                .collect();

            files.sort();
            for (file, build) in files.iter().flat_map(|file| [(file, Build::Dev), (file, Build::Prod)]) {
                let source = read(file).unwrap();
                let Ok(compiled) = compile_build(&source, &format!("custom_scripts/{file}"), game, build, &read) else {
                    continue;
                };

                let script = disassembler::decode(&compiled.bytecode).unwrap();
                let mut model = Model::new(&script, script.vm.field("$notif_checkum"));
                let trees = first_trees(&script, &model);
                let target = Target::of(model.target());
                let mut measure = Measure::new(&model);
                let mut order: Vec<usize> = (0..script.functions.len())
                    .filter(|&i| script.functions[i].export.name != model.crc_name)
                    .collect();

                for round in 0..16 {
                    if round == 8 && !script.tables.strings.is_empty() {
                        for (i, text) in model.dev_text.iter_mut().enumerate() {
                            *text = script.tables.strings[i % script.tables.strings.len()].0.to_vec();
                        }

                        model.dev_keys = model.keys_of_dev();
                    }

                    assert_eq!(
                        measure.far(&model, &order, &trees),
                        target.from(&model.walk(&order, &trees)),
                        "{file} round {round}"
                    );

                    shuffle(&mut order, &mut state);
                    checked += 1;
                }
            }
        }

        assert!(checked > 100, "{checked} walks checked");
    }
}
