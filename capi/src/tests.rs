use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use crate::assembly::*;
use crate::context::*;
use crate::script::*;
use crate::zone::*;
use crate::*;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn header() -> String {
    std::fs::read_to_string(root().join("include/cinnabar.h")).unwrap()
}

fn sources() -> String {
    ["lib.rs", "context.rs", "script.rs", "assembly.rs", "zone.rs"]
        .iter()
        .map(|file| std::fs::read_to_string(root().join("src").join(file)).unwrap())
        .collect()
}

fn functions(text: &str, open: &str) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    let mut rest = text;
    while let Some(at) = rest.find(open) {
        rest = &rest[at + open.len()..];
        let Some(start) = rest.find("cinnabar_") else { break };
        let whole = match open {
            "CINNABAR_API" => &rest[..rest.find(';').unwrap()],
            _ => &rest[start..start + rest[start..].find('{').unwrap()],
        };

        let args = &whole[whole.find('(').unwrap() + 1..whole.rfind(')').unwrap()];
        let name = whole[..whole.find('(').unwrap()]
            .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap();

        let count = args.split(',').filter(|arg| !arg.trim().is_empty() && arg.trim() != "void").count();
        out.insert(name.to_string(), count);
    }

    out
}

#[test]
fn the_header_says_what_the_library_has() {
    let (header, sources) = (header(), sources());
    let said = functions(header.split("extern \"C\"").nth(1).unwrap(), "CINNABAR_API");
    let has = functions(&sources, "#[unsafe(no_mangle)]");
    assert!(has.len() > 45);
    assert_eq!(said, has, "write it again: docs/c.md#the-header");

    let consts: Vec<(&str, &str)> = sources
        .lines()
        .filter_map(|line| line.strip_prefix("pub const CINNABAR_")?.split_once(": "))
        .map(|(name, rest)| (name, rest.split(" = ").nth(1).unwrap().trim_end_matches(';')))
        .collect();

    assert!(consts.len() > 45);

    for (name, value) in consts {
        let value = value.replace("u64::MAX", "UINT64_MAX");
        assert!(header.contains(&format!("#define CINNABAR_{name} {value}\n")), "{name} {value}");
    }
}

#[test]
fn the_c_test_calls_every_function() {
    let test = std::fs::read_to_string(root().join("tests/plain.c")).unwrap();
    for name in functions(header().split("extern \"C\"").nth(1).unwrap(), "CINNABAR_API").keys() {
        assert!(test.contains(&format!("{name}(")), "{name}");
    }
}

#[test]
fn the_docs_name_every_function_and_constant() {
    let (header, docs) = (header(), std::fs::read_to_string(root().join("../docs/c.md")).unwrap());
    let named = functions(header.split("extern \"C\"").nth(1).unwrap(), "CINNABAR_API").into_keys();
    let consts = header.lines().filter_map(|line| line.strip_prefix("#define ")?.split_once(' '));
    for name in named.chain(consts.map(|(name, _)| name.to_string())) {
        assert!(docs.contains(&format!("`{name}`")), "{name}");
    }
}

macro_rules! laid_out {
    ($header:expr, $($name:literal, $of:ty: $($field:ident)+;)+) => {
        $({
            let whole = $header.split(concat!("typedef struct ", $name, "\n{\n")).nth(1).unwrap();
            let said: Vec<&str> = whole.split("\n}").next().unwrap().lines().map(|line| {
                line.trim_end_matches(';').rsplit([' ', '*']).next().unwrap()
            }).collect();
            let mut has = vec![$((std::mem::offset_of!($of, $field), stringify!($field))),+];
            has.sort_unstable();
            assert_eq!(said, has.iter().map(|(_, name)| *name).collect::<Vec<_>>(), $name);
        })+
    };
}

#[test]
fn the_header_lays_the_structs_out_as_the_library_does() {
    let header = header().replace("\r\n", "\n");
    laid_out!(header,
        "cinnabar_view", View: data size;
        "cinnabar_routine", Routine: name offset size first count;
        "cinnabar_instruction", Instruction: name operands operand_count offset size line col opcode routine;
        "cinnabar_define", Define: name text;
        "cinnabar_options", Options: size build devmap flags reserved defines define_count include user;
        "cinnabar_entry", Entry: name data size;
    );

    assert_eq!(header.matches("\n{\n").count(), 6);
}

#[test]
fn a_failure_of_cinnabars_own_is_not_the_scripts() {
    let mistake = |said: &str| {
        vec![cinnabar::Mistake {
            line: 3,
            col: 4,
            said: said.to_string(),
        }]
    };

    let own = Fault::from(mistake("internal compiler error"));
    assert_eq!((own.status, own.line, own.col), (CINNABAR_INTERNAL, 0, 0));

    let scripts = Fault::from(mistake("syntax error"));
    assert_eq!((scripts.status, scripts.line, scripts.col), (CINNABAR_MISTAKE, 3, 4));
    assert_eq!(Fault::unreadable("internal decompiler error".to_string()).status, CINNABAR_INTERNAL);
    assert_eq!(Fault::unreadable("cut short".to_string()).status, CINNABAR_UNREADABLE);
}

#[test]
#[ignore = "needs cbindgen on the path"]
fn the_header_is_cbindgens_own() {
    let out = std::process::Command::new("cbindgen")
        .args(["--quiet", "--config", "cbindgen.toml", "--crate", "cinnabar-c", "."])
        .current_dir(root())
        .output()
        .unwrap();

    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n"),
        header().replace("\r\n", "\n")
    );
}

#[test]
#[ignore = "needs cmake and a c++ compiler"]
fn c_and_cpp_call_it() {
    let build = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/cmake");
    let run = |program: &str, args: &[&str]| {
        let out = std::process::Command::new(program).args(args).current_dir(&build).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{program} {args:?}\n{said}");
    };

    std::fs::create_dir_all(&build).unwrap();
    let source = root().join("..");
    run("cmake", &["-S", source.to_str().unwrap(), "-B", ".", "-DCINNABAR_TESTS=ON"]);
    run("cmake", &["--build", ".", "--config", "Release"]);
    run("ctest", &["-C", "Release", "--output-on-failure", "--no-tests=error"]);
}

#[test]
fn games_and_kinds_go_by_cinnabars_names() {
    assert_eq!(GAMES.len(), cinnabar::Game::ALL.len());
    assert_eq!(KINDS.len(), cinnabar::Kind::ALL.len());

    for (n, (number, game, name)) in GAMES.iter().enumerate() {
        assert_eq!((*number as usize, name.trim_end_matches('\0')), (n + 1, game.name()));

        let named = unsafe { CStr::from_ptr(cinnabar_game_name(*number)) };
        assert_eq!(unsafe { cinnabar_game_from_name(named.as_ptr(), CINNABAR_NUL) }, *number);
    }

    for (n, (number, kind, name)) in KINDS.iter().enumerate() {
        assert_eq!((*number as usize, name.trim_end_matches('\0')), (n + 1, kind.name()));

        let named = unsafe { CStr::from_ptr(cinnabar_kind_name(*number)) };
        assert_eq!(unsafe { cinnabar_kind_from_name(named.as_ptr(), CINNABAR_NUL) }, *number);
    }

    assert!(cinnabar_game_name(0).is_null() && cinnabar_kind_name(0).is_null());
}

unsafe fn said(fault: *mut Fault) -> (Status, String) {
    unsafe {
        let out = (
            cinnabar_fault_status(fault),
            CStr::from_ptr(cinnabar_fault_said(fault, null_mut()))
                .to_string_lossy()
                .into_owned(),
        );

        cinnabar_fault_free(fault);

        out
    }
}

unsafe fn written(buffer: *mut Buffer) -> Vec<u8> {
    unsafe {
        let mut size = 0;
        let data = cinnabar_buffer_data(buffer, &mut size);
        let out = std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec();
        assert_eq!(data.add(size).read(), 0);

        cinnabar_buffer_free(buffer);

        out
    }
}

const SOURCE: &str = "#include maps\\lib;\nmain()\n{\n    x = own( \"caf\\\"\" );\n    helper( x );\n}\n";

unsafe extern "C" fn reads(user: *mut c_void, name: *const c_char, size: usize, file: *mut Included) {
    unsafe {
        assert_eq!(CStr::from_ptr(name).to_bytes(), b"maps/lib.gsc");
        assert_eq!(size, 12);

        let context: *mut Context = user.cast();
        let text = "helper( a )\n{\n}\n";
        cinnabar_include_refuse(file, c"changed its mind".as_ptr(), CINNABAR_NUL);
        cinnabar_include_functions(file, c"helper\n".as_ptr(), 7);
        cinnabar_include_source(file, text.as_ptr().cast(), text.len());

        let mut script = null_mut();
        let made = cinnabar_compile(
            context,
            text.as_ptr().cast(),
            text.len(),
            name,
            size,
            null(),
            &mut script,
            null_mut(),
        );

        assert_eq!(made, CINNABAR_OK);

        cinnabar_include_script(file, script);
        cinnabar_script_free(script);
    }
}

#[test]
fn a_script_goes_there_and_back() {
    unsafe {
        let context = cinnabar_context_new(CINNABAR_IW6);
        let mut id = 0;
        assert_eq!(
            cinnabar_add(context, CINNABAR_FUNCTION, c"own".as_ptr(), 3, CINNABAR_ANY, &mut id, null_mut()),
            CINNABAR_OK
        );

        let options = Options {
            size: size_of::<Options>(),
            build: CINNABAR_DEV,
            devmap: CINNABAR_DEVMAP_WITH,
            flags: 0,
            reserved: 0,
            defines: null(),
            define_count: 0,
            include: Some(reads),
            user: context.cast(),
        };

        let (mut script, mut fault, mut text) = (null_mut(), null_mut(), null_mut());
        let made = cinnabar_compile(
            context,
            SOURCE.as_ptr().cast(),
            SOURCE.len(),
            c"t.gsc".as_ptr(),
            CINNABAR_NUL,
            &options,
            &mut script,
            &mut fault,
        );

        assert_eq!(made, CINNABAR_OK);
        assert_eq!(cinnabar_decompile(context, script, &mut text, &mut fault), CINNABAR_OK);

        let source = String::from_utf8(written(text)).unwrap();
        assert!(
            source.contains("own( \"caf\\\"\" )") && source.contains("maps\\lib::helper( "),
            "{source}"
        );

        let mut assembly = null_mut();
        assert_eq!(cinnabar_assembly_new(context, script, &mut assembly, &mut fault), CINNABAR_OK);

        let (mut routines, mut count) = (0, 0);
        let first = cinnabar_assembly_routines(assembly, &mut routines);
        let list = std::slice::from_raw_parts(cinnabar_assembly_instructions(assembly, &mut count), count);
        assert_eq!((routines, (*first).first, (*first).count), (1, 0, count));

        for instruction in list {
            let name = std::slice::from_raw_parts(instruction.name.data.cast::<u8>(), instruction.name.size);
            assert!(name.starts_with(b"OP_") && instruction.routine == 0);

            let operands: &[View] = match instruction.operand_count {
                0 => &[],
                count => std::slice::from_raw_parts(instruction.operands, count),
            };

            assert!(
                operands
                    .iter()
                    .all(|operand| CStr::from_ptr(operand.data).count_bytes() == operand.size)
            );

            for within in 0..instruction.size {
                assert!(std::ptr::eq(
                    cinnabar_assembly_at(assembly, instruction.offset + within),
                    instruction
                ));
            }
        }

        cinnabar_assembly_free(assembly);
        cinnabar_script_free(script);
        cinnabar_context_free(context);
    }
}

#[test]
fn what_is_missing_or_wrong_is_said() {
    unsafe {
        let (mut fault, mut script, mut text): (*mut Fault, *mut Script, *mut Buffer) = (null_mut(), null_mut(), null_mut());
        assert_eq!(cinnabar_decompile(null(), null(), &mut text, &mut fault), CINNABAR_MISUSE);
        assert_eq!(said(fault), (CINNABAR_MISUSE, "no context given".to_string()));

        let context = cinnabar_context_new(CINNABAR_H2);
        assert_eq!(cinnabar_decompile(context, null(), null_mut(), &mut fault), CINNABAR_MISUSE);
        assert_eq!(said(fault).1, "nowhere to put what is made");

        assert_eq!(
            cinnabar_script_new(c"x".as_ptr().cast(), CINNABAR_NUL, null(), 0, null(), 0, &mut script, &mut fault),
            CINNABAR_MISUSE
        );

        assert!(said(fault).1.contains("give their size"));
        assert_eq!(
            cinnabar_script_new(null(), 4, null(), 0, null(), 0, &mut script, null_mut()),
            CINNABAR_MISUSE
        );

        assert!(script.is_null());

        let junk = [7u8; 40];
        assert_eq!(
            cinnabar_script_new(
                junk.as_ptr().cast(),
                40,
                junk.as_ptr().cast(),
                40,
                null(),
                0,
                &mut script,
                null_mut()
            ),
            CINNABAR_OK
        );

        for read in [cinnabar_decompile, cinnabar_disassemble, cinnabar_script_file] {
            let status = read(context, script, &mut text, &mut fault);
            match status {
                CINNABAR_OK => drop(written(text)),
                _ => assert_eq!(said(fault).0, CINNABAR_UNREADABLE),
            }
        }

        cinnabar_script_free(script);

        for (size, more, want) in [
            (0, 0, CINNABAR_MISUSE),
            (size_of::<usize>(), 0, CINNABAR_OK),
            (120, 0, CINNABAR_OK),
            (120, 1, CINNABAR_MISUSE),
        ] {
            let mut wide = [0usize; 32];
            wide[0] = size;
            wide[size.min(120) / size_of::<usize>() - (size > 0) as usize] |= more;

            let source = "main()\n{\n}\n";
            let found = cinnabar_check(
                context,
                source.as_ptr().cast(),
                source.len(),
                null(),
                0,
                wide.as_ptr().cast(),
                null_mut(),
            );

            assert_eq!(found, want, "{size} {more}");
        }

        let mut zone = null_mut();
        assert_eq!(
            cinnabar_zone_open(junk.as_ptr().cast(), 40, &mut zone, &mut fault),
            CINNABAR_UNREADABLE
        );

        assert_eq!(said(fault).1, "not a supported fastfile");
        assert_eq!((cinnabar_zone_game(zone), cinnabar_zone_scripts(zone, null_mut())), (0, null()));

        cinnabar_context_free(context);
    }
}

#[test]
fn a_copy_and_a_shared_list_live_on() {
    unsafe {
        let context = cinnabar_context_new(CINNABAR_BO7);
        assert_eq!(cinnabar_learn(context, c"one\ntwo\r\nthree".as_ptr(), CINNABAR_NUL), 3);

        let copy = cinnabar_context_copy(context);
        let other = cinnabar_context_new(CINNABAR_JUP);
        cinnabar_share(other, context);
        cinnabar_share(other, other);
        cinnabar_context_free(context);

        for held in [copy, other] {
            let (mut id, mut name) = (0, [1 as c_char; 8]);
            assert_eq!(cinnabar_id(held, CINNABAR_FUNCTION, c"two".as_ptr(), 3, &mut id), CINNABAR_OK);
            assert_eq!(cinnabar_name(held, CINNABAR_FUNCTION, id, name.as_mut_ptr(), 8), 3);
            assert_eq!(CStr::from_ptr(name.as_ptr()), c"two");
            assert_eq!(cinnabar_name(held, CINNABAR_FUNCTION, id ^ 1, name.as_mut_ptr(), 8), 0);
            assert!(cinnabar_shown(held, CINNABAR_FUNCTION, id ^ 1, null_mut(), 0) > 9);

            cinnabar_context_free(held);
        }
    }
}
