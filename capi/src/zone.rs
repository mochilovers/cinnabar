use std::ffi::c_void;

use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub name: View,
    pub data: *const u8,
    pub size: usize,
}

pub struct Zone {
    game: Game,
    entries: Vec<Entry>,
    _kept: Vec<(Buffer, Vec<u8>)>,
}

impl Zone {
    fn new(bytes: &[u8]) -> Result<Zone, String> {
        let head = cinnabar::zone::head(bytes).ok_or("not a supported fastfile")?;
        let zone = cinnabar::zone::unpack(bytes)?;
        let kept: Vec<(Buffer, Vec<u8>)> = cinnabar::zone::scripts(&zone, &head)
            .into_iter()
            .map(|(name, data)| (Buffer::text(&name), data))
            .collect();

        let entries = kept
            .iter()
            .map(|(name, data)| Entry {
                name: name.view(),
                data: data.as_ptr(),
                size: data.len(),
            })
            .collect();

        Ok(Zone {
            game: number(&GAMES, head.game.and_then(cinnabar::Game::from_name)),
            entries,
            _kept: kept,
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_zone_open(file: *const c_void, size: usize, zone: *mut *mut Zone, fault: *mut *mut Fault) -> Status {
    unsafe { made(zone, fault, || Zone::new(script::sized(file, size)?).map_err(Fault::unreadable)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_zone_free(zone: *mut Zone) {
    unsafe { freed(zone) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_zone_game(zone: *const Zone) -> Game {
    unsafe { zone.as_ref() }.map_or(0, |zone| zone.game)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinnabar_zone_scripts(zone: *const Zone, count: *mut usize) -> *const Entry {
    unsafe { list(zone.as_ref().map(|zone| zone.entries.as_slice()), count) }
}
