#[cfg(not(windows))]
use std::sync::mpsc;

use crate::{Include, Mistake, Read};

#[cfg(target_pointer_width = "64")]
pub(crate) const STACK: usize = 64 << 20;
#[cfg(not(target_pointer_width = "64"))]
pub(crate) const STACK: usize = 32 << 20;
#[cfg(windows)]
const SPENT: usize = 1 << 20;

#[cfg(windows)]
pub(crate) fn has_roomy_stack() -> bool {
    unsafe extern "system" {
        fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }

    let (mut low, mut high) = (0usize, 0usize);
    unsafe { GetCurrentThreadStackLimits(&raw mut low, &raw mut high) };
    let here = (&raw const low).addr();

    here.min(high).saturating_sub(low) >= STACK - SPENT
}

#[cfg(not(windows))]
pub(crate) fn has_roomy_stack() -> bool {
    false
}

const BROKEN: [&str; 4] = [
    "internal compiler error",
    "internal decompiler error",
    "couldn't get a stack for the compiler",
    "couldn't get a stack for the decompiler",
];

pub fn internal(said: &str) -> bool {
    BROKEN.contains(&said)
}

fn broken(said: &str) -> Mistake {
    Mistake {
        line: 1,
        col: 1,
        said: said.to_string(),
    }
}

pub(crate) fn roomy<T: Send>(includes: Read, work: impl FnOnce(Read) -> Result<T, Mistake> + Send) -> Result<T, Mistake> {
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

    let thrown = std::cell::RefCell::new(None);
    let includes = |name: &str| match catch_unwind(AssertUnwindSafe(|| includes(name))) {
        Ok(read) => read,
        Err(payload) => {
            thrown.replace(Some(payload));

            Include::Refused("its reader panicked".to_string())
        }
    };

    let out = ran(&includes, work, [BROKEN[0], BROKEN[2]]).unwrap_or_else(|said| Err(broken(said)));

    match thrown.into_inner() {
        Some(payload) => resume_unwind(payload),
        None => out,
    }
}

pub(crate) fn spread<T: Send>(work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    ran(&|_| Include::Missing, |_| work(), [BROKEN[1], BROKEN[3]]).unwrap_or_else(|said| Err(said.to_string()))
}

fn ran<T: Send>(includes: Read, work: impl FnOnce(Read) -> T + Send, [panicked, no_stack]: [&'static str; 2]) -> Result<T, &'static str> {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let work = |includes: Read| catch_unwind(AssertUnwindSafe(|| work(includes))).map_err(|_| panicked);

    match has_roomy_stack() {
        true => work(includes),
        false => aside(includes, work).unwrap_or(Err(no_stack)),
    }
}

#[cfg(windows)]
fn aside<T>(includes: Read, work: impl FnOnce(Read) -> T) -> Option<T> {
    use std::cell::Cell;
    use std::ffi::c_void;

    const FLOAT_SWITCH: u32 = 1;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn IsThreadAFiber() -> i32;
        fn ConvertThreadToFiberEx(parameter: *mut c_void, flags: u32) -> *mut c_void;
        fn ConvertFiberToThread() -> i32;
        fn CreateFiberEx(
            commit: usize,
            reserve: usize,
            flags: u32,
            start: extern "system" fn(*mut c_void),
            parameter: *mut c_void,
        ) -> *mut c_void;
        fn SwitchToFiber(fiber: *mut c_void);
        fn DeleteFiber(fiber: *mut c_void);
    }

    extern "system" fn start(body: *mut c_void) {
        unsafe { (*body.cast::<&mut dyn FnMut()>())() }
    }

    let was_fiber = unsafe { IsThreadAFiber() } != 0;
    let caller = match was_fiber {
        true => current_fiber(),
        false => {
            let _ = std::thread::current();
            unsafe { ConvertThreadToFiberEx(std::ptr::null_mut(), FLOAT_SWITCH) }
        }
    };

    if caller.is_null() {
        return None;
    }

    let (asked, answer, out) = (Cell::new(None::<String>), Cell::new(None), Cell::new(None));
    let read = |name: &str| {
        asked.set(Some(name.to_string()));
        unsafe { SwitchToFiber(caller) };

        answer.take().unwrap_or(Include::Missing)
    };

    let mut work = Some(work);
    let mut body = || {
        out.set(work.take().map(|work| work(&read)));
        unsafe { SwitchToFiber(caller) };
    };

    let mut body: &mut dyn FnMut() = &mut body;
    let fiber = unsafe { CreateFiberEx(0, STACK, FLOAT_SWITCH, start, (&raw mut body).cast()) };
    if !fiber.is_null() {
        unsafe { SwitchToFiber(fiber) };
        while let Some(name) = asked.take() {
            answer.set(Some(includes(&name)));
            unsafe { SwitchToFiber(fiber) };
        }

        unsafe { DeleteFiber(fiber) };
    }

    if !was_fiber {
        unsafe { ConvertFiberToThread() };
    }

    out.take()
}

// GetCurrentFiber
#[cfg(windows)]
fn current_fiber() -> *mut std::ffi::c_void {
    let fiber;
    unsafe {
        #[cfg(target_arch = "x86_64")]
        std::arch::asm!("mov {}, gs:[0x20]", out(reg) fiber, options(nostack, preserves_flags, readonly));
        #[cfg(target_arch = "x86")]
        std::arch::asm!("mov {}, fs:[0x10]", out(reg) fiber, options(nostack, preserves_flags, readonly));
        #[cfg(target_arch = "aarch64")]
        std::arch::asm!("ldr {}, [x18, #0x20]", out(reg) fiber, options(nostack, preserves_flags, readonly));
    }

    fiber
}

#[cfg(not(windows))]
fn aside<T: Send>(includes: Read, work: impl FnOnce(Read) -> T + Send) -> Option<T> {
    let (ask, asked) = mpsc::channel::<String>();
    let (answer, answered) = mpsc::channel::<Include>();

    std::thread::scope(|scope| {
        let work = move || {
            work(&|name| match ask.send(name.to_string()) {
                Ok(()) => answered.recv().unwrap_or(Include::Missing),
                Err(_) => Include::Missing,
            })
        };

        let worker = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work).ok()?;
        for name in asked.iter() {
            if answer.send(includes(&name)).is_err() {
                break;
            }
        }

        worker.join().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, check};

    #[test]
    fn a_failure_of_cinnabar_s_own_is_told_from_a_script_s() {
        for stack in [256 << 10, STACK + (16 << 20)] {
            let work = || {
                let compiled = roomy(&|_| Include::Missing, |_| -> Result<(), Mistake> { panic!("on purpose") }).unwrap_err();
                let decompiled = spread(|| -> Result<(), String> { panic!("on purpose") }).unwrap_err();

                (compiled.said, decompiled)
            };

            let (compiled, decompiled) = std::thread::Builder::new().stack_size(stack).spawn(work).unwrap().join().unwrap();
            assert!(internal(&compiled) && internal(&decompiled) && compiled != decompiled);
        }

        for game in Game::ALL {
            assert!(check("main( { }", "t.gsc", game).iter().all(|m| !internal(&m.said)), "{game:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_call_stays_on_its_thread_and_reads_on_its_stack() {
        unsafe extern "system" {
            fn IsThreadAFiber() -> i32;
        }

        fn nested(depth: usize) -> usize {
            let here = std::thread::current().id();
            let read = |_: &str| {
                assert!(!has_roomy_stack() && std::thread::current().id() == here);

                Include::Functions(vec![String::new(); if depth == 0 { 0 } else { nested(depth - 1) }])
            };

            let found = roomy(&read, |read| {
                assert!(has_roomy_stack() && std::thread::current().id() == here);
                let [Include::Functions(first), Include::Functions(second)] = [read("first"), read("second")] else {
                    panic!("not what the reader gave");
                };

                Ok(first.len() + second.len() + 1)
            });

            found.unwrap()
        }

        let work = || {
            let found = (0..200).map(|_| nested(2)).collect::<Vec<_>>();
            assert_eq!(found, [7; 200]);
            assert_eq!(unsafe { IsThreadAFiber() }, 0);
        };

        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(work)
            .unwrap()
            .join()
            .unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn what_a_reader_keeps_for_its_thread_is_dropped_with_it() {
        use std::ffi::c_void;
        use std::sync::atomic::{AtomicU32, Ordering};

        static DROPPED: AtomicU32 = AtomicU32::new(0);

        struct Kept;

        impl Drop for Kept {
            fn drop(&mut self) {
                DROPPED.fetch_add(1, Ordering::SeqCst);
            }
        }

        thread_local! {
            static KEPT: Kept = const { Kept };
        }

        const STACK_SIZE_IS_A_RESERVATION: u32 = 0x10000;

        unsafe extern "system" {
            fn CreateThread(
                attributes: *mut c_void,
                stack: usize,
                start: extern "system" fn(*mut c_void) -> u32,
                parameter: *mut c_void,
                flags: u32,
                id: *mut u32,
            ) -> *mut c_void;
            fn WaitForSingleObject(object: *mut c_void, time: u32) -> u32;
            fn CloseHandle(object: *mut c_void) -> i32;
        }

        extern "system" fn start(_: *mut c_void) -> u32 {
            let read = |_: &str| {
                assert!(!has_roomy_stack());
                KEPT.with(|_| ());

                Include::Missing
            };

            roomy(&read, |read| Ok(matches!(read("lib"), Include::Missing))).map_or(1, |missing| u32::from(!missing))
        }

        unsafe {
            let null = std::ptr::null_mut();
            let thread = CreateThread(null, 256 << 10, start, null, STACK_SIZE_IS_A_RESERVATION, null.cast());
            assert_eq!(WaitForSingleObject(thread, u32::MAX), 0);
            CloseHandle(thread);
        }

        assert_eq!(DROPPED.load(Ordering::SeqCst), 1);
    }
}
