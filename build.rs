use std::collections::{HashMap, HashSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

#[path = "src/iw/hash.rs"]
#[allow(dead_code)]
mod hash;

use hash::{hash_bytes, mix64};

fn parse_rows(text: &str) -> Vec<(&str, u64)> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let Some((name, num)) = line.rsplit_once(' ') else { continue };
        let Ok(num) = u64::from_str_radix(num.trim_start_matches("0x"), 16) else {
            continue;
        };

        out.push((name, num));
    }

    out
}

fn parse_ops(src: &str) -> HashMap<String, String> {
    let start = src.find("ops! {").expect("ops! macro");
    let body = &src[start + 6..];
    let end = body.find("\n}").expect("ops! end");

    body[..end]
        .lines()
        .map(|line| line.trim().trim_end_matches(','))
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .map(|line| match line.split_once('=') {
            Some((ident, text)) => (text.trim().trim_matches('"').to_string(), ident.trim().to_string()),
            None => (format!("OP_{line}"), line.to_string()),
        })
        .collect()
}

struct Codes<'a> {
    by_byte: Vec<Option<&'a str>>,
    by_op: Vec<(&'a str, u16)>,
}

impl<'a> Codes<'a> {
    fn of(text: &str, ops: &'a HashMap<String, String>) -> Codes<'a> {
        let mut codes = Codes {
            by_byte: vec![None; 256],
            by_op: Vec::new(),
        };

        let mut seen: HashSet<&str> = HashSet::new();
        for (name, num) in parse_rows(text) {
            if let (Some(op), Ok(byte)) = (ops.get(name), u8::try_from(num)) {
                codes.by_byte[byte as usize].get_or_insert(op);
                if seen.insert(op) {
                    codes.by_op.push((op, byte as u16));
                }
            }
        }

        codes
    }

    fn listed(text: &str, ops: &'a HashMap<String, String>) -> Codes<'a> {
        let mut codes = Codes {
            by_byte: vec![None; 0x2000],
            by_op: Vec::new(),
        };

        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let mut words = line.split_ascii_whitespace();
            let Some(op) = words.next().and_then(|name| ops.get(name)) else {
                continue;
            };

            let ids: Vec<u16> = words
                .filter_map(|id| u16::from_str_radix(id.trim_start_matches("0x"), 16).ok())
                .collect();

            codes.by_op.extend(ids.first().map(|id| (op.as_str(), *id)));

            for id in ids {
                codes.by_byte[id as usize].get_or_insert(op);
            }
        }

        codes
    }

    fn by_byte(&self) -> String {
        let each = self.by_byte.iter().map(|op| match op {
            Some(op) => format!("Some(Op::{op}),"),
            None => "None,".to_string(),
        });

        format!("[{}]", each.collect::<String>())
    }

    fn by_op(&self) -> String {
        let each = self.by_op.iter().map(|(op, byte)| format!("(Op::{op}, {byte}),"));

        format!("&[{}]", each.collect::<String>())
    }
}

fn slots<T: Copy + PartialEq>(empty: T, entries: &[(u64, T)]) -> (usize, Vec<T>) {
    let count = (entries.len() * 2).next_power_of_two().max(8);
    let mask = count - 1;
    let mut slots = vec![empty; count];
    for &(hash, entry) in entries {
        let mut at = hash as usize & mask;
        while slots[at] != empty {
            at = (at + 1) & mask;
        }

        slots[at] = entry;
    }

    (mask, slots)
}

fn embed(out_dir: &Path, file: &str, bytes: &[u8]) -> String {
    fs::write(out_dir.join(file), bytes).unwrap();
    let kind = match file.ends_with(".txt") {
        true => "str",
        false => "bytes",
    };

    format!("include_{kind}!(concat!(env!(\"OUT_DIR\"), \"/{file}\"))")
}

struct Blob {
    bytes: String,
    seen: HashMap<String, u32>,
}

impl Blob {
    fn new() -> Self {
        Blob {
            bytes: String::new(),
            seen: HashMap::new(),
        }
    }

    fn intern(&mut self, s: &str) -> u32 {
        if let Some(&span) = self.seen.get(s) {
            return span;
        }

        let off = self.bytes.len();
        let len = s.len();
        assert!(off < (1 << 24), "string blob overflow: {off}");
        assert!(len < 256, "string too long: {len}");

        self.bytes.push_str(s);
        let span = ((off as u32) << 8) | (len as u32);
        assert!(span != u32::MAX);

        self.seen.insert(s.to_string(), span);

        span
    }
}

fn emit_name_map(out_dir: &Path, tag: &str, text: &str, bits: u32) -> String {
    let rows = parse_rows(text);
    if rows.is_empty() {
        return "NameMap::Empty".to_string();
    }

    let mask_val = if bits == 16 { 0xFFFFu64 } else { 0xFFFF_FFFFu64 };
    let mut fwd_entries: Vec<(&str, u32)> = Vec::new();
    let mut fwd_seen: HashSet<&str> = HashSet::new();
    let mut rev_entries: Vec<(u32, &str)> = Vec::new();
    let mut rev_seen: HashSet<u32> = HashSet::new();
    let mut dup_v = false;
    let mut min_id = u32::MAX;
    let mut max_id = 0u32;

    for (name, num) in &rows {
        let id = (*num & mask_val) as u32;
        min_id = min_id.min(id);
        max_id = max_id.max(id);

        if fwd_seen.insert(*name) {
            fwd_entries.push((*name, id));
        }

        match rev_seen.insert(id) {
            true => rev_entries.push((id, *name)),
            false => dup_v = true,
        }
    }

    let range = (max_id - min_id) as usize + 1;
    let dense = !dup_v && range <= rows.len().saturating_mul(4).max(256);

    let mut blob = Blob::new();

    if dense {
        let mut rev = vec![u32::MAX; range];
        for (id, name) in &rev_entries {
            rev[(*id - min_id) as usize] = blob.intern(name);
        }

        let wide = range > u16::MAX as usize;
        let hashed: Vec<(u64, u32)> = fwd_entries
            .iter()
            .map(|(name, id)| (hash_bytes(name.as_bytes()), *id - min_id))
            .collect();

        let (mask, fwd) = slots(u32::MAX, &hashed);
        let fwd: Vec<u8> = match wide {
            true => fwd.into_iter().flat_map(u32::to_le_bytes).collect(),
            false => fwd.into_iter().flat_map(|id| (id as u16).to_le_bytes()).collect(),
        };

        let rev: Vec<u8> = rev.into_iter().flat_map(u32::to_le_bytes).collect();
        let strings = embed(out_dir, &format!("{tag}_str.txt"), blob.bytes.as_bytes());
        let rev = embed(out_dir, &format!("{tag}_rev.bin"), &rev);
        let fwd = embed(out_dir, &format!("{tag}_fwd.bin"), &fwd);

        format!("NameMap::Dense(DenseMap {{ strings: {strings}, base: {min_id}, rev: {rev}, fwd: {fwd}, mask: {mask}, wide: {wide} }})")
    } else {
        let hashed: Vec<(u64, (u32, u32))> = fwd_entries
            .iter()
            .map(|(name, id)| (hash_bytes(name.as_bytes()), (blob.intern(name), *id)))
            .collect();

        let (fwd_mask, fwd) = slots((u32::MAX, 0), &hashed);
        let mixed: Vec<(u64, (u32, u32))> = rev_entries
            .iter()
            .map(|(id, name)| (mix64(*id as u64), (*id, blob.intern(name))))
            .collect();

        let (rev_mask, rev) = slots((0, u32::MAX), &mixed);
        let bytes = |slots: Vec<(u32, u32)>| -> Vec<u8> {
            let words = slots.into_iter().flat_map(|(a, b)| [a, b]);

            words.flat_map(u32::to_le_bytes).collect()
        };

        let strings = embed(out_dir, &format!("{tag}_str.txt"), blob.bytes.as_bytes());
        let rev = embed(out_dir, &format!("{tag}_rev.bin"), &bytes(rev));
        let fwd = embed(out_dir, &format!("{tag}_fwd.bin"), &bytes(fwd));

        format!("NameMap::Sparse(SparseMap {{ strings: {strings}, fwd: {fwd}, fwd_mask: {fwd_mask}, rev: {rev}, rev_mask: {rev_mask} }})")
    }
}

fn emit_hash_map64(out_dir: &Path, tag: &str, text: &str) -> String {
    let rows = parse_rows(text);
    if rows.is_empty() {
        return "HashMap64::EMPTY".to_string();
    }

    let mut seen: HashSet<u64> = HashSet::new();
    let mut blob = Blob::new();
    let entries: Vec<(u64, (u64, u32))> = rows
        .into_iter()
        .filter(|(_, hash)| seen.insert(*hash))
        .map(|(name, hash)| (mix64(hash), (hash, blob.intern(name))))
        .collect();

    let (mask, slots) = slots((0, u32::MAX), &entries);
    let mut bytes = Vec::with_capacity(slots.len() * 12);
    for (hash, span) in slots {
        bytes.extend_from_slice(&hash.to_le_bytes());
        bytes.extend_from_slice(&span.to_le_bytes());
    }

    let strings = embed(out_dir, &format!("{tag}_str.txt"), blob.bytes.as_bytes());
    let slots = embed(out_dir, &format!("{tag}_tbl.bin"), &bytes);

    format!("HashMap64 {{ strings: {strings}, slots: {slots}, mask: {mask} }}")
}

fn emit_crypt(out_dir: &Path, name: &str, text: &str) -> String {
    let mut routines = Vec::new();
    let mut turns: Vec<u8> = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let (way, value) = line.split_once(' ').unwrap_or((line, "0"));
        let key = match way {
            "rot" => {
                assert!(value.len() == 254, "a row of {} turns", value.len());
                turns.extend(value.bytes().map(|digit| digit - b'0'));

                turns.len() as i32 / 254 - 1
            }
            _ => value.parse().unwrap(),
        };

        routines.push(way.as_bytes()[0]);
        routines.extend_from_slice(&key.to_le_bytes());
    }

    assert!(routines.len() == 64 * 43 * 5, "{} bytes of routines", routines.len());
    let routines = embed(out_dir, &format!("{name}_crypt.bin"), &routines);
    let turns = embed(out_dir, &format!("{name}_turns.bin"), &turns);

    format!("Some(Crypt {{ routines: {routines}, turns: {turns} }})")
}

fn data(root: &Path, name: &str) -> String {
    let path = format!("data/{name}.txt");
    println!("cargo::rerun-if-changed={path}");

    fs::read_to_string(root.join(&path)).unwrap()
}

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest_dir);
    let out_dir_str = env::var("OUT_DIR").unwrap();
    let out_dir = Path::new(&out_dir_str);

    link_icon(root, out_dir);
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/iw/hash.rs");
    println!("cargo::rerun-if-changed=src/iw/opcode.rs");
    println!("cargo::rerun-if-changed=src/acts/opcode.rs");

    let iw_ops = parse_ops(&fs::read_to_string(root.join("src/iw/opcode.rs")).unwrap());
    let iw_games = [
        ("iw8", "IW8", true, false),
        ("iw8_120", "IW8_120", true, false),
        ("iw9", "IW9", false, true),
        ("s4", "S4", true, false),
        ("iw5", "IW5", true, false),
        ("iw6", "IW6", true, false),
        ("iw7", "IW7", true, false),
        ("s1", "S1", true, false),
        ("s2", "S2", true, false),
        ("h1", "H1", true, false),
        ("h2", "H2", true, false),
    ];

    let mut iw_gen = String::new();
    for (name, ident, has_token, hashed) in iw_games {
        let older = name == "iw8_120";
        let codes = data(root, &format!("{}_code", if older { "iw8" } else { name }));
        let codes = Codes::of(&codes, &iw_ops);
        let funcs = data(root, &format!("{name}_func"));
        let meths = data(root, &format!("{name}_meth"));
        let tokens = match has_token {
            true => data(root, &format!("{name}_token")),
            false => String::new(),
        };

        let (funcs_expr, meths_expr, fhash_expr, mhash_expr) = match hashed {
            true => (
                "NameMap::Empty".to_string(),
                "NameMap::Empty".to_string(),
                emit_hash_map64(out_dir, &format!("{name}_fhash"), &funcs),
                emit_hash_map64(out_dir, &format!("{name}_mhash"), &meths),
            ),
            false => (
                emit_name_map(out_dir, &format!("{name}_func"), &funcs, 16),
                emit_name_map(out_dir, &format!("{name}_meth"), &meths, 16),
                "HashMap64::EMPTY".to_string(),
                "HashMap64::EMPTY".to_string(),
            ),
        };

        let mut tokens_expr = emit_name_map(out_dir, &format!("{name}_token"), &tokens, 32);
        if older {
            tokens_expr = format!("NameMap::Older(OlderMap {{ last: LAST_120, own: &{tokens_expr}, newer: &IW8.tokens }})");
        }

        let crypt_expr = match name {
            "iw8" => emit_crypt(out_dir, name, &data(root, "iw8_crypt")),
            _ => "None".to_string(),
        };

        let _ = writeln!(iw_gen, "static {ident}: Tables = Tables {{");
        let _ = writeln!(iw_gen, "    code: {},", codes.by_byte());
        let _ = writeln!(iw_gen, "    ids: build_ids({}),", codes.by_op());
        let _ = writeln!(iw_gen, "    funcs: {funcs_expr},");
        let _ = writeln!(iw_gen, "    meths: {meths_expr},");
        let _ = writeln!(iw_gen, "    tokens: {tokens_expr},");
        let _ = writeln!(iw_gen, "    func_hashes: {fhash_expr},");
        let _ = writeln!(iw_gen, "    meth_hashes: {mhash_expr},");
        let _ = writeln!(iw_gen, "    crypt: {crypt_expr},");
        let _ = writeln!(iw_gen, "}};");
        let _ = writeln!(iw_gen, "pub fn {name}() -> &'static Tables {{ &{ident} }}");
    }

    fs::write(out_dir.join("iw_tables_gen.rs"), iw_gen).unwrap();

    let acts_ops = parse_ops(&fs::read_to_string(root.join("src/acts/opcode.rs")).unwrap());
    let jup_tables = [
        ("table", "TABLE", "jup_code"),
        ("mwiii_sp", "MWIII_SP", "jup_sp_code"),
        ("bo6", "BO6", "t10_bo6_code"),
        ("bo6_v1", "BO6_V1", "t10_bo6v1_code"),
        ("bo7", "BO7", "t11_bo7_code"),
        ("mw4", "MW4", "iw10_code"),
        ("mw4_1b", "MW4_1B", "iw10_1b_code"),
        ("mw4_1a", "MW4_1A", "iw10_1a_code"),
    ];

    let mut jup_gen = String::new();
    for (fn_name, ident, name) in jup_tables {
        let codes = data(root, name);
        let codes = Codes::of(&codes, &acts_ops);
        let _ = writeln!(jup_gen, "static {ident}: Table = Table {{");
        let _ = writeln!(jup_gen, "    id: build_op_map({}),", codes.by_op());
        let _ = writeln!(jup_gen, "    op: &{},", codes.by_byte());
        let _ = writeln!(jup_gen, "}};");
        let _ = writeln!(jup_gen, "pub fn {fn_name}() -> &'static Table {{ &{ident} }}");
    }

    let codes = data(root, "t9_38_code");
    let codes = Codes::listed(&codes, &acts_ops);
    let _ = writeln!(
        jup_gen,
        "static T9_OPS: [Option<Op>; {}] = {};",
        codes.by_byte.len(),
        codes.by_byte()
    );

    let _ = writeln!(jup_gen, "static T9: Table = Table {{");
    let _ = writeln!(jup_gen, "    id: build_op_map({}),", codes.by_op());
    let _ = writeln!(jup_gen, "    op: &T9_OPS,");
    let _ = writeln!(jup_gen, "}};");
    let _ = writeln!(jup_gen, "pub fn t9() -> &'static Table {{ &T9 }}");

    fs::write(out_dir.join("jup_opcode_gen.rs"), jup_gen).unwrap();
}

fn icon_resource(ico: &[u8]) -> Vec<u8> {
    const ICON: u32 = 3;
    const GROUP: u32 = 14;
    let mut out = vec![0; 32];
    out[4] = 32;
    out[8..12].copy_from_slice(&[255, 255, 0, 0]);
    out[12..16].copy_from_slice(&[255, 255, 0, 0]);

    let mut put = |kind: u32, id: u32, data: &[u8]| {
        for word in [data.len() as u32, 32, 0xFFFF | kind << 16, 0xFFFF | id << 16, 0, 0x1010, 0, 0] {
            out.extend(word.to_le_bytes());
        }

        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    };

    let word = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let mut group = ico[..6].to_vec();
    for id in 1..=u16::from_le_bytes([ico[4], ico[5]]) {
        let entry = 6 + (id as usize - 1) * 16;
        let (size, from) = (word(entry + 8), word(entry + 12));
        put(ICON, id as u32, &ico[from..from + size]);
        group.extend(&ico[entry..entry + 12]);
        group.extend(id.to_le_bytes());
    }

    put(GROUP, 1, &group);

    out
}

fn link_icon(root: &Path, out_dir: &Path) {
    println!("cargo::rerun-if-changed=images/cinnabar.ico");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }

    let res = out_dir.join("cinnabar.res");
    fs::write(&res, icon_resource(&fs::read(root.join("images/cinnabar.ico")).unwrap())).unwrap();
    println!("cargo::rustc-link-arg-bins={}", res.display());
}
