mod corpora;

use cinnabar::carve::hash_in;
use cinnabar::{Compiled, Game, Include, Options, compile, decompile, disassemble, objects};
use corpora::{folder, knowing};

const SCRIPTS: [(&str, &str); 3] = [("basics.gsc", "gscc"), ("calls.gsc", "gscc"), ("client.csc", "cscc")];

fn fixture(file: &str, end: &str) -> Vec<u8> {
    std::fs::read(folder("corpus_t9").join(file).with_extension(end)).unwrap()
}

fn source(file: &str) -> String {
    std::fs::read_to_string(folder("corpus_t9").join(file)).unwrap()
}

fn made(source: &str, text: &str, file: &str) -> Compiled {
    let options = Options {
        client: file.ends_with(".csc"),
        ..Options::default()
    };

    let name = format!("scripts/cinnabar/{file}");
    knowing(Game::T9, source)
        .compile(text, &name, &options, &|_: &str| Include::Missing)
        .unwrap_or_else(|said| panic!("{file}: {said:?}\n{text}"))
}

fn one(body: &str) -> Compiled {
    compile(body, "scripts/cinnabar/x.gsc", Game::T9, &|_| None).unwrap_or_else(|said| panic!("{said:?}\n{body}"))
}

#[test]
fn compiles_are_acts_byte_for_byte() {
    for (file, end) in SCRIPTS {
        let source = source(file);
        let made = made(&source, &source, file).bytecode;
        let want = fixture(file, end);
        let at = made.iter().zip(&want).position(|(a, b)| a != b);
        assert_eq!((at, made.len()), (None, want.len()), "{file}");
    }
}

#[test]
fn a_decompile_compiles_to_the_same_code() {
    for (file, end) in SCRIPTS {
        let source = source(file);
        let want = Compiled {
            bytecode: fixture(file, end),
            ..Compiled::default()
        };

        let context = knowing(Game::T9, &source);
        let text = context.decompile(&want).unwrap();
        let again = made(&source, &text, file);
        assert_eq!(again.bytecode.len(), want.bytecode.len(), "{file}\n{text}");

        let checksums = |bytes: &[u8]| {
            let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            let count = u16::from_le_bytes([bytes[0x1A], bytes[0x1B]]) as usize;
            let table = word(0x38) as usize;
            let mut rows: Vec<(u32, u32)> = (0..count).map(|i| (word(table + 24 * i + 8), word(table + 24 * i))).collect();

            rows.sort();

            rows
        };

        assert_eq!(checksums(&again.bytecode), checksums(&want.bytecode), "{file}\n{text}");
    }
}

#[test]
fn a_decompile_reads_like_its_source() {
    let source = source("calls.gsc");
    let text = knowing(Game::T9, &source).decompile(&made(&source, &source, "calls.gsc")).unwrap();
    for line in [
        "function event_handler[player_connect] on_connect( info )",
        "    self childthread watch( info );",
        "    self waittillmatch( { #type:1 }, #\"go\" );",
        "    lazy = @util<scripts\\core_common\\util_shared.gsc>::freeze;",
        "    entity.( name ) += 1;",
        "    pixbeginevent( #\"watch\" );",
        "    level.a = game.b;",
    ] {
        assert!(text.contains(line), "no {line:?} in\n{text}");
    }
}

#[test]
fn a_name_that_starts_like_a_hash_is_a_name() {
    let source = "function f(a)\n{\n    self.script_noteworthy = a;\n    self.script_delay = self.var_1a2b;\n}\n";
    let made = one(source);
    for name in ["script_noteworthy", "script_delay", "var_1a2b"] {
        let hash = hash_in(Game::T9, "field", name).unwrap() as u32;
        assert!(made.bytecode.windows(4).any(|bytes| *bytes == hash.to_le_bytes()), "{name}");
    }

    let text = knowing(Game::T9, source).decompile(&made).unwrap();
    assert!(text.contains("self.script_noteworthy = a;"), "{text}");
    assert_eq!(one(&text).bytecode, made.bytecode);
}

#[test]
fn a_class_no_name_is_known_for_keeps_its_hash() {
    let made = one("class my_class\n{\n}\n\nfunction f()\n{\n    return new my_class();\n}\n");
    let text = decompile(&made, Game::T9).unwrap();
    let hash = hash_in(Game::T9, "field", "my_class").unwrap();
    assert!(text.contains(&format!("class var_{hash:x}\n")), "{text}");
    assert!(text.contains(&format!("new var_{hash:x}()")), "{text}");
    assert_eq!(one(&text).bytecode, made.bytecode);
}

#[test]
fn what_acts_refuses_cinnabar_refuses() {
    for source in [
        "function f() { x = y; }",
        "function f() { x = %\"asset\"; }",
        "function f() { x = @\"dvar\"; }",
        "function f() { x = ( 1, 2 ); }",
        "function f() { self waittillmatch( \"a\" ); }",
        "function f() { self endon(); }",
        "function f() { pixbeginevent(); }",
        "function f() { pixbeginevent( 1 ); }",
        "function f() { builtin::iprintln( 1 ); }",
        "function f() { compiler::nothing::here(); }",
        "class a { var b; var c; }",
        "class a : b { }",
        "function f() {} function f() {}",
    ] {
        assert!(compile(source, "x.gsc", Game::T9, &|_| None).is_err(), "{source}");
    }
}

#[test]
fn the_listing_and_the_assembly_agree() {
    let source = source("basics.gsc");
    let made = made(&source, &source, "basics.gsc");
    let listing = disassemble(&made, Game::T9);
    assert_eq!(listing, objects::listing(&made.bytecode).unwrap());

    let assembly = knowing(Game::T9, &source).assembly(&made).unwrap();
    assert_eq!(listing.matches("\nsub:").count(), assembly.routines.len());

    for routine in &assembly.routines {
        let mut lines = listing.lines().map(str::trim);
        for instruction in &routine.instructions {
            let at = format!("{:06x} {}", instruction.offset, instruction.name);
            assert!(lines.any(|line| line.starts_with(&at)), "no {at}\n{listing}");
        }
    }
}

#[test]
fn every_common_name_of_the_game_is_known() {
    for name in ["t9", "cw", "bocw", "coldwar", "blackopscoldwar", "T9"] {
        assert_eq!(Game::from_name(name), Some(Game::T9), "{name}");
    }

    assert_eq!(Game::T9.name(), "t9");
}
