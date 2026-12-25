use std::path::{Path, PathBuf};

use cinnabar::{Build, Game, compile_build, compile_defined, decompile, define_of};

fn tests() -> PathBuf
{
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn cases() -> Vec<(PathBuf, PathBuf, String)>
{
    let own = tests().join("corpus_bo6");
    let mut out: Vec<(PathBuf, PathBuf, String)> = ["basic", "events", "dev", "ops", "directives"]
        .iter()
        .map(|n| (own.join(format!("{n}.gsc")), own.clone(), n.to_string()))
        .collect();
    let jup = tests().join("corpus_jup");
    for n in ["objects", "control", "dev", "prepro"]
    {
        out.push((jup.join(format!("{n}.gsc")), jup.clone(), format!("jup_{n}")));
    }
    out
}

fn reader(root: &Path) -> impl Fn(&str) -> Option<String> + '_
{
    move |file| std::fs::read_to_string(root.join(file)).ok()
}

#[test]
fn compiles_are_acts_byte_for_byte()
{
    let mut checked = 0;
    for (game, map) in [(Game::Bo6, "bo6"), (Game::Bo6V1, "bo6_v1")]
    {
        for (script, root, fixture) in cases()
        {
            let Ok(want) = std::fs::read(tests().join("corpus_bo6").join(format!("{fixture}.{map}.gscc")))
            else
            {
                continue;
            };
            let source = std::fs::read_to_string(&script).unwrap();
            let file = script.file_name().unwrap().to_string_lossy();
            let name = format!("custom_scripts/{file}");
            let got = compile_build(&source, &name, game, Build::Dev, &reader(&root)).unwrap_or_else(|m| panic!("{fixture} {map}: {m:?}"));
            assert!(
                got.bytecode == want,
                "{fixture} {map}: cinnabar wrote {} bytes, acts {}",
                got.bytecode.len(),
                want.len()
            );
            let text = decompile(&got, game).unwrap_or_else(|e| panic!("{fixture} {map}: decompile: {e}"));
            let again = compile_build(&text, &name, game, Build::Dev, &reader(&root))
                .unwrap_or_else(|m| panic!("{fixture} {map}: again: {m:?}\n{text}"));
            assert!(
                again.bytecode == want,
                "{fixture} {map}: the decompile compiles to other bytes\n{text}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 17);
}

#[test]
fn defines_given_from_outside_are_acts_own()
{
    let source = std::fs::read_to_string(tests().join("corpus_bo6").join("defined.gsc")).unwrap();
    let want = std::fs::read(tests().join("corpus_bo6").join("defined.d.gscc")).unwrap();
    let defines: Vec<_> = ["BO6", "SCALE=3"].iter().map(|d| define_of(d).unwrap()).collect();
    let none = |_: &str| None;
    let got = compile_defined(&source, "custom_scripts/defined.gsc", Game::Bo6, Build::Dev, &defines, &none).unwrap();
    assert!(
        got.bytecode == want,
        "cinnabar wrote {} bytes, acts {}",
        got.bytecode.len(),
        want.len()
    );
    let plain = compile_build(&source, "custom_scripts/defined.gsc", Game::Bo6, Build::Dev, &none).unwrap();
    assert!(plain.bytecode != want);
    assert_eq!(define_of("A=b=c"), Some(("A".to_string(), "b=c".to_string())));
    assert_eq!(define_of("=1"), None);
}

#[test]
fn what_acts_refuses_cinnabar_refuses()
{
    let none = |_: &str| None;
    for (source, map, game) in [
        ("f(a, b) { return a !== b; }", "bo6", Game::Bo6),
        ("f(a) { a ^= 1; }", "bo6_v1", Game::Bo6V1),
        ("f() { scripts\\mp\\utility::g(); }", "bo6", Game::Bo6),
        ("f() { x = t\"tag\"; }", "bo6", Game::Bo6),
        ("#static_assert(1 == 2, \"no\");\nf() {}", "bo6", Game::Bo6),
        ("#static_assert(a);\nf() {}", "bo6_v1", Game::Bo6V1),
        ("f(a) { return constexpr(a); }", "bo6", Game::Bo6),
        ("f() { constexpr = 1; }", "bo6", Game::Bo6),
    ]
    {
        assert!(
            compile_build(source, "custom_scripts/x.gsc", game, Build::Dev, &none).is_err(),
            "{map}: {source}"
        );
    }
}

#[test]
fn both_maps_are_told_apart_by_the_bytes()
{
    let none = |_: &str| None;
    for game in [Game::Bo6, Game::Bo6V1]
    {
        let compiled = compile_build("main() { x = 1; }", "custom_scripts/x.gsc", game, Build::Dev, &none).unwrap();
        let listing = cinnabar::disassemble(&compiled, game);
        assert!(listing.starts_with(&format!("// {} script_", game.name())), "{listing}");
    }
}
