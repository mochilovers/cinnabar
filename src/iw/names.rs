use std::ops::Deref;

use crate::fault::{Done, Fault};
use crate::front::token::{canon_in_place, stands_in};
use crate::iw::Spec;
use crate::iw::hash::{fnv, fnv_path};
use crate::iw::opcode::{ALL, Op};
use crate::iw::tables::{self, Sort};
use crate::names::{Extra, Kind, Own, Refused, Seek, Way, identifier};
use crate::number::parse_hex;
use crate::text::{Text, text};

#[derive(Clone, Copy)]
pub struct Dialect<'a> {
    spec: &'a Spec,
    own: Option<&'a Own>,
}

impl Deref for Dialect<'_> {
    type Target = Spec;

    #[inline]
    fn deref(&self) -> &Spec {
        self.spec
    }
}

impl<'a> From<&'a Spec> for Dialect<'a> {
    fn from(spec: &'a Spec) -> Dialect<'a> {
        Dialect { spec, own: None }
    }
}

fn extra(own: &Own, sort: Sort) -> &Extra {
    match sort {
        Sort::Func => &own.funcs,
        Sort::Meth => &own.meths,
        Sort::Token => &own.tokens,
    }
}

fn extra_mut(own: &mut Own, sort: Sort) -> &mut Extra {
    match sort {
        Sort::Func => &mut own.funcs,
        Sort::Meth => &mut own.meths,
        Sort::Token => &mut own.tokens,
    }
}

fn prefix(sort: Sort) -> &'static str {
    match sort {
        Sort::Func => "_func_",
        Sort::Meth => "_meth_",
        Sort::Token => "_id_",
    }
}

pub fn canon(name: impl Into<Text>) -> Text {
    let mut name = name.into();
    canon_in_place(&mut name);

    name
}

fn script_path(name: &str) -> bool {
    name.split('/')
        .all(|part| !part.is_empty() && part.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()))
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

pub fn stem(path: &str) -> &str {
    path.strip_suffix(".gsc").or_else(|| path.strip_suffix(".csc")).unwrap_or(path)
}

fn whole(path: Text, hash: bool) -> Text {
    let bare = stem(&path);

    match (hash, bare.len() < path.len()) {
        (true, false) if !stands_in(&path) => text!("{path}.gsc"),
        (false, true) => bare.into(),
        _ => path,
    }
}

fn learned(own: &Own, way: Way, hash: u64) -> Option<&str> {
    own.known.find(way, hash).filter(|name| fits(way, name))
}

fn fits(way: Way, name: &str) -> bool {
    let bare = stem(name);

    !stands_in(name)
        && match way {
            Way::Iw9Path => bare.len() < name.len() && script_path(&canon(bare)),
            _ => identifier(name),
        }
}

impl<'a> Dialect<'a> {
    pub fn new(spec: &'a Spec, own: Option<&'a Own>) -> Dialect<'a> {
        Dialect { spec, own }
    }

    #[inline]
    fn find(&self, sort: Sort, name: &str) -> Option<u64> {
        match self.own.map(|own| extra(own, sort).seek(name)) {
            Some(Seek::Own(id)) => Some(id),
            Some(Seek::Gone) => None,
            Some(Seek::Stock) | None => self.tables().id(sort, name),
        }
    }

    #[inline]
    fn called(&self, sort: Sort, id: u64) -> Option<&'a str> {
        let stock = self.tables().name(sort, id);

        match self.own {
            Some(own) => extra(own, sort).pick(id, stock, stands_in),
            None => stock,
        }
    }

    pub fn has_builtin(&self, name: &str) -> bool {
        self.has_func(name) || self.has_meth(name)
    }

    pub fn has_func(&self, name: &str) -> bool {
        name.starts_with("_func_") || self.find(Sort::Func, name).is_some()
    }

    pub fn has_meth(&self, name: &str) -> bool {
        name.starts_with("_meth_") || self.find(Sort::Meth, name).is_some()
    }

    pub fn token_id(&self, name: &str) -> Done<u32> {
        if let Some(hex) = name.strip_prefix("_id_") {
            return tables::read_id(name, hex, 32).map(|id| id as u32);
        }

        Ok(self.find(Sort::Token, name).unwrap_or(0) as u32)
    }

    pub fn builtin_id(&self, method: bool, name: &str) -> Done<u64> {
        let (sort, what) = match method {
            true => (Sort::Meth, "method"),
            false => (Sort::Func, "function"),
        };

        let hex = name.strip_prefix(prefix(sort));
        if self.props.hash {
            return match hex
                .filter(|hex| hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|hex| parse_hex(hex, 64))
            {
                Some(id) => Ok(id),
                None => tables::hash_id(name),
            };
        }

        if let Some(hex) = hex {
            return tables::read_id(name, hex, 32);
        }

        self.find(sort, name)
            .ok_or_else(|| Fault::bare(format!("couldn't resolve builtin {what} id for {name}")))
    }

    pub fn builtin_name(&self, method: bool, id: u64) -> Text {
        let sort = match method {
            true => Sort::Meth,
            false => Sort::Func,
        };

        match self.called(sort, id) {
            Some(name) => name.into(),
            None => self.nameless(sort, id),
        }
    }

    fn nameless(&self, sort: Sort, id: u64) -> Text {
        match self.props.hash {
            true => text!("{}{id:016X}", prefix(sort)),
            false => text!("{}{id:04X}", prefix(sort)),
        }
    }

    pub fn method_reference(&self, name: Text) -> Text {
        match self.builtin_id(true, &name) {
            Ok(id) if self.has_func(&name) => self.nameless(Sort::Meth, id),
            _ => name,
        }
    }

    pub fn token_name(&self, id: u32) -> Text {
        match self.called(Sort::Token, id as u64) {
            Some(name) => name.into(),
            None => text!("_id_{id:04X}"),
        }
    }

    fn known(&self, hash: u64) -> Option<&'a str> {
        let own = self.own?;

        own.tokens.pick(hash, None, |_| false).or_else(|| learned(own, Way::Iw9, hash))
    }

    fn known_path(&self, hash: u64) -> Option<&'a str> {
        let own = self.own?;

        own.paths.pick(hash, None, |_| false).or_else(|| learned(own, Way::Iw9Path, hash))
    }

    fn writable(&self, name: &str) -> bool {
        identifier(name) && !stands_in(name) && self.front(true).keyword(name).is_none()
    }

    pub fn word_name(&self, hash: u64) -> Text {
        match self.known(hash).map(canon) {
            Some(name) if self.writable(&name) => name,
            _ => text!("_id_{hash:016X}"),
        }
    }

    pub fn function_name(&self, hash: u64) -> Text {
        match self.known(hash).map(canon) {
            Some(name) if self.writable(&name) && !self.has_builtin(&name) => name,
            _ => text!("_id_{hash:016X}"),
        }
    }

    pub fn path_name(&self, hash: u64) -> Text {
        let path = self.known_path(hash).map(canon);

        match path.as_deref().map(stem) {
            Some(path) if script_path(path) && !stands_in(path) && (path.contains('/') || self.writable(path)) => path.into(),
            _ => text!("_id_{hash:016X}"),
        }
    }

    fn spelled(&self, kind: Kind, name: &str) -> Text {
        let held = |sort| !self.props.hash && self.find(sort, name).is_some();

        match kind != Kind::Path && self.sort(kind).is_ok_and(held) {
            true => name.into(),
            false => canon(name),
        }
    }

    pub fn id(&self, kind: Kind, name: &str) -> Option<u64> {
        let hash = self.props.hash;
        if kind == Kind::Opcode {
            return ALL
                .iter()
                .find(|op| op.name() == name)
                .and_then(|op| self.tables().opcode_id(*op).ok())
                .map(u64::from);
        }

        let name = self.spelled(kind, name);
        if name.is_empty() {
            return None;
        }

        match kind {
            Kind::Function => self.has_func(&name).then(|| self.builtin_id(false, &name).ok()).flatten(),
            Kind::Method => self.has_meth(&name).then(|| self.builtin_id(true, &name).ok()).flatten(),
            Kind::Token if hash => tables::hash_id(&name).ok(),
            Kind::Path if hash => tables::path_id(&whole(name, true)).ok(),
            Kind::Token => self.token_id(&name).ok().filter(|id| *id != 0).map(u64::from),
            Kind::Path if name.contains('/') => self.token_id(stem(&name)).ok().filter(|id| *id != 0).map(u64::from),
            _ => None,
        }
        .filter(|id| hash || *id <= self.most(kind))
    }

    pub fn name(&self, kind: Kind, id: u64) -> Option<&'a str> {
        let real = |name: &&str| !name.is_empty() && !stands_in(name);

        match kind {
            Kind::Function => self.called(Sort::Func, id).filter(real),
            Kind::Method => self.called(Sort::Meth, id).filter(real),
            Kind::Token if self.props.hash => self.known(id),
            Kind::Path if self.props.hash => self.known_path(id),
            Kind::Token => self.called(Sort::Token, id).filter(real),
            Kind::Path => self.called(Sort::Token, id).filter(real).filter(|name| name.contains('/')),
            Kind::Opcode => u8::try_from(id).ok().and_then(|byte| self.tables().opcode(byte)).map(Op::name),
            _ => None,
        }
    }

    pub fn shown(&self, kind: Kind, id: u64) -> Option<String> {
        if !self.props.hash && id > self.most(kind) {
            return None;
        }

        let name = match kind {
            Kind::Function => self.builtin_name(false, id),
            Kind::Method => self.builtin_name(true, id),
            Kind::Token if self.props.hash => self.word_name(id),
            Kind::Path if self.props.hash => self.path_name(id),
            Kind::Token | Kind::Path => match self.token_name(id as u32) {
                name if name.is_empty() => text!("_id_{id:04X}"),
                name => name,
            },
            _ => return self.name(kind, id).map(str::to_string),
        };

        Some(name.into())
    }

    pub fn names(&self, kind: Kind) -> Vec<(String, u64)> {
        let sort = match kind {
            Kind::Function => Sort::Func,
            Kind::Method => Sort::Meth,
            Kind::Token | Kind::Path => Sort::Token,
            Kind::Opcode => {
                return (0..=255u8)
                    .filter_map(|byte| self.tables().opcode(byte).map(|op| (op.name().to_string(), byte as u64)))
                    .collect();
            }
            _ => return Vec::new(),
        };

        let (stock, own, way) = match (self.props.hash, kind) {
            (true, Kind::Token) => (Vec::new(), self.own.map(|own| &own.tokens), Some(Way::Iw9)),
            (true, Kind::Path) => (Vec::new(), self.own.map(|own| &own.paths), Some(Way::Iw9Path)),
            _ => (self.tables().each(sort), self.own.map(|own| extra(own, sort)), None),
        };

        let mut out: Vec<(String, u64)> = stock
            .into_iter()
            .filter(|(name, _)| !name.is_empty() && !stands_in(name) && own.is_none_or(|own| !own.is_gone(name)))
            .map(|(name, id)| (name.to_string(), id))
            .chain(own.into_iter().flat_map(|own| own.each().map(|(name, id)| (name.to_string(), id))))
            .collect();

        if let (Some(way), Some(own)) = (way, self.own) {
            let heard = own.known.iter().filter(|name| fits(way, name));
            out.extend(heard.map(|name| (name.to_string(), way.hash(name))));
        }

        if kind == Kind::Path && !self.props.hash {
            out.retain(|(name, _)| name.contains('/'));
        }

        out.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
        out.dedup();

        out
    }

    fn most(&self, kind: Kind) -> u64 {
        match (kind, self.props.hash, self.props.tok4) {
            (_, true, _) => u64::MAX,
            (Kind::Function | Kind::Method, ..) => 0xFFFF,
            (Kind::Token | Kind::Path, _, true) => 0xFFFF_FFFE,
            (Kind::Token | Kind::Path, _, false) => 0xFFFE,
            _ => 0xFF,
        }
    }

    fn sort(&self, kind: Kind) -> Result<Sort, Refused> {
        match kind {
            Kind::Function => Ok(Sort::Func),
            Kind::Method => Ok(Sort::Meth),
            Kind::Token | Kind::Path => Ok(Sort::Token),
            _ => Err(Refused::Fixed { kind, game: self.game() }),
        }
    }

    fn fit(&self, kind: Kind, name: &str) -> Result<(), Refused> {
        let why = match kind {
            _ if stands_in(name) => "it starts like the stand-in of a nameless id",
            Kind::Path if !script_path(stem(name)) => "it isn't a script path",
            Kind::Path if !self.props.hash && !name.contains('/') => "it names no folder, which makes it a token here",
            Kind::Token if !self.props.hash && name.contains('/') && script_path(name) => return Ok(()),
            Kind::Path => return Ok(()),
            _ if !identifier(name) => "it isn't a name a script can write",
            _ if self.front(true).keyword(name).is_some() => "it is a keyword",
            _ => return Ok(()),
        };

        Err(Refused::Unfit {
            kind,
            name: name.to_string(),
            why,
        })
    }

    pub fn placed(&self, kind: Kind, name: &str, id: Option<u64>) -> Result<(String, u64), Refused> {
        let sort = self.sort(kind)?;
        let mut name = canon(name);
        if !self.returns(sort, &name, id) {
            self.fit(kind, &name)?;
        }

        if kind == Kind::Path {
            name = whole(name, self.props.hash);
        }

        if self.props.hash {
            let hash = match kind {
                Kind::Path => fnv_path(&name),
                _ => fnv(&name),
            };

            if id.is_some_and(|id| id != hash) {
                return Err(Refused::Hashed {
                    kind,
                    name: name.into(),
                    id: hash,
                });
            }

            let taken = |extra: fn(&Own) -> &Extra| self.own.is_some_and(|own| extra(own).pick(hash, None, |_| false).is_some());

            let held = match kind {
                Kind::Token => taken(|own| &own.tokens),
                Kind::Path => taken(|own| &own.paths),
                _ => self.find(sort, &name).is_some(),
            };

            return match held {
                true => Err(Refused::Taken {
                    kind,
                    name: name.into(),
                    id: hash,
                }),
                false => Ok((name.into(), hash)),
            };
        }

        if let Some(id) = self.find(sort, &name) {
            return Err(Refused::Taken {
                kind,
                name: name.into(),
                id,
            });
        }

        let max = self.most(kind);
        let id = match id {
            Some(id) if id > max || (sort == Sort::Token && id == 0) => return Err(Refused::Range { kind, id, max }),
            Some(id) => id,
            None => self.last(sort) + 1,
        };

        match id > max {
            true => Err(Refused::Full { kind }),
            false => Ok((name.into(), id)),
        }
    }

    fn returns(&self, sort: Sort, name: &str, id: Option<u64>) -> bool {
        id.is_some() && id == self.tables().id(sort, name) && self.own.is_some_and(|own| extra(own, sort).is_gone(name))
    }

    fn last(&self, sort: Sort) -> u64 {
        let stock = self.tables().each(sort).into_iter().map(|(_, id)| id).max().unwrap_or(0);

        self.own.and_then(|own| extra(own, sort).last()).unwrap_or(0).max(stock)
    }
}

pub fn add(spec: &Spec, own: &mut Own, kind: Kind, name: &str, id: Option<u64>) -> Result<u64, Refused> {
    let dialect = Dialect::new(spec, Some(own));
    let (name, id) = dialect.placed(kind, name, id)?;
    let sort = dialect.sort(kind)?;
    let stock = spec.tables().id(sort, &name) == Some(id);

    let held = match (spec.props.hash, kind) {
        (true, Kind::Path) => &mut own.paths,
        _ => extra_mut(own, sort),
    };

    if !(stock && held.put_back(&name)) {
        held.add(&name, id);
    }

    Ok(id)
}

pub fn remove(spec: &Spec, own: &mut Own, kind: Kind, name: &str) -> Option<u64> {
    let dialect = Dialect::new(spec, Some(own));
    let sort = dialect.sort(kind).ok()?;
    let mut name = dialect.spelled(kind, name);
    if stands_in(&name) || (kind == Kind::Path && !spec.props.hash && !name.contains('/')) {
        return None;
    }

    if kind == Kind::Path {
        name = whole(name, spec.props.hash);
    }

    let way = match (spec.props.hash, kind) {
        (true, Kind::Token) => Some(Way::Iw9),
        (true, Kind::Path) => Some(Way::Iw9Path),
        _ => None,
    };

    let id = match way {
        Some(way) => {
            let hash = way.hash(&name);
            match kind {
                Kind::Path => dialect.known_path(hash)?,
                _ => dialect.known(hash)?,
            };

            hash
        }
        None => dialect.find(sort, &name)?,
    };

    let held = match way {
        Some(Way::Iw9Path) => &mut own.paths,
        _ => extra_mut(own, sort),
    };

    if held.drop_own(&name).is_none() && way.is_none() {
        held.drop_stock(&name);
    }

    if let Some(way) = way {
        std::sync::Arc::make_mut(&mut own.known).forget(way, id);
    }

    Some(id)
}
