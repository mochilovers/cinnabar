mod ghosts;
pub(crate) mod inflate;
mod iw;
mod lz4;
mod records;
mod treyarch;

#[cfg(test)]
mod fixture;

const ZONE_MOST: usize = 2 << 30;
const BLOCK_MOST: usize = 64 << 20;

const PATCH: &str = "patch to another fastfile's zone, not a zone of its own";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packed
{
    Stored,
    Zlib,
    Deflate,
    Lz4,
    Oodle(&'static str),
    Zstd,
    Delta,
    Other(u8),
}

impl Packed
{
    pub fn word(self) -> String
    {
        match self
        {
            Packed::Stored => "stored".into(),
            Packed::Zlib => "zlib".into(),
            Packed::Deflate => "deflate".into(),
            Packed::Lz4 => "lz4".into(),
            Packed::Oodle(codec) => format!("oodle {codec}"),
            Packed::Zstd => "zstd".into(),
            Packed::Delta => "delta".into(),
            Packed::Other(kind) => format!("kind {kind}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family
{
    Treyarch,
    Iw,
    Remaster,
    Ghosts,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head
{
    pub magic: String,
    pub version: u32,
    pub game: Option<&'static str>,
    pub family: Family,
    pub name: Option<String>,
    pub packed: Option<Packed>,
    pub signed: bool,
    pub locked: Option<String>,
    pub size: Option<u64>,
    pub patch: bool,
}

pub fn head(bytes: &[u8]) -> Option<Head>
{
    match bytes.get(..4)?
    {
        b"TAff" => treyarch::head(bytes),
        b"TAFF" => Some(treyarch::cold_war(bytes)),
        b"IWff" => match u32_at(bytes, 8) == Some(ghosts::VERSION) && matches!(bytes.get(4..8), Some(b"u100" | b"0100"))
        {
            true => Some(ghosts::head(&bytes[..8], bytes)),
            false => iw::head(bytes),
        },
        _ => None,
    }
}

pub fn unpack(bytes: &[u8]) -> Result<Vec<u8>, String>
{
    let head = head(bytes).ok_or("not a fastfile cinnabar reads")?;
    if let Some(why) = head.locked
    {
        return Err(why);
    }
    if head.patch
    {
        return Err(PATCH.into());
    }
    match head.family
    {
        Family::Treyarch => treyarch::unpack(bytes, &head),
        Family::Iw | Family::Remaster => iw::unpack(bytes, &head),
        Family::Ghosts => ghosts::unpack(bytes, &head),
    }
}

pub fn scripts(zone: &[u8], head: &Head) -> Vec<(String, Vec<u8>)>
{
    match head.family
    {
        Family::Remaster => return records::remaster(zone),
        Family::Ghosts =>
        {
            return records::script_files(zone)
                .into_iter()
                .map(|(name, gscbin)| (ghosts::named(name), gscbin))
                .collect();
        }
        Family::Treyarch | Family::Iw => {}
    }
    let mut found = records::trees(zone);
    if found.is_empty()
    {
        found = records::objects(zone);
        found.extend(records::iw_objects(zone));
    }
    if found.is_empty() && head.family == Family::Iw && head.version <= 0x17
    {
        found = records::script_files(zone);
    }
    found
}

fn block(packed: Packed, data: &[u8], size: usize) -> Result<Vec<u8>, String>
{
    if size > BLOCK_MOST
    {
        return Err(format!("block saying it makes {size} bytes, more than any fastfile's"));
    }
    let out = match packed
    {
        Packed::Stored => data.to_vec(),
        Packed::Zlib => inflate::zlib(data, size)?,
        Packed::Deflate => inflate::deflate(data, size)?.0,
        Packed::Lz4 => lz4::block(data, size)?,
        Packed::Oodle(_) => hellea::expand(data, size)?,
        Packed::Zstd => return Err("zstd is not read here".into()),
        Packed::Delta => return Err(PATCH.into()),
        Packed::Other(kind) => return Err(format!("packed a way acts has no name for ({kind})")),
    };
    match out.len() == size
    {
        true => Ok(out),
        false => Err(format!("block made {} bytes where its header says {size}", out.len())),
    }
}

fn put(zone: &mut Vec<u8>, more: Vec<u8>) -> Result<(), String>
{
    if zone.len() + more.len() > ZONE_MOST
    {
        return Err("zone larger than any fastfile's".into());
    }
    match zone.is_empty()
    {
        true => *zone = more,
        false => zone.extend_from_slice(&more),
    }
    Ok(())
}

fn slice(bytes: &[u8], at: usize, len: usize) -> Option<&[u8]>
{
    bytes.get(at..at.checked_add(len)?)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32>
{
    slice(bytes, at, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64>
{
    slice(bytes, at, 8).map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

fn text(bytes: &[u8], at: usize, len: usize) -> Option<String>
{
    let field = slice(bytes, at, len)?;
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    let name = std::str::from_utf8(&field[..end]).ok()?;
    (!name.is_empty() && name.chars().all(|c| !c.is_control())).then(|| name.to_string())
}

fn magic(bytes: &[u8]) -> String
{
    bytes
        .iter()
        .map(|b| {
            if b.is_ascii_graphic()
            {
                char::from(*b).to_string()
            }
            else
            {
                format!("\\x{b:02x}")
            }
        })
        .collect()
}

fn set(bytes: &[u8], at: usize, len: usize) -> Option<bool>
{
    slice(bytes, at, len).map(|field| field.iter().any(|b| *b != 0))
}

#[cfg(test)]
mod tests
{
    use super::fixture::*;
    use super::*;
    use crate::carve::{self, Kind};

    #[test]
    fn every_head_says_what_it_is_from_its_first_bytes()
    {
        let zone = zone();
        let cases: [(Vec<u8>, &str, u32, Option<&str>); 6] = [
            (t78(0x27F, &zone, 1, false), "TAff0000", 0x27F, Some("black ops 4")),
            (t78(0x251, &zone, 0, false), "TAff0000", 0x251, Some("black ops 3")),
            (cold_war(&zone, 0, false), "TAFF", 0x64, Some("black ops cold war")),
            (iw(0x18, &zone, 1, Iw::default()), "IWff\\x00100", 0x18, Some("modern warfare iii")),
            (iw(0x19, &zone, 1, Iw::default()), "IWff\\x00100", 0x19, Some("black ops 6")),
            (remaster_file(&zone), "IWff\\x00100", 0x1D9, Some("black ops, ps4 remaster")),
        ];
        for (file, want_magic, want_version, want_game) in cases
        {
            let full = head(&file).unwrap();
            assert_eq!(
                (full.magic.as_str(), full.version, full.game, full.locked.as_deref()),
                (want_magic, want_version, want_game, None)
            );
            let size = match full.family
            {
                Family::Remaster => None,
                _ => Some(zone.len() as u64),
            };
            assert_eq!(full.size, size);
            let first = head(&file[..16]).unwrap();
            assert_eq!((first.magic, first.family), (full.magic, full.family));
        }
        assert_eq!(head(&t78(0x27F, &zone, 8, false)).unwrap().packed, Some(Packed::Oodle("kraken")));
        assert_eq!(
            head(&iw(0x18, &zone, 12, Iw::default())).unwrap().packed,
            Some(Packed::Oodle("leviathan"))
        );
        assert!(
            head(b"IWffu100\x05\x00\x00\x00").is_none(),
            "call of duty 4's plain zlib is not read here"
        );
        assert!(head(b"TAff0100\x92\x00\x00\x00").is_none() && head(b"PK\x03\x04").is_none() && head(b"").is_none());
    }

    #[test]
    fn a_locked_head_says_why_and_its_zone_is_refused()
    {
        let zone = zone();
        let locked = [
            black_ops_2(),
            t78(0x27F, &zone, 8, true),
            cold_war(&zone, 1, true),
            iw(
                0x18,
                &zone,
                1,
                Iw {
                    encrypted: true,
                    ..Iw::default()
                },
            ),
            iw(
                0x0B,
                &zone,
                2,
                Iw {
                    encrypted: true,
                    ..Iw::default()
                },
            ),
        ];
        for file in &locked
        {
            let head = head(file).unwrap();
            let why = head.locked.clone().unwrap_or_else(|| panic!("{head:?} is not locked"));
            assert!(why.contains("left as it is"), "{why}");
            assert_eq!(unpack(file).unwrap_err(), why);
        }
        assert_eq!(head(&locked[0]).unwrap().name.as_deref(), Some("common_mp"));
        let counted = iw(
            0x17,
            &zone,
            3,
            Iw {
                counter: true,
                ..Iw::default()
            },
        );
        assert!(head(&counted).unwrap().locked.is_none());
        assert!(unpack(&counted).unwrap_err().contains("encryption counter"));
    }

    #[test]
    fn a_patch_is_told_apart_and_not_taken_for_a_zone()
    {
        let zone = zone();
        let fd = t78(0x27F, &zone, 6, false);
        let fp = iw_patch(0x12);
        for file in [&fd, &fp]
        {
            let head = head(file).unwrap();
            assert!(head.patch, "{head:?}");
            assert_eq!(unpack(file).unwrap_err(), PATCH);
        }
        assert_eq!(head(&fd).unwrap().packed, Some(Packed::Delta));
    }

    #[test]
    fn broken_fastfiles_never_panic()
    {
        let zone = zone();
        let files = [
            t78(0x27F, &zone, 1, false),
            t78(0x132, &zone, 1, false),
            cold_war(&zone, 3, false),
            iw(
                0x18,
                &zone,
                1,
                Iw {
                    signed: true,
                    sections: true,
                    ..Iw::default()
                },
            ),
            iw(0x0B, &zone, 5, Iw::default()),
            remaster_file(&zone),
            black_ops_2(),
            ghosts(&ghosts_zone(&zone), true, false),
            ghosts(&ghosts_zone(&zone), false, true),
        ];
        for file in &files
        {
            let head = head(file).unwrap();
            for cut in (0..file.len()).step_by(3)
            {
                let _ = super::head(&file[..cut]);
                let _ = unpack(&file[..cut]);
            }
            let mut rng = 0x9e37_79b9u32;
            for _ in 0..300
            {
                let mut broken = file.clone();
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let at = rng as usize % broken.len();
                broken[at] ^= (rng >> 24) as u8 | 1;
                let _ = super::head(&broken);
                if let Ok(zone) = unpack(&broken)
                {
                    let _ = scripts(&zone, &head);
                }
            }
        }
        let noise: Vec<u8> = (0..1 << 16).map(|n: u32| (n.wrapping_mul(2654435761) >> 13) as u8).collect();
        for family in [Family::Treyarch, Family::Iw, Family::Remaster, Family::Ghosts]
        {
            let head = Head {
                family,
                ..head(&files[0]).unwrap()
            };
            let _ = scripts(&noise, &head);
        }
    }

    #[test]
    fn a_script_in_an_unpacked_zone_is_found_by_carve_and_by_its_record()
    {
        let jup = built(crate::Game::Jup);
        let mut zone = vec![0x11u8; 77];
        put_iw_object(&mut zone, 0x5eed_0000_0000_0001, &jup);
        zone.extend_from_slice(&[0u8; 40]);
        let file = iw(
            0x18,
            &zone,
            6,
            Iw {
                signed: true,
                ..Iw::default()
            },
        );
        let unpacked = unpack(&file).unwrap();
        assert_eq!(unpacked, zone);
        let found = carve::scan(&unpacked);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].kind, found[0].len, found[0].sure), (Kind::Jup, jup.len(), true));
        assert_eq!(&unpacked[found[0].at..found[0].at + found[0].len], &jup[..]);
        let named = scripts(&unpacked, &head(&file).unwrap());
        assert_eq!(named, [(format!("script_{:x}.gscc", 0x5eed_0000_0000_0001u64), jup.clone())]);
        assert!(carve::listing(&named[0].1).is_ok());
    }
    #[test]
    fn a_ghosts_fastfile_signed_or_not_gives_its_zone_and_its_scripts_by_their_path()
    {
        let iw6 = built(crate::Game::Iw6);
        let mut holds = vec![0x11u8; 33];
        put_script_file(&mut holds, Some("maps/mp/alien/_hive.gsc"), &iw6);
        holds.extend((0..0x210000u32).map(|n| (n.wrapping_mul(2654435761) >> 13) as u8));
        put_script_file(&mut holds, Some("1388"), &iw6);
        holds.extend([0u8; 40]);
        let zone = ghosts_zone(&holds);
        for (signed, stored) in [(true, false), (false, false), (true, true), (false, true)]
        {
            let file = ghosts(&zone, signed, stored);
            let full = head(&file).unwrap();
            let packed = if stored { Packed::Stored } else { Packed::Zlib };
            assert_eq!(
                (
                    full.family,
                    full.version,
                    full.game,
                    full.signed,
                    full.packed,
                    full.locked.as_deref()
                ),
                (Family::Ghosts, 0x235, Some("ghosts"), signed, Some(packed), None)
            );
            assert_eq!(head(&file[..16]).unwrap().family, Family::Ghosts);
            assert!(unpack(&file).unwrap() == zone, "signed {signed}, stored {stored}");
        }
        let file = ghosts(&zone, true, false);
        let found = scripts(&unpack(&file).unwrap(), &head(&file).unwrap());
        let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["maps/mp/alien/_hive.gscbin", "maps/mp/mp_alien_town_fx.gscbin"]);
        let (_, packed, made, bytecode) = carve::gscbin(&found[0].1).unwrap();
        let stack = inflate::zlib(packed, made).unwrap();
        let source = crate::decompile(
            &crate::Compiled {
                bytecode: bytecode.to_vec(),
                stack,
                devmap: Vec::new(),
            },
            crate::Game::Iw6,
        )
        .unwrap();
        assert!(source.contains("level.rounds = 3;"), "{source}");
    }

    #[test]
    fn a_ghosts_zone_cut_short_or_saying_another_size_is_refused()
    {
        let zone = ghosts_zone(b"zone of ghosts");
        let file = ghosts(&zone, false, false);
        assert!(unpack(&file[..file.len() - 9]).is_err());
        let mut lies = zone.clone();
        lies[0] += 1;
        assert!(unpack(&ghosts(&lies, false, true)).unwrap_err().contains("says it holds"));
        let mut other = ghosts(&zone, false, false);
        other[13] = 9;
        assert_eq!(head(&other).unwrap().packed, Some(Packed::Other(9)));
        assert!(unpack(&other).is_err());
        assert!(head(b"IWffu100\x35\x02\x00\x00").is_some_and(|head| head.family == Family::Ghosts && head.packed.is_none()));
        assert!(head(b"IWffx100\x35\x02\x00\x00").is_none());
    }
}
