use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cinnabar::{Build, Game, check, check_with, compile, compile_build, disassemble, files};

fn corpus() -> PathBuf
{
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus_jup")
}

fn read(file: &str) -> Option<String>
{
    std::fs::read_to_string(corpus().join(file)).ok()
}

fn fnv(bytes: &[u8]) -> u64
{
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes
    {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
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

#[test]
fn corpus_keeps_its_bytes()
{
    let golden_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_jup.txt");
    let mut lines = vec![
        "# cinnabar's own mwiii output for each corpus script, acts' but for the random byte of `!`:".to_string(),
        "# script build, then the .gscc's length and fnv-1a 64".to_string(),
    ];
    for file in scripts()
    {
        let source = read(&file).unwrap();
        for (kind, build) in [("dev", Build::Dev), ("prod", Build::Prod)]
        {
            let name = format!("custom_scripts/{file}");
            let out = match compile_build(&source, &name, Game::Jup, build, &read)
            {
                Ok(c) => c,
                Err(m) => panic!("{file} {kind}: {m:?}"),
            };
            lines.push(format!("{file} {kind} {} {:016x}", out.bytecode.len(), fnv(&out.bytecode)));
        }
    }
    let got = lines.join("\n") + "\n";
    if std::env::var_os("CINNABAR_BLESS_JUP").is_some()
    {
        std::fs::write(&golden_path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&golden_path).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(got, want, "the mwiii corpus compiled differently; bless it only if that was meant");
}

#[test]
fn compiles_are_deterministic()
{
    for file in scripts()
    {
        let source = read(&file).unwrap();
        let a = compile(&source, "custom_scripts/x.gsc", Game::Jup, &read).unwrap();
        let b = compile(&source, "custom_scripts/x.gsc", Game::Jup, &read).unwrap();
        assert_eq!(a, b, "{file}");
        assert!(!disassemble(&a, Game::Jup).contains("couldn't"), "{file}");
    }
}

#[test]
fn files_are_what_each_tool_writes()
{
    let jup = compile("main() {}", "custom_scripts/x.gsc", Game::Jup, &read).unwrap();
    let out = files(&jup, Game::Jup, Build::Dev);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, ".gscc");
    assert_eq!(out[0].1, jup.bytecode);
    assert_eq!(u64::from_le_bytes(out[0].1[..8].try_into().unwrap()), 0x00000A0D4353478B);

    let iw = compile("main()\n{\n    x = \"a\";\n}\n", "t.gsc", Game::Iw8, &read).unwrap();
    for build in [Build::Dev, Build::Prod]
    {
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
fn the_command_line_names_the_gscc_as_acts_does()
{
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
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_cinnabar"))
        .args([
            "compile",
            script.to_str().unwrap(),
            "-g",
            "mwiii",
            "-o",
            dir.join("x.bin").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let unnamed = std::fs::read(dir.join("x.bin.gscc")).unwrap();
    assert_eq!(&unnamed[8..16], &[0u8; 8]);
}

fn first(source: &str) -> (usize, usize, String)
{
    let found = check_with(source, "t.gsc", Game::Jup, &read);
    let m = found.first().unwrap_or_else(|| panic!("no mistake in {source:?}"));
    (m.line, m.col, m.said.clone())
}

#[test]
fn mistakes_carry_their_place()
{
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
            "main()\n{\n    x = &iprintln;\n}\n",
            (3, 9, "getter for builtin methods not implemented in this vm yet"),
        ),
        ("main()\n{\n    a.size = 1;\n}\n", (3, 5, "unknown variable: a")),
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
    for (source, (line, col, said)) in cases
    {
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
fn check_never_panics()
{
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
    let mut state: u64 = 0x2545f4914f6cdd1d;
    let mut next = move |n: usize| -> usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n.max(1) as u64) as usize
    };
    let mut slowest = Duration::ZERO;
    for _ in 0..2000
    {
        let mut text: Vec<char> = seeds[next(seeds.len())].chars().collect();
        for _ in 0..1 + next(4)
        {
            let at = next(text.len() + 1);
            match next(3)
            {
                0 =>
                {
                    let piece: Vec<char> = pieces[next(pieces.len())].chars().collect();
                    text.splice(at..at, piece);
                }
                1 =>
                {
                    let end = (at + 1 + next(8)).min(text.len());
                    text.drain(at.min(end)..end);
                }
                _ =>
                {
                    let from = next(text.len() + 1);
                    let end = (from + next(12)).min(text.len());
                    let copy: Vec<char> = text[from..end].to_vec();
                    text.splice(at..at, copy);
                }
            }
        }
        let source: String = text.into_iter().collect();
        let started = Instant::now();
        let found = check(&source, "t.gsc", Game::Jup);
        slowest = slowest.max(started.elapsed());
        assert!(found.len() <= 1);
        if let Some(m) = found.first()
        {
            assert!(
                m.line >= 1 && m.col >= 1 && !m.said.is_empty() && m.said != "internal compiler error",
                "{source:?} -> {m:?}"
            );
        }
    }
    assert!(slowest < Duration::from_secs(10), "a check took {slowest:?}");
}

#[test]
fn check_is_quick_on_a_large_script()
{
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
    for i in 0..300
    {
        let mut copy = body.replace("#using", "// #using");
        for name in names
        {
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
fn chains_too_long_are_refused_not_overflowed()
{
    let chain = format!("main()\n{{\n    x = level{};\n}}\n", ".a".repeat(5000));
    assert_eq!(first(&chain).2, "expression nested too deeply");
    let sums = format!("main()\n{{\n    x = 1{};\n}}\n", " + 1".repeat(3000));
    assert!(compile(&sums, "t.gsc", Game::Jup, &read).is_ok());
}
