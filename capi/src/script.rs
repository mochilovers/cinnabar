use std::ffi::{c_char, c_void};
use std::sync::Arc;

use cinnabar::{Build, Compiled, Game, Include, carve};

use crate::context::Context;
use crate::*;

pub const CINNABAR_DEV: u32 = 0;
pub const CINNABAR_PROD: u32 = 1;

pub const CINNABAR_DEVMAP_USUAL: u32 = 0;
pub const CINNABAR_DEVMAP_WITH: u32 = 1;
pub const CINNABAR_DEVMAP_WITHOUT: u32 = 2;

pub const CINNABAR_LENIENT: u32 = 1;
pub const CINNABAR_CLIENT: u32 = 2;

pub const CINNABAR_BYTECODE: u32 = 0;
pub const CINNABAR_STACK: u32 = 1;
pub const CINNABAR_DEVMAP: u32 = 2;

pub struct Script {
    made: Compiled,
}

impl Script {
    pub fn made(&self) -> &Compiled {
        &self.made
    }
}

pub struct Included {
    file: Include,
}

pub type IncludeFn = Option<unsafe extern "C" fn(user: *mut c_void, name: *const c_char, size: usize, file: *mut Included)>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Define {
    pub name: *const c_char,
    pub text: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Options {
    pub size: usize,
    pub build: u32,
    pub devmap: u32,
    pub flags: u32,
    pub reserved: u32,
    pub defines: *const Define,
    pub define_count: usize,
    pub include: IncludeFn,
    pub user: *mut c_void,
}

const USUAL: Options = Options {
    size: size_of::<Options>(),
    build: CINNABAR_DEV,
    devmap: CINNABAR_DEVMAP_USUAL,
    flags: 0,
    reserved: 0,
    defines: std::ptr::null(),
    define_count: 0,
    include: None,
    user: std::ptr::null_mut(),
};

unsafe fn asked(options: *const Options) -> Answer<Options> {
    let mut out = USUAL;
    if options.is_null() {
        return Ok(out);
    }

    let whole = size_of::<Options>();
    let size = unsafe { options.cast::<usize>().read() };
    if size < size_of::<usize>() || size > 4096 {
        return Err(Fault::misuse("options whose size is not set to sizeof(cinnabar_options)"));
    }

    if size > whole {
        let more = unsafe { std::slice::from_raw_parts(options.cast::<u8>().add(whole), size - whole) };
        if more.iter().any(|b| *b != 0) {
            return Err(Fault::misuse("options this cinnabar is too old for"));
        }
    }

    unsafe { std::ptr::copy_nonoverlapping(options.cast::<u8>(), (&raw mut out).cast(), size.min(whole)) };
    if out.reserved != 0 || out.flags & !(CINNABAR_LENIENT | CINNABAR_CLIENT) != 0 {
        return Err(Fault::misuse("a flag this cinnabar does not know"));
    }

    Ok(out)
}

unsafe fn read(options: &Options, game: Game) -> Answer<cinnabar::Options> {
    let mut defines = Vec::new();
    if options.define_count > 0 {
        if options.defines.is_null() {
            return Err(Fault::misuse("a count of defines with no defines"));
        }

        for define in unsafe { std::slice::from_raw_parts(options.defines, options.define_count) } {
            let name = unsafe { text(define.name, CINNABAR_NUL) }?;
            let define = match define.text.is_null() {
                true => game.define_of(&name),
                false => Some((name, unsafe { text(define.text, CINNABAR_NUL) }?)),
            };

            let named = define.filter(|(name, _)| !name.is_empty());
            defines.push(named.ok_or_else(|| Fault::misuse("a define with no name"))?);
        }
    }

    Ok(cinnabar::Options {
        build: match options.build {
            CINNABAR_DEV => Build::Dev,
            CINNABAR_PROD => Build::Prod,
            _ => return Err(Fault::misuse("a build that is neither dev nor prod")),
        },
        devmap: match options.devmap {
            CINNABAR_DEVMAP_USUAL => None,
            CINNABAR_DEVMAP_WITH => Some(true),
            CINNABAR_DEVMAP_WITHOUT => Some(false),
            _ => return Err(Fault::misuse("a devmap choice cinnabar does not know")),
        },
        defines,
        lenient: options.flags & CINNABAR_LENIENT != 0,
        client: options.flags & CINNABAR_CLIENT != 0,
    })
}

struct Asked {
    context: Arc<cinnabar::Context>,
    source: String,
    name: String,
    options: cinnabar::Options,
    include: IncludeFn,
    user: *mut c_void,
}

impl Asked {
    unsafe fn new(
        context: *const Context,
        source: (*const c_char, usize),
        name: (*const c_char, usize),
        options: *const Options,
    ) -> Answer<Asked> {
        unsafe {
            let context = held(context, "context")?.now();
            let options = asked(options)?;

            Ok(Asked {
                source: text(source.0, source.1)?,
                name: text(name.0, name.1)?,
                options: read(&options, context.game())?,
                include: options.include,
                user: options.user,
                context,
            })
        }
    }

    fn file(&self, name: &str) -> Include {
        let Some(include) = self.include else {
            return Include::Missing;
        };

        let mut file = Included { file: Include::Missing };
        let name = Buffer::text(name);
        let shown = name.view();
        unsafe { include(self.user, shown.data, shown.size, &mut file) };

        file.file
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_compile(
    context: *const Context,
    source: *const c_char,
    source_size: usize,
    name: *const c_char,
    name_size: usize,
    options: *const Options,
    script: *mut *mut Script,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(script, fault, || {
            let asked = Asked::new(context, (source, source_size), (name, name_size), options)?;
            let made = asked
                .context
                .compile(&asked.source, &asked.name, &asked.options, &|name| asked.file(name))?;

            Ok(Script { made })
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_check(
    context: *const Context,
    source: *const c_char,
    source_size: usize,
    name: *const c_char,
    name_size: usize,
    options: *const Options,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        answer(fault, || {
            let asked = Asked::new(context, (source, source_size), (name, name_size), options)?;
            let found = asked
                .context
                .check(&asked.source, &asked.name, &asked.options, &|name| asked.file(name));

            match found.is_empty() {
                true => Ok(()),
                false => Err(found.into()),
            }
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_functions(
    context: *const Context,
    source: *const c_char,
    source_size: usize,
    name: *const c_char,
    name_size: usize,
    options: *const Options,
    names: *mut *mut Buffer,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(names, fault, || {
            let asked = Asked::new(context, (source, source_size), (name, name_size), options)?;
            let names = asked
                .context
                .functions(&asked.source, &asked.name, &asked.options, &|name| asked.file(name))?;

            Ok(Buffer::text(&names.join("\n")))
        })
    }
}

unsafe fn include(file: *mut Included, work: impl FnOnce() -> Answer<Include>) {
    caught((), || {
        if let Some(file) = unsafe { file.as_mut() } {
            file.file = work().unwrap_or_else(|fault| Include::Refused(cinnabar::text_of(fault.said.said())));
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_include_source(file: *mut Included, source: *const c_char, size: usize) {
    unsafe { include(file, || text(source, size).map(Include::Source)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_include_compiled(
    file: *mut Included,
    bytecode: *const c_void,
    bytecode_size: usize,
    stack: *const c_void,
    stack_size: usize,
) {
    unsafe {
        include(file, || {
            Ok(Include::Compiled(Compiled {
                bytecode: sized(bytecode, bytecode_size)?.to_vec(),
                stack: sized(stack, stack_size)?.to_vec(),
                devmap: Vec::new(),
            }))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_include_script(file: *mut Included, script: *const Script) {
    unsafe { include(file, || held(script, "script").map(|script| Include::Compiled(script.made.clone()))) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_include_functions(file: *mut Included, names: *const c_char, size: usize) {
    unsafe {
        include(file, || {
            let names = text(names, size)?;

            Ok(Include::Functions(
                names.lines().filter(|name| !name.is_empty()).map(str::to_string).collect(),
            ))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_include_refuse(file: *mut Included, said: *const c_char, size: usize) {
    unsafe { include(file, || text(said, size).map(Include::Refused)) }
}

pub unsafe fn sized<'a>(data: *const c_void, size: usize) -> Answer<&'a [u8]> {
    match size {
        CINNABAR_NUL => Err(Fault::misuse("bytes have no nul to end at: give their size")),
        _ => unsafe { bytes(data, size) },
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_script_new(
    bytecode: *const c_void,
    bytecode_size: usize,
    stack: *const c_void,
    stack_size: usize,
    devmap: *const c_void,
    devmap_size: usize,
    script: *mut *mut Script,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(script, fault, || {
            Ok(Script {
                made: Compiled {
                    bytecode: sized(bytecode, bytecode_size)?.to_vec(),
                    stack: sized(stack, stack_size)?.to_vec(),
                    devmap: sized(devmap, devmap_size)?.to_vec(),
                },
            })
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_script_open(
    file: *const c_void,
    size: usize,
    script: *mut *mut Script,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(script, fault, || {
            let file = sized(file, size)?;
            let made = match carve::what(file) {
                Some(carve::Kind::Lua) => return Err(Fault::unreadable("compiled lua, not a script".into())),
                Some(carve::Kind::Gscbin) => carve::compiled(file).map_err(Fault::unreadable)?,
                Some(_) => Compiled {
                    bytecode: file.to_vec(),
                    ..Compiled::default()
                },
                None => return Err(Fault::unreadable("not a supported compiled script".into())),
            };

            Ok(Script { made })
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_script_free(script: *mut Script) {
    unsafe { freed(script) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_script_data(script: *const Script, part: u32, size: *mut usize) -> *const u8 {
    let part = unsafe { script.as_ref() }.and_then(|script| match part {
        CINNABAR_BYTECODE => Some(script.made.bytecode.as_slice()),
        CINNABAR_STACK => Some(script.made.stack.as_slice()),
        CINNABAR_DEVMAP => Some(script.made.devmap.as_slice()),
        _ => None,
    });

    unsafe { list(part, size) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_script_file(
    context: *const Context,
    script: *const Script,
    file: *mut *mut Buffer,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(file, fault, || {
            let (context, script) = (held(context, "context")?.now(), held(script, "script")?);
            let files = context.files(&script.made);
            let (_, file) = files
                .into_iter()
                .next()
                .ok_or_else(|| Fault::unreadable("nothing to write".into()))?;

            Ok(Buffer::of(file))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_decompile(
    context: *const Context,
    script: *const Script,
    source: *mut *mut Buffer,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(source, fault, || {
            let (context, script) = (held(context, "context")?.now(), held(script, "script")?);
            let source = context.decompile(&script.made).map_err(Fault::unreadable)?;

            Ok(Buffer::text(&source))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_disassemble(
    context: *const Context,
    script: *const Script,
    listing: *mut *mut Buffer,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(listing, fault, || {
            let (context, script) = (held(context, "context")?.now(), held(script, "script")?);
            context.assembly(&script.made).map_err(Fault::unreadable)?;

            Ok(Buffer::text(&context.disassemble(&script.made)))
        })
    }
}

unsafe fn object(
    names: *const Context,
    file: (*const c_void, usize),
    debug: (*const c_void, usize),
    read: fn(&[u8], Option<&[u8]>, &cinnabar::Known) -> Result<String, String>,
) -> Answer<Buffer> {
    unsafe {
        let known = names.as_ref().map_or_default(|names| names.now().known().clone());
        let debug = Some(sized(debug.0, debug.1)?).filter(|debug| !debug.is_empty());
        let text = read(sized(file.0, file.1)?, debug, &known).map_err(Fault::unreadable)?;

        Ok(Buffer::text(&text))
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_object_decompile(
    names: *const Context,
    file: *const c_void,
    file_size: usize,
    debug: *const c_void,
    debug_size: usize,
    source: *mut *mut Buffer,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(source, fault, || {
            object(names, (file, file_size), (debug, debug_size), cinnabar::objects::decompile_known)
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_object_disassemble(
    names: *const Context,
    file: *const c_void,
    file_size: usize,
    debug: *const c_void,
    debug_size: usize,
    listing: *mut *mut Buffer,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        made(listing, fault, || {
            object(names, (file, file_size), (debug, debug_size), cinnabar::objects::listing_known)
        })
    }
}
