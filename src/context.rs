use std::sync::Arc;

use crate::names::Own;
use crate::stack::roomy;
use crate::{Assembly, Compiled, Game, HEADER, Include, Job, Kind, Known, Mistake, Options, Refused, build};

#[derive(Clone)]
pub struct Context {
    game: Game,
    own: Own,
}

impl Context {
    pub fn new(game: Game) -> Context {
        Context { game, own: Own::default() }
    }

    pub fn game(&self) -> Game {
        self.game
    }

    fn own(&self) -> Option<&Own> {
        match self.own.is_empty() {
            true => None,
            false => Some(&self.own),
        }
    }

    pub fn add(&mut self, kind: Kind, name: &str, id: Option<u64>) -> Result<u64, Refused> {
        self.game.backend().add(&mut self.own, kind, name, id)
    }

    pub fn remove(&mut self, kind: Kind, name: &str) -> Option<u64> {
        self.game.backend().remove(&mut self.own, kind, name)
    }

    pub fn learn<S: AsRef<str>>(&mut self, names: impl IntoIterator<Item = S>) -> usize {
        match self.game.backend().learns() {
            true => Arc::make_mut(&mut self.own.known).learn(names),
            false => 0,
        }
    }

    pub fn known(&self) -> &Arc<Known> {
        &self.own.known
    }

    pub fn share(&mut self, known: Arc<Known>) {
        if self.game.backend().learns() {
            self.own.known = known;
        }
    }

    pub(crate) fn added(&self) -> impl Iterator<Item = (&str, bool)> {
        let funcs = self.own.funcs.each().map(|(name, _)| (name, false));

        funcs.chain(self.own.meths.each().map(|(name, _)| (name, true)))
    }

    pub(crate) fn dropped(&self) -> impl Iterator<Item = (&str, bool)> {
        let funcs = self.own.funcs.each_gone().map(|name| (name, false));

        funcs.chain(self.own.meths.each_gone().map(|name| (name, true)))
    }

    pub fn id(&self, kind: Kind, name: &str) -> Option<u64> {
        self.game.backend().id(&self.own, kind, name)
    }

    pub fn name(&self, kind: Kind, id: u64) -> Option<&str> {
        self.game.backend().name(&self.own, kind, id)
    }

    pub fn shown(&self, kind: Kind, id: u64) -> Option<String> {
        self.game.backend().shown(&self.own, kind, id)
    }

    pub fn names(&self, kind: Kind) -> Vec<(String, u64)> {
        self.game.backend().names(&self.own, kind)
    }

    pub fn compile(
        &self,
        source: &str,
        name: &str,
        options: &Options,
        includes: &dyn Fn(&str) -> Include,
    ) -> Result<Compiled, Vec<Mistake>> {
        build(self.game, self.own(), source, name, options, includes)
    }

    pub fn check(&self, source: &str, name: &str, options: &Options, includes: &dyn Fn(&str) -> Include) -> Vec<Mistake> {
        self.compile(source, name, options, includes).err().unwrap_or_default()
    }

    pub fn functions(
        &self,
        source: &str,
        name: &str,
        options: &Options,
        includes: &dyn Fn(&str) -> Include,
    ) -> Result<Vec<String>, Vec<Mistake>> {
        let own = self.own();

        roomy(includes, |includes| {
            self.game.backend().functions(&Job {
                source,
                name,
                options,
                own,
                includes,
            })
        })
        .map_err(|m| vec![m])
    }

    pub fn disassemble(&self, compiled: &Compiled) -> String {
        self.game.backend().listing(compiled, self.own())
    }

    pub fn assembly(&self, compiled: &Compiled) -> Result<Assembly, String> {
        self.game.backend().assembly(compiled, self.own())
    }

    pub fn decompile(&self, compiled: &Compiled) -> Result<String, String> {
        self.game
            .backend()
            .decompile(compiled, self.own())
            .map(|text| format!("{HEADER}{text}"))
    }

    pub fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)> {
        self.game.backend().files(compiled)
    }
}
