use std::path::{Path, PathBuf};

use cinnabar::{Build, Game, compile_build, compile_defined, decompile, define_of};

fn tests() -> PathBuf
{
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn fixture(name: &str) -> Vec<u8>
{
    std::fs::read(tests().join("corpus_bo7").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn cases() -> Vec<(PathBuf, &'static str, String)>
{
    let folders: [(&str, &str, &[&str]); 3] = [
        ("corpus_bo7", "", &["waits", "hashes", "locals"]),
        ("corpus_bo6", "bo6_", &["basic", "events", "dev", "ops"]),
        ("corpus_jup", "jup_", &["control", "dev", "prepro"]),
    ];
    folders
        .iter()
        .flat_map(|(folder, prefix, names)| {
            names
                .iter()
                .map(move |name| (tests().join(folder), *name, format!("{prefix}{name}")))
        })
        .collect()
}

fn reader(root: &Path) -> impl Fn(&str) -> Option<String> + '_
{
    move |file| std::fs::read_to_string(root.join(file)).ok()
}

#[test]
fn compiles_are_acts_byte_for_byte()
{
    for (root, script, name) in cases()
    {
        let want = fixture(&format!("{name}.bo7.gscc"));
        let source = std::fs::read_to_string(root.join(format!("{script}.gsc"))).unwrap();
        let asset = format!("custom_scripts/{script}.gsc");
        let got = compile_build(&source, &asset, Game::Bo7, Build::Dev, &reader(&root)).unwrap_or_else(|m| panic!("{name}: {m:?}"));
        assert!(
            got.bytecode == want,
            "{name}: cinnabar wrote {} bytes, acts {}",
            got.bytecode.len(),
            want.len()
        );
        let text = decompile(&got, Game::Bo7).unwrap_or_else(|e| panic!("{name}: decompile: {e}"));
        let again =
            compile_build(&text, &asset, Game::Bo7, Build::Dev, &reader(&root)).unwrap_or_else(|m| panic!("{name}: again: {m:?}\n{text}"));
        assert!(again.bytecode == want, "{name}: the decompile compiles to other bytes\n{text}");
    }
}

#[test]
fn defines_given_from_outside_are_acts_own()
{
    let source = std::fs::read_to_string(tests().join("corpus_bo6").join("defined.gsc")).unwrap();
    let want = fixture("bo6_defined.d.gscc");
    let defines: Vec<_> = ["BO7", "SCALE=3"].iter().map(|d| define_of(d).unwrap()).collect();
    let got = compile_defined(&source, "custom_scripts/defined.gsc", Game::Bo7, Build::Dev, &defines, &|_| None).unwrap();
    assert!(
        got.bytecode == want,
        "cinnabar wrote {} bytes, acts {}",
        got.bytecode.len(),
        want.len()
    );
}

#[test]
fn what_acts_refuses_cinnabar_refuses()
{
    for source in [
        "f(a, b) { return a !== b; }",
        "f(a) { a ^= 1; }",
        "f() { scripts\\mp\\utility::g(); }",
        "f() { x = t\"tag\"; }",
        "f() { x = self waittill(\"a\"); }",
        "f() { self endon(); }",
        "f() { waittill(\"a\"); }",
    ]
    {
        assert!(
            compile_build(source, "custom_scripts/x.gsc", Game::Bo7, Build::Dev, &|_| None).is_err(),
            "{source}"
        );
    }
}

#[test]
fn its_names_and_its_listing_name_the_vm()
{
    for name in ["bo7", "t11", "sat", "blackops7", "BO7"]
    {
        assert_eq!(Game::from_name(name), Some(Game::Bo7), "{name}");
    }
    let compiled = compile_build("main() { x = 1; }", "custom_scripts/x.gsc", Game::Bo7, Build::Dev, &|_| None).unwrap();
    let listing = cinnabar::disassemble(&compiled, Game::Bo7);
    assert!(listing.starts_with("// bo7 script_"), "{listing}");
}

#[test]
#[ignore = "needs CINNABAR_BO7_SCRIPTS, a folder of scripts with acts' output"]
fn a_folder_of_scripts_is_acts_own()
{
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
        let got =
            compile_defined(&source, &asset, Game::Bo7, Build::Dev, &defines, &reader(&folder)).unwrap_or_else(|m| panic!("{name}: {m:?}"));
        assert!(
            got.bytecode == want,
            "{name}: cinnabar wrote {} bytes, acts {}",
            got.bytecode.len(),
            want.len()
        );
        let text = decompile(&got, Game::Bo7).unwrap_or_else(|e| panic!("{name}: decompile: {e}"));
        let again = compile_defined(&text, &asset, Game::Bo7, Build::Dev, &defines, &reader(&folder))
            .unwrap_or_else(|m| panic!("{name}: again: {m:?}"));
        assert!(again.bytecode == want, "{name}: the decompile compiles to other bytes");
        checked += 1;
    }
    assert!(checked > 0, "no .gsc in {}", folder.display());
    println!("{checked} scripts, every one acts' bytes");
}
