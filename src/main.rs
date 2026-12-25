use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cinnabar::{Build, Game};

struct Args
{
    command: String,
    file: PathBuf,
    game: Option<Game>,
    out: Option<PathBuf>,
    name: Option<String>,
    root: PathBuf,
    build: Build,
    raw: bool,
    asm: bool,
    defines: Vec<cinnabar::Define>,
}

const USAGE: &str = "usage: cinnabar compile <file.gsc> -g <game> [-o out] [--name asset/name.gsc] [--root dir] [--prod] [--raw] [--asm] [-DNAME[=text]]\n       cinnabar check <file.gsc> -g <game> [--name asset/name.gsc] [--root dir] [-DNAME[=text]]\n       cinnabar decompile <file> [-g <game>] [-o out] [--asm]\n       cinnabar decompile <folder> -o <folder> [-g <game>] [--asm]\n       cinnabar zone <file.ff> [-g <game>] [-o folder]\n       cinnabar gscc <file.gsc> -g <game> [-p <platform>] [-o out] [--name asset/name.gsc] [-DNAME[=text]]\n       <game>: iw5 iw6 iw7 iw8 iw9 s1 s2 s4 h1 h2 mwiii bo6 bo6_v1 bo7";

fn parse_args() -> Result<Args, String>
{
    let mut it = std::env::args().skip(1);
    let command = it.next().ok_or("no command")?;
    if !matches!(command.as_str(), "compile" | "check" | "decompile" | "zone" | "gscc")
    {
        return Err(format!("unknown command '{command}'"));
    }
    let mut file = None;
    let mut game = None;
    let mut out = None;
    let mut name = None;
    let mut root = PathBuf::from(".");
    let mut build = Build::Dev;
    let mut raw = false;
    let mut asm = false;
    let mut defines = Vec::new();
    let mut platform = None;
    while let Some(arg) = it.next()
    {
        let mut value = |what: &str| it.next().ok_or(format!("{what} needs a value"));
        match arg.as_str()
        {
            "-g" | "--game" =>
            {
                let text = value("-g")?;
                game = Some(Game::from_name(&text).ok_or(format!("unknown game '{text}'"))?);
            }
            "-o" | "--out" => out = Some(PathBuf::from(value("-o")?)),
            "--name" => name = Some(value("--name")?),
            "-p" | "--platform" => platform = Some(value("-p")?),
            "--root" => root = PathBuf::from(value("--root")?),
            "--prod" => build = Build::Prod,
            "--raw" => raw = true,
            "--asm" => asm = true,
            _ if arg.starts_with("-D") => defines.push(cinnabar::define_of(&arg[2..]).ok_or("-D needs a name")?),
            _ if arg.starts_with('-') => return Err(format!("unknown flag '{arg}'")),
            _ if file.is_none() => file = Some(PathBuf::from(arg)),
            _ => return Err(format!("one file at a time, not '{arg}'")),
        }
    }
    let game = match platform
    {
        Some(platform) => Some(on_platform(game.ok_or("no game, -g <game>")?, &platform)?),
        None => game,
    };
    if game.is_none() && matches!(command.as_str(), "compile" | "check" | "gscc")
    {
        return Err("no game, -g <game>".into());
    }
    Ok(Args {
        command,
        file: file.ok_or("no file")?,
        game,
        out,
        name,
        root,
        build,
        raw,
        asm,
        defines,
    })
}

fn on_platform(game: Game, platform: &str) -> Result<Game, String>
{
    match (game, platform.to_lowercase().as_str())
    {
        (Game::Bo6 | Game::Bo6V1, "bo6") => Ok(Game::Bo6),
        (Game::Bo6 | Game::Bo6V1, "bo6_v1") => Ok(Game::Bo6V1),
        (Game::Bo7, "bo7") => Ok(Game::Bo7),
        (game, "pc") => Ok(game),
        _ => Err(format!("unknown platform '{platform}' for {}", game.name())),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf
{
    let mut text = path.as_os_str().to_os_string();
    text.push(suffix);
    PathBuf::from(text)
}

fn main() -> ExitCode
{
    let args = match parse_args()
    {
        Ok(args) => args,
        Err(said) =>
        {
            eprintln!("{said}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match args.command.as_str()
    {
        "decompile" => return decompile(&args),
        "zone" => return zone(&args),
        _ => {}
    }
    let Some(game) = args.game else { return ExitCode::from(2) };
    let source = match std::fs::read(&args.file)
    {
        Ok(bytes) => cinnabar::text_of(&bytes),
        Err(e) =>
        {
            eprintln!("{}: {e}", args.file.display());
            return ExitCode::from(2);
        }
    };
    let name = match (&args.name, game)
    {
        (Some(name), _) => name.clone(),
        (None, game) if game.acts() => String::new(),
        (None, _) => args.file.to_string_lossy().replace('\\', "/"),
    };
    let beside = args.file.parent().map(Path::to_path_buf).unwrap_or_default();
    let roots = [args.root.clone(), beside];
    let includes = |file: &str| -> Option<String> {
        roots
            .iter()
            .find_map(|root| std::fs::read(root.join(file)).ok())
            .map(|b| cinnabar::text_of(&b))
    };

    let report = |mistakes: &[cinnabar::Mistake]| {
        for m in mistakes
        {
            eprintln!("{}:{}:{}: {}", args.file.display(), m.line, m.col, m.said);
        }
    };

    if args.command == "check"
    {
        let mistakes = cinnabar::check_defined(&source, &name, game, &args.defines, &includes);
        report(&mistakes);
        return match mistakes.is_empty()
        {
            true => ExitCode::SUCCESS,
            false => ExitCode::from(1),
        };
    }

    let compiled = match cinnabar::compile_defined(&source, &name, game, args.build, &args.defines, &includes)
    {
        Ok(compiled) => compiled,
        Err(mistakes) =>
        {
            report(&mistakes);
            return ExitCode::from(1);
        }
    };
    if args.asm
    {
        print!("{}", cinnabar::disassemble(&compiled, game));
        return ExitCode::SUCCESS;
    }
    let base = args.out.clone().unwrap_or_else(|| args.file.with_extension(""));
    let writes: Vec<(PathBuf, Vec<u8>)> = match (args.raw, game)
    {
        (true, game) if game.acts() =>
        {
            eprintln!("--raw is for the iw games; an acts .gscc is one file");
            return ExitCode::from(2);
        }
        (true, _) => vec![
            (with_suffix(&base, ".cgsc"), compiled.bytecode.clone()),
            (with_suffix(&base, ".cgsc.stack"), compiled.stack.clone()),
            (with_suffix(&base, ".gscmap"), compiled.devmap.clone()),
        ],
        (false, game) => cinnabar::files(&compiled, game, args.build)
            .into_iter()
            .map(|(ext, bytes)| {
                let path = match (ext, base.extension())
                {
                    (".gscbin", Some(_)) if args.out.is_some() => base.clone(),
                    _ => with_suffix(&base, ext),
                };
                (path, bytes)
            })
            .collect(),
    };
    let mut made_parent: Option<&Path> = None;
    for (path, bytes) in &writes
    {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
            && made_parent != Some(parent)
        {
            let _ = std::fs::create_dir_all(parent);
            made_parent = Some(parent);
        }
        if let Err(e) = std::fs::write(path, bytes)
        {
            eprintln!("{}: {e}", path.display());
            return ExitCode::from(2);
        }
        println!("wrote {}", path.display());
    }
    ExitCode::SUCCESS
}

fn read_back_script(bytes: &[u8], game: Option<Game>, asm: bool) -> Option<Result<String, String>>
{
    use cinnabar::carve::{self, Kind};
    let kind = carve::what_raw(bytes);
    let mended = match kind
    {
        Some(_) => None,
        None => Some(carve::mended_compiled(bytes)?.1),
    };
    let read = move || match (kind, mended, asm)
    {
        (_, Some(compiled), _) =>
        {
            let game = game
                .filter(|game| !game.acts())
                .ok_or("a .gscbin says nothing of its game: -g <game>")?;
            match asm
            {
                true => Ok(cinnabar::disassemble(&compiled, game)),
                false => cinnabar::decompile(&compiled, game),
            }
        }
        (Some(Kind::Gscbin), None, _) =>
        {
            let game = game
                .filter(|game| !game.acts())
                .ok_or("a .gscbin says nothing of its game: -g <game>")?;
            let compiled = carve::compiled(bytes)?;
            match asm
            {
                true => Ok(cinnabar::disassemble(&compiled, game)),
                false => cinnabar::decompile(&compiled, game),
            }
        }
        (Some(Kind::Jup), _, false) => cinnabar::decompile(
            &cinnabar::Compiled {
                bytecode: bytes.to_vec(),
                ..Default::default()
            },
            Game::Jup,
        ),
        (Some(Kind::Object(..)), _, false) => cinnabar::objects::decompile(bytes),
        (Some(Kind::Lua), _, false) => Err("compiled lua is read into a listing alone: --asm".into()),
        (Some(_), _, true) => carve::listing(bytes),
        (None, None, _) => Err("not a compiled script cinnabar reads".into()),
    };
    Some(std::panic::catch_unwind(read).unwrap_or_else(|_| Err("it does not read as that game's script".into())))
}

fn read_back(bytes: &[u8], game: Option<Game>, asm: bool) -> Result<String, String>
{
    read_back_script(bytes, game, asm).unwrap_or_else(|| Err("not a compiled script cinnabar reads".into()))
}

fn decompile(args: &Args) -> ExitCode
{
    if args.file.is_dir()
    {
        return decompile_folder(args);
    }
    let bytes = match std::fs::read(&args.file)
    {
        Ok(bytes) => bytes,
        Err(e) =>
        {
            eprintln!("{}: {e}", args.file.display());
            return ExitCode::from(2);
        }
    };
    let text = match read_back(&bytes, args.game, args.asm)
    {
        Ok(text) => text,
        Err(why) =>
        {
            eprintln!("{}: {why}", args.file.display());
            return ExitCode::from(1);
        }
    };
    match &args.out
    {
        None => print!("{text}"),
        Some(out) =>
        {
            if let Err(e) = std::fs::write(out, text)
            {
                eprintln!("{}: {e}", out.display());
                return ExitCode::from(2);
            }
            println!("wrote {}", out.display());
        }
    }
    ExitCode::SUCCESS
}

fn files_under(dir: &Path) -> Vec<(PathBuf, u64)>
{
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop()
    {
        let Ok(entries) = std::fs::read_dir(&at) else { continue };
        for entry in entries.flatten()
        {
            let path = entry.path();
            match entry.file_type()
            {
                Ok(t) if t.is_dir() => left.push(path),
                Ok(t) if t.is_file() =>
                {
                    let len = entry.metadata().map_or(0, |m| m.len());
                    found.push((path, len));
                }
                _ => {}
            }
        }
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found
}

fn decompile_folder(args: &Args) -> ExitCode
{
    use std::collections::HashSet;
    use std::sync::RwLock;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let Some(out) = &args.out
    else
    {
        eprintln!("{}: a folder is decompiled into another: -o <folder>", args.file.display());
        return ExitCode::from(2);
    };
    let files = files_under(&args.file);
    let made_dirs: RwLock<HashSet<PathBuf>> = RwLock::new(HashSet::new());
    let ensure_dir = |dir: &Path| -> std::io::Result<()> {
        if made_dirs.read().unwrap().contains(dir)
        {
            return Ok(());
        }
        std::fs::create_dir_all(dir)?;
        made_dirs.write().unwrap().insert(dir.to_path_buf());
        Ok(())
    };
    let next = AtomicUsize::new(0);
    let (read, failed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(files.len().max(1));
    let ext = if args.asm { "gscasm" } else { "gsc" };
    let worker = || {
        while let Some((file, _)) = files.get(next.fetch_add(1, Ordering::Relaxed))
        {
            let Ok(bytes) = std::fs::read(file)
            else
            {
                eprintln!("{}: not read", file.display());
                failed.fetch_add(1, Ordering::Relaxed);
                continue;
            };
            let Some(result) = read_back_script(&bytes, args.game, args.asm)
            else
            {
                continue;
            };
            let target = out.join(file.strip_prefix(&args.file).unwrap_or(file)).with_extension(ext);
            let written = result.and_then(|text| {
                if let Some(parent) = target.parent()
                {
                    ensure_dir(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&target, text).map_err(|e| e.to_string())
            });
            match written
            {
                Ok(()) => _ = read.fetch_add(1, Ordering::Relaxed),
                Err(why) =>
                {
                    eprintln!("{}: {why}", file.display());
                    failed.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    };
    if threads <= 1
    {
        worker();
    }
    else
    {
        std::thread::scope(|scope| {
            for _ in 1..threads
            {
                let _ = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, worker);
            }
            worker();
        });
    }
    let (read, failed) = (read.into_inner(), failed.into_inner());
    println!(
        "{}: {read} of {} scripts decompiled into {}",
        args.file.display(),
        read + failed,
        out.display()
    );
    match failed
    {
        0 => ExitCode::SUCCESS,
        _ => ExitCode::from(1),
    }
}

fn kept(name: &str) -> Option<PathBuf>
{
    let parts: Vec<&str> = name.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    let plain =
        |part: &&str| *part != "." && *part != ".." && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    (!parts.is_empty() && parts.iter().all(plain)).then(|| parts.iter().collect())
}

fn zone(args: &Args) -> ExitCode
{
    let bytes = match std::fs::read(&args.file)
    {
        Ok(bytes) => bytes,
        Err(e) =>
        {
            eprintln!("{}: {e}", args.file.display());
            return ExitCode::from(2);
        }
    };
    let Some(head) = cinnabar::zone::head(&bytes)
    else
    {
        eprintln!("{}: not a fastfile cinnabar reads", args.file.display());
        return ExitCode::from(1);
    };
    let said = format!(
        "{} version {:#x}{}",
        head.magic,
        head.version,
        head.game.map(|game| format!(", {game}")).unwrap_or_default()
    );
    let zone = match std::panic::catch_unwind(|| cinnabar::zone::unpack(&bytes))
        .unwrap_or_else(|_| Err("its blocks do not read as its head says".into()))
    {
        Ok(zone) => zone,
        Err(why) =>
        {
            eprintln!("{}: {said}, {why}", args.file.display());
            return ExitCode::from(1);
        }
    };
    let game = args.game.or_else(|| head.game.and_then(Game::from_name));
    let out = args.out.clone().unwrap_or_else(|| args.file.with_extension(""));
    let scripts = std::panic::catch_unwind(|| cinnabar::zone::scripts(&zone, &head)).unwrap_or_default();
    println!("{}: {said}, {} scripts", args.file.display(), scripts.len());
    let (mut written, mut sourced) = (0, 0);
    for (name, bytes) in &scripts
    {
        let Some(path) = kept(name).map(|path| out.join(path))
        else
        {
            eprintln!("{name}: a name that climbs out of the folder, left");
            continue;
        };
        if let Some(parent) = path.parent()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = std::fs::write(&path, bytes)
        {
            eprintln!("{}: {e}", path.display());
            return ExitCode::from(2);
        }
        written += 1;
        if cinnabar::carve::what(bytes).is_none()
        {
            continue;
        }
        match read_back(bytes, game, false)
        {
            Ok(source) => match std::fs::write(path.with_extension("gsc"), source)
            {
                Ok(()) => sourced += 1,
                Err(e) => eprintln!("{}: {e}", path.with_extension("gsc").display()),
            },
            Err(why) => eprintln!("{name}: {why}"),
        }
    }
    println!("wrote {written} scripts into {}, {sourced} as source", out.display());
    ExitCode::SUCCESS
}
