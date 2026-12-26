mod acts;
mod corpora;

use std::path::PathBuf;

use acts::{is_acts, is_acts_and_comes_back, reader};
use cinnabar::{Build, Game, compile_build, compile_defined, define_of};
use corpora::{folder, knowing};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(folder("corpus_bo7").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn cases() -> Vec<(PathBuf, &'static str, String)> {
    let folders: [(&str, &str, &[&str]); 3] = [
        ("corpus_bo7", "", &["waits", "hashes", "locals"]),
        ("corpus_bo6", "bo6_", &["basic", "events", "dev", "ops"]),
        ("corpus_jup", "jup_", &["control", "dev", "prepro"]),
    ];

    folders
        .iter()
        .flat_map(|(from, prefix, names)| names.iter().map(move |name| (folder(from), *name, format!("{prefix}{name}"))))
        .collect()
}

#[test]
fn compiles_are_acts_byte_for_byte() {
    for (root, script, name) in cases() {
        let want = fixture(&format!("{name}.bo7.gscc"));
        let source = std::fs::read_to_string(root.join(format!("{script}.gsc"))).unwrap();
        let asset = format!("custom_scripts/{script}.gsc");
        is_acts_and_comes_back(&source, Game::Bo7, &want, &name, |source| {
            compile_build(source, &asset, Game::Bo7, Build::Dev, &reader(&root))
        });
    }
}

#[test]
fn defines_given_from_outside_are_acts_own() {
    let source = std::fs::read_to_string(folder("corpus_bo6").join("defined.gsc")).unwrap();
    let want = fixture("bo6_defined.d.gscc");
    let defines: Vec<_> = ["BO7", "SCALE=3"].iter().map(|d| define_of(d).unwrap()).collect();
    let got = compile_defined(&source, "custom_scripts/defined.gsc", Game::Bo7, Build::Dev, &defines, &|_| None).unwrap();
    is_acts(&got, &want, "defined");
}

#[test]
fn what_acts_refuses_cinnabar_refuses() {
    for source in [
        "f(a, b) { return a !== b; }",
        "f() { scripts\\mp\\utility::g(); }",
        "f() { x = world; }",
        "f() { world = 1; x = world.size; y = (1, 2, 3, 4, 5); }",
        "f() { self waittillmatch(\"a\"); }",
        "f() { x = self waittill(\"a\"); }",
        "f() { self endon(); }",
        "f() { waittill(\"a\"); }",
    ] {
        assert!(
            compile_build(source, "custom_scripts/x.gsc", Game::Bo7, Build::Dev, &|_| None).is_err(),
            "{source}"
        );
    }
}

#[test]
fn its_names_and_its_listing_name_the_vm() {
    for name in ["bo7", "t11", "sat", "blackops7", "BO7"] {
        assert_eq!(Game::from_name(name), Some(Game::Bo7), "{name}");
    }

    let compiled = compile_build("main() { x = 1; }", "custom_scripts/x.gsc", Game::Bo7, Build::Dev, &|_| None).unwrap();
    let listing = cinnabar::disassemble(&compiled, Game::Bo7);
    assert!(listing.starts_with("// bo7 script_"), "{listing}");
}

#[test]
#[ignore = "needs CINNABAR_BO7_SCRIPTS, a folder of scripts with acts' output"]
fn a_folder_of_scripts_is_acts_own() {
    let folder = PathBuf::from(std::env::var("CINNABAR_BO7_SCRIPTS").expect("CINNABAR_BO7_SCRIPTS"));
    let defines = [define_of("BO7").unwrap()];
    let mut checked = 0;
    for path in std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "gsc"))
    {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let asset = format!("custom_scripts/{name}");
        let want = std::fs::read(path.with_extension("gscc")).unwrap_or_else(|e| panic!("{name}: {e}"));
        let source = cinnabar::text_of(&std::fs::read(&path).unwrap());
        is_acts_and_comes_back(&source, Game::Bo7, &want, &name, |source| {
            compile_defined(source, &asset, Game::Bo7, Build::Dev, &defines, &reader(&folder))
        });

        checked += 1;
    }

    assert!(checked > 0, "no .gsc in {}", folder.display());

    println!("{checked} scripts, every one acts' bytes");
}

#[test]
fn the_opcodes_acts_has_no_name_for_read_back_as_they_were_written() {
    let lines = [
        "    v = ( a, b );",
        "    v = ( 1.0, 0.5 );",
        "    v = ( a, 1, b, 2 );",
        "    v = ( 0.5, 1.0, 2.0, 3.0 );",
        "    c = a ^ b;",
        "    c ^= 1;",
        "    c = t\"tag_origin\";",
        "    anim.callbacks = getthread();",
        "    anim notify( \"started\", a );",
        "    self waittillmatch( \"animation\", \"end\" );",
        "    profilestart();",
        "    world.mapdata[ a ][ \"saved\" ] = 2;",
        "    world.count++;",
        "    b = world.mapdata.size;",
        "    profilestop();",
        "    g( 1, flat_args( vararg, varargcount ) );",
    ];

    let body = lines.join("\n");
    let source = format!(
        "function f( a, b, ... )\n{{\n{body}\n\n    /#\n        DevOp( 2 );\n    #/\n\n    return v;\n}}\n\nfunction g( a, ... )\n{{\n}}\n"
    );

    let build = |source: &str| compile_build(source, "custom_scripts/x.gsc", Game::Bo7, Build::Dev, &|_| None).unwrap();
    let made = build(&source);
    let text = knowing(Game::Bo7, &source).decompile(&made).unwrap();
    for line in lines.iter().chain(&["        DevOp( 2 );"]) {
        assert!(text.contains(&format!("{line}\n")), "no {line:?} in\n{text}");
    }

    assert_eq!(build(&text).bytecode, made.bytecode);
}
