use std::ffi::{c_char, c_void};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use crate::*;

pub struct Context {
    held: RwLock<Arc<cinnabar::Context>>,
}

impl Context {
    fn new(context: cinnabar::Context) -> Context {
        Context {
            held: RwLock::new(Arc::new(context)),
        }
    }

    pub fn now(&self) -> Arc<cinnabar::Context> {
        self.read().clone()
    }

    fn read(&self) -> RwLockReadGuard<'_, Arc<cinnabar::Context>> {
        self.held.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<T>(&self, change: impl FnOnce(&mut cinnabar::Context) -> T) -> T {
        change(Arc::make_mut(&mut self.held.write().unwrap_or_else(PoisonError::into_inner)))
    }
}

pub type NameFn = Option<unsafe extern "C" fn(user: *mut c_void, name: *const c_char, size: usize, id: u64) -> bool>;

#[unsafe(no_mangle)]
pub extern "C" fn cinnabar_context_new(game: Game) -> *mut Context {
    caught(std::ptr::null_mut(), || match crate::game(game) {
        Ok(game) => Box::into_raw(Box::new(Context::new(cinnabar::Context::new(game)))),
        Err(_) => std::ptr::null_mut(),
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_context_copy(context: *const Context) -> *mut Context {
    caught(std::ptr::null_mut(), || match unsafe { context.as_ref() } {
        Some(context) => Box::into_raw(Box::new(Context {
            held: RwLock::new(context.now()),
        })),
        None => std::ptr::null_mut(),
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_context_free(context: *mut Context) {
    unsafe { freed(context) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_context_game(context: *const Context) -> Game {
    caught(0, || {
        let Some(context) = (unsafe { context.as_ref() }) else {
            return 0;
        };

        number(&GAMES, Some(context.read().game()))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_add(
    context: *mut Context,
    kind: Kind,
    name: *const c_char,
    size: usize,
    id: u64,
    given: *mut u64,
    fault: *mut *mut Fault,
) -> Status {
    unsafe {
        answer(fault, || {
            let context = held(context, "context")?;
            let (kind, name) = (crate::kind(kind)?, text(name, size)?);
            let id = Some(id).filter(|id| *id != CINNABAR_ANY);
            put(given, context.change(|context| context.add(kind, &name, id))?);

            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_remove(context: *mut Context, kind: Kind, name: *const c_char, size: usize, id: *mut u64) -> Status {
    unsafe {
        answer(std::ptr::null_mut(), || {
            let context = held(context, "context")?;
            let (kind, name) = (crate::kind(kind)?, text(name, size)?);
            let had = context.change(|context| context.remove(kind, &name));
            put(id, had.ok_or_else(|| Fault::new(CINNABAR_UNKNOWN, "no such name"))?);

            Ok(())
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_learn(context: *mut Context, names: *const c_char, size: usize) -> usize {
    caught(0, || {
        let (Ok(context), Ok(names)) = (unsafe { held(context, "context") }, unsafe { text(names, size) }) else {
            return 0;
        };

        context.change(|context| context.learn(names.lines()))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_share(context: *mut Context, from: *const Context) {
    caught((), || {
        if let (Some(context), Some(from)) = unsafe { (context.as_ref(), from.as_ref()) } {
            let known = from.read().known().clone();
            context.change(|context| context.share(known));
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_id(context: *const Context, kind: Kind, name: *const c_char, size: usize, id: *mut u64) -> Status {
    unsafe {
        answer(std::ptr::null_mut(), || {
            let context = held(context, "context")?;
            let (kind, name) = (crate::kind(kind)?, text(name, size)?);
            let found = context.read().id(kind, &name);
            put(id, found.ok_or_else(|| Fault::new(CINNABAR_UNKNOWN, "no such name"))?);

            Ok(())
        })
    }
}

unsafe fn copied(
    context: *const Context,
    kind: Kind,
    to: *mut c_char,
    size: usize,
    read: impl FnOnce(&cinnabar::Context, cinnabar::Kind) -> Option<Vec<u8>>,
) -> usize {
    caught(0, || {
        let asked = unsafe { context.as_ref() }.zip(crate::kind(kind).ok());
        let name = asked.and_then(|(context, kind)| read(&context.read(), kind)).unwrap_or_default();
        if !to.is_null() && size > 0 {
            let fits = name.len().min(size - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(name.as_ptr(), to.cast(), fits);
                to.add(fits).write(0);
            }
        }

        name.len()
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_name(context: *const Context, kind: Kind, id: u64, to: *mut c_char, size: usize) -> usize {
    unsafe { copied(context, kind, to, size, |held, kind| held.name(kind, id).map(cinnabar::bytes_of)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_shown(context: *const Context, kind: Kind, id: u64, to: *mut c_char, size: usize) -> usize {
    unsafe {
        copied(context, kind, to, size, |held, kind| {
            held.shown(kind, id).map(|name| cinnabar::bytes_of(&name))
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_names(context: *const Context, kind: Kind, each: NameFn, user: *mut c_void) -> usize {
    caught(0, || {
        let (Some(context), Ok(kind)) = (unsafe { context.as_ref() }, crate::kind(kind)) else {
            return 0;
        };

        let names = context.now().names(kind);
        if let Some(each) = each {
            for (name, id) in &names {
                let name = Buffer::text(name);
                let shown = name.view();
                if !unsafe { each(user, shown.data, shown.size, *id) } {
                    break;
                }
            }
        }

        names.len()
    })
}
