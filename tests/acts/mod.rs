use std::path::Path;

use cinnabar::{Compiled, Game, Mistake, decompile};

pub fn reader(root: &Path) -> impl Fn(&str) -> Option<String> + '_ {
    move |file| std::fs::read_to_string(root.join(file)).ok()
}

pub fn is_acts(got: &Compiled, want: &[u8], what: &str) {
    assert!(
        got.bytecode == want,
        "{what}: cinnabar wrote {} bytes, acts {}",
        got.bytecode.len(),
        want.len()
    );
}

pub fn is_acts_and_comes_back(source: &str, game: Game, want: &[u8], what: &str, compile: impl Fn(&str) -> Result<Compiled, Vec<Mistake>>) {
    let got = compile(source).unwrap_or_else(|m| panic!("{what}: {m:?}"));
    is_acts(&got, want, what);
    let text = decompile(&got, game).unwrap_or_else(|e| panic!("{what}: decompile: {e}"));
    let again = compile(&text).unwrap_or_else(|m| panic!("{what}: again: {m:?}\n{text}"));
    assert!(again.bytecode == want, "{what}: the decompile compiles to other bytes\n{text}");
}
