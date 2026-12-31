use std::sync::Arc;

use crate::acts::ir;
use crate::acts::node::Names;
use crate::encoding::ENCSTR;
use crate::names::{Heard, Kind, Own, Refused, Way, identifier, plain};
use crate::{Game, jup};

use super::object::include_name;
use super::opcode::Op;
use super::vm::{self, Vm};
use super::{hash, lexer};

fn way(vm: &Vm, kind: Kind) -> Option<Way> {
    Some(match kind {
        Kind::Function | Kind::Method | Kind::Token | Kind::Script => vm.ir.field_way(),
        Kind::Path => vm.ir.path_way(),
        Kind::Hash => vm.ir.hash_ways("#").first()?.1,
        Kind::Dvar => Way::Dvar,
        Kind::Asset => Way::Asset,
        Kind::Tag => Way::Tag,
        Kind::Text => Way::Text,
        Kind::Omnvar if vm.table().has(Op::SatGetOmnVarHash) => Way::Omnvar,
        Kind::Omnvar | Kind::Opcode => return None,
    })
}

fn game(vm: &'static Vm) -> Game {
    [
        (&jup::JUP, Game::Jup),
        (&jup::JUP_SP, Game::JupSp),
        (&jup::BO6, Game::Bo6),
        (&jup::BO6_V1, Game::Bo6V1),
        (&jup::BO7, Game::Bo7),
        (&jup::T9, Game::T9),
        (&jup::MW4, Game::Mw4),
        (&jup::MW4_1B, Game::Mw4_1b),
        (&jup::MW4_1A, Game::Mw4_1a),
    ]
    .into_iter()
    .find(|(jup, _)| std::ptr::eq(jup.vm, vm))
    .map_or(Game::Jup, |(_, game)| game)
}

pub fn stem(path: &str) -> &str {
    let end = path.len().saturating_sub(4);

    match path.get(end..) {
        Some(ends) if ends.eq_ignore_ascii_case(".gsc") || ends.eq_ignore_ascii_case(".csc") => &path[..end],
        _ => path,
    }
}

fn whole(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Path if hash::pattern(name.as_bytes()).is_none() => include_name(name, ".gsc"),
        _ => name.to_string(),
    }
}

fn fits(kind: Kind, name: &str) -> bool {
    let fits = match kind {
        Kind::Function | Kind::Method | Kind::Token => identifier(name),
        Kind::Path => name.ends_with(".gsc") || name.ends_with(".csc"),
        Kind::Text => spoken(name),
        _ => true,
    };

    fits && !stands_in(kind, name)
}

fn stands_in(kind: Kind, name: &str) -> bool {
    let pattern = match kind {
        Kind::Text => hash::text_pattern(name.as_bytes()),
        _ => hash::pattern(name.as_bytes()),
    };

    pattern.is_some()
}

pub fn shown_as_text(name: &str) -> bool {
    spoken(name) && !stands_in(Kind::Text, name)
}

pub fn spoken(text: &str) -> bool {
    text.is_ascii() && text.len() < 256 && plain(text) && !text.starts_with(ENCSTR)
}

fn reserved(vm: &Vm, name: &str) -> bool {
    let hash = vm.field(name);

    vm.funcs.iter().any(|f| f.hash == hash) || vm.defines.contains(&name)
}

pub fn tables(game: &str) -> Option<(&'static str, &'static str)> {
    Some(match game {
        "jup" | "jup_sp" => (include_str!("../../data/jup_func.txt"), include_str!("../../data/jup_meth.txt")),
        "bo6" | "bo6_v1" => (
            include_str!("../../data/t10_bo6_func.txt"),
            include_str!("../../data/t10_bo6_meth.txt"),
        ),
        "bo7" => (
            include_str!("../../data/t11_bo7_func.txt"),
            include_str!("../../data/t11_bo7_meth.txt"),
        ),
        "mw4" | "mw4_1b" | "mw4_1a" => (include_str!("../../data/iw10_func.txt"), include_str!("../../data/iw10_meth.txt")),
        _ => return None,
    })
}

pub fn is_method(vm: &'static Vm, known: Heard, hash: u64) -> Option<bool> {
    let held = |kind: Kind| known.added(kind, hash) || builtin(vm, known, kind, hash).is_some();

    match held(Kind::Function) {
        true => Some(false),
        false => held(Kind::Method).then_some(true),
    }
}

fn rows(game: &str, method: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    let (funcs, meths) = tables(game).unwrap_or_default();
    let text = if method { meths } else { funcs };

    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(' '))
}

fn builtin(vm: &'static Vm, known: Heard, kind: Kind, hash: u64) -> Option<&'static str> {
    let method = match kind {
        Kind::Function => false,
        Kind::Method => true,
        _ => return None,
    };

    if !known.has(kind, hash) {
        return None;
    }

    let shown = format!("{hash:#018x}");

    rows(game(vm).name(), method).find(|(_, id)| *id == shown).map(|(name, _)| name)
}

pub fn callable(ir: ir::Vm, name: &str) -> bool {
    let vm = match ir {
        ir::Vm::Jup(_) => &vm::MWIII,
        ir::Vm::T10 => &vm::BO6,
        ir::Vm::T11 => &vm::BO7,
        ir::Vm::Iw10(_) => &vm::MW4,
        ir::Vm::T9(_) => &vm::T9,
        _ => return lexer::plain_word(name),
    };

    lexer::word(name) && !reserved(vm, name)
}

pub fn id(vm: &Vm, kind: Kind, name: &str) -> Option<u64> {
    if kind == Kind::Opcode {
        return Op::ALL
            .iter()
            .find(|op| op.name() == name)
            .and_then(|op| vm.table().id(*op))
            .map(u64::from);
    }

    if !plain(name) {
        return None;
    }

    way(vm, kind).map(|way| way.hash(&whole(kind, name)))
}

pub fn name<'a>(vm: &'static Vm, known: Heard<'a>, kind: Kind, id: u64) -> Option<&'a str> {
    if kind == Kind::Opcode {
        return u16::try_from(id).ok().and_then(|id| vm.table().op(id)).map(Op::name);
    }

    known
        .find(way(vm, kind)?, id)
        .or_else(|| builtin(vm, known, kind, id))
        .filter(|name| fits(kind, name))
}

pub fn shown(vm: &'static Vm, known: Heard, kind: Kind, id: u64) -> Option<String> {
    if kind == Kind::Opcode {
        return name(vm, known, kind, id).map(str::to_string);
    }

    let names = Names::of(vm.ir, known);
    way(vm, kind).filter(|_| kind != Kind::Tag || id <= u32::MAX as u64)?;

    Some(match kind {
        Kind::Function | Kind::Method => names.shown("function", id).to_string(),
        Kind::Token => names.shown("var", id).to_string(),
        Kind::Path => names.shown("script", id).to_string(),
        _ => match name(vm, known, kind, id) {
            Some(name) if kind == Kind::Text => name.to_string(),
            Some(name) => name.replace('\\', "/"),
            None => format!("hash_{id:x}"),
        },
    })
}

pub fn names(vm: &'static Vm, known: Heard, kind: Kind) -> Vec<(String, u64)> {
    if kind == Kind::Opcode {
        return vm.table().ids().map(|(id, op)| (op.name().to_string(), id as u64)).collect();
    }

    let Some(way) = way(vm, kind) else { return Vec::new() };
    let table = match kind {
        Kind::Function | Kind::Method => game(vm).name(),
        _ => "",
    };

    let mut out: Vec<(String, u64)> = rows(table, kind == Kind::Method)
        .map(|(name, _)| (name, way.hash(name)))
        .filter(|(_, hash)| known.has(kind, *hash))
        .chain(known.iter().map(|name| (name, way.hash(name))))
        .filter(|(name, _)| fits(kind, name))
        .map(|(name, hash)| (name.to_string(), hash))
        .collect();

    out.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    out.dedup();

    out
}

pub fn add(vm: &'static Vm, own: &mut Own, kind: Kind, name: &str, id: Option<u64>) -> Result<u64, Refused> {
    let Some(way) = way(vm, kind) else {
        return Err(Refused::Fixed { kind, game: game(vm) });
    };

    let call = matches!(kind, Kind::Function | Kind::Method);
    let word = call || kind == Kind::Token;
    let name = whole(kind, name);
    let why = match name.as_str() {
        text if stands_in(kind, text) => Some("it starts like the stand-in of a nameless hash"),
        text if word && !identifier(text) => Some("it isn't a name a script can write"),
        text if call && !callable(vm.ir, text) => Some("a script reads it as something else"),
        text if word && !call && !lexer::plain_word(text) => Some("a script reads it as something else"),
        text if !plain(text) => Some("it can't stand between quotes"),
        text if kind == Kind::Text && !spoken(text) => Some("a script reads it as something else"),
        _ => None,
    };

    if let Some(why) = why {
        return Err(Refused::Unfit { kind, name, why });
    }

    let hash = way.hash(&name);
    if id.is_some_and(|id| id != hash) {
        return Err(Refused::Hashed { kind, name, id: hash });
    }

    if own.kinds.contains_key(&(kind, hash)) {
        return Err(Refused::Taken { kind, name, id: hash });
    }

    if own.given.find(way, hash) != Some(name.as_str()) {
        own.given.learn([&name]);
    }

    match kind {
        Kind::Function => own.funcs.add(&name, hash),
        Kind::Method => own.meths.add(&name, hash),
        _ => {}
    }

    own.kinds.insert((kind, hash), name.into());

    Ok(hash)
}

pub fn remove(vm: &'static Vm, own: &mut Own, kind: Kind, name: &str) -> Option<u64> {
    let way = way(vm, kind)?;
    let hash = way.hash(&whole(kind, name));
    let given = own.kinds.remove(&(kind, hash));
    let stocked = builtin(vm, Heard::of(own), kind, hash).filter(|name| fits(kind, name));
    if let Some(name) = stocked {
        own.gone.insert((kind, hash));
        match kind {
            Kind::Function => own.funcs.drop_stock(name),
            Kind::Method => own.meths.drop_stock(name),
            _ => {}
        }
    }

    if let Some(name) = &given {
        match kind {
            Kind::Function => own.funcs.drop_own(name),
            Kind::Method => own.meths.drop_own(name),
            _ => None,
        };

        if !own.kinds.values().any(|held| held == name) {
            own.given.drop_name(name);
        }
    }

    let learned = own.known.find(way, hash).is_some() && Arc::make_mut(&mut own.known).forget(way, hash);

    (given.is_some() || learned || stocked.is_some()).then_some(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtins_row_has_the_hash_of_its_name() {
        for vm in [&vm::MWIII, &vm::BO6, &vm::BO7, &vm::MW4] {
            for (name, id) in [false, true].into_iter().flat_map(|method| rows(game(vm).name(), method)) {
                assert_eq!(format!("{:#018x}", vm.field(name)), id, "{name}");
            }
        }
    }
}
