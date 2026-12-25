use std::path::PathBuf;

use cinnabar::{Build, Game, compile_build, decompile};

fn corpus() -> PathBuf
{
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus_jup")
}

fn read(file: &str) -> Option<String>
{
    std::fs::read_to_string(corpus().join(file)).ok()
}

fn scripts() -> Vec<String>
{
    let mut files: Vec<String> = std::fs::read_dir(corpus())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".gsc"))
        .collect();
    files.sort();
    files
}

fn first_difference(a: &[u8], b: &[u8]) -> String
{
    let differs: Vec<usize> = a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i).collect();
    let past = differs.iter().find(|&&i| !(0x28..0x2c).contains(&i)).copied();
    format!(
        "differences at {:x?} (first past the checksum {past:x?}), lengths {:#x} and {:#x}",
        &differs[..differs.len().min(12)],
        a.len(),
        b.len()
    )
}

fn round(source: &str, name: &str, build: Build) -> Result<(Vec<u8>, Vec<u8>, String), String>
{
    let first = compile_build(source, name, Game::Jup, build, &read).map_err(|m| format!("first compile: {m:?}"))?;
    let text = decompile(&first, Game::Jup).map_err(|e| format!("decompile: {e}"))?;
    let again = compile_build(&text, name, Game::Jup, build, &read).map_err(|m| format!("second compile: {m:?}\n{text}"))?;
    Ok((first.bytecode, again.bytecode, text))
}

#[test]
fn corpus_compiles_back_to_its_own_bytes()
{
    let mut failures = Vec::new();
    for file in scripts()
    {
        let source = read(&file).unwrap();
        let name = format!("custom_scripts/{file}");
        for (kind, build) in [("dev", Build::Dev), ("prod", Build::Prod)]
        {
            match round(&source, &name, build)
            {
                Ok((a, b, _)) if a == b => {}
                Ok((a, b, text)) => failures.push(format!("{file} {kind}: {}\n{text}", first_difference(&a, &b))),
                Err(e) => failures.push(format!("{file} {kind}: {e}")),
            }
        }
    }
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n\n"));
}

fn shape(source: &str) -> String
{
    for build in [Build::Dev, Build::Prod]
    {
        let (a, b, text) = round(source, "custom_scripts/shape.gsc", build).unwrap_or_else(|e| panic!("{e}\n{source}"));
        assert!(a == b, "{}\n{text}", first_difference(&a, &b));
    }
    let first = compile_build(source, "custom_scripts/shape.gsc", Game::Jup, Build::Dev, &read).unwrap();
    decompile(&first, Game::Jup).unwrap()
}

fn reads(text: &str, words: &[&str], never: &[&str])
{
    let mut from = 0;
    for w in words
    {
        match text[from..].find(w)
        {
            Some(at) => from += at + w.len(),
            None => panic!("no {w:?} after byte {from} in\n{text}"),
        }
    }
    for w in never
    {
        assert!(!text.contains(w), "{w:?} in\n{text}");
    }
}

#[test]
fn if_else_chains_read_back_as_chains()
{
    let text = shape(
        "#namespace s;\nf(a)\n{\n    if (a == 1)\n        x = 1;\n    else if (a == 2)\n        x = 2;\n    else if (a > 3)\n    {\n        x = 3;\n        wait 1;\n    }\n    else\n        x = 4;\n    if (a) {} else {}\n    if (!a) x = 5;\n    return x;\n}\n",
    );
    reads(
        &text,
        &["if ( var_", "== 1 )", "else if ( var_", "else if ( var_", "else", "if ( !var_"],
        &["goto", "LOC_"],
    );
}

#[test]
fn loops_keep_their_breaks_and_continues()
{
    let text = shape(
        "#namespace s;\nf(a)\n{\n    i = 0;\n    while (i < a)\n    {\n        i++;\n        if (i == 3)\n            continue;\n        if (i == 5)\n            break;\n    }\n    for (j = 0; j < a; j++)\n    {\n        if (j == 2)\n            continue;\n        if (j == 4)\n            break;\n    }\n    do\n    {\n        i--;\n        if (i == 1)\n            continue;\n    } while (i > 0);\n    for (;;)\n    {\n        if (a)\n            continue;\n        break;\n    }\n    while (true)\n    {\n        if (a)\n            continue;\n        wait 1;\n    }\n}\n",
    );
    reads(
        &text,
        &[
            "while ( var_",
            "continue;",
            "break;",
            "for ( var_",
            "continue;",
            "break;",
            "do",
            "continue;",
            "while ( var_",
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
fn foreach_reads_back_with_and_without_its_key()
{
    let text = shape(
        "#namespace s;\nf(a)\n{\n    n = 0;\n    foreach (v in a)\n        n += v;\n    foreach (k, v in a)\n    {\n        if (!isdefined(v))\n            continue;\n        if (k == 3)\n            break;\n        foreach (w in v)\n            n++;\n    }\n    return n;\n}\n",
    );
    reads(
        &text,
        &[
            "foreach ( var_",
            " in var_",
            "foreach ( var_",
            ", var_",
            " in var_",
            "continue;",
            "break;",
            "foreach ( var_",
        ],
        &["goto", "while"],
    );
}

#[test]
fn switches_read_back_with_cases_defaults_and_breaks()
{
    let text = shape(
        "#namespace s;\nf(a)\n{\n    switch (a)\n    {\n    case 1:\n    case 2:\n        x = 1;\n        break;\n    case \"b\":\n        x = 2;\n    default:\n        x = 3;\n        break;\n    case 4:\n        return 4;\n    }\n    for (;;)\n    {\n        switch (x)\n        {\n        case 3:\n            continue;\n        case 1:\n            break;\n        }\n        wait 1;\n    }\n}\n",
    );
    reads(
        &text,
        &[
            "switch ( var_",
            "case 1:",
            "case 2:",
            "break;",
            "case \"b\":",
            "default:",
            "break;",
            "case 4:",
            "return 4;",
            "for ( ;; )",
            "switch ( var_",
            "case 3:",
            "continue;",
            "case 1:",
            "break;",
        ],
        &["goto"],
    );
}

#[test]
fn dev_blocks_and_dev_calls_read_back()
{
    let text = shape(
        "#namespace s;\nf(a)\n{\n    /#\n    x = 1;\n    iprintln(\"dev\");\n    #/\n    assert(isdefined(a));\n    println(\"a\" + a);\n    return a;\n}\n/#\ng()\n{\n    iprintln(\"only dev\");\n}\n#/\n",
    );
    reads(
        &text,
        &["/#", "#/", "function_", "( isdefined( var_", "function_", "/#"],
        &["goto", "jumpdev"],
    );
}

#[test]
fn waittill_endon_and_notify_read_back()
{
    let text = shape(
        "#namespace s;\nf()\n{\n    self endon(\"death\");\n    level endon(\"game_ended\");\n    self waittill(\"hit\");\n    self waittill(\"damage\", amount, attacker);\n    level notify(\"x\");\n    self notify(\"y\", amount, attacker);\n    waitframe();\n    waittillframeend();\n    wait 0.05;\n}\n",
    );
    reads(
        &text,
        &[
            "self endon( \"death\" )",
            "level endon(",
            "self waittill( \"hit\" )",
            "self waittill( \"damage\", var_",
            ", var_",
            "level notify( \"x\" )",
            "self notify( \"y\", var_",
            "waitframe();",
            "waittillframeend();",
            "wait 0.05;",
        ],
        &[],
    );
}

#[test]
fn threads_and_pointers_read_back()
{
    let text = shape(
        "#namespace s;\ng(a) {}\nf(p)\n{\n    thread g(1);\n    childthread g(2);\n    self thread g(3);\n    self childthread g(4);\n    x = &g;\n    y = &s::g;\n    z = &other::h;\n    [[ x ]](5);\n    self [[ x ]](6);\n    thread [[ x ]]();\n    self childthread [[ y ]](7);\n    builtin [[ p ]](8);\n    self builtin [[ p ]]();\n    other::h(9);\n    return [[ z ]]();\n}\n",
    );
    reads(
        &text,
        &[
            "thread function_",
            "childthread function_",
            "self thread function_",
            "self childthread function_",
            "= &function_",
            "= &namespace_",
            "::function_",
            "= &namespace_",
            "[[ var_",
            "self [[ var_",
            "thread [[ var_",
            "self childthread [[ var_",
            "builtin [[ var_",
            "self builtin [[ var_",
            "namespace_",
            "return [[ var_",
        ],
        &[],
    );
}

#[test]
fn a_goto_back_stays_a_goto_and_a_label()
{
    let text = shape(
        "#namespace s;\nf(times)\n{\n    tries = 0;\nagain:\n    tries++;\n    if (tries < times)\n        goto again;\n    for (i = 0; i < 3; i++)\n    {\n        for (j = 0; j < 3; j++)\n        {\n            if (j == i)\n                goto done;\n        }\n        wait 0.1;\n    }\ndone:\n    return tries;\n}\n",
    );
    reads(
        &text,
        &["LOC_", ":", "goto LOC_", "for ( ", "for ( ", "goto LOC_", "LOC_", "return var_"],
        &["break;"],
    );
}

#[test]
fn a_damaged_gscc_decompiles_in_words_or_not_at_all_and_soon()
{
    for source in [
        "#namespace s;\nf(a)\n{\n    /# println(\"one\"); #/\n    x = \"two\";\n    return a + 1;\n}\n",
        "#namespace s;\nf(a)\n{\n    /# println(\"one\"); #/\n    return g(a);\n}\ng(a)\n{\n    /# println(\"two\"); #/\n    return a;\n}\nh()\n{\n    level notify(\"three\");\n}\n",
    ]
    {
        let first = compile_build(source, "custom_scripts/damaged.gsc", Game::Jup, Build::Dev, &read).unwrap();
        let started = std::time::Instant::now();
        for at in (0..first.bytecode.len()).step_by(3)
        {
            for value in [0xff, first.bytecode[at] ^ 0x21]
            {
                let mut bytes = first.bytecode.clone();
                bytes[at] = value;
                let _ = decompile(
                    &cinnabar::Compiled {
                        bytecode: bytes,
                        stack: Vec::new(),
                        devmap: Vec::new(),
                    },
                    Game::Jup,
                );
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
#[ignore]
fn dump_rounds()
{
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("jup_rounds");
    std::fs::create_dir_all(&dir).unwrap();
    for file in scripts()
    {
        let source = read(&file).unwrap();
        let name = format!("custom_scripts/{file}");
        let first = compile_build(&source, &name, Game::Jup, Build::Dev, &read).unwrap();
        let text = decompile(&first, Game::Jup).unwrap_or_else(|e| e);
        std::fs::write(dir.join(format!("{file}.dec")), &text).unwrap();
        std::fs::write(dir.join(format!("{file}.a.lst")), cinnabar::disassemble(&first, Game::Jup)).unwrap();
        if let Ok(again) = compile_build(&text, &name, Game::Jup, Build::Dev, &read)
        {
            std::fs::write(dir.join(format!("{file}.b.lst")), cinnabar::disassemble(&again, Game::Jup)).unwrap();
        }
    }
}
