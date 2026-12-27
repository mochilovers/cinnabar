mod corpora;

use cinnabar::carve::hash_in;
use cinnabar::{Build, Compiled, Context, Game, Include, Kind, Options, compile, compile_build, decompile};
use corpora::knowing;

const BOTH: [Game; 2] = [Game::Jup, Game::JupSp];
const ALL: [Game; 8] = [
    Game::Jup,
    Game::JupSp,
    Game::Bo6,
    Game::Bo6V1,
    Game::Bo7,
    Game::Mw4,
    Game::Mw4_1b,
    Game::Mw4_1a,
];
const ALL_HASH: u64 = 0xe6f0_9b19_0519_daa4;
const UNKNOWN: u64 = 0xfac2_c5f6_bddd_49be;
const DEFAULT: u64 = 0xddef_deff_deff_deff;
const NAMES: &str = "f g a b c d k v x iprintln axis _a all scripts\\common\\callbacks";

fn made(source: &str, name: &str, game: Game) -> Compiled {
    compile(source, name, game, &|_| None).unwrap_or_else(|m| panic!("{game:?}: {m:?}\n{source}"))
}

fn refused(source: &str, game: Game) -> String {
    compile(source, "x.gsc", game, &|_| None).unwrap_err()[0].said.clone()
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |number, byte| number << 8 | u64::from(*byte))
}

fn code(made: &Compiled, game: Game, op: &str) -> Vec<Vec<u8>> {
    let assembly = Context::new(game).assembly(made).unwrap();
    let every = assembly.routines.iter().flat_map(|routine| &routine.instructions);

    every
        .filter(|instruction| instruction.name == op)
        .map(|instruction| {
            let at = instruction.offset as usize;

            made.bytecode[at + 1..at + instruction.size as usize].to_vec()
        })
        .collect()
}

fn files(made: &Compiled) -> Vec<u64> {
    let bytes = &made.bytecode;
    let table = number(&bytes[0x40..0x44]) as usize;
    let count = number(&bytes[0x18..0x1a]) as usize;
    let mut files: Vec<u64> = (0..count).map(|n| number(&bytes[table + 40 * n + 16..][..8])).collect();

    files.retain(|&file| file != 0);
    files.sort_unstable();
    files.dedup();

    files
}

fn tables(made: &Compiled, game: Game) -> Vec<Vec<(u64, u8)>> {
    let rows = |table: Vec<u8>| table[2..].chunks(12).map(|row| (number(&row[..8]), row[11])).collect();

    code(made, game, "IW_EndSwitch").into_iter().map(rows).collect()
}

fn back(context: &Context, made: &Compiled, name: &str) -> String {
    let text = context.decompile(made).unwrap();
    let game = context.game();
    assert_eq!(self::made(&text, name, game).bytecode, made.bytecode, "{game:?}\n{text}");

    text
}

fn again(made: &Compiled, name: &str, game: Game) -> String {
    back(&Context::new(game), made, name);

    back(&knowing(game, NAMES), made, name)
}

fn cased(cases: &str) -> String {
    format!("f( a )\n{{\n    switch ( a )\n    {{\n{cases}    }}\n\n    return 0;\n}}\n")
}

#[test]
fn a_thread_call_has_its_count_behind_its_place() {
    let source = "f()\n{\n    thread g( 1, 2 );\n    self thread g( 1 );\n    childthread g( 1, 2, 3 );\n    self childthread g();\n    g( 1 );\n    self g( 1 );\n}\n\ng( a, b, c )\n{\n}\n";
    for game in BOTH {
        let made = made(source, "x.gsc", game);
        for (op, count) in [
            ("ScriptThreadCall", 2),
            ("ScriptMethodThreadCall", 1),
            ("ScriptThreadCallEndOn", 3),
            ("ScriptMethodThreadCallEndOn", 0),
        ] {
            assert_eq!(code(&made, game, op), [[0, 1, 2, 3, count]], "{game:?} {op}");
        }

        for op in ["ScriptFunctionCall", "ScriptMethodCall"] {
            assert_eq!(code(&made, game, op), [[0, 1, 2, 3]], "{game:?} {op}");
        }

        let text = again(&made, "x.gsc", game);
        for call in ["    thread g( 1, 2 );", "    self childthread g();"] {
            assert!(text.contains(call), "{game:?}\n{text}");
        }
    }
}

#[test]
fn a_thread_call_with_its_count_before_its_place_still_reads() {
    let source = "f()\n{\n    thread g( 1, 2 );\n    self childthread g();\n}\n\ng( a, b, c )\n{\n}\n";
    for game in BOTH {
        let mut made = made(source, "x.gsc", game);
        let text = decompile(&made, game).unwrap();
        let assembly = Context::new(game).assembly(&made).unwrap();
        for thread in assembly.routines.iter().flat_map(|routine| &routine.instructions) {
            if thread.name.contains("ThreadCall") {
                let at = thread.offset as usize + 1;
                made.bytecode[at..at + 5].rotate_right(1);
            }
        }

        assert_eq!(code(&made, game, "ScriptThreadCall"), [[2, 0, 1, 2, 3]]);
        assert_eq!(decompile(&made, game).unwrap(), text);
    }
}

#[test]
fn a_call_by_path_finds_the_script_by_its_name() {
    let (bare, spaced) = ("f()\n{\n}\n", "#namespace s;\n\nf()\n{\n}\n");
    let other = "#file scripts\\other;\n\n#namespace s;\n\nf()\n{\n}\n";
    for game in BOTH {
        let field = |name: &str| hash_in(game, "field", name).unwrap();
        let path = |name: &str| hash_in(game, "path", name).unwrap();
        let known = format!("script_{:x}.gsc", path("scripts\\common\\callbacks.gsc"));

        for (source, name, want) in [
            (spaced, "scripts/mymod.gsc", field("scripts\\mymod")),
            (spaced, "scripts\\MyMod.GSC", field("scripts\\mymod")),
            (spaced, "scripts/mymod.csc", field("scripts\\mymod")),
            (spaced, "scripts/mymod", field("scripts\\mymod")),
            (bare, "scripts/mymod.gsc", field("scripts\\mymod")),
            (other, "scripts/mymod.gsc", field("scripts\\other")),
            (spaced, &known, field("s")),
            (spaced, "script_123456789abc.gsc", field("s")),
            (spaced, "", field("s")),
        ] {
            assert_eq!(files(&made(source, name, game)), [want], "{game:?} {name:?}\n{source}");
        }

        let context = knowing(game, NAMES);
        let learned = context.compile(spaced, &known, &Options::default(), &|_| Include::Missing);
        assert_eq!(files(&learned.unwrap()), [field("scripts\\common\\callbacks")], "{game:?}");

        assert_eq!(files(&made(bare, "", game)), []);
        assert_eq!(files(&made(bare, "script_123456789abc.gsc", game)), []);

        let called = made("f()\n{\n    scripts\\mymod::g();\n}\n", "x.gsc", game);
        let import = number(&called.bytecode[0x4c..0x50]) as usize;
        assert_eq!(number(&called.bytecode[import + 8..][..8]), field("scripts\\mymod"));
        assert_eq!(called.bytecode[import + 19] & 0x20, 0x20);
    }

    for game in [Game::Bo6, Game::Bo6V1, Game::Bo7, Game::Mw4, Game::Mw4_1b, Game::Mw4_1a] {
        assert_eq!(files(&made(bare, "scripts/mymod.gsc", game)), []);
    }
}

#[test]
fn a_learned_stand_in_is_no_path_and_hides_none() {
    let source = "#namespace s;\n\nf()\n{\n}\n";
    let stem = "scripts\\common\\callbacks";
    let path = format!("{stem}.gsc");
    for game in BOTH {
        let field = |name: &str| hash_in(game, "field", name).unwrap();
        let name = format!("script_{:x}.gsc", hash_in(game, "path", &path).unwrap());
        let file = |context: &Context| {
            let made = context.compile(source, &name, &Options::default(), &|_| Include::Missing);

            files(&made.unwrap())
        };

        let mut context = Context::new(game);
        context.learn([&name]);
        assert_eq!(file(&context), [field("s")], "{game:?}");

        context.learn([&path]);
        assert_eq!(file(&context), [field(stem)], "{game:?}");

        let mut context = Context::new(game);
        context.learn([&name, &path]);
        assert_eq!(file(&context), [field(stem)], "{game:?}");
    }
}

#[test]
fn a_decompile_keeps_the_script_s_file_under_any_name() {
    let bare = "f()\n{\n}\n";
    let spaced = "#namespace s;\n\nf()\n{\n}\n";
    let own = "#file scripts\\common\\callbacks;\n\nf()\n{\n}\n";
    let path = "#file scripts\\common\\callbacks;\n\n#namespace namespace_7f0bcee5d45a1dea;\n\nf()\n{\n}\n\n#namespace s;\n\ng()\n{\n}\n";
    let nought = "#namespace namespace_0;\n\nf()\n{\n}\n\n#namespace s;\n\ng()\n{\n}\n";
    let two = "#file scripts\\a;\n\n#namespace s;\n\nf()\n{\n}\n\n#file scripts\\b;\n\ng()\n{\n}\n";
    for game in BOTH {
        let mymod = format!("#file namespace_{:x};", hash_in(game, "field", "scripts\\mymod").unwrap());
        let known = "#file scripts\\common\\callbacks;";
        for (source, name, file, count) in [
            (spaced, "scripts/common/callbacks.gsc", known, 1),
            (spaced, "scripts/mymod.gsc", &mymod, 1),
            (bare, "scripts/mymod.gsc", &mymod, 1),
            (bare, "scripts/common/callbacks.gsc", known, 1),
            (own, "scripts/mymod.gsc", known, 1),
            (path, "scripts/mymod.gsc", known, 1),
            (nought, "scripts/mymod.gsc", &mymod, 1),
            (two, "scripts/mymod.gsc", "#file namespace_", 2),
        ] {
            let first = made(source, name, game);
            let text = back(&knowing(game, NAMES), &first, name);
            assert!(text.contains(file), "{game:?}: no {file:?} in\n{text}");
            assert_eq!(text.matches("#file ").count(), count, "{game:?}\n{text}");

            let moved = made(&text, "scripts/moved.gsc", game);
            assert_eq!(files(&first).len(), count);
            assert_eq!(files(&moved), files(&first), "{game:?}\n{text}");
        }
    }
}

#[test]
fn a_script_without_functions_keeps_its_file_too() {
    let source = "#file scripts\\common\\callbacks;\n";
    let first = made(source, "scripts/mymod.gsc", Game::Jup);
    let context = knowing(Game::Jup, NAMES);
    assert!(back(&context, &first, "scripts/mymod.gsc").contains(source));
}

#[test]
fn a_script_whose_file_is_its_namespace_takes_its_name_s() {
    for game in BOTH {
        let old = made("#namespace s;\n\nf()\n{\n}\n\n#namespace z;\n\ng()\n{\n}\n", "", game);
        assert_eq!(files(&old), [hash_in(game, "field", "s").unwrap()]);

        let text = again(&old, "", game);
        assert!(!text.contains("#file"), "{game:?}\n{text}");

        let named = made(&text, "scripts/mymod.gsc", game);
        assert_eq!(files(&named), [hash_in(game, "field", "scripts\\mymod").unwrap()], "{game:?}");
    }
}

#[test]
fn a_hash_keeps_its_top_bit() {
    let source = format!(
        "f()\n{{\n    a = #\"all\";\n    b = #\"hash_{:x}\";\n    return a == b;\n}}\n",
        ALL_HASH + 1
    );
    for game in ALL {
        let made = made(&source, "x.gsc", game);
        let hashes: Vec<u64> = code(&made, game, "GetHash").iter().map(|hash| number(hash)).collect();
        assert!(hashes.ends_with(&[ALL_HASH, ALL_HASH + 1]), "{game:?} {hashes:x?}");

        let text = again(&made, "x.gsc", game);
        for hash in ["= #\"all\";".to_string(), format!("= #\"hash_{:x}\";", ALL_HASH + 1)] {
            assert!(text.contains(&hash), "{game:?}: no {hash:?} in\n{text}");
        }

        let context = knowing(game, NAMES);
        assert_eq!(context.id(Kind::Hash, "all"), Some(ALL_HASH), "{game:?}");
        assert_eq!(context.name(Kind::Hash, ALL_HASH), Some("all"), "{game:?}");
        assert_eq!(Context::new(game).name(Kind::Hash, ALL_HASH), None, "{game:?}");
    }
}

#[test]
fn a_hash_without_its_top_bit_still_reads_as_its_name() {
    for game in BOTH {
        let context = knowing(game, NAMES);
        let mut old = made("f()\n{\n    return #\"all\";\n}\n", "x.gsc", game);
        let text = context.decompile(&old).unwrap();
        let at = old.bytecode.windows(8).position(|held| held == ALL_HASH.to_le_bytes()).unwrap();
        old.bytecode[at + 7] &= 0x7f;

        assert_eq!(code(&old, game, "GetHash"), [(ALL_HASH & !(1 << 63)).to_le_bytes()]);
        assert_eq!(context.decompile(&old).unwrap(), text);
        assert!(text.contains("return #\"all\";"), "{text}");
    }
}

#[test]
fn the_other_hashes_are_masked_or_not_as_the_game_has_them() {
    for game in BOTH {
        let made = made("f()\n{\n    a = @\"mapname\";\n    b = %\"white\";\n}\n", "x.gsc", game);
        let held = |op: &str| number(&code(&made, game, op)[0]);
        assert_eq!(held("IW_GetDVarHash"), 0xf644_e90e_b9a0_08cf);
        assert_eq!(held("IW_GetResourceHash"), 0xeda4_bd37_d90d_db77 & !(1 << 63));
    }
}

#[test]
fn a_case_of_an_unknown_text_makes_the_game_s_own_table() {
    let cases = format!(
        "        case #text\"_a\":\n            return 1;\n        case \"axis\":\n        case #text\"hash_{UNKNOWN:x}\":\n            a = 2;\n            break;\n        default:\n            return 3;\n        case -1:\n        case 7:\n            return 4;\n        case #\"all\":\n            a = 5;\n            break;\n"
    );

    let text = |game, text: &str| Context::new(game).id(Kind::Text, text).unwrap();
    for game in ALL {
        let made = made(&cased(&cases), "x.gsc", game);
        assert_eq!(text(game, "_a"), 0xfac2_c5f6_bddd_49bd);
        assert_ne!(text(game, "_a"), text(game, "_A"));

        let mut rows = vec![
            (text(game, "_a"), 2),
            (text(game, "axis"), 2),
            (UNKNOWN, 2),
            (u64::MAX, 1),
            (7, 1),
            (ALL_HASH, 4),
        ];

        rows.sort_unstable();
        rows.push((DEFAULT, 0));
        assert_eq!(tables(&made, game), [rows], "{game:?}");

        let switch = &code(&made, game, "IW_Switch")[0];
        let assembly = Context::new(game).assembly(&made).unwrap();
        let every: Vec<_> = assembly.routines.iter().flat_map(|routine| &routine.instructions).collect();
        let at = |name: &str| every.iter().find(|found| found.name == name).unwrap().offset as u64;
        assert_eq!(at("IW_Switch") + 5 + number(switch), at("IW_EndSwitch") + 1, "{game:?}");

        let text = again(&made, "x.gsc", game);
        for case in [
            "case -1:",
            "case 7:",
            "case \"_a\":",
            "case \"axis\":",
            "case #\"all\":",
            &format!("case #text\"hash_{UNKNOWN:x}\":"),
            "default:",
        ] {
            assert!(text.contains(case), "{game:?}: no {case:?} in\n{text}");
        }
    }
}

#[test]
fn a_number_of_a_table_has_all_its_bits() {
    let numbers = [
        0,
        5,
        -1,
        -300,
        0x7fff_ffff,
        0x8000_0000,
        0xffff_ffff,
        5_000_000_000,
        -5_000_000_000,
        i64::MAX,
    ];

    let cases: String = numbers.iter().map(|number| format!("        case {number}:\n")).collect();
    let source = cased(&format!("        case #text\"hash_{UNKNOWN:x}\":\n{cases}            return 1;\n"));
    for game in ALL {
        let made = made(&source, "x.gsc", game);
        let mut rows: Vec<(u64, u8)> = numbers.iter().map(|&number| (number as u64, 1)).chain([(UNKNOWN, 2)]).collect();
        rows.sort_unstable();
        assert_eq!(tables(&made, game), [rows], "{game:?}");

        let text = again(&made, "x.gsc", game);
        for number in numbers {
            assert!(text.contains(&format!("case {number}:")), "{game:?}: no {number} in\n{text}");
        }
    }
}

#[test]
fn an_asset_s_row_has_no_top_bit() {
    let source = cased(&format!(
        "        case #text\"hash_{UNKNOWN:x}\":\n        case %\"hash_eda4bd37d90ddb77\":\n        case #\"hash_eda4bd37d90ddb77\":\n            return 1;\n"
    ));

    for game in ALL {
        let rows = tables(&made(&source, "x.gsc", game), game);
        assert!(rows[0].contains(&(0x6da4_bd37_d90d_db77, 6)), "{game:?} {rows:x?}");
        assert!(rows[0].contains(&(0xeda4_bd37_d90d_db77, 4)), "{game:?} {rows:x?}");
    }
}

#[test]
fn a_tag_s_row_has_32_bits() {
    let source = cased("        case #text\"axis\":\n        case t\"hash_ffffffff12345678\":\n            return 1;\n");
    for game in ALL {
        let rows = tables(&made(&source, "x.gsc", game), game);
        assert!(rows[0].contains(&(0x1234_5678, 5)), "{game:?} {rows:x?}");
    }
}

#[test]
fn a_table_comes_back_the_same_however_its_last_case_ends() {
    let first = format!("        case #text\"hash_{UNKNOWN:x}\":\n            a = 1;\n            break;\n        default:\n");
    for game in ALL {
        for (last, ends) in [("a = 2;\n            break;", true), ("return 2;", true), ("a = 2;", false)] {
            let first = made(&cased(&format!("{first}            {last}\n")), "x.gsc", game);
            let text = decompile(&first, game).unwrap();
            let second = made(&text, "x.gsc", game);
            assert_eq!(first.bytecode == second.bytecode, ends, "{game:?} {last}\n{text}");

            again(&second, "x.gsc", game);
        }
    }
}

#[test]
fn a_switch_of_known_texts_compares_them() {
    let source = cased("        case \"axis\":\n            return 1;\n        case #\"all\":\n            return 2;\n");
    for game in ALL {
        let made = made(&source, "x.gsc", game);
        assert_eq!(tables(&made, game), [] as [Vec<_>; 0], "{game:?}");

        let text = again(&made, "x.gsc", game);
        assert!(
            text.contains("case \"axis\":") && text.contains("case #\"all\":"),
            "{game:?}\n{text}"
        );
    }
}

#[test]
fn a_case_of_nought_alone_is_no_default() {
    let zero = "        case #text\"hash_0\":\n            return 1;\n";
    for game in ALL {
        let mut made = made(&cased(zero), "x.gsc", game);
        let context = Context::new(game);
        let assembly = context.assembly(&made).unwrap();
        let mut every = assembly.routines.iter().flat_map(|routine| &routine.instructions);
        let table = every.find(|found| found.name == "IW_EndSwitch").unwrap().offset as usize;
        assert_eq!(made.bytecode[table + 14], 2);

        made.bytecode[table + 14] = 1;

        let text = context.decompile(&made).unwrap();
        assert!(text.contains("case 0:") && !text.contains("default"), "{game:?}\n{text}");

        made.bytecode[table + 14] = 0;

        let text = context.decompile(&made).unwrap();
        assert!(!text.contains("case ") && text.contains("default:"), "{game:?}\n{text}");
    }
}

#[test]
fn a_text_s_hash_is_for_a_case_among_constants() {
    for game in ALL {
        let said = refused("f()\n{\n    return #text\"axis\";\n}\n", game);
        assert_eq!(said, "#text\"axis\" is only for a case", "{game:?}");

        let beside = |case: &str| {
            cased(&format!(
                "        case #text\"axis\":\n            return 1;\n        case {case}:\n            return 2;\n"
            ))
        };
        for case in ["( 0, 0, 1 )", "a", "\"\u{e9}\""] {
            let said = refused(&beside(case), game);
            let want = "a case beside a #text has to be an ascii text, a hash or a number";
            assert_eq!(said, want, "{game:?} {case}");
        }

        let twice = cased("        case #text\"axis\":\n        default:\n        default:\n            return 1;\n");
        assert_eq!(refused(&twice, game), "a switch can't have more than one default block");
    }
}

#[test]
fn a_constexpr_of_a_text_s_hash_makes_a_table() {
    let cases = |text: &str| {
        cased(&format!(
            "        case {text}:\n            return 1;\n        case 2:\n            return 2;\n"
        ))
    };
    let named = format!("#constexpr AXIS = #text\"axis\";\n#constexpr SIDE = AXIS;\n\n{}", cases("SIDE"));
    for game in ALL {
        let made = made(&named, "x.gsc", game);
        assert_eq!(
            made.bytecode,
            self::made(&cases("#text\"axis\""), "x.gsc", game).bytecode,
            "{game:?}"
        );
        assert_eq!(tables(&made, game)[0].len(), 2, "{game:?}");
    }
}

#[test]
fn each_type_of_a_case_comes_back() {
    let cases = format!(
        "        case #text\"hash_{UNKNOWN:x}\":\n        case #\"all\":\n        case t\"tag_origin\":\n        case %\"white\":\n        case @\"scr_br_gametype\":\n        case 5:\n            return 1;\n"
    );

    for game in ALL {
        let made = made(&cased(&cases), "x.gsc", game);
        let mut kinds: Vec<u8> = tables(&made, game)[0].iter().map(|(_, kind)| *kind).collect();
        kinds.sort_unstable();
        assert_eq!(kinds, [1, 2, 4, 5, 6, 7], "{game:?}");

        again(&made, "x.gsc", game);
    }
}

#[test]
fn a_text_in_the_file_that_a_case_can_t_have_stays_a_hash() {
    for game in BOTH {
        let mut made = made(
            &cased("        case #text\"hash_1234567890abcdef\":\n            return \"zz\";\n"),
            "x.gsc",
            game,
        );

        let text = made.bytecode.windows(3).position(|held| held == b"zz\0").unwrap();
        let case = made
            .bytecode
            .windows(8)
            .position(|held| number(held) == 0x1234_5678_90ab_cdef)
            .unwrap();
        let hash = "\u{e9}".bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_0193)
        });
        made.bytecode[text..text + 2].copy_from_slice("\u{e9}".as_bytes());
        made.bytecode[case..case + 8].copy_from_slice(&hash.to_le_bytes());

        let said = decompile(&made, game).unwrap();
        assert!(said.contains(&format!("case #text\"hash_{hash:x}\":")), "{game:?}\n{said}");
    }
}

#[test]
fn a_text_that_looks_like_another_stand_in_is_a_text() {
    for game in ALL {
        let context = Context::new(game);
        for text in ["", "event_ace", "var_1", "hash_", "hash_xyz", "Hash_12"] {
            let quoted = format!("        case #text\"hash_{UNKNOWN:x}\":\n        case \"{text}\":\n            return 1;\n");
            let hashed = quoted.replace("case \"", "case #text\"");
            let first = made(&cased(&quoted), "x.gsc", game);
            assert_eq!(first.bytecode, made(&cased(&hashed), "x.gsc", game).bytecode, "{game:?} {text:?}");

            let hash = context.id(Kind::Text, text);
            assert_eq!(hash.is_none(), text.is_empty(), "{game:?} {text:?}");

            let empty = 0xcbf2_9ce4_8422_2325;
            assert!(tables(&first, game)[0].contains(&(hash.unwrap_or(empty), 2)), "{game:?} {text:?}");
        }

        assert_eq!(context.id(Kind::Text, "hash_12"), Some(0x12));

        let mut context = context;
        context.learn(["hash_12"]);
        let stand_in = made(&cased("        case #text\"hash_12\":\n            return 1;\n"), "x.gsc", game);
        assert!(context.decompile(&stand_in).unwrap().contains("case #text\"hash_12\":"), "{game:?}");
    }
}

#[test]
fn a_text_is_learned_as_it_is_written() {
    let source = cased("        case #text\"Zz_Mymod\":\n            return 1;\n");
    for game in ALL {
        let mut context = Context::new(game);
        let made = made(&source, "x.gsc", game);
        let hash = context.id(Kind::Text, "Zz_Mymod").unwrap();
        let unknown = format!("case #text\"hash_{hash:x}\":");
        assert!(context.decompile(&made).unwrap().contains(&unknown));

        for (name, reads) in [("zz_mymod", &*unknown), ("Zz_Mymod", "case \"Zz_Mymod\":")] {
            context.learn([name]);

            let text = context.decompile(&made).unwrap();
            assert!(text.contains(reads), "{game:?}: no {reads:?} in\n{text}");
        }
    }
}

#[test]
fn a_text_of_the_checksum_s_first_digits_stays_what_it_is() {
    let source = "f( a )\n{\n    /#\n        a = \"0\";\n    #/\n\n    return a + \"0\" + \"00\";\n}\n";
    for game in ALL {
        for build in [Build::Dev, Build::Prod] {
            let made = compile_build(source, "x.gsc", game, build, &|_| None).unwrap();
            let text = knowing(game, NAMES).decompile(&made).unwrap();
            assert!(text.contains("return a + \"0\" + \"00\";"), "{game:?}\n{text}");

            if game == Game::Jup {
                let digits = (number(&made.bytecode[0x28..0x2c]) as i32).to_string() + "\0";
                assert!(made.bytecode.windows(digits.len()).any(|held| held == digits.as_bytes()));
            }
        }

        let two = "f()\n{\n    return \"0\" + \"b\" + \"c\";\n}\n\ng()\n{\n    return \"c\" + \"z\";\n}\n";
        again(&made(two, "x.gsc", game), "x.gsc", game);
    }
}

fn code_of(text: &str) -> Vec<&str> {
    text.lines().filter(|line| !line.starts_with("//")).collect()
}

#[test]
fn a_decompile_compiles_as_a_release_build_too() {
    let nested = "f( a )\n{\n    /#\n        /#\n            iprintln( a );\n        #/\n\n        while ( a > 0 )\n        {\n            if ( a == 2 )\n            {\n                /#\n                    a = 0;\n                    iprintln( a );\n                #/\n            }\n\n            a--;\n\n            /#\n                iprintln( a );\n            #/\n        }\n\n        /#\n            a = 1;\n        #/\n    #/\n\n    return a;\n}\n";
    let hidden = "f( a )\n{\n    /#\n        b = 1;\n        c = 1;\n        d = 1;\n    #/\n\n    c = 2;\n\n    /#\n        d = d + b;\n    #/\n\n    return a + b + c;\n}\n";
    let each = "f( a )\n{\n    /#\n        foreach ( k, v in a )\n        {\n            iprintln( k );\n        }\n    #/\n\n    return a + k + v;\n}\n";
    for game in ALL {
        let context = knowing(game, NAMES);
        let starts = |names: &[&str]| -> String { names.iter().map(|name| format!("    {name} = undefined;\n")).collect() };
        for (source, blocks, unset) in [
            (nested, 1, starts(&[])),
            (hidden, 2, starts(&["b"])),
            (each, 1, starts(&["k", "v"])),
        ] {
            let text = context.decompile(&made(source, "x.gsc", game)).unwrap();
            assert_eq!(text.matches("/#").count(), blocks, "{game:?}\n{text}");
            assert_eq!(text.matches("= undefined;").count(), unset.lines().count(), "{game:?}\n{text}");
            assert!(text.contains(&format!("{{\n{unset}")), "{game:?}\n{text}");

            let release = compile_build(&text, "x.gsc", game, Build::Prod, &|_| None);
            assert!(release.is_ok(), "{game:?} {release:?}\n{text}");

            let second = context.decompile(&made(&text, "x.gsc", game)).unwrap();
            assert_eq!(code_of(&second), code_of(&text), "{game:?}");
        }
    }
}

#[test]
fn a_label_beside_a_developer_block_stands_outside_of_it() {
    let past = "f( a )\n{\n    foreach ( b in a )\n    {\n        foreach ( c in b )\n        {\n            if ( c == 7 )\n            {\n                goto out;\n            }\n        }\n\n        /#\n            if ( b )\n            {\n                iprintln( b );\n            }\n        #/\n\nout:\n        iprintln( \"x\" );\n    }\n}\n";
    let before = "f( a )\n{\n    foreach ( b in a )\n    {\n        foreach ( c in b )\n        {\n            if ( c == 7 )\n            {\n                goto out;\n            }\n        }\n\n        iprintln( \"x\" );\nout:\n        {}\n\n        /#\n            iprintln( b );\n        #/\n    }\n}\n";
    for game in ALL {
        for source in [past, before] {
            let text = again(&made(source, "x.gsc", game), "x.gsc", game);
            let release = compile_build(&text, "x.gsc", game, Build::Prod, &|_| None);
            assert!(release.is_ok(), "{game:?} {release:?}\n{text}");
        }
    }
}

#[test]
fn a_switch_does_not_end_inside_an_if_that_a_loop_goes_on_behind() {
    let source = "f( a, p )\n{\n    foreach ( x in a )\n    {\n        switch ( p )\n        {\n            case 0:\n                return a;\n            case 1:\n                return x;\n        }\n\n        if ( p == 1 )\n        {\n            switch ( a )\n            {\n                case 0:\n                    iprintln( x );\n                    break;\n                case 1:\n                    p = 2;\n                    break;\n            }\n\n            a = 2;\n        }\n    }\n}\n";
    for game in ALL {
        again(&made(source, "x.gsc", game), "x.gsc", game);
    }
}
