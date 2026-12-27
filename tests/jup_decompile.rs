mod corpora;

use std::path::PathBuf;

use cinnabar::carve::hash_in;
use cinnabar::{Build, Context, Game, compile_build, decompile};
use corpora::knowing;

fn read(file: &str) -> Option<String> {
    corpora::read("corpus_jup", file)
}

fn scripts() -> Vec<String> {
    corpora::scripts("corpus_jup")
}

fn first_difference(a: &[u8], b: &[u8]) -> String {
    let differs: Vec<usize> = a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i).collect();
    let past = differs.iter().find(|&&i| !(0x28..0x2c).contains(&i)).copied();

    format!(
        "differences at {:x?} (first past the checksum {past:x?}), lengths {:#x} and {:#x}",
        &differs[..differs.len().min(12)],
        a.len(),
        b.len()
    )
}

fn round(source: &str, name: &str, game: Game, build: Build) -> Result<(Vec<u8>, Vec<u8>, String), String> {
    let first = compile_build(source, name, game, build, &read).map_err(|m| format!("first compile: {m:?}"))?;
    let bare = decompile(&first, game).map_err(|e| format!("decompile: {e}"))?;
    let text = knowing(game, source).decompile(&first).map_err(|e| format!("decompile: {e}"))?;
    let [bare, again] = [&bare, &text].map(|text| {
        let again = compile_build(text, name, game, build, &read);

        again.map_err(|m| format!("second compile: {m:?}\n{text}"))
    });

    let (bare, again) = (bare?, again?);
    if bare.bytecode != again.bytecode {
        return Err(format!("names change the bytes\n{text}"));
    }

    Ok((first.bytecode, again.bytecode, text))
}

#[test]
fn corpus_compiles_back_to_its_own_bytes() {
    let mut failures = Vec::new();
    for file in scripts() {
        let source = read(&file).unwrap();
        let name = format!("custom_scripts/{file}");
        for (game, build) in [Game::Jup, Game::JupSp]
            .into_iter()
            .flat_map(|game| [(game, Build::Dev), (game, Build::Prod)])
        {
            match round(&source, &name, game, build) {
                Ok((a, b, _)) if a == b => {}
                Ok((a, b, text)) => failures.push(format!("{file} {game:?} {build:?}: {}\n{text}", first_difference(&a, &b))),
                Err(e) => failures.push(format!("{file} {game:?} {build:?}: {e}")),
            }
        }
    }

    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n\n"));
}

fn shape(source: &str) -> String {
    for (game, build) in [(Game::Jup, Build::Dev), (Game::Jup, Build::Prod), (Game::JupSp, Build::Dev)] {
        let (a, b, text) = round(source, "custom_scripts/shape.gsc", game, build).unwrap_or_else(|e| panic!("{e}\n{source}"));
        assert!(a == b, "{}\n{text}", first_difference(&a, &b));
    }

    let first = compile_build(source, "custom_scripts/shape.gsc", Game::Jup, Build::Dev, &read).unwrap();

    knowing(Game::Jup, source).decompile(&first).unwrap()
}

fn reads(text: &str, words: &[&str], never: &[&str]) {
    let mut from = 0;
    for w in words {
        match text[from..].find(w) {
            Some(at) => from += at + w.len(),
            None => panic!("no {w:?} after byte {from} in\n{text}"),
        }
    }

    for w in never {
        assert!(!text.contains(w), "{w:?} in\n{text}");
    }
}

#[test]
fn if_else_chains_read_back_as_chains() {
    let text = shape(
        "#namespace s;\nf(a)\n{\n    if (a == 1)\n        x = 1;\n    else if (a == 2)\n        x = 2;\n    else if (a > 3)\n    {\n        x = 3;\n        wait 1;\n    }\n    else\n        x = 4;\n    if (a) {} else {}\n    if (!a) x = 5;\n    return x;\n}\n",
    );

    reads(
        &text,
        &[
            "if ( a == 1 )",
            "x = 1;",
            "else if ( a == 2 )",
            "else if ( a > 3 )",
            "else",
            "if ( !a )",
            "return x;",
        ],
        &["goto", "LOC_"],
    );
}

#[test]
fn loops_keep_their_breaks_and_continues() {
    let text = shape(
        "#namespace s;\nf(a)\n{\n    i = 0;\n    while (i < a)\n    {\n        i++;\n        if (i == 3)\n            continue;\n        if (i == 5)\n            break;\n    }\n    for (j = 0; j < a; j++)\n    {\n        if (j == 2)\n            continue;\n        if (j == 4)\n            break;\n    }\n    do\n    {\n        i--;\n        if (i == 1)\n            continue;\n    } while (i > 0);\n    for (;;)\n    {\n        if (a)\n            continue;\n        break;\n    }\n    while (true)\n    {\n        if (a)\n            continue;\n        wait 1;\n    }\n}\n",
    );

    reads(
        &text,
        &[
            "while ( i < a )",
            "continue;",
            "break;",
            "for ( j = 0; j < a; j++ )",
            "continue;",
            "break;",
            "do",
            "continue;",
            "while ( i > 0 )",
            "for ( ;; )",
            "continue;",
            "break;",
            "while ( true )",
            "continue;",
        ],
        &["goto", "LOC_"],
    );
}

#[test]
fn foreach_reads_back_with_and_without_its_key() {
    let text = shape(
        "#namespace s;\nf(a)\n{\n    n = 0;\n    foreach (v in a)\n        n += v;\n    foreach (k, v in a)\n    {\n        if (!isdefined(v))\n            continue;\n        if (k == 3)\n            break;\n        foreach (w in v)\n            n++;\n    }\n    return n;\n}\n",
    );

    reads(
        &text,
        &[
            "foreach ( v in a )",
            "foreach ( k, v in a )",
            "continue;",
            "break;",
            "foreach ( w in v )",
        ],
        &["goto", "while"],
    );
}

#[test]
fn switches_read_back_with_cases_defaults_and_breaks() {
    let text = shape(
        "#namespace s;\nf(a)\n{\n    switch (a)\n    {\n    case 1:\n    case 2:\n        x = 1;\n        break;\n    case \"b\":\n        x = 2;\n    default:\n        x = 3;\n        break;\n    case 4:\n        return 4;\n    }\n    for (;;)\n    {\n        switch (x)\n        {\n        case 3:\n            continue;\n        case 1:\n            break;\n        }\n        wait 1;\n    }\n}\n",
    );

    reads(
        &text,
        &[
            "switch ( a )",
            "case 1:",
            "case 2:",
            "break;",
            "case \"b\":",
            "default:",
            "break;",
            "case 4:",
            "return 4;",
            "for ( ;; )",
            "switch ( x )",
            "case 3:",
            "continue;",
            "case 1:",
            "break;",
        ],
        &["goto"],
    );
}

#[test]
fn dev_blocks_and_dev_calls_read_back() {
    let text = shape(
        "#namespace s;\nf(a)\n{\n    /#\n    x = 1;\n    iprintln(\"dev\");\n    #/\n    assert(isdefined(a));\n    println(\"a\" + a);\n    return a;\n}\n/#\ng()\n{\n    iprintln(\"only dev\");\n}\n#/\n",
    );

    reads(
        &text,
        &[
            "/#",
            "iprintln( ",
            "#/",
            "assert( isdefined( a )",
            "println( ",
            "function g()",
            "/#",
            "iprintln( ",
        ],
        &["goto", "jumpdev"],
    );
}

#[test]
fn waittill_endon_and_notify_read_back() {
    let text = shape(
        "#namespace s;\nf()\n{\n    self endon(\"death\");\n    level endon(\"game_ended\");\n    self waittill(\"hit\");\n    self waittill(\"damage\", amount, attacker);\n    level notify(\"x\");\n    self notify(\"y\", amount, attacker);\n    waitframe();\n    waittillframeend();\n    wait 0.05;\n}\n",
    );

    reads(
        &text,
        &[
            "self endon( \"death\" )",
            "level endon(",
            "self waittill( \"hit\" )",
            "self waittill( \"damage\", amount, attacker )",
            "level notify( \"x\" )",
            "self notify( \"y\", amount, attacker )",
            "waitframe();",
            "waittillframeend();",
            "wait 0.05;",
        ],
        &[],
    );
}

#[test]
fn a_pointer_into_another_script_reads_back() {
    let text = shape(
        "#namespace s;\nf()\n{\n    x = &scripts\\common\\utility::_freezecontrols;\n    y = &namespace_12ab34\\::g;\n    self [[ x ]]( y );\n    level.start = &scripts\\common\\utility::init;\n}\n",
    );

    reads(
        &text,
        &[
            "#using scripts\\common\\utility;",
            "x = &scripts\\common\\utility::_freezecontrols;",
            "y = &namespace_12ab34\\::g;",
            "level.start = &scripts\\common\\utility::init;",
        ],
        &["script_12ab34"],
    );
}

#[test]
fn a_script_included_by_its_hash_is_called_by_its_path() {
    let hash = hash_in(Game::Jup, "path", "scripts\\engine\\utility.gsc").unwrap();
    let source = format!(
        "#using script_0{hash:x};\n#using scripts\\common\\utility;\n#namespace s;\nf()\n{{\n    scripts\\engine\\utility::flag_set(1);\n    scripts\\common\\utility::init();\n}}\n"
    );

    let text = shape(&source);
    reads(
        &text,
        &[
            "; // scripts\\engine\\utility",
            "#using scripts\\common\\utility;",
            "scripts\\engine\\utility::flag_set( 1 );",
            "scripts\\common\\utility::init();",
        ],
        &[],
    );

    let by_hash = |line: &str| line.contains("namespace_") && line.contains("::");
    assert!(!text.lines().any(by_hash), "{text}");

    let made = compile_build(&source, "x.gsc", Game::Jup, Build::Dev, &read).unwrap();
    assert_eq!(made.bytecode.windows(8).filter(|bytes| **bytes == hash.to_le_bytes()).count(), 1);
}

#[test]
fn an_encrypted_string_reads_back_to_its_own_bytes() {
    let source = "#using_animtree( \"_encstr_8A11\" );\n#namespace s;\nf()\n{\n    x = \"_encstr_91A318DD\";\n    y = x + \"_encstr_1234\";\n    z = \"_encstr_xyz\";\n    self [[ x ]]( %_encstr_8A22, #animtree, y, z );\n}\n";
    let text = shape(source);
    reads(
        &text,
        &[
            "#using_animtree( \"_encstr_8A11\" );",
            "x = \"_encstr_91A318DD\";",
            "y = x + \"_encstr_1234\";",
            "z = \"_encstr_xyz\";",
        ],
        &[],
    );

    let made = compile_build(source, "custom_scripts/shape.gsc", Game::Jup, Build::Dev, &read).unwrap();
    let held = |bytes: &[u8]| made.bytecode.windows(bytes.len()).any(|at| at == bytes);
    assert!(held(&[0x91, 0xA3, 0x18, 0xDD, 0]) && held(&[0x8A, 0x11, 0]) && held(b"_encstr_1234\0"));
}

#[test]
fn a_letter_outside_ascii_keeps_its_byte() {
    let source = cinnabar::text_of(b"#namespace s;\nf()\n{\n    x = \"caf\xe9 \xc3\xa9\";\n    return x;\n}\n");
    let text = shape(&source);
    let said = cinnabar::bytes_of(&text);
    let want = b"x = \"caf\xe9 \xc3\xa9\";";
    assert!(said.windows(want.len()).any(|at| at == want), "{text}");
}

#[test]
fn a_method_call_something_is_read_from_stands_in_parentheses() {
    let text = shape(
        "#namespace s;\nf(a)\n{\n    x = (self g())[0];\n    y = (a getorigin()).size;\n    (a g()) g();\n    z = g().size + g()[1];\n    (self g()).count = 2;\n    return x + y + z;\n}\ng() {}\n",
    );

    reads(
        &text,
        &[
            "x = ( self g() )[ 0 ];",
            "y = ( a getorigin() ).size;",
            "( a g() ) g();",
            "z = g().size + g()[ 1 ];",
            "( self g() ).count = 2;",
        ],
        &[],
    );
}

#[test]
fn threads_and_pointers_read_back() {
    let text = shape(
        "#namespace s;\ng(a) {}\nf(p)\n{\n    thread g(1);\n    childthread g(2);\n    self thread g(3);\n    self childthread g(4);\n    x = &g;\n    y = &s::g;\n    z = &other::h;\n    [[ x ]](5);\n    self [[ x ]](6);\n    thread [[ x ]]();\n    self childthread [[ y ]](7);\n    builtin [[ p ]](8);\n    self builtin [[ p ]]();\n    other::h(9);\n    return [[ z ]]();\n}\n",
    );

    reads(
        &text,
        &[
            "thread g( 1 )",
            "childthread g( 2 )",
            "self thread g( 3 )",
            "self childthread g( 4 )",
            "x = &g;",
            "y = &s::g;",
            "z = &other::h;",
            "[[ x ]]( 5 )",
            "self [[ x ]]( 6 )",
            "thread [[ x ]]()",
            "self childthread [[ y ]]( 7 )",
            "builtin [[ p ]]( 8 )",
            "self builtin [[ p ]]()",
            "other::h( 9 )",
            "return [[ z ]]()",
        ],
        &[],
    );
}

const BLOCKS: &str = r#"
steps_in_an_if( n, x )
{
    i = 0;

    while ( i < n )
    {
        wait 1;

        if ( x )
        {
            i++;
        }
    }
}

starts_in_an_if( i, n )
{
    if ( !isdefined( i ) )
    {
        i = n;
    }

    while ( i.size != 0 )
    {
        wait 1;
        i = i.next;
    }
}

starts_in_an_else( n )
{
    if ( n )
    {
        i = 1;
    }
    else
    {
        i = 2;
    }

    while ( i > 0 )
    {
        wait 1;
        i--;
    }
}

goes_on_from_a_switch( n, k )
{
    for ( i = 0; i < n; i++ )
    {
        switch ( k )
        {
            case 1:
                wait 1;
                break;
            case 2:
                if ( n == 1 )
                {
                    wait 2;
                }

                break;
            default:
                continue;
        }

        if ( k != 2 )
        {
            wait 3;
        }
    }
}

switches_over_nothing( n )
{
    switch ( n )
    {
        default:
            break;
    }

    wait 1;
}

ends_in_a_return( n )
{
    while ( true )
    {
        wait 1;

        if ( n )
        {
            continue;
        }

        wait 2;
        return;
    }
}

ends_in_a_switch_that_returns( n )
{
    while ( true )
    {
        wait 1;

        switch ( n )
        {
            case 1:
            case 2:
                continue;
            default:
                wait 2;
                return;
                break;
        }
    }
}

keeps_its_keys()
{
    a = [ "a", "b", "c" ];
    b = [ 4:"a", 3:"b", 2:"c", 1:"d", 0:"e" ];
    c = [ "a", 5:"b", 2:"c" ];
    return a + b + c;
}
"#;

#[test]
fn blocks_read_back_as_they_were_written() {
    for game in [
        Game::Jup,
        Game::JupSp,
        Game::Bo6,
        Game::Bo6V1,
        Game::Bo7,
        Game::Mw4,
        Game::Mw4_1b,
        Game::Mw4_1a,
    ] {
        let (a, b, text) = round(BLOCKS, "custom_scripts/blocks.gsc", game, Build::Dev).unwrap_or_else(|e| panic!("{game:?}: {e}"));
        assert!(a == b, "{game:?}: {}\n{text}", first_difference(&a, &b));

        for function in BLOCKS.split_terminator("\n}\n") {
            let (name, body) = function.split_once("\n{\n").unwrap();
            assert!(text.contains(body), "{game:?}: no {name} in\n{text}");
        }
    }
}

#[test]
fn a_loop_left_by_a_jump_on_true_is_a_while() {
    let source = "f(a)\n{\n    do\n        wait 1;\n    while (a);\n    while (a)\n        wait 2;\n}\n";
    for game in [Game::Jup, Game::JupSp] {
        let mut made = compile_build(source, "x.gsc", game, Build::Prod, &read).unwrap();
        let listing = Context::new(game).assembly(&made).unwrap();
        let place = |op: &str| {
            let mut all = listing.routines.iter().flat_map(|routine| &routine.instructions);

            all.find(|i| i.name == op).map(|i| i.offset as usize).unwrap()
        };

        let (on_true, on_false) = (place("JumpOnTrue"), place("JumpOnFalse"));
        made.bytecode[on_false] = made.bytecode[on_true];

        let text = knowing(game, source).decompile(&made).unwrap();
        reads(&text, &["do", "while ( a );", "while ( !a )", "wait 2;"], &["goto", "LOC_"]);
    }
}

#[test]
fn black_ops_7s_own_foreach_reads_back_without_a_body_too() {
    for body in ["", "wait 1;"] {
        let source = format!(
            "f(n)\n{{\n    a = n;\n    if (isdefined(a))\n    {{\n        k = getarraykeys(a);\n        for (i = 0; i < k.size; i++)\n        {{\n            key = k[i];\n            v = a[key];\n            if (isdefined(v)) {{ {body} }}\n        }}\n    }}\n    wait 2;\n}}\n"
        );

        let made = compile_build(&source, "x.gsc", Game::Bo7, Build::Dev, &read).unwrap();
        let text = knowing(Game::Bo7, &source).decompile(&made).unwrap();
        reads(&text, &["foreach ( v in n )", body, "wait 2;"], &["getarraykeys", "isdefined"]);
    }
}

#[test]
fn a_goto_back_stays_a_goto_and_a_label() {
    let text = shape(
        "#namespace s;\nf(times)\n{\n    tries = 0;\nagain:\n    tries++;\n    if (tries < times)\n        goto again;\n    for (i = 0; i < 3; i++)\n    {\n        for (j = 0; j < 3; j++)\n        {\n            if (j == i)\n                goto done;\n        }\n        wait 0.1;\n    }\ndone:\n    return tries;\n}\n",
    );

    reads(
        &text,
        &["LOC_", ":", "goto LOC_", "for ( ", "for ( ", "goto LOC_", "LOC_", "return tries"],
        &["break;"],
    );
}

#[test]
fn a_damaged_gscc_decompiles_in_words_or_not_at_all_and_soon() {
    for source in [
        "#namespace s;\nf(a)\n{\n    /# println(\"one\"); #/\n    x = \"two\";\n    return a + 1;\n}\n",
        "#namespace s;\nf(a)\n{\n    /# println(\"one\"); #/\n    return g(a);\n}\ng(a)\n{\n    /# println(\"two\"); #/\n    return a;\n}\nh()\n{\n    level notify(\"three\");\n}\n",
    ] {
        let first = compile_build(source, "custom_scripts/damaged.gsc", Game::Jup, Build::Dev, &read).unwrap();
        let started = std::time::Instant::now();
        for at in (0..first.bytecode.len()).step_by(3) {
            for value in [0xff, first.bytecode[at] ^ 0x21] {
                let mut bytes = first.bytecode.clone();
                bytes[at] = value;

                let read = decompile(
                    &cinnabar::Compiled {
                        bytecode: bytes,
                        stack: Vec::new(),
                        devmap: Vec::new(),
                    },
                    Game::Jup,
                );

                assert!(!read.is_err_and(|said| cinnabar::internal(&said)), "{value:#x} at {at:#x}");
            }
        }

        assert!(
            started.elapsed().as_secs() < 60,
            "{:?} for {} bytes",
            started.elapsed(),
            first.bytecode.len()
        );
    }
}

#[test]
fn a_damaged_unpack_never_panics() {
    let source = "main()\n{\n    [a, b] = f();\n    if (a)\n    {\n        [c, d] = f();\n    }\n}\n";
    for game in [Game::Jup, Game::JupSp, Game::Bo6, Game::Bo7, Game::Mw4, Game::Mw4_1b, Game::Mw4_1a] {
        let first = compile_build(source, "custom_scripts/damaged.gsc", game, Build::Dev, &read).unwrap();
        for at in 0..first.bytecode.len() {
            for value in 0..32 {
                let mut damaged = first.clone();
                damaged.bytecode[at] = value;

                let read = decompile(&damaged, game);
                assert!(
                    !read.is_err_and(|said| cinnabar::internal(&said)),
                    "{game:?}: {value:#x} at {at:#x}"
                );
            }
        }
    }
}

#[test]
#[ignore]
fn dump_rounds() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("jup_rounds");
    std::fs::create_dir_all(&dir).unwrap();

    for file in scripts() {
        let source = read(&file).unwrap();
        let name = format!("custom_scripts/{file}");
        let first = compile_build(&source, &name, Game::Jup, Build::Dev, &read).unwrap();
        let text = decompile(&first, Game::Jup).unwrap_or_else(|e| e);
        std::fs::write(dir.join(format!("{file}.dec")), &text).unwrap();
        std::fs::write(dir.join(format!("{file}.a.lst")), cinnabar::disassemble(&first, Game::Jup)).unwrap();

        if let Ok(again) = compile_build(&text, &name, Game::Jup, Build::Dev, &read) {
            std::fs::write(dir.join(format!("{file}.b.lst")), cinnabar::disassemble(&again, Game::Jup)).unwrap();
        }
    }
}
