mod corpora;
mod spoilt;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cinnabar::{Build, Compiled, Context, Game, Kind, compile_build, decompile, disassemble};
use corpora::{folder, knowing};
use spoilt::Random;

const IW: [Game; 4] = [Game::Iw8, Game::Iw8_120, Game::Iw9, Game::S4];
const OLDER: [Game; 7] = [Game::Iw5, Game::Iw6, Game::Iw7, Game::S1, Game::S2, Game::H1, Game::H2];

fn read(file: &str) -> Option<String> {
    corpora::read("corpus", file)
}

fn scripts(dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            scripts(&path, out);
        } else if path.extension().is_some_and(|e| e == "gsc") {
            out.push(path.strip_prefix(folder("corpus")).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

fn build(source: &str, name: &str, game: Game, kind: Build) -> Result<Compiled, String> {
    compile_build(source, name, game, kind, &read).map_err(|m| format!("{m:?}"))
}

fn round_trip(source: &str, name: &str, game: Game, kind: Build) -> Result<String, String> {
    let first = build(source, name, game, kind).map_err(|m| format!("first compile: {m}"))?;
    let text = decompile(&first, game).map_err(|m| format!("decompile: {m}"))?;
    let again = build(&text, name, game, kind).map_err(|m| format!("second compile: {m}\n{text}"))?;
    if again.bytecode != first.bytecode {
        return Err(format!("bytecode differs\n{text}"));
    }

    match again.stack == first.stack {
        true => Ok(text),
        false => Err(format!("stack differs\n{text}")),
    }
}

#[test]
fn what_a_bracket_or_a_paren_begins_reads_back() {
    let source = "f( a, b )
{
    c = ( a - b )[2];
    d = ( [ a, b ] )[1];
    e = [ [ a ], [ b, b ] ];
    g = [ [ a ] ];
    h = ( 1, 2, 3 )[0] + ( 1, b, 3 )[1];
    i = ( [ a ] )[( [ b ] )];
    i[( [[ b ]]() )] = 1;
    i = ( a + b ).size;
    ( [ a, b ] ) thread f();
    ( 9 ) f();
}
";

    for game in IW.into_iter().chain(OLDER) {
        for kind in [Build::Dev, Build::Prod] {
            round_trip(source, "t.gsc", game, kind).unwrap_or_else(|m| panic!("{game:?} {kind:?}: {m}"));
        }
    }
}

const JUMPS: [&str; 15] = [
    "for (;;) { if ( a ) { if ( b ) { if ( c ) continue; } d = 1; } }",
    "for (;;) { if ( a ) return; else if ( b ) { if ( c ) return; continue; } break; }",
    "foreach ( d in a ) { if ( b ) { if ( d ) return d; else {} } }",
    "for (;;) { switch ( a ) { case 1: if ( b ) { if ( c ) {} else { break; } continue; } } }",
    "for (;;) { if ( a ) { if ( b ) { if ( c ) { break; } else { d = 1; continue; } } e = 1; } }",
    "for (;;) { if ( a ) { if ( b ) { break; continue; } if ( c ) { a = 1; continue; } } else {} }",
    "for (;;) { if ( a ) { if ( b ) { break; } continue; } else {} }",
    "for (;;) { d = 1; if ( a ) { return; break; } if ( b ) { continue; break; } d = c; }",
    "switch ( a ) { case 1: return; break; case 2: break; break; }",
    "for (;;) { if ( a ) {} }",
    "for (;;) { for (;;) { if ( a ) {} } }",
    "for (;; wait 1) { if ( a ) { f( b ); continue; } else if ( b ) { f( a ); } }",
    "for (;; f( c )) { if ( a ) { f( b ); continue; } else if ( b ) { f( a ); } }",
    "for (;; c++) { if ( a ) { f( b ); continue; } else if ( b ) { f( a ); } }",
    "for (;; c = 1) { if ( !a ) continue; if ( b ) { if ( c ) continue; f( a ); } else { f( b ); } }",
];

#[test]
fn an_array_in_a_field_of_a_calls_result_is_written_to() {
    let source = "g()\n{\n    return level;\n}\n\nf( a )\n{\n    g().x[a] = 1;\n    g().x[a][2] = self g().y;\n    g().z[a]++;\n}\n";
    for game in IW.into_iter().chain(OLDER) {
        round_trip(source, "scripts/mp/call_field", game, Build::Dev).unwrap_or_else(|m| panic!("{game:?}: {m}"));
    }

    assert!(build("g()\n{\n}\n\nf()\n{\n    g()[0] = 1;\n}\n", "x", Game::S2, Build::Dev).is_err());
}

#[test]
fn a_script_with_no_functions_reads_back() {
    for game in IW.into_iter().chain(OLDER) {
        round_trip("", "scripts/mp/empty", game, Build::Dev).unwrap_or_else(|m| panic!("{game:?}: {m}"));
    }
}

#[test]
fn every_jump_reads_back_as_what_it_was() {
    for game in IW.into_iter().chain(OLDER) {
        let step = IW
            .contains(&game)
            .then_some("for (;; waitframe()) { if ( a ) { continue; } else if ( b ) { wait 1; } }");

        for body in JUMPS.into_iter().chain(step) {
            let source = format!("main( a, b, c )\n{{\n    {body}\n}}\n\nf( a )\n{{\n}}\n");
            for kind in [Build::Dev, Build::Prod] {
                round_trip(&source, "t.gsc", game, kind).unwrap_or_else(|m| panic!("{game:?} {kind:?}: {body}: {m}"));
            }
        }
    }
}

const MIXED: &str = "f( a )
{
    switch ( a )
    {
        case 1:
            wait 1;
            break;
        case \"x\":
            wait 2;
            break;
        default:
            wait 3;
    }
}
";

#[test]
fn a_switch_takes_strings_and_integers_together() {
    for game in IW.into_iter().chain(OLDER) {
        for kind in [Build::Dev, Build::Prod] {
            let text = round_trip(MIXED, "t.gsc", game, kind).unwrap_or_else(|m| panic!("{game:?} {kind:?}: {m}"));
            assert!(
                text.contains("case 1:") && text.contains("case \"x\":") && text.contains("default:"),
                "{text}"
            );
        }
    }
}

#[test]
fn a_case_whose_id_is_0_is_the_default_only_without_its_text() {
    for game in [Game::Iw8, Game::Iw8_120, Game::S4] {
        let mut script = build(MIXED, "t.gsc", game, Build::Prod).unwrap();
        let word = script.bytecode.windows(4).rposition(|w| w == [2, 0, 0, 0]).unwrap();
        script.bytecode[word] = 0;

        let text = decompile(&script, game).unwrap();
        assert!(
            text.contains("case \"x\":") && text.matches("default:").count() == 1,
            "{game:?}\n{text}"
        );
    }
}

#[test]
fn every_corpus_script_round_trips() {
    let mut names = Vec::new();
    scripts(&folder("corpus"), &mut names);
    assert!(names.contains(&"scripts/mp/helper.gsc".to_string()), "{names:?}");
    assert!(names.len() >= 17, "{names:?}");

    let mut failures = Vec::new();
    for game in IW {
        let mut exact = 0;
        for name in &names {
            let source = read(name).unwrap();
            for kind in [Build::Dev, Build::Prod] {
                match round_trip(&source, name, game, kind) {
                    Ok(_) => exact += 1,
                    Err(why) => failures.push(format!("{name} {game:?} {kind:?}: {why}")),
                }
            }
        }

        eprintln!("{game:?}: {exact} of {} round trip byte for byte", names.len() * 2);
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn every_script_round_trips_in_the_older_games() {
    let mut names = Vec::new();
    scripts(&folder("corpus"), &mut names);

    let mut sources: Vec<(String, String)> = names.iter().map(|n| (n.clone(), read(n).unwrap())).collect();
    for entry in std::fs::read_dir(folder("older")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        sources.push((name, std::fs::read_to_string(&path).unwrap()));
    }

    let mut failures = Vec::new();
    for game in OLDER {
        let (mut tried, mut exact) = (0, 0);
        for (name, source) in &sources {
            for kind in [Build::Dev, Build::Prod] {
                if build(source, name, game, kind).is_err() {
                    continue;
                }

                tried += 1;
                match round_trip(source, name, game, kind) {
                    Ok(_) => exact += 1,
                    Err(why) => failures.push(format!("{name} {game:?} {kind:?}: {why}")),
                }
            }
        }

        eprintln!("{game:?}: {exact} of {tried} round trip byte for byte");
        assert!(tried >= 20, "{game:?}: {tried}");
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn shape(source: &str) -> String {
    for game in IW {
        for kind in [Build::Dev, Build::Prod] {
            if let Err(why) = round_trip(source, "t.gsc", game, kind) {
                panic!("{game:?} {kind:?}: {why}");
            }
        }
    }

    let text = decompile(&build(source, "t.gsc", Game::Iw8, Build::Dev).unwrap(), Game::Iw8).unwrap();

    match text.strip_prefix(&format!("{}// IW8 GSC SOURCE\n// after gsc-tool by xensik\n", cinnabar::HEADER)) {
        Some(rest) => rest.to_string(),
        None => panic!("{text}"),
    }
}

#[test]
fn else_if_chains() {
    let source = "main(a)\n{\n    if (a == 1)\n        b = 1;\n    else if (a == 2)\n        b = 2;\n    else if (a == 3)\n    {\n        b = 3;\n        c = b + 1;\n    }\n    else\n        b = 5;\n    wait 1;\n}\n";
    let want = "
main( var_0 )
{
    if ( var_0 == 1 )
        var_1 = 1;
    else if ( var_0 == 2 )
        var_1 = 2;
    else if ( var_0 == 3 )
    {
        var_1 = 3;
        var_2 = var_1 + 1;
    }
    else
        var_1 = 5;

    wait 1;
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn loops_with_break_and_continue() {
    let source = "main(list)\n{\n    i = 0;\n    while (i < 10)\n    {\n        i++;\n        if (i == 2)\n            continue;\n        if (i == 8)\n            break;\n        level.n = i;\n    }\n\
        for (j = 0; j < 3; j++)\n    {\n        if (j == 1)\n            continue;\n        level.m = j;\n    }\n\
        for (;;)\n    {\n        wait 0.05;\n        if (isdefined(level.done))\n            break;\n    }\n    do\n    {\n        i--;\n    }\n    while (i > 0);\n}\n";

    let want = "
main( var_0 )
{
    var_1 = 0;

    while ( var_1 < 10 )
    {
        var_1++;

        if ( var_1 == 2 )
            continue;

        if ( var_1 == 8 )
            break;

        level.n = var_1;
    }

    for ( var_2 = 0; var_2 < 3; var_2++ )
    {
        if ( var_2 == 1 )
            continue;

        level.m = var_2;
    }

    for (;;)
    {
        wait 0.05;

        if ( isdefined( level.done ) )
            break;
    }

    do
        var_1--;
    while (var_1 > 0 );
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn foreach_over_arrays() {
    let source = "main(list)\n{\n    foreach (v in list)\n        iprintln(v);\n    foreach (k, v in list)\n    {\n        if (k == \"skip\")\n            continue;\n        level.last = v;\n    }\n}\n";
    let want = "
main( var_0 )
{
    foreach ( var_2 in var_0 )
        iprintln( var_2 );

    foreach ( var_5, var_2 in var_0 )
    {
        if ( var_5 == \"skip\" )
            continue;

        level.last = var_2;
    }
}
";

    assert_eq!(shape(source), want);

    let iw9 = build(source, "t.gsc", Game::Iw9, Build::Dev).unwrap();
    let iw9 = knowing(Game::Iw9, source).decompile(&iw9).unwrap();
    assert!(iw9.contains("    foreach ( v in list )"), "{iw9}");
    assert!(iw9.contains("    foreach ( k, v in list )"), "{iw9}");
}

#[test]
fn switch_with_default_and_fall_through() {
    let source = "main(mode)\n{\n    switch (mode)\n    {\n    case 1:\n    case 2:\n        level.x = 1;\n    case 3:\n        level.x = 3;\n        break;\n    default:\n        level.x = 0;\n        break;\n    case 4:\n        return;\n    }\n\
        switch (level.name)\n    {\n    case \"dm\":\n        level.y = 1;\n        break;\n    }\n}\n";

    let want = "
main( var_0 )
{
    switch ( var_0 )
    {
        case 1:
        case 2:
            level.x = 1;
        case 3:
            level.x = 3;
            break;
        default:
            level.x = 0;
            break;
        case 4:
            return;
    }

    switch ( level.name )
    {
        case \"dm\":
            level.y = 1;
            break;
    }
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn dev_blocks_come_back_as_plain_code() {
    let source = "/#\ndev_only()\n{\n    iprintln(\"dev\");\n}\n#/\n\nmain()\n{\n    a = 1;\n    /#\n    iprintln(a);\n    dev_only();\n    #/\n    level.a = a;\n}\n";
    let want = "
dev_only()
{
    iprintln( \"dev\" );
}

main()
{
    var_0 = 1;
    iprintln( var_0 );
    dev_only();
    level.a = var_0;
}
";

    assert_eq!(shape(source), want);

    let prod = decompile(&build(source, "t.gsc", Game::Iw8, Build::Prod).unwrap(), Game::Iw8).unwrap();
    assert!(!prod.contains("dev_only") && !prod.contains("iprintln"), "{prod}");
}

#[test]
fn waittill_and_endon() {
    let source = "main()\n{\n    self endon(\"death\");\n    level endon(\"game_ended\");\n    self waittill(\"damage\", amount, attacker);\n    self waittillmatch(\"anim\", \"end\");\n\
        level notify(\"hit\", attacker, amount);\n    level notify(\"done\");\n    wait(amount);\n    waittillframeend;\n}\n";

    let want = "
main()
{
    self endon( \"death\" );
    level endon( \"game_ended\" );
    self waittill( \"damage\", var_0, var_1 );
    self waittillmatch( \"anim\", \"end\" );
    level notify( \"hit\", var_1, var_0 );
    level notify( \"done\" );
    wait( var_0 );
    waittillframeend;
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn threads_methods_and_pointers() {
    let source = "#include scripts\\mp\\helper;\n\nmain()\n{\n    thread f(1);\n    childthread f();\n    self thread f(1, 2);\n    self childthread f();\n    x = self f(3);\n    self delete();\n\
        level thread scripts\\mp\\helper::helper_one(1);\n    helper_two();\n    p = ::f;\n    q = scripts\\mp\\helper::helper_one;\n    [[ p ]](1);\n    thread [[ p ]]();\n\
        self [[ q ]](2);\n    self childthread [[ p ]]();\n    call [[ ::iprintln ]](\"x\");\n    self call [[ ::setorigin ]]((0, 0, 0));\n}\n\nf(a, b)\n{\n    return a;\n}\n";

    let want = "
main()
{
    thread f( 1 );
    childthread f();
    self thread f( 1, 2 );
    self childthread f();
    var_0 = self f( 3 );
    self delete();
    level thread scripts\\mp\\helper::helper_one( 1 );
    scripts\\mp\\helper::helper_two();
    var_1 = ::f;
    var_2 = scripts\\mp\\helper::helper_one;
    [[ var_1 ]]( 1 );
    thread [[ var_1 ]]();
    self [[ var_2 ]]( 2 );
    self childthread [[ var_1 ]]();
    call [[ ::iprintln ]]( \"x\" );
    self call [[ ::setorigin ]]( ( 0, 0, 0 ) );
}

f( var_0, var_1 )
{
    return var_0;
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn anim_refs() {
    let source = "#using_animtree(\"multiplayer\");\n\nmain()\n{\n    self useanimtree(#animtree);\n    a = %pb_stand_alert;\n    level.anims = [%pb_crouch_alert, a];\n}\n";
    let want = "
#using_animtree(\"multiplayer\");

main()
{
    self useanimtree( #animtree );
    var_0 = %pb_stand_alert;
    level.anims = [ %pb_crouch_alert, var_0 ];
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn local_and_global_vars() {
    let source = "main(p)\n{\n    level.count = 1;\n    self.health = p;\n    anim.speed = level.count;\n    game[\"state\"] = \"on\";\n    x = p;\n    y = [];\n    y[x] = level.count;\n\
        self.list[0] = y.size;\n    z = game[\"state\"];\n    return x + z;\n}\n";

    let want = "
main( var_0 )
{
    level.count = 1;
    self.health = var_0;
    anim.speed = level.count;
    game[\"state\"] = \"on\";
    var_1 = var_0;
    var_2 = [];
    var_2[var_1] = level.count;
    self.list[0] = var_2.size;
    var_3 = game[\"state\"];
    return var_1 + var_3;
}
";

    assert_eq!(shape(source), want);
}

#[test]
fn iw9_names_come_back_as_their_hashes_or_as_they_were_learned() {
    let source = "main(a)\n{\n    level.flag = a;\n    x = helper(a);\n    level.zz_flag = x;\n    maps\\mp\\_utility::zz_do();\n}\n\nhelper(b)\n{\n    return b;\n}\n";
    let hashes = |text: &str| -> usize {
        let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        let hashed: Vec<&str> = words.filter(|w| w.starts_with("_id_")).collect();
        for name in &hashed {
            assert!(
                name.len() == 20 && name[4..].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()),
                "{name} in {text}"
            );
        }

        hashed.len()
    };

    let text = round_trip(source, "t.gsc", Game::Iw9, Build::Dev).unwrap();
    assert!(
        text.contains("level._id_") && text.contains(" = _id_") && text.contains("::_id_"),
        "{text}"
    );
    assert!(
        !["main", "flag", "helper", "utility"].iter().any(|name| text.contains(name)),
        "{text}"
    );
    assert_eq!(hashes(&text), 14, "{text}");

    let first = build(source, "t.gsc", Game::Iw9, Build::Dev).unwrap();
    let text = knowing(Game::Iw9, "main a flag x helper b").decompile(&first).unwrap();
    assert!(
        text.contains("main( a )") && text.contains("    level.flag = a;") && text.contains("x = helper( a )"),
        "{text}"
    );

    assert!(text.contains("level._id_") && text.contains("::_id_"), "{text}");
    assert_eq!(hashes(&text), 3, "{text}");
}

#[test]
fn where_gsc_tool_reads_wrong() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "main(a, b)\n{\n    x = (a ? 1 : 2) * b;\n    y = !(a ? b : 0);\n    z = (a ? b : 0) ? 1 : 2;\n}\n",
            "( var_0 ? 1 : 2 ) * var_1",
            "!( var_0 ? var_1 : 0 )",
        ),
        (
            "main(n)\n{\n    while (n > 0)\n    {\n        n--;\n        if (n % 2)\n        {\n            a = n;\n            level.t = a;\n        }\n        else\n        {\n            b = n;\n            level.t = b;\n        }\n    }\n}\n",
            "        else\n",
            "            var_2 = var_0;",
        ),
        (
            "main(p, q)\n{\n    do\n    {\n        if (p)\n        {\n            v = q;\n            level.v = v;\n        }\n        else\n        {\n        }\n    }\n    while (q);\n}\n",
            "        else\n",
            "level.v = var_2;",
        ),
        (
            "main(p)\n{\n    switch (p)\n    {\n    default:\n        if (p)\n            level.x = 1;\n    case 6:\n    }\n}\n",
            "        case 6:",
            "            if ( var_0 )",
        ),
        (
            "main(p)\n{\n    if (p)\n    {\n        for (;;)\n        {\n        }\n    }\n    level.x = 1;\n}\n",
            "for (;;)",
            "level.x = 1;",
        ),
        (
            "main(p)\n{\n    level.x = p;\n    if (p)\n    {\n    }\n}\n",
            "    if ( var_0 )\n    {\n\n    }",
            "level.x = var_0;",
        ),
        (
            "main(p)\n{\n    if (p)\n        level.x = 1;\n    {\n    }\n}\n",
            "        level.x = 1;\n\n    {\n\n    }",
            "if ( var_0 )",
        ),
        (
            "main(p)\n{\n    switch (p)\n    {\n    case 1:\n        v = 1;\n        level.v = v;\n        break;\n    default:\n    }\n    level.w = p;\n}\n",
            "level.w = var_0;",
            "level.v = var_1;",
        ),
        ("X = 5;\nmain()\n{\n    v = (X, 1, 2);\n}\n", "( ( 5 ), 1, 2 )", "var_0 = "),
        (
            "main()\n{\n    s = \"a\\tb\\nc\\\\d\\\"e\";\n}\n",
            "\"a\\tb\\nc\\\\d\\\"e\"",
            "var_0 = ",
        ),
        (
            "main(p, q)\n{\n    switch (q)\n    {\n    case 3:\n        q = 1;\n    case 6:\n        while (p)\n            q = 2;\n    }\n}\n",
            "        case 6:\n            while ( var_0 )",
            "            var_1 = 1;",
        ),
        (RETURNS_ONE, "    return 1;", "        return;"),
        (NEGATIVE_CASE, "switch ( var_0 )", "break;"),
    ];

    for (source, one, two) in cases {
        let text = shape(source);
        assert!(text.contains(one) && text.contains(two), "{source}\n{text}");
    }

    let iw9 = round_trip(NEGATIVE_CASE, "t.gsc", Game::Iw9, Build::Dev).unwrap();
    assert!(iw9.contains("case -5:"), "{iw9}");
}

const NEGATIVE_CASE: &str = "main(p)\n{\n    switch (p)\n    {\n    case -5:\n        break;\n    }\n}\n";

const RETURNS_ONE: &str =
    "main(p)\n{\n    if (p)\n    {\n        level.x = 1;\n        return;\n    }\n    level.y = 2;\n    return 1;\n}\n";

#[test]
fn older_games_read_back_to_their_bytes() {
    let cases: &[(&str, &str, &str)] = &[
        (RETURNS_ONE, "    return 1;", "        return;"),
        (
            "main(a, b)\n{\n    x = (a - b)[2];\n    y = (a + b).size;\n}\n",
            "( var_0 - var_1 )[2]",
            "( var_0 + var_1 ).size",
        ),
        (
            "X = 8 * 8;\nf()\n{\n}\nmain()\n{\n    level.d = ( [] ) f();\n    return X[0];\n}\n",
            "( [] ) f()",
            "( 64 )[0]",
        ),
        (
            "main(p)\n{\n    switch (p)\n    {\n    case 7:\n        break;\n    case -5:\n        break;\n    }\n}\n",
            "case -5:",
            "case 7:",
        ),
        (
            "main()\n{\n    level.o = 0100000;\n    level.t = 99999999999999999999;\n}\n",
            "level.o = 4295000064;",
            "level.t = -4294967297;",
        ),
    ];

    for (source, one, two) in cases {
        for game in OLDER {
            for kind in [Build::Dev, Build::Prod] {
                let text = round_trip(source, "t.gsc", game, kind).unwrap_or_else(|why| panic!("{game:?} {kind:?}: {why}"));
                assert!(text.contains(one) && text.contains(two), "{game:?} {kind:?}\n{source}\n{text}");
            }
        }
    }
}

#[test]
fn a_path_kept_encrypted_comes_back_to_its_bytes() {
    let source = "main()\n{\n    _encstr_96322092::main();\n}\n";
    for game in [Game::Iw8, Game::S4] {
        let text = round_trip(source, "t.gsc", game, Build::Prod).unwrap_or_else(|why| panic!("{game:?}: {why}"));
        assert!(text.contains("_encstr_96322092::main();"), "{game:?}\n{text}");

        let stack = build(source, "t.gsc", game, Build::Prod).unwrap().stack;
        assert!(stack.windows(5).any(|at| at == [0x96, 0x32, 0x20, 0x92, 0]), "{game:?} {stack:x?}");
    }
}

#[test]
fn an_animation_whose_tree_is_an_encrypted_nothing_keeps_the_tree_before_it() {
    let tree = "#using_animtree(\"_encstr_A5AD0EDA0198272AF00797B83388B643\");\n";
    let nothing = "#using_animtree(\"_encstr_B40101\");\n";
    let (first, second) = ("main()\n{\n    a = %walk;\n}\n", "other()\n{\n    b = %run;\n}\n");
    for game in [Game::Iw8, Game::Iw8_120, Game::S4] {
        let own = build(&format!("{tree}{first}{nothing}{second}"), "t.gsc", game, Build::Prod).unwrap();
        let text = decompile(&own, game).unwrap();
        let shown = match game {
            Game::Iw8 => text.lines().find(|line| line.starts_with("#using_animtree")).unwrap(),
            _ => tree.trim_end(),
        };

        assert!(text.contains(shown) && !text.contains(nothing), "{game:?}\n{text}");
        assert_eq!(text.matches("#using_animtree").count(), 1, "{game:?}\n{text}");
        assert_eq!(shown.contains("_encstr_"), game != Game::Iw8, "{shown}");

        let again = build(&text, "t.gsc", game, Build::Prod).unwrap();
        let plain = build(&format!("{shown}\n{first}{second}"), "t.gsc", game, Build::Prod).unwrap();
        assert_eq!((again.bytecode, again.stack), (plain.bytecode, plain.stack), "{game:?}");
    }
}

#[test]
fn an_encrypted_string_of_mw2019_is_shown_as_its_text() {
    let source = "main()\n{\n    a = \"_encstr_9A870CBAB0B0189E98DB118B91AB\";\n    b = \"_encstr_90870CBAB0B0\";\n    switch (a)\n    {\n        case \"_encstr_B2980B28E72ED6E96274942B0B\":\n            a._encstr_8AE90BB5B4DCEB1B95E69DD1D0 = b;\n    }\n}\n";
    let own = build(source, "t.gsc", Game::Iw8, Build::Prod).unwrap();
    let text = decompile(&own, Game::Iw8).unwrap();
    for want in [
        "\"arrival_yaw\"",
        "\"_encstr_90870CBAB0B0\"",
        "case \"min_height\":",
        ".min_length =",
    ] {
        assert!(text.contains(want), "no {want} in\n{text}");
    }

    assert!(disassemble(&own, Game::Iw8).contains("\"arrival_yaw\""));

    round_trip(&text, "t.gsc", Game::Iw8, Build::Prod).unwrap();
    for game in [Game::Iw8_120, Game::S4] {
        let own = build(source, "t.gsc", game, Build::Prod).unwrap();
        assert!(
            decompile(&own, game).unwrap().contains("\"_encstr_9A870CBAB0B0189E98DB118B91AB\""),
            "{game:?}"
        );
    }
}

#[test]
fn a_name_iw9_keeps_as_a_hash_compiles_back_to_the_hash() {
    let words = [
        "dvar_7686FCB92CCC5EDB",
        "enum_6AA606A18241AD16",
        "stat_EF9582D72160F199",
        "hunk_11272493",
    ];

    let ops = ["OP_GetDvarHash", "OP_GetEnumHash", "OP_GetStatHash", "OP_GetUnkxHash"];
    let plain = ["dvar_", "dvar_7686", "stat_EF9582D72160F19G", "hunk_EF9582D72160F199"];
    let lines: String = words.iter().chain(&plain).map(|w| format!("    f(\"{w}\");\n")).collect();
    let source = format!("main()\n{{\n{lines}}}\n\nf(a)\n{{\n}}\n");
    let text = round_trip(&source, "t.gsc", Game::Iw9, Build::Prod).unwrap();
    assert!(words.iter().chain(&plain).all(|w| text.contains(&format!("\"{w}\""))), "{text}");

    let listing = disassemble(&build(&source, "t.gsc", Game::Iw9, Build::Prod).unwrap(), Game::Iw9);
    for (op, word) in ops.iter().zip(words) {
        assert!(listing.contains(&format!("{op} {}", &word[5..])), "{word}\n{listing}");
    }

    assert_eq!(listing.matches("OP_GetString").count(), plain.len(), "{listing}");

    let s4 = disassemble(&build(&source, "t.gsc", Game::S4, Build::Prod).unwrap(), Game::S4);
    assert_eq!(s4.matches("OP_GetString").count(), words.len() + plain.len(), "{s4}");
}

#[test]
fn a_function_named_like_a_builtin_is_written_by_its_id() {
    let id = Context::new(Game::Iw8).id(Kind::Token, "playsoundtoteam").unwrap();
    let name = format!("_id_{id:04X}");
    let source = format!(
        "{name}( var_0, var_1 )\n{{\n    self playsoundtoteam( var_0, var_1 );\n}}\n\nmain()\n{{\n    self {name}( \"a\", \"b\" );\n    var_0 = ::{name};\n    scripts\\mp\\x::{name}( var_0 );\n    self.playsoundtoteam = 1;\n}}\n"
    );

    let text = round_trip(&source, "t.gsc", Game::Iw8, Build::Prod).unwrap();
    for line in source.lines() {
        assert!(text.contains(line), "no {line:?} in\n{text}");
    }
}

#[test]
fn a_vanguard_field_with_the_highest_id_is_read_as_one() {
    let text = round_trip("main()\n{\n    self._id_110F4 = 1;\n}\n", "t.gsc", Game::S4, Build::Prod).unwrap();
    assert!(text.contains("self._id_110F4 = 1;"), "{text}");
}

#[test]
fn bytes_read_as_another_familys_say_so() {
    let jup = compile_build("main()\n{\n}\n", "t.gsc", Game::Jup, Build::Dev, &read).unwrap();
    let iw8 = compile_build("main()\n{\n}\n", "t.gsc", Game::Iw8, Build::Dev, &read).unwrap();
    assert!(decompile(&jup, Game::Jup).is_ok() && decompile(&iw8, Game::Iw8).is_ok());

    let (a, b) = (decompile(&jup, Game::Iw8), decompile(&iw8, Game::Jup));
    assert!(a.is_err() && b.is_err(), "{a:?} {b:?}");
}

#[test]
fn decompile_never_panics() {
    let mut seeds = Vec::new();
    for name in ["basic.gsc", "control.gsc", "switch.gsc", "loops.gsc", "calls.gsc", "locals.gsc"] {
        let source = read(name).unwrap();
        for game in IW {
            seeds.push((game, build(&source, name, game, Build::Dev).unwrap()));
        }
    }

    let mut random = Random(0x2545f4914f6cdd1d);
    let mut next = |n: usize| random.next(n);
    let mut read_back = 0;
    let mut slowest = Duration::ZERO;
    for _ in 0..300 {
        let (game, seed) = &seeds[next(seeds.len())];
        let mut compiled = seed.clone();
        for _ in 0..1 + next(3) {
            let part = match next(2) {
                0 => &mut compiled.bytecode,
                _ => &mut compiled.stack,
            };

            if part.is_empty() {
                continue;
            }

            let at = next(part.len());
            match next(3) {
                0 => part[at] = next(256) as u8,
                1 => part[at] ^= 1 << next(8),
                _ => {
                    part.remove(at);
                }
            }
        }

        let started = Instant::now();
        let out = decompile(&compiled, *game);
        slowest = slowest.max(started.elapsed());

        match out {
            Ok(_) => read_back += 1,
            Err(said) => assert!(said != "internal decompiler error" && !said.is_empty(), "{game:?}: {said}"),
        }
    }

    assert!(read_back > 0, "no mutation decompiled");
    assert!(slowest < Duration::from_secs(10), "a decompile took {slowest:?}");
}

#[test]
fn deeply_nested_scripts_decompile() {
    let nest = |what: &str, n: usize| format!("main(a)\n{{\n{}a = 1;\n}}\n", what.repeat(n));
    for game in IW {
        for source in [nest("if (a) ", 1000), nest("while (a) ", 1000)] {
            let text = decompile(&build(&source, "t.gsc", game, Build::Dev).unwrap(), game);
            assert!(
                text.is_ok_and(|t| t.matches("var_0 = 1;").count() + t.matches(" = 1;").count() > 0),
                "{game:?}"
            );
        }

        for source in [nest("if (a) ", 300), nest("while (a) ", 300)] {
            if let Err(why) = round_trip(&source, "t.gsc", game, Build::Dev) {
                panic!("{game:?}: {}", why.lines().next().unwrap_or(""));
            }
        }
    }
}
