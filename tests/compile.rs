mod corpora;
mod spoilt;

use std::time::{Duration, Instant};

use cinnabar::{Build, Compiled, Context, Game, check, check_with, compile, compile_build, decompile, disassemble};
use corpora::{Row, rows, sum};
use spoilt::{Random, never_panics};

const IW: [Game; 4] = [Game::Iw8, Game::Iw8_120, Game::Iw9, Game::S4];

fn read(file: &str) -> Option<String> {
    corpora::read("corpus", file)
}

fn build(source: &str, game: Game) -> Compiled {
    match compile(source, "t.gsc", game, &read) {
        Ok(c) => c,
        Err(m) => panic!("{game:?}: {m:?}"),
    }
}

#[test]
fn bytes_match_gsc_tool() {
    let golden = rows("golden.txt");
    for Row {
        file,
        game,
        kind,
        build,
        rest,
    } in &golden
    {
        let wants: Vec<&str> = rest.split(' ').collect();
        let source = read(file).unwrap();
        let out = match compile_build(&source, file, *game, *build, &read) {
            Ok(c) => c,
            Err(m) => panic!("{file} {game:?} {kind}: {m:?}"),
        };

        for (i, (name, bytes)) in [("bytecode", &out.bytecode), ("stack", &out.stack), ("devmap", &out.devmap)]
            .iter()
            .enumerate()
        {
            let want = format!("{} {}", wants[2 * i], wants[1 + 2 * i]);
            assert_eq!(sum(bytes), want, "{file} {game:?} {kind} {name}");
        }
    }

    assert_eq!(golden.len(), 128);
}

fn read_older(file: &str) -> Option<String> {
    corpora::read("older", file).or_else(|| read(file))
}

#[test]
fn older_games_match_gsc_tool_main() {
    let golden = rows("golden_older.txt");
    let mut wrong = Vec::new();
    for Row {
        file,
        game,
        kind,
        build,
        rest,
    } in &golden
    {
        let source = read_older(file).unwrap();
        let head = format!("{file} {} {kind}", game.name());
        match (rest.strip_prefix("fail "), compile_build(&source, file, *game, *build, &read_older)) {
            (Some(fail), Err(mistakes)) => {
                let bits: Vec<&str> = fail.splitn(3, ' ').collect();
                let (at, said) = ((bits[0].parse::<usize>().unwrap(), bits[1].parse::<usize>().unwrap()), bits[2]);
                let got = &mistakes[0];
                let placed = at == (0, 0) || at == (got.line, got.col);
                if !placed || got.said != said {
                    wrong.push(format!(
                        "{head}: wants {}:{} {said}, said {}:{} {}",
                        at.0, at.1, got.line, got.col, got.said
                    ));
                }
            }
            (Some(fail), Ok(_)) => wrong.push(format!("{head}: wants fail {fail}, compiled")),
            (None, Err(mistakes)) => wrong.push(format!("{head}: compiles in gsc-tool, said {:?}", mistakes[0])),
            (None, Ok(out)) => {
                let got = [&out.bytecode, &out.stack, &out.devmap].map(|bytes| sum(bytes)).join(" ");
                if got != *rest {
                    wrong.push(format!("{head}: wants {rest}, got {got}"));
                }
            }
        }
    }

    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        golden.len(),
        wrong.join("\n")
    );

    assert_eq!(golden.len(), 294);
}

const SCRIPT: &str = r#"
#include scripts\mp\helper;

main()
{
    level.round = 0;
    level thread watch_players();
    setup(1, "ffa");
    total = helper_one(2);
    players = getentarray("player", "classname");
    foreach (player in players)
    {
        player thread on_spawn(total);
    }
    /#
    iprintln("developer");
    #/
}

setup(count, mode)
{
    switch (mode)
    {
    case "ffa":
        level.teams = 0;
        break;
    case "tdm":
        level.teams = 2;
        break;
    default:
        level.teams = count;
        break;
    }
    origin = (0, 0, 64);
    angles = (count, 0, 0);
    level.spawns = [origin, angles];
}

watch_players()
{
    level endon("game_ended");
    for (;;)
    {
        level waittill("connected", player);
        level.round++;
        level notify("player_joined", player, level.round);
        wait 0.05;
    }
}

on_spawn(total)
{
    self endon("disconnect");
    self waittill("spawned_player");
    if (isdefined(self.score) && !istrue(self.hidden))
        self setorigin(level.spawns[0]);
    self iprintln(total);
}
"#;

fn ops(listing: &str) -> Vec<&str> {
    listing
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("OP_"))
        .map(|l| l.split(' ').next().unwrap_or(""))
        .collect()
}

#[test]
fn each_game_gets_its_own_opcodes() {
    for game in IW {
        let out = build(SCRIPT, game);
        let listing = disassemble(&out, game);
        let seen = ops(&listing);
        for want in [
            "OP_FormalParams",
            "OP_endon",
            "OP_waittill",
            "OP_notify",
            "OP_switch",
            "OP_endswitch",
            "OP_GetVector",
            "OP_IsDefined",
            "OP_IsTrue",
            "OP_BoolNotAfterAnd",
            "OP_jumpback",
        ] {
            assert!(seen.contains(&want), "{game:?} lacks {want}\n{listing}");
        }

        match game {
            Game::Iw9 => {
                assert!(seen.contains(&"OP_ScriptFarFunctionCall"));
                assert!(seen.contains(&"OP_ScriptFarMethodThreadCall"));
                assert!(seen.contains(&"OP_CallBuiltin"));
                assert!(!seen.contains(&"OP_ScriptLocalFunctionCall"));
                assert!(!seen.contains(&"OP_CallBuiltin1"));
            }
            _ => {
                assert!(seen.contains(&"OP_ScriptLocalFunctionCall"));
                assert!(seen.contains(&"OP_ScriptLocalMethodThreadCall"));
                assert!(seen.contains(&"OP_ScriptFarFunctionCall"));
                assert!(seen.contains(&"OP_CallBuiltin2"));
                assert!(seen.contains(&"OP_CallBuiltinMethod1"));
                assert!(listing.contains("getfirstarraykey"));
                assert!(listing.contains("sub:watch_players"));
            }
        }
    }
}

fn table(out: &Compiled, game: Game) -> (usize, Vec<Vec<u8>>) {
    let listed = Context::new(game).assembly(out).unwrap();
    let ends = |i: &&cinnabar::Instruction| i.name == "OP_endswitch";
    let end = listed.routines.iter().flat_map(|r| &r.instructions).find(ends).unwrap();
    let from = end.offset as usize + 3;
    let cases = &out.bytecode[from..(end.offset + end.size) as usize];
    let width = if game == Game::Iw9 { 8 } else { 7 };

    (from, cases.chunks(width).map(<[u8]>::to_vec).collect())
}

#[test]
fn a_macro_spells_its_argument_as_it_is_written() {
    let source = "#define SPELL( x ) #x\nmain( a )\n{\n    b = SPELL( { a[1] } );\n    b = SPELL( \"it\" );\n}\n";
    for game in [Game::Iw8, Game::Iw8_120, Game::S4, Game::Iw7, Game::H1] {
        let made = compile(source, "t.gsc", game, &|_| None).unwrap();
        let listing = disassemble(&made, game);
        let it = if matches!(game, Game::Iw7 | Game::H1) {
            r#""\"it\"""#
        } else {
            r#""it""#
        };

        assert!(listing.contains(r#""{ a[1] }""#) && listing.contains(it), "{game:?}\n{listing}");
    }
}

#[test]
fn a_new_array_is_made_two_deep() {
    for game in IW.into_iter().chain([Game::Iw5, Game::Iw7, Game::H2]) {
        let source = "main()\n{\n    a[\"x\"][\"y\"] = 1;\n    b[0][1][2]++;\n}\n";
        let out = compile(source, "t.gsc", game, &read).unwrap_or_else(|m| panic!("{game:?}: {m:?}"));
        let listing = disassemble(&out, game);
        let ops: Vec<&str> = listing.lines().filter_map(|l| l.split_whitespace().next()).collect();
        let made = ops.iter().position(|op| op.ends_with("EvalNewLocalArrayRefCached0")).unwrap();
        let next: Vec<&str> = ops[made + 1..made + 3].iter().map(|op| op.trim_start_matches("OP_")).collect();
        assert_eq!(next, ["EvalArrayRef", "SetVariableField"], "{game:?}\n{listing}");
    }

    let said = &check("main()\n{\n    a[0]++;\n}\n", "t.gsc", Game::Iw8)[0].said;
    assert!(said.contains("created but not set"), "{said}");
}

#[test]
fn a_vanguard_script_calls_bbprint() {
    let listing = disassemble(&build("main()\n{\n    bbPrint( \"a\", \"b\" );\n}\n", Game::S4), Game::S4);
    assert!(listing.contains("OP_CallBuiltin2 bbprint"), "{listing}");
}

#[test]
fn an_animation_has_an_at_in_its_name() {
    let source = "#using_animtree( \"generic_human\" );\n\nmain( a )\n{\n    a = %walk_6@2;\n    a = a %a;\n}\n";
    for game in IW.into_iter().chain([Game::Iw5, Game::H1]) {
        let out = build(source, game);
        assert!(disassemble(&out, game).contains("walk_6@2"), "{game:?}");

        let again = build(&decompile(&out, game).unwrap(), game);
        assert_eq!(again.bytecode, out.bytecode, "{game:?}");
        assert_eq!(again.stack, out.stack, "{game:?}");
    }

    assert_eq!(check("main()\n{\n    a@b = 1;\n}\n", "t.gsc", Game::Iw8)[0].said, "bad token: '@'");
}

#[test]
fn an_iw9_switch_jumps_back_by_24_bits() {
    let source = "main(p)\n{\n    switch (p)\n    {\n    case -1:\n        break;\n    case \"a\":\n        break;\n    default:\n        p = 1;\n    }\n}\n";
    let (_, cases) = table(&build(source, Game::Iw9), Game::Iw9);
    let heads: Vec<(&[u8], &[u8])> = cases.iter().map(|c| (&c[..4], &c[6..])).collect();
    let want: [(&[u8], &[u8]); 3] = [(&[0xFF; 4], &[0xFF, 1]), (&[0; 4], &[0xFF, 2]), (&[0; 4], &[0xFF, 0])];
    assert_eq!(heads, want);

    let long = "        p = 70000;\n".repeat(20000);
    let far = format!("main(p)\n{{\n    switch (p)\n    {{\n    case 1:\n        break;\n    default:\n{long}    }}\n}}\n");
    let out = build(&far, Game::Iw9);
    let (from, cases) = table(&out, Game::Iw9);
    assert!(from > 0x10000);

    let back = i32::from_le_bytes([0, cases[0][4], cases[0][5], cases[0][6]]) >> 8;
    let listed = Context::new(Game::Iw9).assembly(&out).unwrap();
    let first = listed.routines[0].instructions.iter().find(|i| i.name == "OP_jump").unwrap();
    assert_eq!(from as i32 + 4 + back, first.offset as i32);
}

#[test]
fn a_negative_case_is_the_word_the_game_looks_for() {
    let source = "main(p)\n{\n    switch (p)\n    {\n    case -1:\n        break;\n    }\n}\n";
    let games = Game::ALL.into_iter().filter(|g| !g.acts() && *g != Game::Iw9);
    for game in games {
        let out = build(source, game);
        let (_, cases) = table(&out, game);
        let word = u32::from_le_bytes([cases[0][0], cases[0][1], cases[0][2], cases[0][3]]);
        let want = match game {
            Game::Iw5 | Game::Iw8 => 0x17FFFFF,
            _ => 0x7FFFFF,
        };

        assert_eq!(word, want, "{game:?}");

        let text = cinnabar::decompile(&out, game).unwrap();
        assert!(text.contains("case -1:"), "{game:?}\n{text}");
    }
}

#[test]
fn compiles_are_deterministic() {
    for game in Game::ALL {
        let older = SCRIPT.replace("istrue(", "isdefined(");
        let script = match game {
            Game::Iw8 | Game::Iw8_120 | Game::Iw9 | Game::S4 | Game::Jup => SCRIPT.to_string(),
            Game::S2 => older.replace(" iprintln(\"developer\")", " self iprintln(\"developer\")"),
            Game::H2 => older.replace("self iprintln(total)", "iprintln(total)"),
            Game::T9 => include_str!("corpus_t9/basics.gsc").to_string(),
            _ => older,
        };

        assert_eq!(build(&script, game), build(&script, game));
        assert_eq!(disassemble(&build(&script, game), game), disassemble(&build(&script, game), game));
    }
}

#[test]
fn listing_reads_back_the_whole_script() {
    for game in IW {
        let listing = disassemble(&build(SCRIPT, game), game);
        assert!(!listing.contains("// couldn't"), "{listing}");
        assert_eq!(listing.matches("\nsub:").count(), 4, "{listing}");
        assert_eq!(listing.matches("\nend:").count(), 4);
    }
}

#[test]
fn devblocks_go_in_dev_and_out_in_prod() {
    let dev = compile_build(SCRIPT, "t.gsc", Game::Iw8, Build::Dev, &read).unwrap();
    let prod = compile_build(SCRIPT, "t.gsc", Game::Iw8, Build::Prod, &read).unwrap();
    assert!(dev.bytecode.len() > prod.bytecode.len());
    assert!(String::from_utf8_lossy(&dev.stack).contains("developer"));
    assert!(!String::from_utf8_lossy(&prod.stack).contains("developer"));
}

fn first(source: &str, game: Game) -> (usize, usize, String) {
    let found = check_with(source, "t.gsc", game, &read);
    let m = found.first().unwrap_or_else(|| panic!("no mistake in {source:?}"));

    (m.line, m.col, m.said.clone())
}

#[test]
fn a_constant_that_names_itself_is_a_mistake_and_never_a_crash() {
    for game in [Game::Iw8, Game::Iw6] {
        assert_eq!(
            first("a = a + 1;\nmain()\n{\n    x = a;\n}\n", game),
            (1, 5, "constant 'a' refers to itself".to_string())
        );

        assert_eq!(
            first("a = b;\nb = a * 2;\nmain()\n{\n    x = b;\n}\n", game),
            (1, 5, "constant 'b' refers to itself".to_string())
        );
    }
}

#[test]
fn mistakes_carry_their_place() {
    let cases: &[(&str, (usize, usize, &str))] = &[
        ("main()\n{\n    x = ;\n}\n", (3, 9, "syntax error, unexpected ;")),
        (
            "main(\n",
            (2, 1, "syntax error, unexpected end of file, expecting size or ) or , or identifier"),
        ),
        ("main()\n{\n    foo()\n    bar();\n}\n", (4, 5, "missing ';' ?")),
        ("main()\n{\n    a b;\n}\n", (3, 8, "syntax error, unexpected ;, expecting ( or ::")),
        (
            "main()\n{\n    thread ;\n}\n",
            (3, 12, "syntax error, unexpected ;, expecting size or [ or path or identifier"),
        ),
        ("main()\n{\n    x = \"abc\n}\n", (3, 9, "unterminated string literal")),
        ("main()\n{\n    x = y;\n}\n", (3, 9, "local variable 'y' not found")),
        ("main()\n{\n    unknown_fn();\n}\n", (3, 5, "couldn't determine function call type")),
        ("main()\n{\n    thread iprintln(1);\n}\n", (3, 5, "builtin calls can't be threaded")),
        ("main()\n{\n    break;\n}\n", (3, 5, "illegal break statement")),
        ("main()\n{\n    while (0) {}\n}\n", (3, 12, "condition can't be always false")),
        (
            "main()\n{\n    x = %a;\n}\n",
            (3, 9, "trying to use animation without specified using animtree"),
        ),
        ("getdvar() {}\n", (1, 1, "function name 'getdvar' already defined as builtin")),
        ("#if 1\n", (2, 1, "missing #endif")),
        (
            "#include scripts\\mp\\nothing;\n",
            (
                1,
                1,
                "parsing include file 'scripts/mp/nothing': couldn't open scripts/mp/nothing.gsc",
            ),
        ),
        ("main()\n{\n    x = 0x80000000;\n}\n", (3, 9, "hexadecimal literal out of range")),
    ];

    for (source, (line, col, said)) in cases {
        assert_eq!(first(source, Game::Iw8), (*line, *col, said.to_string()), "{source:?}");
    }
}

#[test]
fn each_game_knows_its_own_builtins() {
    let source = "main()\n{\n    x = sqrt(4);\n}\n";
    assert!(check(source, "t.gsc", Game::Iw8).is_empty());
    assert!(check(source, "t.gsc", Game::Iw9).is_empty());
    assert_eq!(first(source, Game::S4).2, "couldn't determine function call type");
}

#[test]
fn integers_take_their_smallest_form() {
    let source = "main()\n{\n    a = 255;\n    b = -256;\n    c = 70000;\n    d = 5000000000;\n}\n";
    let iw8 = disassemble(
        &build("main()\n{\n    a = 255;\n    b = -256;\n    c = 70000;\n}\n", Game::Iw8),
        Game::Iw8,
    );

    assert!(
        iw8.contains("OP_GetByte 255") && iw8.contains("OP_GetNegUnsignedShort 256") && iw8.contains("OP_GetInteger 70000"),
        "{iw8}"
    );

    let iw9 = disassemble(&build(source, Game::Iw9), Game::Iw9);
    assert!(
        iw9.contains("OP_GetUnsignedInt 70000") && iw9.contains("OP_GetInteger64 5000000000"),
        "{iw9}"
    );
}

#[test]
fn check_without_files_trusts_includes() {
    let source = "#include scripts\\mp\\elsewhere;\n#inline scripts\\mp\\defs;\nmain()\n{\n    from_elsewhere();\n}\n";
    assert!(check(source, "t.gsc", Game::Iw8).is_empty());
    assert!(!check_with(source, "t.gsc", Game::Iw8, &read).is_empty());
}

#[test]
fn check_never_panics() {
    let seeds: Vec<String> = [
        "basic", "calls", "control", "edge", "loops", "objects", "prepro", "switch", "values", "dev",
    ]
    .iter()
    .filter_map(|n| read(&format!("{n}.gsc")))
    .chain([SCRIPT.to_string()])
    .collect();

    let pieces = [
        "[",
        "]",
        "[[",
        "]]",
        "(",
        ")",
        "{",
        "}",
        ",",
        ";",
        "-",
        "!",
        "?",
        ":",
        "::",
        ".",
        "size",
        "x",
        "self",
        "thread",
        "=",
        "++",
        "1",
        "1.5",
        "\"s\"",
        "&\"i\"",
        "%a",
        "#animtree",
        "#",
        "/#",
        "#/",
        "/*",
        "*/",
        "\\",
        "\n",
        "#if 1\n",
        "#define",
        "#include",
        "0x",
        "1'",
        "\u{e9}",
        "\0",
        "case",
        "default",
        "foreach",
        "in",
        "waittill",
        "notify",
        "[[[",
        "]]]",
    ];

    never_panics(300, &seeds, &pieces, Random(0x9e3779b97f4a7c15), |random| Game::ALL[random.next(3)]);
}

#[test]
fn check_is_quick_on_a_large_script() {
    let mut big = String::from("#include scripts\\mp\\helper;\n");
    let body = SCRIPT.replace("#include scripts\\mp\\helper;", "");
    for i in 0..400 {
        big.push_str(
            &body
                .replace("main()", &format!("main{i}()"))
                .replace("setup(", &format!("setup{i}("))
                .replace("watch_players", &format!("watch_players{i}"))
                .replace("on_spawn", &format!("on_spawn{i}")),
        );
    }

    let lines = big.lines().count();
    check(&big, "t.gsc", Game::Iw8);
    let started = Instant::now();
    let found = check(&big, "t.gsc", Game::Iw8);
    let took = started.elapsed();
    assert!(found.is_empty(), "{found:?}");

    eprintln!("checked {lines} lines in {took:?}");
    assert!(took < Duration::from_secs(5));
}

#[test]
fn scripts_at_the_limits_compile_without_running_out_of_stack() {
    let parens = format!("main()\n{{\n    x = {}1{};\n}}\n", "(".repeat(1000), ")".repeat(1000));
    let chain = format!("main()\n{{\n    x = 1{};\n}}\n", " + 1".repeat(1000));
    let blocks = format!("main()\n{{\n{}x = 1;{}\n}}\n", "{".repeat(1000), "}".repeat(1000));
    let ifs = format!("main(a)\n{{\n{}a = 1;\n}}\n", "if (a) ".repeat(1000));
    for source in [&parens, &chain, &blocks, &ifs] {
        for game in Game::ALL {
            let out = compile(source, "t.gsc", game, &read);
            assert!(out.is_ok(), "{game:?}: {:?}", out.err());
        }
    }

    let past = format!("main()\n{{\n    x = {}1{};\n}}\n", "(".repeat(1100), ")".repeat(1100));
    assert!(check(&past, "t.gsc", Game::Iw8)[0].said.contains("nested too deeply"));
}
