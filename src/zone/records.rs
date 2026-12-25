use super::{inflate, slice, u32_at, u64_at};

const FOLLOWS: u64 = u64::MAX;
const OBJECT: u64 = 0x0a0d_4353_4780;
const DEBUG: u64 = 0x0a0d_4244_4780;
const FIRST_BYTES: u64 = 0xF_FFFF_FFFF_FFFF;
const BACK: usize = 0x1000;
const NAME_MOST: usize = 512;
const ENDINGS: [&str; 4] = [".gsc", ".csc", ".gsh", ".csh"];
const HASH_LEAST: u64 = 0x10_0000_0000;
const REMASTER_MOST: usize = 0x400_0000;

fn i32_at(bytes: &[u8], at: usize) -> Option<i32>
{
    u32_at(bytes, at).map(|value| value as i32)
}

fn named(zone: &[u8], at: usize) -> Option<(String, usize)>
{
    let rest = zone.get(at..)?;
    let end = rest.iter().take(NAME_MOST).position(|b| *b == 0)?;
    let name = std::str::from_utf8(&rest[..end]).ok()?;
    ENDINGS
        .iter()
        .any(|ending| name.ends_with(ending))
        .then(|| (name.to_string(), at + end + 1))
}

fn is(bytes: &[u8], first: u64) -> bool
{
    u64_at(bytes, 0).is_some_and(|magic| magic & FIRST_BYTES == first)
}

pub(super) fn trees(zone: &[u8]) -> Vec<(String, Vec<u8>)>
{
    let mut out = Vec::new();
    let mut at = 0;
    while at + 24 <= zone.len()
    {
        let record = u64_at(zone, at) == Some(FOLLOWS) && u32_at(zone, at + 12) == Some(0) && u64_at(zone, at + 16) == Some(FOLLOWS);
        let found = match record
        {
            true => tree(zone, at),
            false => None,
        };
        match found
        {
            Some((name, object, next)) =>
            {
                out.push((name, object));
                at = next;
            }
            None => at += 1,
        }
    }
    at = 0;
    while at + 32 <= zone.len()
    {
        let record = u64_at(zone, at) == Some(FOLLOWS) && u64_at(zone, at + 16) == Some(FOLLOWS) && u64_at(zone, at + 24) == Some(FOLLOWS);
        let found = match record
        {
            true => debug_tree(zone, at),
            false => None,
        };
        match found
        {
            Some((name, source, next)) =>
            {
                out.push((name, source));
                at = next;
            }
            None => at += 1,
        }
    }
    out
}

fn tree(zone: &[u8], at: usize) -> Option<(String, Vec<u8>, usize)>
{
    let len = usize::try_from(i32_at(zone, at + 8)?).ok().filter(|len| *len >= 8)?;
    let (name, from) = named(zone, at + 24)?;
    let object = slice(zone, from, len).filter(|object| is(object, OBJECT))?;
    Some((format!("{name}c"), object.to_vec(), from + len))
}

fn debug_tree(zone: &[u8], at: usize) -> Option<(String, Vec<u8>, usize)>
{
    let debug = usize::try_from(i32_at(zone, at + 8)?).ok().filter(|len| *len >= 8)?;
    let source = usize::try_from(i32_at(zone, at + 12)?).ok().filter(|len| *len > 0)?;
    let (name, from) = named(zone, at + 32)?;
    slice(zone, from, debug).filter(|object| is(object, DEBUG))?;
    let from = from + debug + 1;
    let text = slice(zone, from, source)?;
    Some((name, text.to_vec(), from + source))
}

pub(super) fn objects(zone: &[u8]) -> Vec<(String, Vec<u8>)>
{
    let mut out = Vec::new();
    let mut at = 0;
    while at + 0x18 <= zone.len()
    {
        if zone[at] != 0x80 || &zone[at + 1..at + 7] != b"GSC\r\n\0"
        {
            at += 1;
            continue;
        }
        let name = u64_at(zone, at + 0x10).unwrap_or(0);
        match length_before(zone, at, name).filter(|len| *len >= 0x18 && at + len <= zone.len())
        {
            Some(len) =>
            {
                out.push((format!("script_{name:x}.gscc"), zone[at..at + len].to_vec()));
                at += len;
            }
            None => at += 1,
        }
    }
    out
}

fn length_before(zone: &[u8], object: usize, name: u64) -> Option<usize>
{
    let start = object.checked_sub(0x18)?;
    let floor = object.saturating_sub(BACK);
    let tree = (floor..=start).rev().find(|at| u64_at(zone, *at) == Some(name))?;
    let len = match (u64_at(zone, tree + 0x10), u64_at(zone, tree + 8))
    {
        (Some(FOLLOWS), _) => u32_at(zone, tree + 0x18)?,
        (_, Some(FOLLOWS)) => u32_at(zone, tree + 0x10)?,
        _ => return None,
    };
    Some((len & 0x7FFF_FFFF) as usize)
}

pub(super) fn iw_objects(zone: &[u8]) -> Vec<(String, Vec<u8>)>
{
    let mut out = Vec::new();
    let mut at = 24;
    while at + 8 <= zone.len()
    {
        if &zone[at + 1..at + 8] != b"GSC\r\n\0\0"
        {
            at += 1;
            continue;
        }
        let name = u64_at(zone, at - 24).unwrap_or(0);
        let len = u32_at(zone, at - 16).map_or(0, |len| len as usize);
        match name != 0 && len >= 8 && at + len <= zone.len()
        {
            true =>
            {
                out.push((format!("script_{name:x}.gscc"), zone[at..at + len].to_vec()));
                at += len;
            }
            false => at += 1,
        }
    }
    out
}

pub(super) fn script_files(zone: &[u8]) -> Vec<(String, Vec<u8>)>
{
    let mut out = Vec::new();
    let mut at = 0;
    while at + 0x28 <= zone.len()
    {
        let unlinked = |at| u64_at(zone, at).is_some_and(|pointer| pointer | 1 == FOLLOWS);
        let found = match unlinked(at + 0x18) && unlinked(at + 0x20)
        {
            true => script_file(zone, at),
            false => None,
        };
        match found
        {
            Some((name, gscbin, next)) =>
            {
                out.push((name, gscbin));
                at = next;
            }
            None => at += 1,
        }
    }
    out
}

fn script_file(zone: &[u8], at: usize) -> Option<(String, Vec<u8>, usize)>
{
    let hash = u64_at(zone, at)?;
    let size = |at| i32_at(zone, at).and_then(|len| usize::try_from(len).ok()).filter(|len| *len > 0);
    let (packed, made, code) = (size(at + 8)?, size(at + 12)?, size(at + 16)?);
    if hash < HASH_LEAST
    {
        return None;
    }
    let (name, from) = match hash
    {
        FOLLOWS =>
        {
            let rest = zone.get(at + 0x28..)?;
            let end = rest.iter().take(NAME_MOST).position(|b| *b == 0)?;
            (String::from_utf8_lossy(&rest[..end]).into_owned(), at + 0x28 + end + 1)
        }
        hash => (format!("script_{hash:x}"), at + 0x28),
    };
    let stack = slice(zone, from, packed).filter(|stack| stack[0] == 0x78)?;
    let bytecode = slice(zone, from + packed, code)?;
    let mut gscbin = b"GSC\0".to_vec();
    for len in [packed, made, code]
    {
        gscbin.extend_from_slice(&(len as u32).to_le_bytes());
    }
    gscbin.extend_from_slice(stack);
    gscbin.extend_from_slice(bytecode);
    Some((with_ending(&name, ".gscbin"), gscbin, from + packed + code))
}

fn with_ending(name: &str, ending: &str) -> String
{
    let stem = match name.rfind('.')
    {
        Some(dot) if !name[dot..].contains('/') && !name[dot..].contains('\\') => &name[..dot],
        _ => name,
    };
    format!("{stem}{ending}")
}

fn name_byte(b: u8) -> bool
{
    b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'.' | b'-')
}

pub(super) fn remaster(zone: &[u8]) -> Vec<(String, Vec<u8>)>
{
    let mut out = Vec::new();
    let mut at = 0;
    while at + 5 <= zone.len()
    {
        let ends = matches!(&zone[at..at + 5], b".gsc\0" | b".csc\0");
        let found = match ends
        {
            true => remaster_script(zone, at),
            false => None,
        };
        match found
        {
            Some((name, text, next)) =>
            {
                out.push((name, text));
                at = next;
            }
            None => at += 1,
        }
    }
    out
}

fn remaster_script(zone: &[u8], ending: usize) -> Option<(String, Vec<u8>, usize)>
{
    let start = zone[..ending].iter().rposition(|b| !name_byte(*b)).map_or(0, |n| n + 1);
    let name = &zone[start..ending + 4];
    if !(4..=260).contains(&name.len())
    {
        return None;
    }
    let from = ending + 5;
    let (made, packed) = (u32_at(zone, from)? as usize, u32_at(zone, from + 4)? as usize);
    if made == 0 || packed == 0 || made > REMASTER_MOST
    {
        return None;
    }
    let text = inflate::zlib(slice(zone, from + 8, packed)?, made).ok()?;
    Some((String::from_utf8_lossy(name).into_owned(), text, from + 8 + packed))
}

#[cfg(test)]
mod tests
{
    use super::super::fixture::*;
    use super::super::{Family, head, scripts, unpack};
    use super::*;

    #[test]
    fn black_ops_3_trees_name_their_objects_and_a_debug_tree_its_source()
    {
        let object = treyarch_object(0x1c, 0, 120);
        let mut zone = vec![0xFFu8; 40];
        put_tree(&mut zone, "scripts/shared/demo.gsc", &object);
        zone.extend_from_slice(&[7u8; 13]);
        put_debug_tree(
            &mut zone,
            "scripts/zm/zm_demo.gsc",
            &treyarch_debug(64),
            b"main()\n{\n    wait 1;\n}\n",
        );
        put_tree(&mut zone, "ui/menu.lua", &object);
        zone.extend_from_slice(&[0xFF; 8]);
        let file = t78(0x251, &zone, 1, false);
        let found = scripts(&unpack(&file).unwrap(), &head(&file).unwrap());
        assert_eq!(
            found,
            [
                ("scripts/shared/demo.gscc".to_string(), object),
                ("scripts/zm/zm_demo.gsc".to_string(), b"main()\n{\n    wait 1;\n}\n".to_vec())
            ]
        );
    }

    #[test]
    fn black_ops_4_and_cold_war_objects_are_cut_by_the_tree_before_them()
    {
        let (bo4, cw) = (
            treyarch_object(0x36, 0xabc1_2345_6789_def0, 200),
            treyarch_object(0x38, 0x1234_5678_9abc_def0, 96),
        );
        let mut zone = vec![0x22u8; 51];
        put_t8_object(&mut zone, &bo4);
        zone.extend_from_slice(&[0u8; 7]);
        put_cw_object(&mut zone, &cw);
        zone.extend_from_slice(&treyarch_object(0x36, 0x5555_5555_5555_5555, 64));
        let found = scripts(&zone, &head(&t78(0x27F, &zone, 0, false)).unwrap());
        assert_eq!(
            found,
            [
                (format!("script_{:x}.gscc", 0xabc1_2345_6789_def0u64), bo4),
                (format!("script_{:x}.gscc", 0x1234_5678_9abc_def0u64), cw)
            ]
        );
        assert!(crate::carve::scan(&zone).len() >= 3);
    }

    #[test]
    fn older_infinity_ward_scripts_come_back_as_the_gscbin_gsc_tool_writes()
    {
        let bin = built(crate::Game::Iw8);
        let mut zone = vec![0x33u8; 19];
        put_script_file(&mut zone, None, &bin);
        zone.extend_from_slice(&[0u8; 5]);
        put_script_file(&mut zone, Some("maps/mp/demo.gsc"), &bin);
        let file = iw(0x0B, &zone, 2, Iw::default());
        let found = scripts(&unpack(&file).unwrap(), &head(&file).unwrap());
        assert_eq!(
            found.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            [format!("script_{:x}.gscbin", SCRIPT_HASH).as_str(), "maps/mp/demo.gscbin"]
        );
        assert!(found.iter().all(|(_, gscbin)| *gscbin == bin));
        let (_, packed, stack, bytecode) = crate::carve::gscbin(&found[0].1).unwrap();
        let stack = inflate::zlib(packed, stack).unwrap();
        assert!(crate::carve::listing_iw(bytecode, &stack, crate::Game::Iw8).is_ok());
        assert!(scripts(&zone, &head(&iw(0x18, &zone, 2, Iw::default())).unwrap()).is_empty());
    }

    #[test]
    fn the_ps4_remasters_scripts_are_words_behind_their_names()
    {
        let text = b"main()\n{\n    level thread watch();\n}\n".repeat(9);
        let mut zone = vec![0x44u8; 23];
        zone.push(0);
        put_remaster_script(&mut zone, "maps/mp/_load.gsc", &text);
        zone.extend_from_slice(b"..junk.gsc\0\xff\xff\xff\xff\x01\x00\x00\x00\x00");
        put_remaster_script(&mut zone, "clientscripts/mp/_fx.csc", b"init() {}\n");
        let file = remaster_file(&zone);
        let head = head(&file).unwrap();
        assert_eq!(head.family, Family::Remaster);
        let found = scripts(&unpack(&file).unwrap(), &head);
        assert_eq!(
            found,
            [
                ("maps/mp/_load.gsc".to_string(), text.clone()),
                ("clientscripts/mp/_fx.csc".to_string(), b"init() {}\n".to_vec())
            ]
        );
    }

    #[test]
    fn records_that_lie_about_their_lengths_are_passed_over()
    {
        let name = 0x7777_0000_0000_0001u64;
        let mut zone = Vec::new();
        put_t8_object(&mut zone, &treyarch_object(0x36, name, 64));
        let tree = zone.windows(8).position(|w| w == name.to_le_bytes()).unwrap();
        zone[tree + 0x18..tree + 0x1c].copy_from_slice(&0x7000_0000u32.to_le_bytes());
        let head = head(&t78(0x27F, &zone, 0, false)).unwrap();
        assert!(scripts(&zone, &head).is_empty());
        for cut in 0..zone.len()
        {
            let _ = scripts(&zone[..cut], &head);
        }
        assert_eq!(with_ending("maps/mp/demo.gsc", ".gscbin"), "maps/mp/demo.gscbin");
        assert_eq!(with_ending("a.b/demo", ".gscbin"), "a.b/demo.gscbin");
    }
}
