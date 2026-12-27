mod acts;
mod corpora;

use std::path::PathBuf;

use acts::{is_acts_and_comes_back, reader};
use cinnabar::{Build, Game, compile_build, decompile, disassemble};
use corpora::folder;

const MAPS: [(Game, &str); 3] = [(Game::Mw4, "mw4"), (Game::Mw4_1b, "mw4_1b"), (Game::Mw4_1a, "mw4_1a")];

fn cases() -> Vec<(PathBuf, &'static str, String)> {
    let folders: [(&str, &str, &[&str]); 4] = [
        ("corpus_mw4", "", &["numbers"]),
        ("corpus_bo7", "bo7_", &["waits", "hashes", "locals"]),
        ("corpus_bo6", "bo6_", &["basic", "events", "dev", "ops"]),
        ("corpus_jup", "jup_", &["control", "dev", "prepro"]),
    ];

    folders
        .iter()
        .flat_map(|(from, prefix, names)| names.iter().map(move |name| (folder(from), *name, format!("{prefix}{name}"))))
        .collect()
}

fn build(game: Game, source: &str) -> Result<cinnabar::Compiled, Vec<cinnabar::Mistake>> {
    compile_build(source, "custom_scripts/x.gsc", game, Build::Dev, &|_| None)
}

#[test]
fn compiles_are_acts_byte_for_byte() {
    for (game, map) in MAPS {
        for (root, script, name) in cases() {
            let fixture = format!("{name}.{map}.gscc");
            let want = std::fs::read(folder("corpus_mw4").join(&fixture)).unwrap_or_else(|e| panic!("{fixture}: {e}"));
            let source = std::fs::read_to_string(root.join(format!("{script}.gsc"))).unwrap();
            let asset = format!("custom_scripts/{script}.gsc");
            is_acts_and_comes_back(&source, game, &want, &fixture, |source| {
                compile_build(source, &asset, game, Build::Dev, &reader(&root))
            });
        }
    }
}

#[test]
fn what_its_maps_lack_is_refused() {
    for source in [
        "f(a, b) { return a !== b; }",
        "f() { scripts\\mp\\utility::g(); }",
        "f(a) { a ^= 1; }",
        "f() { x = t\"tag_origin\"; }",
        "f() { x = getthread(); }",
        "f(a, b) { return (a, b); }",
        "f() { self endon(); }",
    ] {
        for (game, map) in MAPS {
            assert!(build(game, source).is_err(), "{map}: {source}");
        }
    }
}

#[test]
fn each_build_is_known_by_its_names_and_its_magic() {
    for name in ["mw4", "iw10", "modernwarfare7", "MW4"] {
        assert_eq!(Game::from_name(name), Some(Game::Mw4), "{name}");
    }

    for name in ["mw4_1b", "iw10_1b", "modernwarfare7_1b"] {
        assert_eq!(Game::from_name(name), Some(Game::Mw4_1b), "{name}");
    }

    for name in ["mw4_1a", "iw10_1a", "modernwarfare7_1a"] {
        assert_eq!(Game::from_name(name), Some(Game::Mw4_1a), "{name}");
    }

    let source = "#ifdef _GSC\nmain() { x = 300; }\n#endif\n#ifndef _BLACK_OPS_7\ng() { x = 1; }\n#endif\n";
    for (game, map) in MAPS {
        let made = build(game, source).unwrap();
        let listing = disassemble(&made, game);
        assert!(listing.starts_with(&format!("// {map} script_")), "{listing}");
        assert_eq!(listing.matches("GetByte").count(), usize::from(game != Game::Mw4), "{listing}");

        let text = decompile(&made, game).unwrap();
        assert!(text.contains("= 300;") && text.contains("= 1;"), "{text}");
    }
}
