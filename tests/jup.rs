mod corpora;
mod spoilt;

use std::path::Path;
use std::time::{Duration, Instant};

use cinnabar::carve::hash_in;
use cinnabar::{Build, Compiled, Context, Game, check, check_with, compile, compile_build, decompile, disassemble, files};
use corpora::{knowing, sum};
use spoilt::{Random, never_panics};

fn read(file: &str) -> Option<String> {
    corpora::read("corpus_jup", file)
}

fn scripts() -> Vec<String> {
    corpora::scripts("corpus_jup")
}

#[test]
fn corpus_keeps_its_bytes() {
    let golden_path = corpora::folder("golden_jup.txt");
    let mut lines = vec![
        "# cinnabar's own mwiii output for each corpus script, acts' but for what docs/mwiii.md lists:".to_string(),
        "# script build, then the .gscc's length and fnv-1a 64".to_string(),
    ];

    for file in scripts() {
        let source = read(&file).unwrap();
        for (kind, build) in [("dev", Build::Dev), ("prod", Build::Prod)] {
            let name = format!("custom_scripts/{file}");
            let out = match compile_build(&source, &name, Game::Jup, build, &read) {
                Ok(c) => c,
                Err(m) => panic!("{file} {kind}: {m:?}"),
            };

            lines.push(format!("{file} {kind} {}", sum(&out.bytecode)));
        }
    }

    let got = lines.join("\n") + "\n";
    if std::env::var_os("CINNABAR_BLESS_JUP").is_some() {
        std::fs::write(&golden_path, &got).unwrap();

        return;
    }

    let want = std::fs::read_to_string(&golden_path).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(got, want, "the mwiii corpus compiled differently; bless it only if that was meant");
}

#[test]
fn compiles_are_deterministic() {
    for file in scripts() {
        let source = read(&file).unwrap();
        let a = compile(&source, "custom_scripts/x.gsc", Game::Jup, &read).unwrap();
        let b = compile(&source, "custom_scripts/x.gsc", Game::Jup, &read).unwrap();
        assert_eq!(a, b, "{file}");
        assert!(!disassemble(&a, Game::Jup).contains("couldn't"), "{file}");
    }
}

#[test]
fn files_are_what_each_tool_writes() {
    let jup = compile("main() {}", "custom_scripts/x.gsc", Game::Jup, &read).unwrap();
    let out = files(&jup, Game::Jup, Build::Dev);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, ".gscc");
    assert_eq!(out[0].1, jup.bytecode);
    assert_eq!(u64::from_le_bytes(out[0].1[..8].try_into().unwrap()), 0x00000A0D4353478B);

    let iw = compile("main()\n{\n    x = \"a\";\n}\n", "t.gsc", Game::Iw8, &read).unwrap();
    for build in [Build::Dev, Build::Prod] {
        let out = files(&iw, Game::Iw8, build);
        let exts: Vec<&str> = out.iter().map(|f| f.0).collect();
        assert_eq!(exts, [".gscbin", ".gscmap"]);

        let bin = &out[0].1;
        assert_eq!(&bin[..4], b"GSC\0");

        let packed = u32::from_le_bytes(bin[4..8].try_into().unwrap()) as usize;
        assert_eq!(u32::from_le_bytes(bin[8..12].try_into().unwrap()) as usize, iw.stack.len());
        assert_eq!(u32::from_le_bytes(bin[12..16].try_into().unwrap()) as usize, iw.bytecode.len());
        assert_eq!(&bin[16 + packed..], &iw.bytecode[..]);
        assert_eq!(out[1].1, iw.devmap);
    }
}

#[test]
fn the_command_line_names_the_gscc_as_acts_does() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("jup_cli");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("hello.gsc");
    let source = "#namespace hello;\n\nautoexec main()\n{\n    level thread greet();\n}\n\ngreet()\n{\n    iprintln(\"hello\");\n}\n";
    std::fs::write(&script, source).unwrap();

    let out = dir.join("custom").join("hello");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_cinnabar"))
        .args([
            "compile",
            script.to_str().unwrap(),
            "-g",
            "mwiii",
            "-o",
            out.to_str().unwrap(),
            "--name",
            "custom_scripts/hello.gsc",
        ])
        .status()
        .unwrap();

    assert!(status.success());

    let written = std::fs::read(dir.join("custom").join("hello.gscc")).unwrap();
    let want = compile(source, "custom_scripts/hello.gsc", Game::Jup, &read).unwrap();
    assert_eq!(written, want.bytecode);

    for (command, root, name) in [
        ("compile", Some(&dir), "hello.gsc"),
        ("compile", Some(&dir.join("custom")), ""),
        ("gscc", None, ""),
    ] {
        let mut line = std::process::Command::new(env!("CARGO_BIN_EXE_cinnabar"));
        line.args([command, script.to_str().unwrap(), "-g", "mwiii", "-o"])
            .arg(dir.join("x.bin"));

        if let Some(root) = root {
            line.arg("--root").arg(root);
        }

        assert!(line.status().unwrap().success());

        let unnamed = std::fs::read(dir.join("x.bin.gscc")).unwrap();
        assert_eq!(unnamed, compile(source, name, Game::Jup, &read).unwrap().bytecode, "{command}");
        assert_eq!(unnamed[8..16] == [0; 8], name.is_empty());
    }
}

#[cfg(windows)]
fn link(folder: &Path, at: &Path) {
    let mut made = std::process::Command::new("cmd");
    made.args(["/C", "mklink", "/J"]);
    made.args([at, folder].map(|path| path.components().collect::<std::path::PathBuf>()));
    assert!(made.output().unwrap().status.success());
}

#[cfg(unix)]
fn link(folder: &Path, at: &Path) {
    std::os::unix::fs::symlink(folder, at).unwrap();
}

#[test]
fn the_command_line_names_a_script_by_its_path_from_the_root() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("jup-root");
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["mod", "shared/mp"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }

    let source = "f()\n{\n}\n";
    std::fs::write(dir.join("shared/mp/mymod.gsc"), source).unwrap();
    link(&dir.join("shared"), &dir.join("mod/scripts"));

    for (within, file, name) in [
        ("mod", "scripts/mp/mymod.gsc", "scripts/mp/mymod.gsc"),
        ("mod", "./scripts/mp/mymod.gsc", "scripts/mp/mymod.gsc"),
        ("shared", "mp/../mp/mymod.gsc", "mp/mymod.gsc"),
        ("shared", "../mod/scripts/mp/mymod.gsc", "mp/mymod.gsc"),
        ("shared/mp", "mymod.gsc", "mymod.gsc"),
        ("mod", "../shared/mp/mymod.gsc", ""),
    ] {
        let line = std::process::Command::new(env!("CARGO_BIN_EXE_cinnabar"))
            .args(["compile", file, "-g", "mwiii", "-o"])
            .arg(dir.join("x"))
            .current_dir(dir.join(within))
            .status();

        assert!(line.unwrap().success());

        let made = std::fs::read(dir.join("x.gscc")).unwrap();
        assert_eq!(made, compile(source, name, Game::Jup, &read).unwrap().bytecode, "{within} {file}");
    }
}

fn first(source: &str) -> (usize, usize, String) {
    let found = check_with(source, "t.gsc", Game::Jup, &read);
    let m = found.first().unwrap_or_else(|| panic!("no mistake in {source:?}"));

    (m.line, m.col, m.said.clone())
}

#[test]
fn mistakes_carry_their_place() {
    let cases: &[(&str, (usize, usize, &str))] = &[
        ("main()\n{\n    x = ;\n}\n", (3, 9, "no viable alternative at input ';'")),
        ("main()\n{\n    x = y;\n}\n", (3, 9, "unknown variable: y")),
        (
            "main()\n{\n    x = 1;\n    y = x -1;\n}\n",
            (4, 11, "mismatched input '-1' expecting ';'"),
        ),
        ("main()\n{\n    continue;\n}\n", (3, 5, "not in a continue context")),
        (
            "main()\n{\n    thread iprintln(1);\n}\n",
            (3, 12, "usage of thread modifier on a builtin call iprintln"),
        ),
        ("main() {}\nmain() {}\n", (2, 1, "the export main was defined twice")),
        (
            "main()\n{\n    level = 1;\n}\n",
            (3, 5, "the level global variable can't be used as a lvalue"),
        ),
        (
            "main(a, b)\n{\n    x = a === b;\n}\n",
            (3, 9, "can't find opcode SuperEqual for mwiii"),
        ),
        ("#ifdef X\nmain() {}\n", (3, 1, "end of file before the end of all the if")),
        (
            "main()\n{\n    x = #o\"omn\";\n}\n",
            (3, 9, "hash type not available for this vm: #o\"omn\""),
        ),
        (
            "main()\n{\n    waitframe(1);\n}\n",
            (3, 15, "too many params for operator 'waitframe', usage: waitframe()"),
        ),
        (
            "main()\n{\n    waittill(\"x\");\n}\n",
            (
                3,
                5,
                "operator 'waittill' should have a caller, usage: <caller> waittill(event, var*)",
            ),
        ),
        ("/#\nmain() {}\n", (1, 1, "missing 1 #/")),
        (
            "class a {}\n",
            (1, 1, "can't find classes global variable, does this vm support classes?"),
        ),
        (
            "main()\n{\n    x = &nowhere;\n}\n",
            (3, 9, "neither the script nor the game has a function nowhere"),
        ),
        (
            "main()\n{\n    thread builtin::iprintln();\n}\n",
            (3, 12, "usage of thread modifier on a builtin call iprintln"),
        ),
        ("main()\n{\n    a.size = 1;\n}\n", (3, 5, "unknown variable: a")),
        ("main()\n{\n    a = ( 0, hieght, 1 );\n}\n", (3, 14, "unknown variable: hieght")),
        (
            "main(a)\n{\n    a.size = 1;\n}\n",
            (3, 5, ".size can't be used as a lvalue: a.size"),
        ),
        ("main(...) {}\n", (1, 6, "modifier not available for this vm: vararg...")),
        (
            "main()\n{\n    x = {a: 1};\n}\n",
            (3, 10, "structure names in this vm should be hashes: a"),
        ),
        (
            "main()\n{\n    if (1 / 0) {}\n}\n",
            (3, 9, "division by zero in a constant expression"),
        ),
        (
            "main()\n{\n    goto nowhere;\n}\n",
            (3, 5, "the location nowhere was used, but isn't declared"),
        ),
        (
            "main()\n{\n    x = %idle;\n}\n",
            (3, 9, "can't use %anim without having a #using_animtree before the function"),
        ),
    ];

    for (source, (line, col, said)) in cases {
        assert_eq!(first(source), (*line, *col, said.to_string()), "{source:?}");
    }

    assert!(check("main()\n{\n    x = 1; ` \n}\n", "t.gsc", Game::Jup).is_empty());

    let (line, col, said) = first("main()\n{\n    x = $;\n}\n");
    assert_eq!((line, col), (3, 9));
    assert!(said.starts_with("token recognition error at: '$;'"), "{said}");
    assert!(check("#insert missing.gsh;\nmain() {}\n", "t.gsc", Game::Jup).is_empty());

    assert_eq!(
        first("#insert missing.gsh;\nmain() {}\n"),
        (1, 1, "can't read insert 'missing.gsh'".to_string())
    );
}

#[test]
fn check_never_panics() {
    let seeds: Vec<String> = scripts().iter().filter_map(|n| read(n)).collect();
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
        "?.",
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
        "-1",
        "1.5",
        "\"s\"",
        "&\"i\"",
        "#\"h\"",
        "#h",
        "%a",
        "$t",
        "#animtree",
        "#",
        "/#",
        "#/",
        "/*",
        "*/",
        "//",
        "\\",
        "\n",
        "#ifdef X\n",
        "#else\n",
        "#endif\n",
        "#define A 123456\n",
        "#insert x;\n",
        "0x",
        "0b",
        "'",
        "\u{e9}",
        "\0",
        "case",
        "default",
        "foreach",
        "in",
        "is",
        "not",
        "waittill",
        "notify",
        "function",
        "=>",
        "@",
        "<",
        ">",
        "...",
        "goto",
        "a:",
        "autoexec",
        "private",
        "class",
        "new",
        "var",
        "nop",
        "devop(1)",
        "&f",
        "builtin",
        "->",
    ];

    never_panics(2000, &seeds, &pieces, Random(0x2545f4914f6cdd1d), |_| Game::Jup);
}

#[test]
fn check_is_quick_on_a_large_script() {
    let body = read("mod.gsc").unwrap().replace("#namespace custom_mod;", "");
    let names = [
        "main",
        "on_connect",
        "is_bot",
        "on_spawn",
        "show_points",
        "watch_damage",
        "watch_buy",
        "give_armor",
        "announce_loop",
    ];

    let mut big = String::from("#namespace custom_big;\n");
    for i in 0..300 {
        let mut copy = body.replace("#using", "// #using");
        for name in names {
            copy = copy.replace(&format!("{name}("), &format!("{name}{i}("));
        }

        big.push_str(&copy);
    }

    let lines = big.lines().count();
    check(&big, "t.gsc", Game::Jup);
    let started = Instant::now();
    let found = check(&big, "t.gsc", Game::Jup);
    let took = started.elapsed();
    assert!(found.is_empty(), "{found:?}");

    eprintln!("checked {lines} lines of mwiii in {took:?}");
    assert!(took < Duration::from_secs(5));
}

#[test]
fn chains_too_long_are_refused_not_overflowed() {
    let chain = format!("main()\n{{\n    x = level{};\n}}\n", ".a".repeat(5000));
    assert_eq!(first(&chain).2, "expression nested too deeply");

    let sums = format!("main()\n{{\n    x = 1{};\n}}\n", " + 1".repeat(3000));
    assert!(compile(&sums, "t.gsc", Game::Jup, &read).is_ok());
}

#[test]
fn nesting_costs_what_it_holds() {
    let nested = |open: &str, inner: &str, close: &str, deep: usize| {
        format!(
            "main()\n{{\n    a = 1;\n    {}{inner}{};\n}}\n",
            open.repeat(deep),
            close.repeat(deep)
        )
    };

    let started = Instant::now();
    for game in [Game::Jup, Game::JupSp, Game::Bo6, Game::Bo7, Game::Mw4, Game::Mw4_1b, Game::Mw4_1a] {
        for (open, inner, close) in [
            ("[", "a", "]"),
            ("[[ ", "a", " ]]()"),
            ("[ a, ", "a", " ]"),
            ("[ [ ", "a", " ], a ]"),
        ] {
            let source = nested(open, inner, close, 300).replace("    [", "    x = [");
            let first = compile(&source, "t.gsc", game, &|_| None).unwrap_or_else(|m| panic!("{game:?} {open}: {m:?}"));
            let again = compile(&decompile(&first, game).unwrap(), "t.gsc", game, &|_| None).unwrap();
            assert_eq!(again.bytecode.len(), first.bytecode.len(), "{game:?} {open}");
        }

        let doubled = nested("a[", "1", "] = 1", 60);
        assert_eq!(
            compile(&doubled, "t.gsc", game, &|_| None).unwrap_err()[0].said,
            "expression too large"
        );
    }

    assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
}

fn laid_out_for_the_game(acts: &[u8], made: &Compiled, file: &str) -> Vec<u8> {
    let mut bytes = acts.to_vec();
    let mut copy = |at: usize, new: &[u8]| bytes[at..at + new.len()].copy_from_slice(new);
    let number = |at: usize| u32::from_le_bytes(acts[at..at + 4].try_into().unwrap()) as usize;
    let file = hash_in(Game::JupSp, "field", file).unwrap().to_le_bytes();
    copy(0x28, &made.bytecode[0x28..0x2c]);

    for export in 0..acts[0x18] as usize {
        let at = number(0x40) + 40 * export;
        copy(at + 24, &made.bytecode[at + 24..at + 32]);

        if acts[at + 16..at + 24] != [0; 8] {
            copy(at + 16, &file);
        }
    }

    let assembly = Context::new(Game::JupSp).assembly(made).unwrap();
    for thread in assembly.routines.iter().flat_map(|routine| &routine.instructions) {
        if thread.name.contains("ThreadCall") {
            let at = thread.offset as usize + 1;
            copy(at, &acts[at + 1..at + 5]);
            copy(at + 4, &acts[at..at + 1]);
        }
    }

    bytes
}

#[test]
fn the_campaigns_objects_are_acts_own_but_for_what_the_game_reads_another_way() {
    let source = include_str!("corpus_jup_sp/calls.gsc");
    let acts = include_bytes!("corpus_jup_sp/calls.mwiii_sp.gscc");
    let made = compile(source, "custom_scripts/calls.gsc", Game::JupSp, &read).unwrap();
    let want = laid_out_for_the_game(acts, &made, "custom_scripts\\calls");
    assert!(made.bytecode == want, "not acts' bytes");

    let text = decompile(&made, Game::JupSp).unwrap();
    assert!(text.contains("vm: jup 8a (pc)"), "{text}");
    assert!(decompile(&made, Game::Jup).as_ref() == Ok(&text));
    assert!(compile(&text, "custom_scripts/calls.gsc", Game::JupSp, &read).unwrap().bytecode == want);
}

#[test]
fn the_campaign_takes_what_its_own_scripts_have() {
    let long = "x".repeat(280);
    let source = format!(
        "#using_animtree(\"generic_human\");\nf(a)\n{{\n    x = %cower_idle@1;\n    y = %generic_human::cower_idle@23;\n    self childthread f(x);\n    self waittillmatch(a, \"end\");\n    return y + \"{long}\";\n}}\n"
    );

    let made = compile(&source, "x.gsc", Game::JupSp, &read).unwrap();
    let text = knowing(Game::JupSp, &source).decompile(&made).unwrap();
    for line in [
        "x = %cower_idle@1;",
        "y = %cower_idle@23;",
        "self childthread f( x );",
        "self waittillmatch( a, \"end\" );",
    ] {
        assert!(text.contains(line), "no {line:?} in\n{text}");
    }

    assert_eq!(compile(&text, "x.gsc", Game::JupSp, &read).unwrap().bytecode, made.bytecode);
    let said = compile(&source, "x.gsc", Game::Jup, &read).unwrap_err();
    assert!(said[0].said.starts_with("string too long"), "{said:?}");

    let listing = disassemble(&made, Game::JupSp);
    assert!(
        listing.contains("ScriptMethodThreadCallEndOn") && listing.contains("flags 0x01"),
        "{listing}"
    );
}

#[test]
fn a_name_that_starts_like_a_hash_is_a_name() {
    let source = "f(a)\n{\n    self.script_noteworthy = a;\n    level.var_0 = script_delay(self.script_delay);\n}\n";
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
        let made = compile(source, "x.gsc", game, &read).unwrap();
        for name in ["script_noteworthy", "script_delay"] {
            let hash = hash_in(game, "field", name).unwrap().to_le_bytes();
            assert!(made.bytecode.windows(8).any(|bytes| *bytes == hash), "{game:?} {name}");
        }

        let text = knowing(game, source).decompile(&made).unwrap();
        for part in ["self.script_noteworthy = ", "level.var_0 = script_delay( self.script_delay );"] {
            assert!(text.contains(part), "{game:?}: no {part:?} in\n{text}");
        }

        assert_eq!(compile(&text, "x.gsc", game, &read).unwrap().bytecode, made.bytecode, "{game:?}");
    }
}

#[test]
fn a_builtin_is_called_past_a_function_of_its_name() {
    let source = "iprintln(text) {}\nwaittillmatch(a) {}\nf(a)\n{\n    iprintln(1);\n    builtin::iprintln(1);\n    self builtin::iprintln(1);\n    self builtin::iprintlnbold(1);\n    x = &iprintln;\n    x = &builtin::iprintln;\n    x = &builtin method::iprintln;\n    x = &delete;\n    x = &builtin function::delete;\n    self builtin::waittillmatch(a, x);\n    a = randomint(1) + builtin::randomint(1);\n    self builtin [[ x ]](a);\n}\n";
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
        let pointer = "    self builtin [[ x ]](a);\n";
        let points = !matches!(game, Game::Mw4 | Game::Mw4_1b);
        let kept = if points { source.to_owned() } else { source.replace(pointer, "") };
        assert_eq!(compile(source, "x.gsc", game, &read).is_ok(), points, "{game:?}");

        let made = compile(&kept, "x.gsc", game, &read).unwrap();
        let text = knowing(game, &kept).decompile(&made).unwrap();
        let mut from = 0;
        for line in [
            "    iprintln( 1 );",
            "    builtin::iprintln( 1 );",
            "    self builtin::iprintln( 1 );",
            "    self iprintlnbold( 1 );",
            "    x = &iprintln;",
            "    x = &builtin::iprintln;",
            "    x = &builtin method::iprintln;",
            "    x = &builtin::delete;",
            "    x = &builtin function::delete;",
            "    self builtin::waittillmatch( a, x );",
            "    a = randomint( 1 ) + randomint( 1 );",
            "    self builtin [[ x ]]( a );",
        ]
        .into_iter()
        .take(if points { 12 } else { 11 })
        {
            let at = text[from..].find(line);
            from += at.unwrap_or_else(|| panic!("{game:?}: no {line:?} after byte {from} in\n{text}"));
        }

        assert_eq!(compile(&text, "x.gsc", game, &read).unwrap().bytecode, made.bytecode, "{game:?}");

        let listing = disassemble(&made, game);
        let count = |op: &str| listing.matches(op).count();
        assert_eq!((count("IW_GetBuiltinFunction"), count("IW_GetBuiltinMethod")), (2, 2), "{game:?}");
    }
}
