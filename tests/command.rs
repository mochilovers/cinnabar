use std::path::Path;
use std::process::{Command, Output};

use cinnabar::{Build, Game};

const SOURCE: &str = "init()\n{\n    level.rounds = 3;\n    level thread watch();\n}\n\nwatch()\n{\n    wait 1;\n}\n";

const FOLLOWS: u64 = 0xFDFD_FDFF_FFFF_FFFF;

fn gscbin(game: Game) -> Vec<u8> {
    let compiled = cinnabar::compile(SOURCE, "maps/mp/alien/_hive", game, &|_| None).unwrap();

    cinnabar::files(&compiled, game, Build::default()).into_iter().next().unwrap().1
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cinnabar")).args(args).output().unwrap()
}

fn record(name: &str, gscbin: &[u8]) -> Vec<u8> {
    let (_, packed, made, bytecode) = cinnabar::carve::gscbin(gscbin).unwrap();
    let mut out = FOLLOWS.to_le_bytes().to_vec();
    for len in [packed.len(), made, bytecode.len(), 0] {
        out.extend((len as u32).to_le_bytes());
    }

    out.extend(FOLLOWS.to_le_bytes());
    out.extend(FOLLOWS.to_le_bytes());
    out.extend(name.as_bytes());
    out.push(0);
    out.extend(packed);
    out.extend(bytecode);

    out
}

fn ghosts(holds: &[u8]) -> Vec<u8> {
    let mut file = b"IWffu100".to_vec();
    file.extend(0x235u32.to_le_bytes());
    file.extend([1, 3, 8, 4]);
    file.extend([0u8; 12 + 16]);
    file.extend((holds.len() as u64).to_le_bytes());
    file.extend([0u8; 8 + 7 * 8]);
    file.extend(holds);

    file
}

#[test]
fn a_gscbin_is_read_back_as_its_source_or_its_listing_and_never_without_its_game() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_decompile");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("_hive.gscbin");
    std::fs::write(&file, gscbin(Game::Iw6)).unwrap();

    let source = run(&["decompile", file.to_str().unwrap(), "-g", "ghosts"]);
    let text = String::from_utf8_lossy(&source.stdout);
    assert!(
        source.status.success() && text.contains("level.rounds = 3;") && text.contains("wait 1;"),
        "{text}"
    );

    let again = cinnabar::compile(&text, "maps/mp/alien/_hive", Game::Iw6, &|_| None).unwrap();
    assert_eq!(again.bytecode, cinnabar::carve::compiled(&gscbin(Game::Iw6)).unwrap().bytecode);

    let listing = run(&["decompile", file.to_str().unwrap(), "-g", "iw6", "--asm"]);
    assert!(listing.status.success() && String::from_utf8_lossy(&listing.stdout).lines().count() > 5);

    let out = dir.join("_hive.gsc");
    assert!(
        run(&["decompile", file.to_str().unwrap(), "-g", "iw6", "-o", out.to_str().unwrap()])
            .status
            .success()
    );

    assert_eq!(std::fs::read_to_string(&out).unwrap(), text);

    let blind = run(&["decompile", file.to_str().unwrap()]);
    assert!(!blind.status.success() && String::from_utf8_lossy(&blind.stderr).contains("-g <game>"));

    std::fs::write(dir.join("words.txt"), "no script here").unwrap();
    assert!(
        !run(&["decompile", dir.join("words.txt").to_str().unwrap(), "-g", "iw6"])
            .status
            .success()
    );
}

#[test]
fn a_folder_gives_each_script_under_it_and_says_which_did_not_come_back() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_folder");
    let _ = std::fs::remove_dir_all(&dir);
    let given = dir.join("in");
    std::fs::create_dir_all(given.join("maps/mp")).unwrap();
    std::fs::create_dir_all(given.join("none")).unwrap();

    for n in 0..40 {
        std::fs::write(given.join(format!("maps/mp/_{n}.gscbin")), gscbin(Game::Iw6)).unwrap();
    }

    std::fs::write(given.join("maps/words.txt"), "no script here").unwrap();
    std::fs::write(given.join("z.luac"), include_bytes!("luac/demo.luac")).unwrap();
    let (given, out) = (format!("{}/", given.to_str().unwrap()), dir.join("out"));
    let given = given.as_str();
    assert_eq!(run(&["decompile", given, "-g", "iw6"]).status.code(), Some(2));

    let ran = run(&["decompile", given, "-g", "iw6", "-o", out.to_str().unwrap()]);
    let (said, wrong) = (String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    assert_eq!(ran.status.code(), Some(1));
    assert!(said.contains(&format!("decompiled 40 of 41 scripts from {given} into")), "{said}");
    assert_eq!(wrong.lines().count(), 1, "{wrong}");
    assert!(wrong.starts_with(&format!("{given}z.luac: ")), "{wrong}");

    let want = String::from_utf8(run(&["decompile", &format!("{given}maps/mp/_7.gscbin"), "-g", "iw6"]).stdout).unwrap();
    for n in 0..40 {
        assert_eq!(std::fs::read_to_string(out.join(format!("maps/mp/_{n}.gsc"))).unwrap(), want);
    }

    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn a_letter_outside_ascii_goes_through_a_file_and_a_pipe_as_its_byte() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_letters");
    std::fs::create_dir_all(&dir).unwrap();
    let source = b"init()\n{\n    level.said = \"caf\xe9 \xc3\xa9\";\n}\n";
    let said = b"\"caf\xe9 \xc3\xa9\"";

    for game in ["iw6", "mwiii", "bo7", "mw4"] {
        let [first, read, second] = ["first.gsc", "read.gsc", "second.gsc"].map(|name| dir.join(format!("{game}_{name}")));
        std::fs::write(&first, source).unwrap();
        let build = |file: &Path| {
            let out = file.with_extension("made");
            let paths = [file, &out].map(|path| path.to_str().unwrap());
            let ran = run(&["compile", paths[0], "-g", game, "--name", "x", "-o", paths[1]]);
            assert!(ran.status.success(), "{game}: {ran:?}");

            match game {
                "iw6" => out,
                _ => file.with_extension("made.gscc"),
            }
        };

        let made = build(&first);
        let args = ["decompile", made.to_str().unwrap(), "-g", game];
        let piped = run(&args).stdout;
        assert!(piped.windows(said.len()).any(|at| at == said), "{game}: {piped:?}");

        assert!(run(&[&args[..], &["-o", read.to_str().unwrap()]].concat()).status.success());
        assert_eq!(std::fs::read(&read).unwrap(), piped, "{game}");

        std::fs::copy(&read, &second).unwrap();
        assert_eq!(std::fs::read(build(&second)).unwrap(), std::fs::read(&made).unwrap(), "{game}");
    }
}

#[test]
fn a_ghosts_zone_gives_its_scripts_and_their_source_inside_the_folder_alone() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_zone");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut holds = vec![0u8; 40];
    holds.extend(record("maps/mp/alien/_hive.gsc", &gscbin(Game::Iw6)));
    holds.extend(record("1388", &gscbin(Game::Iw6)));
    holds.extend(record("../../escape.gsc", &gscbin(Game::Iw6)));
    let file = dir.join("mp_alien_town.ff");
    std::fs::write(&file, ghosts(&holds)).unwrap();

    let ran = run(&["zone", file.to_str().unwrap()]);
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(
        ran.status.success()
            && said.contains("found 3 scripts")
            && said.contains("IWffu100 version 0x235 (ghosts)")
            && said.contains("wrote 2 scripts"),
        "{said}"
    );

    let out = dir.join("mp_alien_town");
    for script in ["maps/mp/alien/_hive", "maps/mp/mp_alien_town_fx"] {
        assert_eq!(std::fs::read(out.join(format!("{script}.gscbin"))).unwrap(), gscbin(Game::Iw6));
        assert!(
            std::fs::read_to_string(out.join(format!("{script}.gsc")))
                .unwrap()
                .contains("level.rounds = 3;"),
            "{script}"
        );
    }

    assert!(!dir.join("escape.gscbin").exists() && !Path::new(env!("CARGO_TARGET_TMPDIR")).join("escape.gscbin").exists());
    assert!(String::from_utf8_lossy(&ran.stderr).contains("leaves the output folder"));

    let mut short = ghosts(&holds);
    short.truncate(short.len() - 9);
    std::fs::write(&file, short).unwrap();
    assert!(!run(&["zone", file.to_str().unwrap()]).status.success());
}

#[test]
fn the_fastfile_the_c_tests_read_is_the_one_built_here() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("capi/tests/ghosts.ff");
    let mut holds = vec![0u8; 40];
    holds.extend(record("maps/mp/alien/_hive.gsc", &gscbin(Game::Iw6)));

    let file = ghosts(&holds);
    if std::env::var_os("CINNABAR_BLESS_CAPI").is_some() {
        std::fs::write(&path, &file).unwrap();
    }

    assert_eq!(std::fs::read(&path).unwrap(), file);
}

#[test]
fn a_folder_of_sources_is_compiled_like_each_one_alone() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_compile_folder");
    let _ = std::fs::remove_dir_all(&dir);
    let given = dir.join("in");
    std::fs::create_dir_all(given.join("maps/mp")).unwrap();

    std::fs::write(given.join("maps/bad.gsc"), "init()\n{\n    x = ;\n}\n").unwrap();
    std::fs::write(given.join("maps/words.txt"), "no script here").unwrap();
    let [from, out, alone] = [given.clone(), dir.join("out"), dir.join("alone")].map(|path| path.to_str().unwrap().to_string());

    for (game, end) in [("iw6", "gscbin"), ("t9", "gscc"), ("bo6", "gscc")] {
        let source = match game {
            "iw6" => SOURCE.to_string(),
            _ => format!("function {}", SOURCE.replace("\n\nwatch", "\n\nfunction watch")),
        };

        for n in 0..20 {
            std::fs::write(given.join(format!("maps/mp/_{n}.gsc")), &source).unwrap();
        }

        assert_eq!(run(&["compile", &from, "-g", game]).status.code(), Some(2));
        assert_eq!(
            run(&["compile", &from, "-g", game, "-o", &out, "--name", "x"]).status.code(),
            Some(2)
        );

        let ran = run(&["compile", &from, "-g", game, "-o", &out, "--root", &from]);
        let (said, wrong) = (String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        assert_eq!(ran.status.code(), Some(1), "{wrong}");
        assert_eq!(said.trim_end(), format!("compiled 20 of 21 scripts from {from} into {out}"));
        assert!(wrong.contains("bad.gsc:3:"), "{wrong}");

        let file = given.join("maps/mp/_7.gsc");
        let name = ["--name", "maps/mp/_7.gsc"];
        assert!(
            run(&["compile", file.to_str().unwrap(), "-g", game, "-o", &alone, name[0], name[1]])
                .status
                .success()
        );

        let one = [alone.clone(), format!("{alone}.{end}")]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
            .unwrap();

        assert!(
            std::fs::read(Path::new(&out).join(format!("maps/mp/_7.{end}"))).unwrap() == one,
            "{game}"
        );
        let _ = std::fs::remove_file(&alone);
    }
}

#[test]
fn a_csc_is_a_client_script() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_client");
    std::fs::create_dir_all(dir.join("maps/mp")).unwrap();
    std::fs::write(dir.join("maps/mp/lib.csc"), "go( a )\n{\n}\n").unwrap();
    let source = "#include maps\\mp\\lib;\n\nmain()\n{\n    go( 1 );\n    maps\\mp\\other::go( 1 );\n}\n";
    std::fs::write(dir.join("x.csc"), source).unwrap();
    std::fs::write(dir.join("x.gsc"), source).unwrap();

    let at = |name: &str| dir.join(name).to_str().unwrap().to_string();
    for game in ["iw8", "iw8_120", "s4"] {
        let options = cinnabar::Options {
            client: true,
            ..Default::default()
        };

        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok().into();
        let context = cinnabar::Context::new(Game::from_name(game).unwrap());
        let want = context.compile(source, &at("x.csc").replace('\\', "/"), &options, &read).unwrap();
        assert!(run(&["compile", &at("x.csc"), "-g", game, "-o", &at("x.gscbin")]).status.success());

        let made = cinnabar::carve::compiled(&std::fs::read(at("x.gscbin")).unwrap()).unwrap();
        assert_eq!((&made.bytecode, &made.stack), (&want.bytecode, &want.stack));

        assert!(
            run(&["decompile", &at("x.gscbin"), "-g", game, "-o", &at("again.csc")])
                .status
                .success()
        );

        assert!(
            run(&["compile", &at("again.csc"), "-g", game, "-o", &at("again.gscbin")])
                .status
                .success()
        );

        assert_eq!(
            cinnabar::carve::compiled(&std::fs::read(at("again.gscbin")).unwrap())
                .unwrap()
                .stack,
            made.stack
        );

        assert!(run(&["check", &at("x.csc"), "-g", game]).status.success());
        assert!(!run(&["compile", &at("x.gsc"), "-g", game]).status.success());
        assert!(run(&["compile", &at("x.gsc"), "-g", game, "--name", "maps/x.csc"]).status.success());
    }
}

#[test]
fn the_last_of_a_repeated_flag_counts_and_a_bad_line_is_refused_with_2() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_line");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("x.gsc");
    std::fs::write(&source, "main()\n{\n    level.x = ONE + TWO;\n}\n").unwrap();
    let source = source.to_str().unwrap();
    let listing = |flags: &[&str]| run(&[&["compile", source, "--asm", "-DONE=1"], flags].concat());
    let want = listing(&["-g", "iw5", "-DTWO=2"]).stdout;
    assert!(!want.is_empty());

    for flags in [
        &["-g", "iw8", "-g", "iw5", "-DTWO=2"][..],
        &["--game=iw8", "-giw5", "--prod", "--prod", "-DTWO=2"],
    ] {
        assert_eq!(listing(flags).stdout, want, "{flags:?}");
    }

    for flags in [
        &["-DTWO=2"][..],
        &["-g", "t6"],
        &["-g", "iw5", "-D"],
        &["-g", "iw5", "-D="],
        &["-g", "iw5", "--nope"],
        &["-g", "iw5", "y.gsc"],
        &["-g", "iw5", "-p", "bo6"],
    ] {
        let ran = listing(flags);
        assert_eq!((ran.status.code(), ran.stdout.is_empty()), (Some(2), true), "{flags:?}");
        assert!(String::from_utf8_lossy(&ran.stderr).starts_with("error: "), "{flags:?}");
    }

    assert_eq!(run(&[]).status.code(), Some(2));
    assert_eq!(run(&["nope"]).status.code(), Some(2));
    assert!(run(&["--help"]).status.success() && run(&["gscc", "--help"]).status.success());
}

#[test]
fn a_list_of_names_is_shown_in_a_decompile_a_listing_and_a_folder() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("command_names");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    let compiled = cinnabar::compile(SOURCE, "", Game::Bo7, &|_| None).unwrap();
    let [file, first, second, out] = ["in/x.gscc", "first.txt", "second.txt", "out"].map(|name| dir.join(name));
    std::fs::write(&file, &compiled.bytecode).unwrap();
    std::fs::write(&first, "rounds\n").unwrap();
    std::fs::write(&second, "watch\n").unwrap();

    let folder = dir.join("in");
    let [folder, file, first, second, out] = [&folder, &file, &first, &second, &out].map(|path| path.to_str().unwrap());
    let names = ["--names", first, "--names", second];
    let shown = |flags: &[&str]| String::from_utf8(run(&[&["decompile", file], flags].concat()).stdout).unwrap();

    assert!(!shown(&[]).contains("rounds"));
    assert!(shown(&names).contains("level.rounds = 3;") && shown(&names).contains("watch()"));
    assert!(shown(&[&names[..], &["--asm"]].concat()).contains("sub:watch "));

    assert!(run(&[&["decompile", folder, "-o", out], &names[..]].concat()).status.success());
    assert_eq!(std::fs::read_to_string(dir.join("out/x.gsc")).unwrap(), shown(&names));

    let refused = run(&["decompile", file, "--names", dir.join("none.cdb").to_str().unwrap()]);
    assert_eq!((refused.status.code(), refused.stdout.is_empty()), (Some(2), true));
}

#[test]
fn acts_gscc_line_writes_acts_file() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("corpus_bo6");
    let dir = std::env::temp_dir().join(format!("cinnabar-gscc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let out = dir.join("defined");
    let source = corpus.join("defined.gsc");
    let ran = run(&[
        "gscc",
        source.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "-g",
        "bo6",
        "-p",
        "bo6",
        "-DBO6",
        "-DSCALE=3",
        "--name",
        "custom_scripts/defined.gsc",
    ]);

    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));

    let got = std::fs::read(dir.join("defined.gscc")).unwrap();
    let acts = std::fs::read(corpus.join("defined.d.gscc")).unwrap();
    assert_eq!(got, acts);

    let refused = run(&["gscc", source.to_str().unwrap(), "-g", "mwiii", "-p", "bo6"]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("unknown platform"));

    let _ = std::fs::remove_dir_all(&dir);
}
