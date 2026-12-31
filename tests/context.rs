mod corpora;

use std::assert_matches;
use std::collections::HashSet;
use std::sync::Arc;

use cinnabar::sense::{GAMES, Index, problems};
use cinnabar::{
    Build, Compiled, Context, Define, Game, Include, Kind, Known, Mistake, Options, Refused, bytes_of, compile_build, compile_defined,
    decompile, text_of,
};
use corpora::{Row, rows, sum};

const IW: [Game; 11] = [
    Game::Iw5,
    Game::Iw6,
    Game::Iw7,
    Game::Iw8,
    Game::Iw8_120,
    Game::Iw9,
    Game::S1,
    Game::S2,
    Game::S4,
    Game::H1,
    Game::H2,
];

const ACTS: [Game; 8] = [
    Game::Jup,
    Game::JupSp,
    Game::Bo6,
    Game::Bo6V1,
    Game::Bo7,
    Game::Mw4,
    Game::Mw4_1b,
    Game::Mw4_1a,
];

const CUSTOM: &str =
    "main()\n{\n    x = mymod_print(\"hello\", 1);\n    level.player mymod_heal(x);\n    f = ::mymod_print;\n    setdvar(\"x\", x);\n}\n";

fn none(_: &str) -> Include {
    Include::Missing
}

fn options(build: Build) -> Options {
    Options {
        build,
        ..Options::default()
    }
}

fn made(context: &Context, source: &str) -> Compiled {
    context
        .compile(source, "t.gsc", &Options::default(), &none)
        .unwrap_or_else(|m| panic!("{}: {m:?}\n{source}", context.game().name()))
}

fn bytes(compiled: Compiled) -> (Vec<u8>, Vec<u8>) {
    (compiled.bytecode, compiled.stack)
}

fn custom(game: Game) -> Context {
    let mut context = Context::new(game);
    context.add(Kind::Function, "MyMod_Print", None).unwrap();
    context.add(Kind::Method, "mymod_heal", None).unwrap();

    context
}

#[test]
fn added_builtins_compile_list_and_read_back() {
    for game in IW {
        let mut context = custom(game);
        context.learn(["player"]);

        for build in [Build::Dev, Build::Prod] {
            let first = context.compile(CUSTOM, "t.gsc", &options(build), &none).unwrap();
            let listing = context.disassemble(&first);
            assert!(listing.contains("mymod_print") && listing.contains("mymod_heal"), "{listing}");

            let text = context.decompile(&first).unwrap();
            assert!(
                text.contains("mymod_print( \"hello\", 1 )") && text.contains("level.player mymod_heal( "),
                "{game:?}\n{text}"
            );

            let again = context.compile(&text, "t.gsc", &options(build), &none).unwrap();
            assert_eq!(
                (again.bytecode, again.stack),
                (first.bytecode.clone(), first.stack.clone()),
                "{game:?}\n{text}"
            );

            let plain = decompile(&first, game).unwrap();
            assert!(
                !plain.contains("mymod_") && plain.contains("_func_") && plain.contains("_meth_"),
                "{plain}"
            );

            let read = compile_build(&plain, "t.gsc", game, build, &|_| None).unwrap();
            assert_eq!((read.bytecode, read.stack), (first.bytecode, first.stack), "{game:?}\n{plain}");
        }

        assert!(
            Context::new(game).compile(CUSTOM, "t.gsc", &Options::default(), &none).is_err(),
            "{game:?}"
        );
    }
}

#[test]
fn ids_are_the_ones_asked_for() {
    for game in IW.into_iter().filter(|g| *g != Game::Iw9) {
        let mut context = Context::new(game);
        let last = |kind| Context::new(game).names(kind).into_iter().map(|(_, id)| id).max().unwrap();
        for (kind, name) in [(Kind::Function, "mymod_print"), (Kind::Method, "mymod_heal")] {
            assert_eq!(context.id(kind, name), None);

            let next = context.add(kind, name, None).unwrap();
            assert!(next > last(kind), "{game:?}");
            assert_eq!(context.remove(kind, name), Some(next));

            for id in [1, next, 0x7FFE, 0xFFFF] {
                assert_eq!(context.add(kind, name, Some(id)), Ok(id));
                assert_eq!(context.id(kind, &name.to_uppercase()), Some(id));

                let first = made(
                    &context,
                    "main()\n{\n    mymod_print();\n    self mymod_heal();\n}\n"
                        .replace(other(name), "wait 1")
                        .as_str(),
                );

                let routines = context.assembly(&first).unwrap().routines;
                let call = routines[0].instructions.iter().find(|i| i.name.contains("CallBuiltin")).unwrap();
                let at = (call.offset + call.size - 2) as usize;
                assert_eq!(
                    u16::from_le_bytes([first.bytecode[at], first.bytecode[at + 1]]) as u64,
                    id,
                    "{game:?} {call:?}"
                );

                assert_eq!(context.remove(kind, name), Some(id));
            }

            assert_eq!(
                context.add(kind, name, Some(0x10000)),
                Err(Refused::Range {
                    kind,
                    id: 0x10000,
                    max: 0xFFFF
                })
            );

            context.add(kind, name, Some(0xFFFF)).unwrap();
            assert_eq!(context.add(kind, "mymod_more", None), Err(Refused::Full { kind }));
        }
    }
}

fn other(name: &str) -> &'static str {
    match name {
        "mymod_print" => "self mymod_heal()",
        _ => "mymod_print()",
    }
}

#[test]
fn what_cannot_be_added_says_why() {
    for game in IW {
        let mut context = Context::new(game);
        for kind in [Kind::Function, Kind::Method] {
            let (name, id) = context
                .names(kind)
                .into_iter()
                .find(|(name, _)| context.id(kind, name).is_some())
                .unwrap();

            let taken = context.add(kind, &name.to_uppercase(), Some(id)).unwrap_err();
            assert_eq!(taken, Refused::Taken { kind, name, id });

            for name in ["", "9lives", "my-mod", "my mod", "maps\\mp\\x", "caf\u{e9}"] {
                let said = context.add(kind, name, None).unwrap_err().to_string();
                assert!(said.contains("isn't a name a script can write"), "{game:?} {name:?} {said}");
            }

            for name in ["foreach", "Self", "level", "waittill", "thread", "true"] {
                let said = context.add(kind, name, None).unwrap_err().to_string();
                assert!(said.contains("is a keyword"), "{game:?} {name:?} {said}");
            }

            for name in ["_func_00FF", "_meth_8001", "_id_1234"] {
                let said = context.add(kind, name, None).unwrap_err().to_string();
                assert!(said.contains("stand-in"), "{game:?} {name:?} {said}");
            }
        }

        for kind in [
            Kind::Opcode,
            Kind::Hash,
            Kind::Dvar,
            Kind::Asset,
            Kind::Tag,
            Kind::Script,
            Kind::Omnvar,
        ] {
            assert_eq!(context.add(kind, "mymod_x", None), Err(Refused::Fixed { kind, game }));
            assert_eq!(context.remove(kind, "mymod_x"), None);
        }
    }

    let mut iw9 = Context::new(Game::Iw9);
    let hash = iw9.add(Kind::Function, "mymod_print", None).unwrap();
    iw9.remove(Kind::Function, "mymod_print").unwrap();

    assert_eq!(
        iw9.add(Kind::Function, "mymod_print", Some(7)),
        Err(Refused::Hashed {
            kind: Kind::Function,
            name: "mymod_print".into(),
            id: hash
        })
    );

    assert_eq!(iw9.add(Kind::Function, "mymod_print", Some(hash)), Ok(hash));
}

#[test]
fn tokens_and_paths_are_added_like_builtins() {
    let source = "main()\n{\n    level.MyMod_Ready = 1;\n    maps\\mp\\mymod::main();\n}\n";
    for game in IW.into_iter().filter(|game| *game != Game::Iw9) {
        let mut context = Context::new(game);
        let max = match game {
            Game::Iw7 | Game::Iw8 | Game::Iw8_120 | Game::S4 => 0xFFFF_FFFE,
            _ => 0xFFFE,
        };

        let last = context.names(Kind::Token).last().unwrap().1;
        let plain = made(&context, source);
        let id = context.add(Kind::Token, "MyMod_Ready", None).unwrap();
        assert!(id > last && id <= max, "{game:?} {id:#x}");
        assert_eq!(context.add(Kind::Path, "maps\\mp\\mymod.gsc", Some(max)), Ok(max));

        for (kind, name, id) in [(Kind::Token, "mymod_ready", id), (Kind::Path, "maps/mp/mymod", max)] {
            assert_eq!((context.id(kind, name), context.name(kind, id)), (Some(id), Some(name)), "{game:?}");
            assert!(context.names(kind).contains(&(name.to_string(), id)));

            assert_eq!(
                context.add(kind, name, None),
                Err(Refused::Taken {
                    kind,
                    name: name.into(),
                    id
                })
            );

            for id in [0, max + 1] {
                assert_eq!(
                    context.add(kind, "a/b", Some(id)),
                    Err(Refused::Range { kind, id, max }),
                    "{game:?}"
                );
            }

            assert_eq!(context.add(kind, "a/b", None), Err(Refused::Full { kind }));
        }

        let first = made(&context, source);
        assert_ne!(first.stack, plain.stack, "{game:?}");

        let text = context.decompile(&first).unwrap();
        assert!(
            text.contains("level.mymod_ready = 1;") && text.contains("maps\\mp\\mymod::main();"),
            "{text}"
        );

        assert_eq!(bytes(made(&context, &text)), bytes(first.clone()));

        let bare = Context::new(game).decompile(&first).unwrap();
        assert!(bare.contains(&format!("_id_{max:04X}::main();")), "{bare}");

        let main = context.id(Kind::Token, "main").unwrap();
        assert_eq!((context.id(Kind::Path, "main"), context.name(Kind::Path, main)), (None, None));
        assert_eq!(context.remove(Kind::Path, "main"), None);

        let said = context.add(Kind::Path, "mymod", None).unwrap_err().to_string();
        assert!(said.contains("it names no folder"), "{said}");

        assert_eq!(context.remove(Kind::Token, "MyMod_Ready"), Some(id));
        assert_eq!(context.remove(Kind::Path, "maps/mp/mymod.gsc"), Some(max));
        assert_eq!(made(&context, source), plain, "{game:?}");
    }

    let mut iw9 = Context::new(Game::Iw9);
    let first = made(&iw9, source);
    let ids = ["maps\\mp\\mymod", "maps/mp/mymod.csc"].map(|path| iw9.add(Kind::Path, path, None).unwrap());
    assert_eq!(
        ids.map(|id| iw9.name(Kind::Path, id).unwrap()),
        ["maps/mp/mymod.gsc", "maps/mp/mymod.csc"]
    );

    iw9.add(Kind::Token, "MyMod_Ready", None).unwrap();
    iw9.learn(["main"]);

    let text = iw9.decompile(&first).unwrap();
    assert!(
        text.contains("level.mymod_ready = 1;") && text.contains("maps\\mp\\mymod::main();"),
        "{text}"
    );

    assert_eq!(bytes(made(&iw9, &text)), bytes(first));
    assert_eq!(iw9.remove(Kind::Path, "maps/mp/mymod.csc"), Some(ids[1]));

    assert_eq!(
        (iw9.name(Kind::Path, ids[0]), iw9.name(Kind::Path, ids[1])),
        (Some("maps/mp/mymod.gsc"), None)
    );
}

#[test]
fn a_name_is_added_and_removed_by_its_kind() {
    for game in ACTS {
        let mut context = Context::new(game);
        assert_eq!(context.learn(["zz", "learned"]), 2);

        let field = context.id(Kind::Function, "zz").unwrap();
        for kind in [Kind::Function, Kind::Method, Kind::Token, Kind::Script] {
            assert_eq!(context.add(kind, "zz", None), Ok(field));

            let taken = Refused::Taken {
                kind,
                name: "ZZ".into(),
                id: field,
            };

            assert_eq!(context.add(kind, "ZZ", None), Err(taken));
        }

        assert_eq!(context.remove(Kind::Tag, "zz"), context.id(Kind::Tag, "zz"));
        assert_eq!(context.remove(Kind::Tag, "zz"), None);
        assert_eq!(context.remove(Kind::Function, "zz"), Some(field));
        assert_eq!(context.remove(Kind::Function, "zz"), None);
        assert_eq!(context.name(Kind::Function, field), Some("zz"));

        let index = Index::of(&context);
        assert!(index.builtin("zz", true).is_some_and(|b| b.method), "{game:?}");

        for kind in [Kind::Method, Kind::Token, Kind::Script] {
            assert_eq!(context.remove(kind, "zz"), Some(field));
        }

        assert_eq!(context.name(Kind::Function, field), None);
        assert_eq!(context.known().len(), 1);
    }
}

#[test]
fn the_hashed_games_show_hashes_till_they_learn_the_names() {
    let source = "main()\n{\n    level.players = getentarray( \"x\", \"targetname\" );\n    level.players[0] setorigin( ( 0, 0, 0 ) );\n    self.zz_mymod = 1;\n}\n";
    for game in ACTS.into_iter().chain([Game::Iw9]) {
        let mut context = Context::new(game);
        let first = made(&context, source);
        let text = context.decompile(&first).unwrap();
        assert_eq!(cinnabar::decompile(&first, game).unwrap(), text, "{game:?}");
        assert_eq!(made(&context, &text).bytecode, first.bytecode, "{game:?}\n{text}");

        for (kind, name) in [
            (Kind::Token, "main"),
            (Kind::Token, "players"),
            (Kind::Token, "zz_mymod"),
            (Kind::Function, "getentarray"),
            (Kind::Method, "setorigin"),
        ] {
            let hash = context.id(kind, name).unwrap();
            let hashed = game.acts() || kind == Kind::Token;
            assert_eq!(text.contains(name), !hashed, "{game:?} {name}\n{text}");
            assert_eq!(context.name(kind, hash).is_none(), kind == Kind::Token, "{game:?} {name}");
            assert_eq!(context.shown(kind, hash).unwrap() == name, !hashed, "{game:?} {name}");
            assert!(
                text.contains(&format!("{hash:x}")) || text.contains(&format!("{hash:016X}")) || !hashed,
                "{game:?} {name}\n{text}"
            );
        }

        context.learn(["main", "players", "getentarray", "setorigin"]);
        let nameless = context.shown(Kind::Token, context.id(Kind::Token, "zz_mymod").unwrap()).unwrap();
        let text = context.decompile(&first).unwrap();
        for want in [
            "main()",
            "level.players = getentarray( \"x\", \"targetname\" );",
            "] setorigin( ",
            &nameless,
        ] {
            assert!(text.contains(want), "{game:?}: no {want:?} in\n{text}");
        }

        assert_eq!(made(&context, &text).bytecode, first.bytecode, "{game:?}\n{text}");
    }
}

#[test]
fn a_builtin_of_the_hashed_games_is_taken_out_as_its_kind() {
    for game in ACTS.into_iter().chain([Game::Iw9]) {
        let mut context = Context::new(game);
        for (kind, name) in [(Kind::Function, "getentarray"), (Kind::Method, "setorigin")] {
            let id = context.id(kind, name).unwrap();
            assert!(context.names(kind).contains(&(name.to_string(), id)), "{game:?} {name}");
            assert_eq!(context.name(kind, id), Some(name), "{game:?}");
            assert_eq!(context.remove(kind, name), Some(id), "{game:?} {name}");
            assert_eq!(context.remove(kind, name), None, "{game:?} {name}");
            assert!(!context.names(kind).iter().any(|(_, held)| *held == id), "{game:?} {name}");
            assert_eq!(context.name(kind, id), None, "{game:?} {name}");
            assert_eq!(context.add(kind, name, None), Ok(id), "{game:?} {name}");
            assert_eq!(context.name(kind, id), Some(name), "{game:?} {name}");
        }
    }
}

#[test]
fn a_call_may_have_any_name_but_an_instruction_s() {
    for game in ACTS {
        let mut context = Context::new(game);
        for name in ["gsc_log", "csc_x", "gscfoo", "_ABC", "size", "self"] {
            context.add(Kind::Function, name, None).unwrap();
            let source = format!("main()\n{{\n    {name}( 1 );\n    level {name}( 2 );\n    x = {name}( 3 );\n}}\n");
            let first = made(&context, &source);
            let text = context.decompile(&first).unwrap();
            assert!(
                text.contains(&format!("    {name}( 1 );")) && text.contains(&format!("    level {name}( 2 );")),
                "{game:?} {name}\n{text}"
            );

            assert_eq!(made(&context, &text), first, "{game:?} {name}");
        }

        for name in ["waittill", "Notify", "endon", "waitframe", "isdefined", "wait", "thread", "_GSC"] {
            for kind in [Kind::Function, Kind::Method] {
                let said = context.add(kind, name, None).unwrap_err().to_string();
                assert!(said.contains("reads it as something else"), "{game:?} {name} {said}");
            }
        }

        for name in ["gsc_log", "_ABC", "foreach"] {
            assert!(context.add(Kind::Token, name, None).is_err(), "{game:?} {name}");
        }

        assert!(context.add(Kind::Token, "notify", None).is_ok());
    }
}

#[test]
fn a_pointer_to_a_method_a_function_shares_its_name_with_reads_back() {
    for game in IW {
        let mut context = Context::new(game);
        for (kind, id) in [(Kind::Function, 0x7F00), (Kind::Method, 0xFF00)] {
            context.add(kind, "mymod_both", (game != Game::Iw9).then_some(id)).unwrap();
        }

        let id = context.id(Kind::Method, "mymod_both").unwrap();
        let nameless = Context::new(game).shown(Kind::Method, id).unwrap();
        let first = made(&context, &format!("main()\n{{\n    x = ::{nameless};\n    y = ::mymod_both;\n}}\n"));
        assert!(context.disassemble(&first).contains("OP_GetBuiltinMethod"), "{game:?}");

        let text = context.decompile(&first).unwrap();
        assert!(
            text.contains(&format!(" = ::{nameless};")) && text.contains(" = ::mymod_both;"),
            "{game:?}\n{text}"
        );

        assert_eq!(made(&context, &text).bytecode, first.bytecode, "{game:?}");
    }
}

#[test]
fn what_is_learned_and_no_name_is_never_one() {
    let odd = ["var_12", "function_12", "_func_12", "_meth_12", "_id_12", "a b", "9x", "hash_5"];
    for game in ACTS.into_iter().chain([Game::Iw9]) {
        let mut context = Context::new(game);
        let bare: Vec<_> = Kind::ALL.iter().map(|kind| context.names(*kind).len()).collect();
        assert_eq!(context.learn(odd), odd.len());

        for (kind, bare) in Kind::ALL.into_iter().zip(bare).take(4) {
            let ours = context.names(kind);
            assert!(ours.len() <= bare + 3, "{game:?} {kind:?}");

            for name in odd {
                let standing = match game.acts() {
                    true => ["var_", "function_", "hash_"].iter().any(|word| name.starts_with(word)),
                    false => name.starts_with('_'),
                };

                let unfit = standing || name.contains(' ') || name.starts_with('9');
                assert!(!unfit || !ours.iter().any(|(held, _)| held == name), "{game:?} {kind:?} {name}");

                let id = context.id(kind, name);
                assert!(
                    !unfit || id.and_then(|id| context.name(kind, id)).is_none(),
                    "{game:?} {kind:?} {name}"
                );
            }
        }
    }
}

#[test]
fn a_learned_stand_in_hides_no_name() {
    for game in ACTS {
        for (kind, prefix, name) in [
            (Kind::Function, "function_", "mymod_go"),
            (Kind::Token, "var_", "mymod_go"),
            (Kind::Path, "script_", "scripts/mymod.gsc"),
            (Kind::Hash, "hash_", "mymod_go"),
            (Kind::Dvar, "hash_", "mymod_go"),
            (Kind::Asset, "hash_", "mymod_go"),
            (Kind::Tag, "hash_", "mymod_go"),
            (Kind::Text, "hash_", "mymod_go"),
        ] {
            let mut context = Context::new(game);
            let id = context.id(kind, name).unwrap();
            let stand_in = format!("{prefix}{id:x}");

            context.learn([&stand_in]);
            assert_eq!(context.name(kind, id), None, "{game:?} {kind:?}");

            context.learn([name]);
            assert_eq!(context.name(kind, id), Some(name), "{game:?} {kind:?}");

            let mut context = Context::new(game);
            context.learn([&stand_in, name]);
            assert_eq!(context.name(kind, id), Some(name), "{game:?} {kind:?}");
        }

        let mut context = Context::new(game);
        context.learn(["var_12"]);
        let id = context.id(Kind::Text, "var_12").unwrap();
        assert_eq!(context.name(Kind::Text, id), Some("var_12"), "{game:?}");
    }
}

#[test]
fn a_pointer_to_an_added_builtin_knows_its_kind() {
    let source = "main()\n{\n    x = &my_method;\n    x = &my_function;\n    x = &delete;\n}\n";
    for game in ACTS {
        let mut context = Context::new(game);
        assert!(context.compile(source, "t.gsc", &Options::default(), &none).is_err(), "{game:?}");

        context.add(Kind::Method, "my_method", None).unwrap();
        context.add(Kind::Function, "my_function", None).unwrap();
        context.learn(["delete"]);

        let first = made(&context, source);
        let text = context.decompile(&first).unwrap();
        for pointer in ["&builtin::my_method;", "&builtin::my_function;", "&builtin::delete;"] {
            assert!(text.contains(pointer), "{game:?}: no {pointer} in\n{text}");
        }

        assert_eq!(made(&context, &text).bytecode, first.bytecode, "{game:?}");
        context.remove(Kind::Method, "delete");
        assert!(context.compile(source, "t.gsc", &Options::default(), &none).is_err(), "{game:?}");
    }
}

#[test]
fn a_removed_builtin_is_a_name_like_any_other() {
    let own = "main()\n{\n    setdvar(\"x\");\n}\n\nsetdvar(text)\n{\n    level.said = text;\n}\n";
    for game in IW {
        let mut context = Context::new(game);
        let id = context.id(Kind::Function, "setdvar").unwrap();
        let called = made(&context, "main()\n{\n    setdvar(\"x\");\n}\n");
        assert!(context.compile(own, "t.gsc", &Options::default(), &none).is_err(), "{game:?}");
        assert_eq!(context.remove(Kind::Function, "SetDvar"), Some(id));
        assert_eq!(context.remove(Kind::Function, "setdvar"), None);

        assert_eq!(
            (context.id(Kind::Function, "setdvar"), context.name(Kind::Function, id)),
            (None, None)
        );

        assert!(!context.names(Kind::Function).iter().any(|(name, _)| name == "setdvar"));
        assert!(context.shown(Kind::Function, id).unwrap().starts_with("_func_"));

        let first = made(&context, own);
        let text = context.decompile(&first).unwrap();
        assert_eq!(made(&context, &text).bytecode, first.bytecode, "{game:?}\n{text}");
        assert!(context.decompile(&called).unwrap().contains("    _func_"));
        assert_eq!(context.add(Kind::Function, "setdvar", Some(id)), Ok(id));
        assert_eq!(context.name(Kind::Function, id), Some("setdvar"));
        assert_eq!(made(&context, "main()\n{\n    setdvar(\"x\");\n}\n"), called);
    }
}

#[test]
fn every_name_taken_out_goes_back_with_its_id() {
    for game in IW {
        let mut context = Context::new(game);
        for kind in [Kind::Function, Kind::Method] {
            let listed = |context: &Context| -> Vec<(String, u64)> {
                let names = context.names(kind).into_iter();

                names.map(|(name, id)| (name.to_lowercase(), id)).collect()
            };

            let all = listed(&context);
            for (name, _) in context.names(kind) {
                let id = context.id(kind, &name).unwrap();
                assert_eq!(context.remove(kind, &name), Some(id), "{game:?} {name}");
                assert_eq!(context.add(kind, &name, Some(id)), Ok(id), "{game:?} {name}");
            }

            assert!(listed(&context) == all, "{game:?} {kind:?}");
        }

        context.remove(Kind::Function, "assert");
        assert_matches!(
            context.add(Kind::Function, "assert", None),
            Err(Refused::Unfit { .. } | Refused::Taken { .. })
        );
    }
}

#[test]
fn two_names_of_one_id_read_back_as_the_first() {
    let mut context = Context::new(Game::H1);
    let id = context.id(Kind::Function, "iprintln").unwrap();
    context.add(Kind::Function, "say", Some(id)).unwrap();
    assert_eq!(context.id(Kind::Function, "say"), Some(id));
    assert_eq!(context.name(Kind::Function, id), Some("iprintln"));

    let text = context.decompile(&made(&context, "main()\n{\n    say(1);\n}\n")).unwrap();
    assert!(text.contains("    iprintln( 1 );"), "{text}");

    context.add(Kind::Method, "first", Some(0x9000)).unwrap();
    context.add(Kind::Method, "second", Some(0x9000)).unwrap();
    assert_eq!(context.name(Kind::Method, 0x9000), Some("first"));

    context.remove(Kind::Method, "first").unwrap();
    assert_eq!(context.name(Kind::Method, 0x9000), Some("second"));
}

#[test]
fn a_nameless_id_takes_the_name_it_is_given() {
    for game in IW.into_iter().filter(|g| *g != Game::Iw9) {
        let mut context = Context::new(game);
        for (kind, call) in [(Kind::Function, "NAME()"), (Kind::Method, "self NAME()")] {
            let id = (1..0xFFFF).find(|id| context.name(kind, *id).is_none()).unwrap();
            let nameless = context.shown(kind, id).unwrap();
            let first = made(&context, &format!("main()\n{{\n    {};\n}}\n", call.replace("NAME", &nameless)));
            context.add(kind, "mymod_named", Some(id)).unwrap();
            assert_eq!(context.shown(kind, id).as_deref(), Some("mymod_named"));

            assert!(
                context
                    .decompile(&first)
                    .unwrap()
                    .contains(&call.replace("NAME()", "mymod_named();")),
                "{game:?} {id:#x}"
            );

            context.remove(kind, "mymod_named").unwrap();
            assert_eq!(context.shown(kind, id), Some(nameless));
        }
    }
}

#[test]
fn every_name_leads_to_its_id_and_back() {
    for game in Game::ALL {
        let context = Context::new(game);
        let hashed = game == Game::Iw9 || game.acts();
        for kind in Kind::ALL {
            let names = context.names(kind);
            let has = match kind {
                Kind::Opcode => Some(true),
                Kind::Function | Kind::Method => Some(game != Game::T9),
                Kind::Token => Some(!hashed),
                Kind::Path => hashed.then_some(false),
                _ => Some(false),
            };

            assert!(has.is_none_or(|has| has != names.is_empty()), "{game:?} {kind:?}");

            let rows: HashSet<(&str, u64)> = names.iter().map(|(name, id)| (name.as_str(), *id)).collect();
            for (name, id) in &names {
                let found = context.id(kind, name).unwrap_or_else(|| panic!("{game:?} {kind:?} {name}"));
                assert!(rows.contains(&(name, found)), "{game:?} {kind:?} {name} {found:#x}");

                let back = context
                    .name(kind, *id)
                    .unwrap_or_else(|| panic!("{game:?} {kind:?} {name} {id:#x}"));

                assert!(rows.contains(&(back, *id)), "{game:?} {kind:?} {name} {back}");
            }
        }
    }
}

#[test]
fn what_no_table_names_comes_back_defined() {
    for game in Game::ALL {
        let context = Context::new(game);
        for kind in [Kind::Function, Kind::Method] {
            let id = match game.acts() || game == Game::Iw9 {
                true => 0x1234_5678_9ABC,
                false => 0xFFF0,
            };

            assert_eq!(context.name(kind, id), None, "{game:?}");

            let shown = context.shown(kind, id).unwrap();
            assert_eq!(context.id(kind, &shown), Some(id), "{game:?} {shown}");
            assert_eq!(context.id(kind, "mymod_none").is_none(), !game.acts(), "{game:?}");
        }

        assert_eq!(context.id(Kind::Opcode, "OP_None"), None);
        assert_eq!(
            (context.name(Kind::Opcode, 0x1_0000), context.shown(Kind::Opcode, 0x1_0000)),
            (None, None)
        );

        assert_eq!(
            (context.id(Kind::Function, ""), context.id(Kind::Path, "")),
            (None, None),
            "{game:?}"
        );
    }
}

fn folder(dir: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(corpora::folder(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "gsc" || e == "gsh"))
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(&path).unwrap(),
            )
        })
        .collect();

    out.sort();

    out
}

const AWKWARD: &[&str] = &[
    "self",
    "size",
    "level",
    "game",
    "anim",
    "world",
    "classes",
    "function",
    "if",
    "else",
    "class",
    "namespace",
    "var",
    "private",
    "autoexec",
    "event_handler",
    "thread",
    "waittill",
    "endon",
    "notify",
    "wait",
    "undefined",
    "true",
    "false",
    "isdefined",
    "new",
    "in",
    "foreach",
    "gsc",
    "gscc",
    "gsc_x",
    "using",
    "insert",
    "define",
    "include",
    "namespace_x",
    "compiler",
    "Compiler",
    "hash_12",
    "var_12",
    "function_a",
    "script_1",
    "event_1",
    "_id_1",
    "__file__",
    "__FILE__",
    "arg",
    "const",
    "a b",
    "a\\b",
    "a/b",
    "caf\u{e9}",
    "9x",
    "",
    "\"",
    "%",
    "vararg",
    "profilestart",
    "scripts/mp/x.gsc",
    "scripts\\mp\\x.gsc",
    "x.gsc",
    "9/x.gsc",
    "if/x.gsc",
    "Scripts/MP/Y.gsc",
    "a-b/c.gsc",
    "a//b.gsc",
    "/a.gsc",
    "a/b.csc",
];

fn words(files: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = files.iter().flat_map(|(_, text)| corpora::words(text)).collect();
    out.extend(AWKWARD.iter().map(|word| word.to_string()));

    out
}

#[test]
fn learned_names_never_change_the_bytes() {
    for (game, dirs) in [
        (Game::Jup, vec!["corpus_jup"]),
        (Game::JupSp, vec!["corpus_jup"]),
        (Game::Bo6, vec!["corpus_bo6", "corpus_jup"]),
        (Game::Bo6V1, vec!["corpus_bo6", "corpus_jup"]),
        (Game::Bo7, vec!["corpus_bo7", "corpus_bo6", "corpus_jup"]),
        (Game::Mw4, vec!["corpus_bo7", "corpus_bo6", "corpus_jup"]),
    ] {
        let files: Vec<(String, String)> = dirs.iter().flat_map(|dir| folder(dir)).collect();
        let read = |name: &str| files.iter().find(|(file, _)| file == name).map(|(_, text)| text.clone()).into();
        let mut context = Context::new(game);
        let bare = context.clone();
        assert!(context.learn(words(&files)) > 100);

        let (mut done, mut learned, mut nameless) = (0, 0, 0);
        for (name, source) in files.iter().filter(|(name, _)| name.ends_with(".gsc")) {
            for build in [Build::Dev, Build::Prod] {
                let mut options = options(build);
                options.defines = vec![("MYDEF".into(), "3".into())];

                let Ok(first) = context.compile(source, name, &options, &read) else {
                    continue;
                };

                assert_eq!(bare.compile(source, name, &options, &read), Ok(first.clone()), "{game:?} {name}");

                let text = context.decompile(&first).unwrap();
                let again = context
                    .compile(&text, name, &options, &read)
                    .unwrap_or_else(|m| panic!("{game:?} {name} {m:?}\n{text}"));

                let hashes = bare.decompile(&first).unwrap();
                let plain = bare.compile(&hashes, name, &options, &read).unwrap();
                assert!(again.bytecode == plain.bytecode, "{game:?} {name}\n{text}");

                done += 1;
                learned += text.matches("function_").count();
                nameless += hashes.matches("function_").count();
            }
        }

        assert!(done > 10, "{game:?} {done}");
        assert!(learned < nameless, "{game:?} {learned} of {nameless}");
    }
}

#[test]
fn awkward_names_read_back_wherever_they_stand() {
    let shapes = [
        "x = #\"W\";",
        "x = @\"W\";",
        "x = %\"W\";",
        "x = &\"W\";",
        "x = t\"W\";",
        "x = s\"W\";",
        "x = o\"W\";",
        "level.W = 1;",
        "x = self.W.W;",
        "W = 1; x = W + 1;",
        "W();",
        "self thread W(1);",
        "x = &W;",
        "W::f();",
        "x = &W::W;",
        "x = W::W;",
        "scripts\\W::f();",
        "level waittill(#\"W\"); level notify(#\"W\");",
    ];

    for game in ACTS {
        let mut bare = Context::new(game);
        for word in AWKWARD {
            bare.remove(Kind::Token, word);
        }

        let mut context = Context::new(game);
        context.learn(AWKWARD);
        context.learn(AWKWARD.iter().map(|word| format!("scripts/{word}.gsc")));

        let (mut done, mut named) = (0, 0);
        for shape in shapes {
            for word in AWKWARD {
                for source in [
                    format!("function f(a)\n{{\n    {}\n}}\n", shape.replace('W', word)),
                    format!(
                        "#namespace {word};\n\nfunction f({word})\n{{\n    {}\n}}\n",
                        shape.replace('W', word)
                    ),
                ] {
                    let Ok(first) = bare.compile(&source, "t.gsc", &Options::default(), &none) else {
                        continue;
                    };

                    let plain = bare.decompile(&first).unwrap();
                    let text = context.decompile(&first).unwrap();
                    let again = context.compile(&text, "t.gsc", &Options::default(), &none);
                    let want = bare.compile(&plain, "t.gsc", &Options::default(), &none);
                    assert_eq!(again, want, "{game:?}\n{source}\n{text}");

                    done += 1;
                    named += (text != plain) as usize;
                }
            }
        }

        assert!(done > 300 && named > done / 2, "{game:?} {done} {named}");
    }
}

fn opens(game: Game) -> &'static str {
    match game.acts() {
        true => "function ",
        false => "",
    }
}

fn placed(game: Game) -> String {
    let word = opens(game);

    format!(
        "{word}first(a)\n{{\n    level.x = 1;\n    /# setdvar(\"d\", 1); #/\n    if (a)\n        wait 5;\n}}\n\n{word}second()\n{{\n    wait 7;\n    first(2);\n}}\n"
    )
}

#[test]
fn every_instruction_has_its_place() {
    for game in Game::ALL {
        let context = Context::new(game);
        let source = placed(game);
        for build in [Build::Dev, Build::Prod] {
            let made = |devmap| {
                let options = Options { devmap, ..options(build) };

                context.compile(&source, "t.gsc", &options, &none).unwrap()
            };

            let (usual, with, without) = (made(None), made(Some(true)), made(Some(false)));
            assert_eq!((&with.bytecode, &with.stack), (&usual.bytecode, &usual.stack), "{game:?}");
            assert_eq!((&without.bytecode, &without.stack), (&usual.bytecode, &usual.stack), "{game:?}");

            let mapped = |made: &Compiled| made.devmap.len() > 4;
            assert!(mapped(&with) && !mapped(&without), "{game:?}");

            let always = matches!(game, Game::Iw8 | Game::Iw8_120 | Game::Iw9 | Game::S4);
            assert_eq!(
                mapped(&usual),
                !game.acts() && (always || build == Build::Dev),
                "{game:?} {build:?}"
            );

            let assembly = context.assembly(&with).unwrap();
            let bare = context.assembly(&without).unwrap();
            assert!(
                bare.routines
                    .iter()
                    .flat_map(|r| &r.instructions)
                    .all(|i| (i.line, i.col) == (0, 0))
            );

            let mut waits = Vec::new();
            for routine in &assembly.routines {
                let mut at = routine.offset;
                for i in &routine.instructions {
                    assert_eq!(i.offset, at, "{game:?} {routine:?}");
                    assert_eq!(i.opcode as u8, with.bytecode[at as usize]);
                    assert_eq!(context.name(Kind::Opcode, i.opcode as u64), Some(i.name), "{game:?}");

                    for within in at..at + i.size {
                        let (r, found) = assembly.at(within).unwrap();
                        assert_eq!((&r.name, found), (&routine.name, i));
                    }

                    at += i.size;
                    if i.name.to_lowercase().ends_with("wait") {
                        waits.push(i.line);
                        assert!((5..=14).contains(&i.col), "{game:?} {i:?}");
                    }
                }

                assert!(
                    at <= routine.offset + routine.size && at + 8 > routine.offset + routine.size,
                    "{game:?} {routine:?}"
                );
            }

            waits.sort();
            assert_eq!(waits, [6, 11], "{game:?} {build:?}");
            assert_eq!(assembly.at(u32::MAX), None);
        }
    }
}

const LIB: &str = "helper(a)\n{\n    return a;\n}\n\nOther()\n{\n}\n";
const USER: &str = "#include maps\\lib;\n\nmain()\n{\n    x = helper(1);\n    other();\n    y = x;\n}\n";

#[test]
fn an_include_is_source_bytecode_or_a_list_of_names() {
    for game in IW {
        let context = Context::new(game);
        let options = Options::default();
        let compile = |file: Include| {
            context.compile(USER, "t.gsc", &options, &move |name| match name {
                "maps/lib.gsc" => file.clone(),
                _ => Include::Missing,
            })
        };

        let first = compile(Include::Source(LIB.into())).unwrap();
        assert_eq!(
            compile_build(USER, "t.gsc", game, Build::Dev, &|_| Some(LIB.into())),
            Ok(first.clone())
        );

        let names = context.functions(LIB, "lib.gsc", &options, &none).unwrap();
        assert_eq!(names, ["helper", "other"]);
        assert_eq!(compile(Include::Functions(names)), Ok(first.clone()), "{game:?}");

        let lib = context.compile(LIB, "lib.gsc", &options, &none).unwrap();
        assert_eq!(compile(Include::Compiled(lib)), Ok(first), "{game:?}");

        for (file, want) in [
            (Include::Refused("no such mod".into()), "no such mod"),
            (Include::Missing, "couldn't open maps/lib.gsc"),
            (
                Include::Compiled(Compiled {
                    bytecode: vec![1; 9],
                    stack: vec![1; 9],
                    devmap: Vec::new(),
                }),
                "parsing include file 'maps/lib'",
            ),
            (Include::Source("helper(".into()), "maps/lib"),
        ] {
            let found = compile(file).unwrap_err();
            assert_eq!((found[0].line, found[0].col), (1, 1), "{game:?} {found:?}");
            assert!(found[0].said.contains(want), "{game:?} {found:?}");
        }
    }
}

#[test]
fn a_client_script_asks_for_client_files() {
    let options = Options {
        client: true,
        ..Options::default()
    };

    let asked = std::cell::RefCell::new(Vec::new());
    let read = |name: &str| {
        asked.borrow_mut().push(name.to_string());

        Include::Source(LIB.into())
    };

    Context::new(Game::Iw7).compile(USER, "t.csc", &options, &read).unwrap();
    assert_eq!(asked.borrow().as_slice(), ["maps/lib.csc"]);
}

#[test]
fn a_call_into_another_file_reads_back_for_server_and_client() {
    for (game, client) in Game::ALL.into_iter().flat_map(|game| [(game, true), (game, false)]) {
        let mut context = Context::new(game);
        let options = Options {
            client,
            ..Options::default()
        };

        let build = |context: &Context, source: &str| context.compile(source, "scripts/mp/t", &options, &none).unwrap();
        let source = match game {
            Game::Jup => "main()\n{\n    maps\\mp\\mymod::mymod_go( 1 );\n    level thread maps\\mp\\mymod::mymod_go( 2 );\n}\n",
            _ if game.acts() => "#using maps\\mp\\mymod;\nmain()\n{\n    mymod_go( 1 );\n}\n",
            _ => "main()\n{\n    maps\\mp\\mymod::mymod_go( 1 );\n    x = maps\\mp\\mymod::mymod_go;\n}\n",
        };

        let compiled = build(&context, source);
        let first = bytes(compiled.clone());
        assert_eq!(bytes(build(&context, &context.decompile(&compiled).unwrap())), first, "{game:?}");

        if game.acts() || game == Game::Iw9 {
            context.learn(["maps/mp/mymod.gsc", "maps/mp/mymod.csc", "mymod_go"]);
        }

        let text = context.decompile(&compiled).unwrap();
        let call = match (game, client) {
            (Game::Jup, false) => "    maps\\mp\\mymod::mymod_go( 1 );",
            _ if !game.acts() => "    maps\\mp\\mymod::mymod_go( 1 );",
            (_, false) => "#using maps\\mp\\mymod;",
            (_, true) => "#using maps\\mp\\mymod.csc;",
        };

        assert!(text.contains(call), "{game:?} {client}\n{text}");
        assert_eq!(bytes(build(&context, &text)), first, "{game:?} {client}\n{text}");
    }
}

#[test]
fn a_reader_may_use_the_context_it_reads_for() {
    let mut context = custom(Game::H1);
    context.add(Kind::Function, "mymod_more", Some(0x7F00)).unwrap();
    let lib = "helper(a)\n{\n    return mymod_more(a);\n}\n\nother()\n{\n}\n";
    let read = |_: &str| Include::Compiled(context.compile(lib, "lib.gsc", &Options::default(), &none).unwrap());
    assert!(context.compile(USER, "t.gsc", &Options::default(), &read).is_ok());
}

#[test]
fn a_reader_that_panics_panics_where_it_was_called() {
    for stack in [128 << 10, 80 << 20] {
        for game in [Game::Iw5, Game::Iw8] {
            let said = std::thread::Builder::new()
                .stack_size(stack)
                .spawn(move || {
                    let read = |_: &str| -> Include { panic!("mine") };
                    let thrown = std::panic::catch_unwind(|| Context::new(game).compile(USER, "t.gsc", &Options::default(), &read));

                    *thrown.unwrap_err().downcast::<&str>().unwrap()
                })
                .unwrap()
                .join()
                .unwrap();

            assert_eq!(said, "mine");
        }
    }
}

#[test]
fn one_context_serves_many_threads() {
    let context = Arc::new(custom(Game::S1));
    let want = context.compile(CUSTOM, "t.gsc", &Options::default(), &none).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let (context, want) = (context.clone(), &want);
            scope.spawn(move || {
                for _ in 0..20 {
                    assert_eq!(context.compile(CUSTOM, "t.gsc", &Options::default(), &none).as_ref(), Ok(want));
                    assert_eq!(
                        context.id(Kind::Method, "mymod_heal").and_then(|id| context.name(Kind::Method, id)),
                        Some("mymod_heal")
                    );

                    assert!(context.decompile(want).unwrap().contains("mymod_print("));
                }
            });
        }
    });

    let mut copy = (*context).clone();
    copy.remove(Kind::Function, "mymod_print").unwrap();
    assert!(copy.id(Kind::Function, "mymod_print").is_none() && context.id(Kind::Function, "mymod_print").is_some());
}

#[test]
fn a_small_stack_is_enough_for_the_deepest_script() {
    let shapes = ["if (a) N a = 1;", "x = (N a)N;", "x = a N;"];
    for game in [Game::Iw5, Game::Iw8, Game::Iw9, Game::Jup, Game::Bo7, Game::Mw4] {
        for (shape, open, close) in [(shapes[0], "if (a) ", ""), (shapes[1], "(a + ", ")"), (shapes[2], "+ a ", "")] {
            let word = opens(game);
            let source = format!(
                "{word}f(a)\n{{\n    {}\n}}\n",
                shape.replacen('N', &open.repeat(240), 1).replacen('N', &close.repeat(240), 1)
            );

            let text = std::thread::Builder::new()
                .stack_size(64 << 10)
                .spawn(move || {
                    let context = Context::new(game);
                    let first = made(&context, &source);
                    context.assembly(&first).unwrap();
                    assert!(context.disassemble(&first).len() > 1000);

                    context.decompile(&first).unwrap()
                })
                .unwrap()
                .join()
                .unwrap();

            assert!(text.len() > 700, "{game:?} {text}");
        }
    }
}

#[test]
fn the_older_calls_say_what_a_context_says() {
    let source = "main()\n{\n    foo(;\n}\n";
    let defined = "main()\n{\n#if MINE\n    level.x = MINE;\n#endif\n}\n";
    for game in IW {
        let context = Context::new(game);
        let found: Vec<Mistake> = context.check(source, "t.gsc", &Options::default(), &none);
        assert_eq!(found, cinnabar::check(source, "t.gsc", game));
        assert_eq!((found[0].line, found[0].col), (3, 9), "{game:?} {found:?}");

        let defines = vec![("MINE".to_string(), "4".to_string())];
        let options = Options {
            defines: defines.clone(),
            ..Options::default()
        };

        let first = context.compile(defined, "t.gsc", &options, &none);
        assert_eq!(first, compile_defined(defined, "t.gsc", game, Build::Dev, &defines, &|_| None));

        let first = first.unwrap();
        assert_eq!(context.disassemble(&first), cinnabar::disassemble(&first, game));
        assert_eq!(context.files(&first), cinnabar::files(&first, game, Build::Dev));
    }
}

#[test]
fn iw9_reads_back_the_names_it_learns() {
    let mut context = Context::new(Game::Iw9);
    let source = "main()\n{\n    level.mymod_ready = 1;\n    maps\\mp\\mymod::mymod_go();\n    mymod_near();\n}\n\nmymod_near()\n{\n}\n";
    let first = made(&context, source);
    assert!(!context.decompile(&first).unwrap().contains("mymod"));
    assert_eq!(context.learn(["MyMod_Ready", "mymod_go", "mymod_near", "maps\\mp\\mymod.gsc"]), 4);

    let text = context.decompile(&first).unwrap();
    assert!(
        text.contains("level.mymod_ready = 1;") && text.contains("maps\\mp\\mymod::mymod_go();") && text.contains("mymod_near()\n{"),
        "{text}"
    );

    assert_eq!(made(&context, &text).bytecode, first.bytecode);

    let hash = context.id(Kind::Token, "mymod_go").unwrap();
    assert_eq!(context.name(Kind::Token, hash), Some("mymod_go"));
    assert_eq!(context.remove(Kind::Token, "mymod_go"), Some(hash));
    assert_eq!(context.name(Kind::Token, hash), None);
    assert_eq!(context.shown(Kind::Token, hash), Some(format!("_id_{hash:016X}")));
}

#[test]
fn a_list_of_names_is_shared_not_copied() {
    let mut known = Known::new();
    known.learn((0..1000).map(|i| format!("name_{i}")));
    let known = Arc::new(known);
    let mut context = Context::new(Game::Jup);
    context.share(known.clone());
    assert!(Arc::ptr_eq(context.known(), &known));

    let hash = context.id(Kind::Function, "name_7").unwrap();
    assert_eq!(context.name(Kind::Function, hash), Some("name_7"));
    assert_eq!(context.add(Kind::Function, "name_7", None), Ok(hash));
    assert!(Arc::ptr_eq(context.known(), &known));

    context.share(Arc::default());
    assert_eq!(context.name(Kind::Function, hash), Some("name_7"));

    context.share(known.clone());
    context.learn(["another"]);
    assert_eq!((known.len(), context.known().len()), (1000, 1001));

    let mut older = Context::new(Game::Iw5);
    older.share(known);
    assert_eq!((older.learn(["x"]), older.known().len()), (0, 0));
}

#[test]
fn an_index_of_a_context_knows_its_builtins() {
    for game in Game::ALL {
        assert!(GAMES.contains(&game.name()), "{game:?}");

        let mut context = custom(game);
        let index = Index::of(&context);
        assert_eq!(index.game, game.name());
        assert!(index.builtin("MyMod_Print", false).is_some_and(|b| !b.method), "{game:?}");
        assert!(index.builtin("mymod_heal", true).is_some_and(|b| b.method), "{game:?}");

        context.remove(Kind::Function, "mymod_print").unwrap();
        assert!(Index::of(&context).builtin("mymod_print", false).is_none(), "{game:?}");

        if game == Game::T9 {
            continue;
        }

        context.remove(Kind::Function, "setdvar").unwrap();
        assert!(Index::new(game.name()).builtin("setdvar", false).is_some(), "{game:?}");
        assert!(Index::of(&context).builtin("setdvar", false).is_none(), "{game:?}");
    }

    let path = "C:/ws/maps/t.gsc";
    let said = |mut index: Index| {
        index.put(path, CUSTOM, false);

        problems(&index, path, CUSTOM)
            .into_iter()
            .map(|p| p.said)
            .filter(|said| said.contains("mymod_"))
            .collect::<Vec<_>>()
    };

    assert_eq!(said(Index::new("h1")).len(), 2);
    assert_eq!(said(Index::of(&custom(Game::H1))), Vec::<String>::new());
}

fn told(text: &str) -> String {
    text.split_inclusive('\n').filter(|line| !line.starts_with("//")).collect()
}

fn given(context: &mut Context) -> Vec<Define> {
    let mut defines = Vec::new();
    for line in custom_file("given.txt").unwrap().lines() {
        let (what, rest) = line.split_once(' ').unwrap();
        if what == "define" {
            defines.push(context.game().define_of(rest).unwrap());
            continue;
        }

        let kind = match what {
            "func" => Kind::Function,
            _ => Kind::Method,
        };

        let (name, id) = rest.split_once(' ').unwrap();
        let id = match id.strip_prefix('=') {
            Some(stock) => context.id(kind, stock).unwrap(),
            None => id.parse().unwrap(),
        };

        assert_eq!(context.add(kind, name, Some(id)), Ok(id));
    }

    defines
}

fn custom_file(name: &str) -> Option<String> {
    std::fs::read(corpora::folder("custom").join(name))
        .ok()
        .map(|bytes| text_of(&bytes))
}

#[test]
fn custom_builtins_and_defines_match_gsc_tool_main() {
    let golden = rows("golden_custom.txt");
    let mut wrong = Vec::new();
    for Row {
        file,
        game,
        kind,
        build,
        rest: want,
    } in &golden
    {
        let (game, build) = (*game, *build);
        let mut context = Context::new(game);
        let defines = given(&mut context);
        let placed = !matches!(game, Game::Iw8 | Game::Iw8_120 | Game::S4);
        let options = Options {
            build,
            devmap: Some(build == Build::Dev),
            defines,
            ..Options::default()
        };

        let got = match context.compile(&custom_file(file).unwrap(), file, &options, &|name| custom_file(name).into()) {
            Err(mistakes) => {
                let Mistake { line, col, said } = &mistakes[0];

                match placed {
                    true => format!("fail {line} {col} {said}"),
                    false => format!("fail {line} - {said}"),
                }
            }
            Ok(out) => [
                sum(&out.bytecode),
                sum(&out.stack),
                match placed {
                    true => sum(&out.devmap),
                    false => "-".to_string(),
                },
                sum(&bytes_of(&told(&context.disassemble(&out)))),
                sum(&bytes_of(&told(&context.decompile(&out).unwrap()))),
            ]
            .join(" "),
        };

        if got != *want {
            wrong.push(format!("{file} {} {kind}: wants {want}, got {got}", game.name()));
        }
    }

    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        golden.len(),
        wrong.join("\n")
    );

    assert_eq!(golden.len(), 234);
}

#[test]
fn defines_from_outside_read_as_the_script_s_own() {
    let define = |arg: &str| Game::Iw5.define_of(arg).unwrap();
    let source = "main()\n{\n    x = LIMIT;\n    LOG( \"a\" )\n    x = PAIR( ON ) EMPTY + ONE( 7 );\n#ifdef ON\n    x = 1;\n#endif\n}\n";
    let written =
        format!("#define ON 1\n#define LIMIT 3\n#define PAIR(x) [ x, x ]\n#define LOG(x)\n#define EMPTY\n#define ONE(x) 1\n{source}");

    let defines = ["ON", "LIMIT=3", "PAIR(x)=[ x, x ]", "LOG(x)=", "EMPTY=", "ONE(x)"]
        .map(define)
        .to_vec();

    for game in IW {
        let context = Context::new(game);
        let options = Options {
            defines: defines.clone(),
            devmap: Some(false),
            ..Options::default()
        };

        let plain = Options {
            devmap: Some(false),
            ..Options::default()
        };

        let out = context.compile(source, "t.gsc", &options, &none).unwrap();
        assert_eq!(out, context.compile(&written, "t.gsc", &plain, &none).unwrap(), "{game:?}");
        assert_eq!(context.functions(source, "t.gsc", &options, &none).unwrap(), ["main"]);

        for (given, line, said) in [
            ("9x=1", 1, "invalid macro name in define '9x'"),
            ("a-b", 1, "invalid macro name in define 'a-b'"),
            ("a=1\n2", 1, "line break in define 'a'"),
            ("LIMIT=4", 1, "macro redefinition (in <command line> at 7:9)"),
            ("__LINE__=4", 1, "macro redefinition (in <command line> at 7:9)"),
        ] {
            let options = Options {
                defines: defines.iter().cloned().chain([define(given)]).collect(),
                ..Options::default()
            };

            let got = context.check(source, "t.gsc", &options, &none);
            assert_eq!((got[0].line, got[0].said.as_str()), (line, said), "{game:?}");
        }

        let skipped = "#if 0\n#error no\n#warning no\n#pragma no\n#line 3\n#endif\nmain()\n{\n}\n";
        assert_eq!(context.check(skipped, "t.gsc", &plain, &none), []);

        let label = game.name().trim_end_matches("_120").to_uppercase();
        let own = format!("#ifdef {label}\nmain()\n{{\n}}\n#endif\n");
        assert_eq!(context.functions(&own, "t.gsc", &plain, &none).unwrap(), ["main"]);
    }
}

#[test]
fn a_bare_define_is_what_the_game_s_own_tool_makes_it() {
    for game in Game::ALL {
        let bare = match game.acts() {
            true => "",
            false => "1",
        };

        let read = |arg: &str| game.define_of(arg).map(|(name, text)| format!("{name}|{text}"));
        assert_eq!(read("ON"), Some(format!("ON|{bare}")));
        assert_eq!(read("ON="), Some("ON|".into()));
        assert_eq!(read("F(x)=x=1"), Some("F(x)|x=1".into()));
        assert_eq!((read(""), read("=1")), (None, None));
    }
}
