use std::path::Path;
use std::process::{Command, Output};

use cinnabar::{Build, Game};

const SOURCE: &str = "init()\n{\n    level.rounds = 3;\n    level thread watch();\n}\n\nwatch()\n{\n    wait 1;\n}\n";

fn gscbin(game: Game) -> Vec<u8>
{
    let compiled = cinnabar::compile(SOURCE, "maps/mp/alien/_hive", game, &|_| None).unwrap();
    cinnabar::files(&compiled, game, Build::default()).into_iter().next().unwrap().1
}

fn run(args: &[&str]) -> Output
{
    Command::new(env!("CARGO_BIN_EXE_cinnabar")).args(args).output().unwrap()
}

fn record(name: &str, gscbin: &[u8]) -> Vec<u8>
{
    let (_, packed, made, bytecode) = cinnabar::carve::gscbin(gscbin).unwrap();
    let mut out = u64::MAX.to_le_bytes().to_vec();
    for len in [packed.len(), made, bytecode.len(), 0]
    {
        out.extend((len as u32).to_le_bytes());
    }
    out.extend((u64::MAX - 1).to_le_bytes());
    out.extend(u64::MAX.to_le_bytes());
    out.extend(name.as_bytes());
    out.push(0);
    out.extend(packed);
    out.extend(bytecode);
    out
}

fn ghosts(holds: &[u8]) -> Vec<u8>
{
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
fn a_gscbin_is_read_back_as_its_source_or_its_listing_and_never_without_its_game()
{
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
fn a_ghosts_zone_gives_its_scripts_and_their_source_inside_the_folder_alone()
{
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
        ran.status.success() && said.contains("found 3 scripts") && said.contains("IWffu100 version 0x235 (ghosts)") && said.contains("wrote 2 scripts"),
        "{said}"
    );
    let out = dir.join("mp_alien_town");
    for script in ["maps/mp/alien/_hive", "maps/mp/mp_alien_town_fx"]
    {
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
fn acts_gscc_line_writes_acts_file()
{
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
