#![expect(clippy::missing_safety_doc)]

mod assembly;
mod context;
mod script;
#[cfg(test)]
mod tests;
mod zone;

use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use cinnabar::Refused;

pub type Game = u32;
pub type Kind = u32;
pub type Status = u32;

pub const CINNABAR_ABI: u32 = 1;
const CINNABAR_NUL: usize = usize::MAX;
pub const CINNABAR_ANY: u64 = u64::MAX;

pub const CINNABAR_OK: Status = 0;
pub const CINNABAR_MISTAKE: Status = 1;
pub const CINNABAR_UNREADABLE: Status = 2;
pub const CINNABAR_UNKNOWN: Status = 3;
pub const CINNABAR_TAKEN: Status = 4;
pub const CINNABAR_UNFIT: Status = 5;
pub const CINNABAR_RANGE: Status = 6;
pub const CINNABAR_HASHED: Status = 7;
pub const CINNABAR_FIXED: Status = 8;
pub const CINNABAR_FULL: Status = 9;
pub const CINNABAR_MISUSE: Status = 10;
pub const CINNABAR_INTERNAL: Status = 11;

pub const CINNABAR_IW5: Game = 1;
pub const CINNABAR_IW6: Game = 2;
pub const CINNABAR_IW7: Game = 3;
pub const CINNABAR_IW8: Game = 4;
pub const CINNABAR_IW9: Game = 5;
pub const CINNABAR_S1: Game = 6;
pub const CINNABAR_S2: Game = 7;
pub const CINNABAR_S4: Game = 8;
pub const CINNABAR_H1: Game = 9;
pub const CINNABAR_H2: Game = 10;
pub const CINNABAR_JUP: Game = 11;
pub const CINNABAR_BO6: Game = 12;
pub const CINNABAR_BO6_V1: Game = 13;
pub const CINNABAR_BO7: Game = 14;
pub const CINNABAR_IW8_120: Game = 15;
pub const CINNABAR_JUP_SP: Game = 16;
pub const CINNABAR_MW4: Game = 17;
pub const CINNABAR_MW4_1B: Game = 18;
pub const CINNABAR_MW4_1A: Game = 19;
pub const CINNABAR_T9: Game = 20;

pub const CINNABAR_FUNCTION: Kind = 1;
pub const CINNABAR_METHOD: Kind = 2;
pub const CINNABAR_TOKEN: Kind = 3;
pub const CINNABAR_PATH: Kind = 4;
pub const CINNABAR_OPCODE: Kind = 5;
pub const CINNABAR_HASH: Kind = 6;
pub const CINNABAR_DVAR: Kind = 7;
pub const CINNABAR_ASSET: Kind = 8;
pub const CINNABAR_TAG: Kind = 9;
pub const CINNABAR_SCRIPT: Kind = 10;
pub const CINNABAR_OMNVAR: Kind = 11;
pub const CINNABAR_TEXT: Kind = 12;

type Row<T> = (u32, T, &'static str);

const GAMES: [Row<cinnabar::Game>; 20] = [
    (CINNABAR_IW5, cinnabar::Game::Iw5, "iw5\0"),
    (CINNABAR_IW6, cinnabar::Game::Iw6, "iw6\0"),
    (CINNABAR_IW7, cinnabar::Game::Iw7, "iw7\0"),
    (CINNABAR_IW8, cinnabar::Game::Iw8, "iw8\0"),
    (CINNABAR_IW9, cinnabar::Game::Iw9, "iw9\0"),
    (CINNABAR_S1, cinnabar::Game::S1, "s1\0"),
    (CINNABAR_S2, cinnabar::Game::S2, "s2\0"),
    (CINNABAR_S4, cinnabar::Game::S4, "s4\0"),
    (CINNABAR_H1, cinnabar::Game::H1, "h1\0"),
    (CINNABAR_H2, cinnabar::Game::H2, "h2\0"),
    (CINNABAR_JUP, cinnabar::Game::Jup, "jup\0"),
    (CINNABAR_BO6, cinnabar::Game::Bo6, "bo6\0"),
    (CINNABAR_BO6_V1, cinnabar::Game::Bo6V1, "bo6_v1\0"),
    (CINNABAR_BO7, cinnabar::Game::Bo7, "bo7\0"),
    (CINNABAR_IW8_120, cinnabar::Game::Iw8_120, "iw8_120\0"),
    (CINNABAR_JUP_SP, cinnabar::Game::JupSp, "jup_sp\0"),
    (CINNABAR_MW4, cinnabar::Game::Mw4, "mw4\0"),
    (CINNABAR_MW4_1B, cinnabar::Game::Mw4_1b, "mw4_1b\0"),
    (CINNABAR_MW4_1A, cinnabar::Game::Mw4_1a, "mw4_1a\0"),
    (CINNABAR_T9, cinnabar::Game::T9, "t9\0"),
];

const KINDS: [Row<cinnabar::Kind>; 12] = [
    (CINNABAR_FUNCTION, cinnabar::Kind::Function, "function\0"),
    (CINNABAR_METHOD, cinnabar::Kind::Method, "method\0"),
    (CINNABAR_TOKEN, cinnabar::Kind::Token, "token\0"),
    (CINNABAR_PATH, cinnabar::Kind::Path, "path\0"),
    (CINNABAR_OPCODE, cinnabar::Kind::Opcode, "opcode\0"),
    (CINNABAR_HASH, cinnabar::Kind::Hash, "hash\0"),
    (CINNABAR_DVAR, cinnabar::Kind::Dvar, "dvar\0"),
    (CINNABAR_ASSET, cinnabar::Kind::Asset, "asset\0"),
    (CINNABAR_TAG, cinnabar::Kind::Tag, "tag\0"),
    (CINNABAR_SCRIPT, cinnabar::Kind::Script, "script\0"),
    (CINNABAR_OMNVAR, cinnabar::Kind::Omnvar, "omnvar\0"),
    (CINNABAR_TEXT, cinnabar::Kind::Text, "text\0"),
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct View {
    pub data: *const c_char,
    pub size: usize,
}

pub struct Buffer {
    bytes: Vec<u8>,
}

impl Buffer {
    fn text(text: &str) -> Buffer {
        Buffer::of(cinnabar::bytes_of(text))
    }

    fn of(mut bytes: Vec<u8>) -> Buffer {
        bytes.push(0);

        Buffer { bytes }
    }

    fn said(&self) -> &[u8] {
        &self.bytes[..self.bytes.len() - 1]
    }

    fn view(&self) -> View {
        View {
            data: self.bytes.as_ptr().cast(),
            size: self.said().len(),
        }
    }
}

pub struct Fault {
    status: Status,
    line: u32,
    col: u32,
    said: Buffer,
}

impl Fault {
    fn new(status: Status, said: &str) -> Fault {
        Fault {
            status,
            line: 0,
            col: 0,
            said: Buffer::text(said),
        }
    }

    fn misuse(said: &str) -> Fault {
        Fault::new(CINNABAR_MISUSE, said)
    }

    fn unreadable(said: String) -> Fault {
        Fault::unless_internal(CINNABAR_UNREADABLE, &said)
    }

    fn unless_internal(status: Status, said: &str) -> Fault {
        match cinnabar::internal(said) {
            true => Fault::new(CINNABAR_INTERNAL, said),
            false => Fault::new(status, said),
        }
    }
}

impl From<Vec<cinnabar::Mistake>> for Fault {
    fn from(found: Vec<cinnabar::Mistake>) -> Fault {
        match found.first() {
            Some(mistake) if cinnabar::internal(&mistake.said) => Fault::new(CINNABAR_INTERNAL, &mistake.said),
            Some(mistake) => Fault {
                line: u32::try_from(mistake.line).unwrap_or(u32::MAX),
                col: u32::try_from(mistake.col).unwrap_or(u32::MAX),
                ..Fault::new(CINNABAR_MISTAKE, &mistake.said)
            },
            None => Fault::new(CINNABAR_INTERNAL, "failed without a word"),
        }
    }
}

impl From<Refused> for Fault {
    fn from(refused: Refused) -> Fault {
        let status = match refused {
            Refused::Taken { .. } => CINNABAR_TAKEN,
            Refused::Unfit { .. } => CINNABAR_UNFIT,
            Refused::Range { .. } => CINNABAR_RANGE,
            Refused::Hashed { .. } => CINNABAR_HASHED,
            Refused::Fixed { .. } => CINNABAR_FIXED,
            Refused::Full { .. } => CINNABAR_FULL,
        };

        Fault::new(status, &refused.to_string())
    }
}

type Answer<T> = Result<T, Fault>;

unsafe fn put<T>(to: *mut T, value: T) {
    if !to.is_null() {
        unsafe { to.write(value) };
    }
}

unsafe fn list<T>(items: Option<&[T]>, count: *mut usize) -> *const T {
    unsafe { put(count, items.map_or(0, <[T]>::len)) };

    items.map_or(std::ptr::null(), <[T]>::as_ptr)
}

fn caught<T>(otherwise: T, work: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or(otherwise)
}

unsafe fn answer(fault: *mut *mut Fault, work: impl FnOnce() -> Answer<()>) -> Status {
    unsafe { put(fault, std::ptr::null_mut()) };
    let done = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(Fault::new(CINNABAR_INTERNAL, "internal error")));

    match done {
        Ok(()) => CINNABAR_OK,
        Err(found) => {
            let status = found.status;
            if !fault.is_null() {
                unsafe { fault.write(Box::into_raw(Box::new(found))) };
            }

            status
        }
    }
}

unsafe fn made<T>(out: *mut *mut T, fault: *mut *mut Fault, work: impl FnOnce() -> Answer<T>) -> Status {
    unsafe {
        put(out, std::ptr::null_mut());

        answer(fault, || {
            if out.is_null() {
                return Err(Fault::misuse("nowhere to put what is made"));
            }

            work().map(|value| out.write(Box::into_raw(Box::new(value))))
        })
    }
}

unsafe fn freed<T>(it: *mut T) {
    if !it.is_null() {
        caught((), || drop(unsafe { Box::from_raw(it) }));
    }
}

unsafe fn held<'a, T>(it: *const T, what: &str) -> Answer<&'a T> {
    unsafe { it.as_ref() }.ok_or_else(|| Fault::misuse(&format!("no {what} given")))
}

unsafe fn bytes<'a>(data: *const c_void, size: usize) -> Answer<&'a [u8]> {
    match (data.is_null(), size) {
        (_, 0) => Ok(&[]),
        (true, CINNABAR_NUL) => Err(Fault::misuse("a null where text belongs")),
        (true, _) => Err(Fault::misuse("a size with no bytes")),
        (false, CINNABAR_NUL) => Ok(unsafe { std::ffi::CStr::from_ptr(data.cast()) }.to_bytes()),
        (false, _) if size > isize::MAX as usize => Err(Fault::misuse("a size past the end of memory")),
        (false, _) => Ok(unsafe { std::slice::from_raw_parts(data.cast(), size) }),
    }
}

unsafe fn text(data: *const c_char, size: usize) -> Answer<String> {
    unsafe { bytes(data.cast(), size) }.map(cinnabar::text_of)
}

fn row<T>(rows: &[Row<T>], wanted: u32) -> Option<&Row<T>> {
    rows.iter().find(|(number, ..)| *number == wanted)
}

fn number<T: Copy + PartialEq>(rows: &[Row<T>], wanted: Option<T>) -> u32 {
    rows.iter()
        .find(|(_, held, _)| Some(*held) == wanted)
        .map_or(0, |(number, ..)| *number)
}

fn name<T>(rows: &[Row<T>], wanted: u32) -> *const c_char {
    row(rows, wanted).map_or(std::ptr::null(), |(_, _, name)| name.as_ptr().cast())
}

fn game(game: Game) -> Answer<cinnabar::Game> {
    row(&GAMES, game)
        .map(|(_, game, _)| *game)
        .ok_or_else(|| Fault::misuse(&format!("no game is {game}")))
}

fn kind(kind: Kind) -> Answer<cinnabar::Kind> {
    row(&KINDS, kind)
        .map(|(_, kind, _)| *kind)
        .ok_or_else(|| Fault::misuse(&format!("no kind of name is {kind}")))
}

#[unsafe(no_mangle)]
pub extern "C" fn cinnabar_abi() -> u32 {
    CINNABAR_ABI
}

#[unsafe(no_mangle)]
pub extern "C" fn cinnabar_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[unsafe(no_mangle)]
pub extern "C" fn cinnabar_game_name(game: Game) -> *const c_char {
    name(&GAMES, game)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_game_from_name(name: *const c_char, size: usize) -> Game {
    caught(0, || {
        let name = unsafe { text(name, size) }.unwrap_or_default();

        number(&GAMES, cinnabar::Game::from_name(&name))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn cinnabar_kind_name(kind: Kind) -> *const c_char {
    name(&KINDS, kind)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_kind_from_name(name: *const c_char, size: usize) -> Kind {
    caught(0, || {
        let name = unsafe { text(name, size) }.unwrap_or_default();

        number(&KINDS, cinnabar::Kind::from_name(&name))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_buffer_data(buffer: *const Buffer, size: *mut usize) -> *const c_char {
    unsafe { list(buffer.as_ref().map(Buffer::said), size).cast() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_buffer_free(buffer: *mut Buffer) {
    unsafe { freed(buffer) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_fault_said(fault: *const Fault, size: *mut usize) -> *const c_char {
    unsafe { list(fault.as_ref().map(|fault| fault.said.said()), size).cast() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_fault_status(fault: *const Fault) -> Status {
    unsafe { fault.as_ref() }.map_or(CINNABAR_OK, |fault| fault.status)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_fault_line(fault: *const Fault) -> u32 {
    unsafe { fault.as_ref() }.map_or(0, |fault| fault.line)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_fault_col(fault: *const Fault) -> u32 {
    unsafe { fault.as_ref() }.map_or(0, |fault| fault.col)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_fault_free(fault: *mut Fault) {
    unsafe { freed(fault) }
}
