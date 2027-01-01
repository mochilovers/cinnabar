use std::fmt::Display;
use std::io::{IsTerminal, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use cinnabar::{Build, Context, Game, Include, Known, Options};
use clap::builder::{OsStringValueParser, TypedValueParser};
use clap::error::ErrorKind;
use clap::{Args as _, Command, FromArgMatches as _};
use walkdir::WalkDir;

const GAMES: &str = "iw5 iw6 iw7 iw8 iw8_120 iw9 s1 s2 s4 h1 h2 mwiii mwiii_sp bo6 bo6_v1 bo7 mw4 mw4_1b mw4_1a t9";

const COMMANDS: [(&str, &str, &str); 5] = [
    (
        "compile",
        "make the file a game loads from a script, or from each one in a folder",
        "game out name root prod raw asm defines",
    ),
    ("check", "print the mistakes in a script, write nothing", "game name root defines"),
    (
        "decompile",
        "read a compiled script, or a folder of them, back into source",
        "game out asm names",
    ),
    ("zone", "take the scripts out of a fastfile", "game out names"),
    ("gscc", "compile, under acts' own command line", "game platform out name defines"),
];

#[derive(clap::Args, Clone)]
struct Args {
    #[arg(skip)]
    command: String,
    #[arg(skip)]
    quiet: bool,
    #[arg(value_parser = path(), help = "what to read")]
    file: PathBuf,
    #[arg(short, long, value_parser = game, help = GAMES)]
    game: Option<Game>,
    #[arg(short, long, allow_hyphen_values = true, value_parser = path(), help = "where to write")]
    out: Option<PathBuf>,
    #[arg(
        long,
        allow_hyphen_values = true,
        help = "the script's name in the game, asset/name.gsc (mwiii: its path from --root)"
    )]
    name: Option<String>,
    #[arg(long, allow_hyphen_values = true, value_parser = path(), default_value = ".", help = "where includes are read from")]
    root: PathBuf,
    #[arg(long, help = "leave developer blocks out")]
    prod: bool,
    #[arg(long, help = "write .cgsc and .cgsc.stack, not .gscbin (iw games)")]
    raw: bool,
    #[arg(long, help = "the listing in place of the output")]
    asm: bool,
    #[arg(long, value_name = "FILE", value_parser = path(), help = "names to show for hashes, a .cdb or a text file, one a flag")]
    names: Vec<PathBuf>,
    #[arg(short = 'D', value_name = "NAME[=TEXT]", value_parser = define, help = "a define, one a flag")]
    defines: Vec<String>,
    #[arg(short, long, allow_hyphen_values = true, requires = "game", help = "bo6, bo6_v1, bo7, mw4 or pc")]
    platform: Option<String>,
}

fn path() -> impl TypedValueParser<Value = PathBuf> {
    OsStringValueParser::new().map(PathBuf::from)
}

fn game(text: &str) -> Result<Game, String> {
    Game::from_name(text).ok_or(format!("not one of {GAMES}"))
}

fn define(text: &str) -> Result<String, &'static str> {
    cinnabar::define_of(text).map(|_| text.to_string()).ok_or("it needs a name")
}

fn command_line() -> Command {
    let commands = COMMANDS.map(|(name, about, takes)| {
        Args::augment_args(Command::new(name).about(about))
            .mut_args(|arg| match arg.is_positional() || takes.split(' ').any(|id| arg.get_id() == id) {
                true => arg,
                false => arg.hide(true),
            })
            .mut_arg("game", |game| game.required(!matches!(name, "decompile" | "zone")))
    });

    clap::command!()
        .bin_name("cinnabar")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .args_override_self(true)
        .subcommands(commands)
}

fn parse_args() -> Result<Args, clap::Error> {
    let mut line = command_line();
    let matches = line.try_get_matches_from_mut(std::env::args_os())?;
    let (command, matches) = matches.subcommand().expect("clap asks for one");
    let mut args = Args::from_arg_matches(matches)?;
    args.command = command.to_string();

    if let (Some(game), Some(platform)) = (args.game, &args.platform) {
        let line = line.find_subcommand_mut(command).expect("clap read it");
        args.game = Some(on_platform(game, platform).map_err(|said| line.error(ErrorKind::ValueValidation, said))?);
    }

    Ok(args)
}

fn on_platform(game: Game, platform: &str) -> Result<Game, String> {
    match (game, platform.to_lowercase().as_str()) {
        (Game::Bo6 | Game::Bo6V1, "bo6") => Ok(Game::Bo6),
        (Game::Bo6 | Game::Bo6V1, "bo6_v1") => Ok(Game::Bo6V1),
        (Game::Bo7 | Game::Mw4_1a, "bo7") => Ok(Game::Bo7),
        (Game::Bo7 | Game::Mw4_1a, "mw4") => Ok(Game::Mw4_1a),
        (game, "pc") => Ok(game),
        _ => Err(format!("unknown platform '{platform}' for {}", game.name())),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut text = path.as_os_str().to_os_string();
    text.push(suffix);

    PathBuf::from(text)
}

fn stop(path: &Path, why: impl Display, code: u8) -> ExitCode {
    eprintln!("{}: {why}", path.display());

    ExitCode::from(code)
}

fn read(path: &Path) -> Result<Vec<u8>, ExitCode> {
    std::fs::read(path).map_err(|e| stop(path, e, 2))
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<(), ExitCode> {
    std::fs::write(path, bytes).map_err(|e| stop(path, e, 2))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(said) => said.exit(),
    };

    let done = match args.command.as_str() {
        "decompile" if args.file.is_dir() => decompile_folder(&args),
        "decompile" => decompile(&args),
        "zone" => zone(&args),
        "compile" | "gscc" if args.file.is_dir() => compile_folder(&args),
        _ => compile(&args),
    };

    done.err().unwrap_or(ExitCode::SUCCESS)
}

fn from_root(args: &Args) -> Option<String> {
    let under = |whole: fn(&Path) -> std::io::Result<PathBuf>| {
        let [root, file] = [&args.root, &args.file].map(|path| whole(path).ok());
        let file = file?;
        let mut under = file.components();
        for part in root?.components() {
            let [a, b] = [part, under.next()?].map(|part| part.as_os_str().to_owned());
            if a != b && !(cfg!(windows) && a.eq_ignore_ascii_case(&b)) {
                return None;
            }
        }

        let plain = under.clone().all(|part| matches!(part, Component::Normal(_)));

        Some(under.as_path().to_str().filter(|_| plain)?.replace('\\', "/"))
    };

    under(|path| std::path::absolute(path)).or_else(|| under(|path| path.canonicalize()))
}

fn compile(args: &Args) -> Result<(), ExitCode> {
    let game = args.game.ok_or(ExitCode::from(2))?;
    let source = cinnabar::text_of(&read(&args.file)?);
    let name = match (&args.name, game) {
        (Some(name), _) => name.clone(),
        (None, Game::Jup | Game::JupSp) if args.command != "gscc" => from_root(args).unwrap_or_default(),
        (None, game) if game.acts() => String::new(),
        (None, _) => args.file.to_string_lossy().replace('\\', "/"),
    };

    let beside = args.file.parent().map_or_default(Path::to_path_buf);
    let roots = [args.root.clone(), beside];
    let includes = |file: &str| -> Option<String> {
        roots
            .iter()
            .find_map(|root| std::fs::read(root.join(file)).ok())
            .map(|b| cinnabar::text_of(&b))
    };

    let client =
        [&name, &*args.file.to_string_lossy()].iter().any(|name| name.ends_with(".csc")) && (args.command != "gscc" || game == Game::T9);
    let context = Context::new(game);
    let check = args.command == "check";
    let build = match args.prod && !check {
        true => Build::Prod,
        false => Build::Dev,
    };

    let options = Options {
        build,
        defines: args.defines.iter().filter_map(|define| game.define_of(define)).collect(),
        lenient: check,
        client,
        ..Options::default()
    };

    let includes = |file: &str| Include::from(includes(file));

    let report = |mistakes: &[cinnabar::Mistake]| {
        for m in mistakes {
            eprintln!("{}:{}:{}: {}", args.file.display(), m.line, m.col, m.said);
        }
    };

    if check {
        let mistakes = context.check(&source, &name, &options, &includes);
        report(&mistakes);

        return match mistakes.is_empty() {
            true => Ok(()),
            false => Err(ExitCode::from(1)),
        };
    }

    let compiled = context.compile(&source, &name, &options, &includes).map_err(|mistakes| {
        report(&mistakes);

        ExitCode::from(1)
    })?;

    if args.asm {
        print!("{}", cinnabar::disassemble(&compiled, game));

        return Ok(());
    }

    let base = args.out.clone().unwrap_or_else(|| args.file.with_extension(""));
    let writes: Vec<(PathBuf, Vec<u8>)> = match (args.raw, game) {
        (true, game) if game.acts() => {
            eprintln!("--raw only works with the iw games");

            return Err(ExitCode::from(2));
        }
        (true, _) => vec![
            (with_suffix(&base, ".cgsc"), compiled.bytecode.clone()),
            (with_suffix(&base, ".cgsc.stack"), compiled.stack.clone()),
            (with_suffix(&base, ".gscmap"), compiled.devmap.clone()),
        ],
        (false, game) => cinnabar::files(&compiled, game, build)
            .into_iter()
            .map(|(ext, bytes)| {
                let ext = match (ext, game) {
                    (".gscc", Game::T9) if client => ".cscc",
                    _ => ext,
                };

                let path = match (ext, base.extension()) {
                    (".gscbin", Some(_)) if args.out.is_some() => base.clone(),
                    _ => with_suffix(&base, ext),
                };

                (path, bytes)
            })
            .collect(),
    };

    let mut made_parent: Option<&Path> = None;
    for (path, bytes) in &writes {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
            && made_parent != Some(parent)
        {
            let _ = std::fs::create_dir_all(parent);
            made_parent = Some(parent);
        }

        write(path, bytes)?;

        if !args.quiet {
            println!("wrote {}", path.display());
        }
    }

    Ok(())
}

fn compile_folder(args: &Args) -> Result<(), ExitCode> {
    use rayon::iter::{ParallelBridge, ParallelIterator};

    let Some(out) = &args.out else {
        eprintln!("compiling a folder needs -o <folder>");

        return Err(ExitCode::from(2));
    };

    if args.name.is_some() || args.asm {
        eprintln!("--name and --asm take one script, not a folder");

        return Err(ExitCode::from(2));
    }

    let mut files = files_under(&args.file);
    files.retain(|(file, _)| file.extension().is_some_and(|end| end == "gsc" || end == "csc"));

    let made = |(file, _): &(PathBuf, u64)| {
        let under = file.strip_prefix(&args.file).unwrap_or(file);
        let mut one = Args {
            file: file.clone(),
            out: Some(out.join(under).with_extension("")),
            quiet: true,
            ..args.clone()
        };

        one.name = from_root(&one).or_else(|| Some(under.to_str()?.replace('\\', "/")));

        compile(&one).is_ok()
    };

    let done: Vec<bool> = match pool(files.len()) {
        Some(pool) => pool.install(|| files.iter().par_bridge().map(made).collect()),
        None => files.iter().map(made).collect(),
    };

    let compiled = done.iter().filter(|made| **made).count();
    println!(
        "compiled {compiled} of {} scripts from {} into {}",
        done.len(),
        args.file.display(),
        out.display()
    );

    match compiled == done.len() {
        true => Ok(()),
        false => Err(ExitCode::from(1)),
    }
}

fn names(args: &Args) -> Result<Arc<Known>, ExitCode> {
    let mut known = Known::new();
    for file in &args.names {
        let read = Known::read(&read(file)?).map_err(|why| stop(file, why, 2))?;
        match known.is_empty() {
            true => known = read,
            false => _ = known.learn(read.iter()),
        }
    }

    Ok(Arc::new(known))
}

fn read_back_script(bytes: &[u8], game: Option<Game>, asm: bool, known: &Arc<Known>) -> Option<Result<Vec<u8>, String>> {
    use cinnabar::carve::{self, Kind};

    let kind = carve::what_raw(bytes);
    let mended = match kind {
        Some(_) => None,
        None => Some(carve::mended_compiled(bytes)?.1),
    };

    let context = |game| {
        let mut context = Context::new(game);
        context.share(known.clone());

        context
    };

    let read = move || match (kind, asm) {
        (None | Some(Kind::Gscbin), _) => {
            let game = game.filter(|game| !game.acts()).ok_or("a .gscbin needs -g <game>")?;
            let compiled = mended.map_or_else(|| carve::compiled(bytes), Ok)?;

            match asm {
                true => Ok(context(game).disassemble(&compiled)),
                false => context(game).decompile(&compiled),
            }
        }
        (Some(Kind::Jup), false) => context(Game::Jup).decompile(&cinnabar::Compiled {
            bytecode: bytes.to_vec(),
            ..Default::default()
        }),
        (Some(Kind::Object(..)), false) => cinnabar::objects::decompile_known(bytes, None, known),
        (Some(Kind::Lua), false) => Err("compiled lua needs --asm".into()),
        (Some(_), true) => carve::listing_known(bytes, known),
    };

    let text = std::panic::catch_unwind(read).unwrap_or_else(|_| Err("not a valid script for that game".into()));

    Some(text.map(|text| match text.is_ascii() {
        true => text.into_bytes(),
        false => cinnabar::bytes_of(&text),
    }))
}

fn read_back(bytes: &[u8], game: Option<Game>, asm: bool, known: &Arc<Known>) -> Result<Vec<u8>, String> {
    read_back_script(bytes, game, asm, known).unwrap_or_else(|| Err("not a supported compiled script".into()))
}

fn decompile(args: &Args) -> Result<(), ExitCode> {
    let text = read_back(&read(&args.file)?, args.game, args.asm, &names(args)?).map_err(|why| stop(&args.file, why, 1))?;
    match &args.out {
        None if std::io::stdout().is_terminal() => print!("{}", String::from_utf8_lossy(&text)),
        None => std::io::stdout().write_all(&text).map_err(|e| stop(&args.file, e, 2))?,
        Some(out) => {
            write(out, text)?;
            println!("wrote {}", out.display());
        }
    }

    Ok(())
}

fn files_under(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    for entry in WalkDir::new(dir).into_iter().flatten() {
        if entry.file_type().is_file() {
            let len = entry.metadata().map_or(0, |m| m.len());
            let under = entry.path().strip_prefix(dir).unwrap_or(entry.path());
            found.push((dir.join(under), len));
        }
    }

    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    found
}

fn pool(files: usize) -> Option<rayon::ThreadPool> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(files.max(1));
    let pool = |n| rayon::ThreadPoolBuilder::new().num_threads(n).stack_size(64 << 20).build().ok();

    std::iter::successors(Some(threads), |n| (*n > 1).then_some(n / 2)).find_map(pool)
}

fn decompile_folder(args: &Args) -> Result<(), ExitCode> {
    use rayon::iter::{ParallelBridge, ParallelIterator};
    use std::collections::HashSet;
    use std::sync::RwLock;

    let Some(out) = &args.out else {
        eprintln!("decompiling a folder needs -o <folder>");

        return Err(ExitCode::from(2));
    };

    let known = names(args)?;
    let files = files_under(&args.file);
    let made_dirs: RwLock<HashSet<PathBuf>> = RwLock::new(HashSet::new());
    let ensure_dir = |dir: &Path| -> std::io::Result<()> {
        if made_dirs.read().unwrap().contains(dir) {
            return Ok(());
        }

        std::fs::create_dir_all(dir)?;
        made_dirs.write().unwrap().insert(dir.to_path_buf());

        Ok(())
    };

    let ext = if args.asm { "gscasm" } else { "gsc" };
    let came_back = |(file, _): &(PathBuf, u64)| -> Option<bool> {
        let Ok(bytes) = std::fs::read(file) else {
            eprintln!("couldn't read {}", file.display());

            return Some(false);
        };

        let target = out.join(file.strip_prefix(&args.file).unwrap_or(file)).with_extension(ext);
        let written = read_back_script(&bytes, args.game, args.asm, &known)?.and_then(|text| {
            if let Some(parent) = target.parent() {
                ensure_dir(parent).map_err(|e| e.to_string())?;
            }

            std::fs::write(&target, text).map_err(|e| e.to_string())
        });

        if let Err(why) = &written {
            eprintln!("{}: {why}", file.display());
        }

        Some(written.is_ok())
    };

    let done: Vec<bool> = match pool(files.len()) {
        Some(pool) => pool.install(|| files.iter().par_bridge().filter_map(came_back).collect()),
        None => files.iter().filter_map(came_back).collect(),
    };

    let read = done.iter().filter(|came_back| **came_back).count();
    let failed = done.len() - read;
    println!(
        "decompiled {read} of {} scripts from {} into {}",
        read + failed,
        args.file.display(),
        out.display()
    );

    match failed {
        0 => Ok(()),
        _ => Err(ExitCode::from(1)),
    }
}

fn kept(name: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = name.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    let plain =
        |part: &&str| *part != "." && *part != ".." && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));

    (!parts.is_empty() && parts.iter().all(plain)).then(|| parts.iter().collect())
}

fn zone(args: &Args) -> Result<(), ExitCode> {
    let known = names(args)?;
    let bytes = read(&args.file)?;
    let Some(head) = cinnabar::zone::head(&bytes) else {
        eprintln!("{} is not a supported fastfile", args.file.display());

        return Err(ExitCode::from(1));
    };

    let said = format!(
        "{} version {:#x}{}",
        head.magic,
        head.version,
        head.game.map_or_default(|game| format!(" ({game})"))
    );

    let zone = std::panic::catch_unwind(|| cinnabar::zone::unpack(&bytes))
        .unwrap_or_else(|_| Err("the blocks don't match the header".into()))
        .map_err(|why| {
            eprintln!("couldn't unpack {}, {said}, {why}", args.file.display());

            ExitCode::from(1)
        })?;

    let game = args.game.or_else(|| head.game.and_then(Game::from_name));
    let out = args.out.clone().unwrap_or_else(|| args.file.with_extension(""));
    let scripts = std::panic::catch_unwind(|| cinnabar::zone::scripts(&zone, &head)).unwrap_or_default();
    println!("found {} scripts in {}, {said}", scripts.len(), args.file.display());

    let (mut written, mut sourced) = (0, 0);
    for (name, bytes) in &scripts {
        let Some(path) = kept(name).map(|path| out.join(path)) else {
            eprintln!("skipped {name}, its path leaves the output folder");
            continue;
        };

        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        write(&path, bytes)?;
        written += 1;

        if cinnabar::carve::what(bytes).is_none() {
            continue;
        }

        match read_back(bytes, game, false, &known) {
            Ok(source) => match std::fs::write(path.with_extension("gsc"), source) {
                Ok(()) => sourced += 1,
                Err(e) => eprintln!("{}: {e}", path.with_extension("gsc").display()),
            },
            Err(why) => eprintln!("{name}: {why}"),
        }
    }

    println!("wrote {written} scripts into {} and decompiled {sourced}", out.display());

    Ok(())
}
