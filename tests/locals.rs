mod corpora;

use std::collections::HashMap;

use cinnabar::{Build, Compiled, Context, Game, Include, Options, Routine};

const PROGRAMS: &[&str] = &[
    r#"player = 1; x waittill( "origin player result", origin, player, result );"#,
    r#"foreach ( velocity in x )
    {
        if ( x )
        {
            if ( x )
                origin = 1;
            else
            {
                x waittill( "player", player );
                origin = 1;
            }
            x waittill( "velocity", velocity );
        }
        player["x"] = 1;
    }"#,
    r#"if ( x )
    {
        x waittill( "result", result );
        player = 1;
    }
    else
    {
        player = 1;
        x waittill( "origin result", origin, result );
    }"#,
    r#"if ( x )
        x waittill( "origin player", origin, player );
    else
        player = 1;
    f( player, "use_player" );"#,
    r#"if ( x )
        player = 1;
    else
    {
        result["x"] = 1;
        player["x"] = 1;
    }
    f( player, "use_player" );"#,
    r#"player = 1;
    if ( x )
        result["x"] = 1;
    else
    {
        origin["x"] = 1;
        result = 1;
        f( player, "use_player" );
    }"#,
    r#"for (;;)
    {
        if ( x )
        {
            if ( x )
                x waittill( "origin velocity", origin, velocity );
            else
                break;
        }
        else
        {
            x waittill( "velocity", velocity );
            if ( x )
                break;
        }
    }"#,
    r#"for (;;)
    {
        player = 1;
        if ( x )
            break;
        result = 2;
    }
    f( player, "use_player" );"#,
    r#"player = 1;
    if ( x )
        result = 1;
    else
    {
        switch ( x )
        {
            default:
        }
    }
    f( player, "use_player" );"#,
    r#"if ( x )
        x waittill( "normal", normal );
    else
    {
        switch ( x )
        {
            default:
                origin["x"] = 1;
                x waittill( "normal", normal );
                break;
        }
    }
    f( normal, "use_normal" );"#,
    r#"switch ( x )
    {
        default:
            x waittill( "result", result );
    }
    f( result, "use_result" );"#,
    r#"switch ( x )
    {
        case 1:
            result = 1;
            break;
        default:
            x waittill( "result", result );
    }
    f( result, "use_result" );"#,
    r#"switch ( x )
    {
        default:
            result = 1;
            break;
        case 1:
            player = 1;
            result = 2;
    }
    f( result, "use_result" );"#,
    r#"switch ( x )
    {
        case 1:
            velocity = 1;
            origin["x"] = 1;
            break;
        default:
            player["x"] = 1;
            origin = 1;
            velocity = 1;
            break;
    }
    f( origin, "use_origin" );"#,
    r#"switch ( x )
    {
        default:
            if ( x )
                break;
            player = 1;
            x waittill( "player origin", player, origin );
    }
    x waittill( "origin", origin );"#,
    r#"switch ( x )
    {
        case 1:
            player = 1;
            if ( x )
            {
                result = 1;
                break;
            }
            result = 1;
            origin = 1;
            break;
        default:
            result = 1;
            player = 1;
    }
    f( player, "use_player" );
    f( result, "use_result" );"#,
    r#"for (;;)
    {
        if ( x )
        {
            switch ( x )
            {
                default:
                    x waittill( "normal", normal );
                case 2:
                    x waittill( "normal", normal );
            }
            f( normal, "use_normal" );
        }
    }"#,
    r#"player = 1;
    if ( x )
        origin = 1;
    else
    {
        switch ( x )
        {
            default:
                switch ( x )
                {
                    default:
                        x waittill( "origin", origin );
                    case 2:
                        return;
                }
        }
    }
    f( player, "use_player" );"#,
    r#"switch ( x )
    {
        case 1:
            if ( x )
            {
                switch ( x )
                {
                    default:
                        result["x"] = 1;
                    case 2:
                        return;
                }
            }
            else
                x waittill( "result", result );
            origin["x"] = 1;
    }"#,
];

type Locals = Vec<String>;

struct At {
    index: usize,
    locals: Locals,
    read: Option<String>,
    waits: Vec<String>,
}

fn cached(name: &str, operands: &[String]) -> usize {
    match name.chars().last().and_then(|c| c.to_digit(10)) {
        Some(back) => back as usize,
        None => operands[0].parse().unwrap(),
    }
}

fn walk(routine: &Routine, named: bool) -> Result<(), String> {
    let list = &routine.instructions;
    let places: HashMap<String, usize> = list
        .iter()
        .enumerate()
        .map(|(i, inst)| (format!("loc_{:X}", inst.offset), i))
        .collect();

    let mut seen: Vec<Option<Locals>> = vec![None; list.len()];
    let mut work = vec![(0, Locals::new())];
    while let Some((index, locals)) = work.pop() {
        let mut at = At {
            index,
            locals,
            read: None,
            waits: Vec::new(),
        };

        while let Some(inst) = list.get(at.index) {
            if let Some(was) = &seen[at.index] {
                if *was != at.locals {
                    return Err(format!("{} is reached with {was:?} and with {:?}", inst.offset, at.locals));
                }

                break;
            }

            seen[at.index] = Some(at.locals.clone());
            step(inst.name, &inst.operands, &mut at, named)?;

            let to = |place: &String| places.get(place).copied();
            let mut targets: Vec<usize> = inst.operands.iter().filter_map(to).collect();
            let goes_on = match inst.name {
                "OP_End" | "OP_Return" | "OP_jump" | "OP_jumpback" => false,
                "OP_switch" => {
                    let end = targets[0];
                    targets = list[end].operands.iter().filter_map(to).collect();

                    if !list[end].operands.iter().any(|o| o == "default") {
                        targets.push(end + 1);
                    }

                    false
                }
                "OP_endswitch" => {
                    targets.clear();

                    true
                }
                _ => true,
            };

            work.extend(targets.into_iter().map(|index| (index, at.locals.clone())));
            if !goes_on {
                break;
            }

            at.index += 1;
        }
    }

    Ok(())
}

fn step(name: &str, operands: &[String], at: &mut At, named: bool) -> Result<(), String> {
    let base = name.trim_start_matches("OP_").trim_end_matches(|c: char| c.is_ascii_digit());
    match base {
        "FormalParams" => at.locals.extend(operands[1..].iter().cloned()),
        "CreateLocalVariable" | "SafeCreateVariableFieldCached" | "SetNewLocalVariableFieldCached" | "EvalNewLocalArrayRefCached" => {
            at.locals.push(operands[0].clone())
        }
        "RemoveLocalVariables" => {
            let removed: usize = operands[0].parse().unwrap();
            let left = at.locals.len().checked_sub(removed);
            at.locals
                .truncate(left.ok_or_else(|| format!("removes {removed} of {:?}", at.locals))?);
        }
        "GetString" => match operands[0].strip_prefix("use_") {
            Some(name) => at.read = Some(name.into()),
            None => at.waits = operands[0].split(' ').map(str::to_string).collect(),
        },
        _ if base.contains("Cached") && (base.contains("Local") || base.starts_with("SafeSet")) => {
            let back = cached(name, operands);
            let found = at.locals.iter().rev().nth(back);
            let found = found.ok_or_else(|| format!("{name} {back} of {:?}", at.locals))?;
            let wanted = match base.contains("Waittill") {
                true => Some(at.waits.remove(0)),
                false => at.read.take(),
            };

            if let Some(wanted) = wanted.filter(|wanted| named && wanted != found) {
                return Err(format!("{found} is used for {wanted}"));
            }
        }
        _ => {}
    }

    Ok(())
}

fn compile(context: &Context, source: &str, build: Build) -> Result<Compiled, String> {
    let options = Options {
        build,
        ..Default::default()
    };

    context
        .compile(source, "t.gsc", &options, &|_| Include::Missing)
        .map_err(|e| e[0].said.clone())
}

fn check(context: &Context, script: &Compiled) -> Result<(), String> {
    let named = context.game() == Game::Iw9;

    walk(&context.assembly(script)?.routines[0], named)
}

fn every(judge: impl Fn(&Context, &str, Build) -> Result<(), String>) {
    let mut wrong = Vec::new();
    for game in [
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
    ] {
        for body in PROGRAMS {
            let source = format!("main( x )\n{{\n    {body}\n}}\n\nf( p, q )\n{{\n}}\n");
            let context = corpora::knowing(game, &source);
            for build in [Build::Dev, Build::Prod] {
                if let Err(said) = judge(&context, &source, build) {
                    wrong.push(format!("{} {build:?}: {said}\n    {body}", game.name()));
                }
            }
        }
    }

    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn every_way_to_a_place_has_the_same_locals() {
    every(|context, source, build| check(context, &compile(context, source, build)?));
}

#[test]
fn decompiled_locals_are_the_ones_the_script_reads() {
    every(|context, source, build| {
        let text = context.decompile(&compile(context, source, build)?)?;
        let again = compile(context, &text, build).map_err(|said| format!("{said}\n{text}"))?;

        check(context, &again).map_err(|said| format!("{said}\n{text}"))
    });
}
