use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

fn hash_bytes(bytes: &[u8]) -> u64
{
    const K: u64 = 0x517cc1b727220a95;
    let mut h: u64 = bytes.len() as u64;
    let mut chunks = bytes.chunks_exact(8);
    for c in &mut chunks
    {
        let w = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        h = (h.rotate_left(5) ^ w).wrapping_mul(K);
    }
    let rem = chunks.remainder();
    if !rem.is_empty()
    {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate()
        {
            tail |= (b as u64) << (i * 8);
        }
        h = (h.rotate_left(5) ^ tail).wrapping_mul(K);
    }
    h ^= h >> 33;
    h
}

fn mix64(mut x: u64) -> u64
{
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x
}

fn parse_rows(text: &str) -> Vec<(&str, u64)>
{
    let mut out = Vec::new();
    for line in text.lines()
    {
        if line.is_empty() || line.starts_with('#')
        {
            continue;
        }
        let Some((name, num)) = line.rsplit_once(' ') else { continue };
        let Ok(num) = u64::from_str_radix(num.trim_start_matches("0x"), 16)
        else
        {
            continue;
        };
        out.push((name, num));
    }
    out
}

fn parse_iw_ops(src: &str) -> (HashMap<String, String>, usize)
{
    let mut map = HashMap::new();
    let mut count = 0usize;
    let start = src.find("ops! {").expect("iw ops! macro");
    let body = &src[start + 6..];
    let end = body.find("\n}").expect("iw ops! end");
    for line in body[..end].lines()
    {
        let t = line.trim().trim_end_matches(',');
        if t.is_empty() || t.starts_with("//")
        {
            continue;
        }
        let (ident, text) = if let Some((id, lit)) = t.split_once('=')
        {
            let id = id.trim();
            let lit = lit.trim().trim_matches('"');
            (id.to_string(), lit.to_string())
        }
        else
        {
            (t.to_string(), format!("OP_{t}"))
        };
        map.insert(text, ident);
        count += 1;
    }
    (map, count)
}

fn parse_acts_ops(src: &str) -> (HashMap<String, String>, usize)
{
    let mut map = HashMap::new();
    let mut count = 0usize;
    let start = src.find("ops! {").expect("acts ops! macro");
    let body = &src[start + 6..];
    let end = body.find("\n}").expect("acts ops! end");
    for line in body[..end].lines()
    {
        let t = line.trim().trim_end_matches(',');
        if t.is_empty() || t.starts_with("//")
        {
            continue;
        }
        if let Some((id, lit)) = t.split_once('=')
        {
            let id = id.trim().to_string();
            let lit = lit.trim().trim_matches('"').to_string();
            map.insert(lit, id);
            count += 1;
        }
    }
    (map, count)
}

struct Blob
{
    bytes: String,
    seen: HashMap<String, u32>,
}

impl Blob
{
    fn new() -> Self
    {
        Blob {
            bytes: String::new(),
            seen: HashMap::new(),
        }
    }

    fn intern(&mut self, s: &str) -> u32
    {
        if let Some(&span) = self.seen.get(s)
        {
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

fn emit_name_map(out_dir: &Path, tag: &str, text: &str, bits: u32) -> String
{
    let rows = parse_rows(text);
    if rows.is_empty()
    {
        return "NameMap::Empty".to_string();
    }
    let mask_val = if bits == 16 { 0xFFFFu64 } else { 0xFFFF_FFFFu64 };
    let mut fwd_entries: Vec<(&str, u32)> = Vec::new();
    let mut fwd_seen: HashMap<&str, u32> = HashMap::new();
    let mut rev_entries: Vec<(u32, &str)> = Vec::new();
    let mut rev_seen: HashMap<u32, &str> = HashMap::new();
    let mut dup_v = false;
    let mut min_id = u32::MAX;
    let mut max_id = 0u32;

    for (name, num) in &rows
    {
        let id = (*num & mask_val) as u32;
        min_id = min_id.min(id);
        max_id = max_id.max(id);
        if !fwd_seen.contains_key(*name)
        {
            fwd_seen.insert(*name, id);
            fwd_entries.push((*name, id));
        }
        if rev_seen.contains_key(&id)
        {
            dup_v = true;
        }
        else
        {
            rev_seen.insert(id, *name);
            rev_entries.push((id, *name));
        }
    }

    let range = (max_id - min_id) as usize + 1;
    let dense = !dup_v && range <= rows.len().saturating_mul(4).max(256);

    let mut blob = Blob::new();
    if dense
    {
        let mut rev = vec![u32::MAX; range];
        for (id, name) in &rev_entries
        {
            rev[(*id - min_id) as usize] = blob.intern(name);
        }
        let slots = (fwd_entries.len() * 2).next_power_of_two().max(8);
        let mask = slots - 1;
        let wide = range > u16::MAX as usize;
        let mut fwd_bytes = Vec::with_capacity(slots * if wide { 4 } else { 2 });
        if wide
        {
            let mut tbl = vec![u32::MAX; slots];
            for (name, id) in &fwd_entries
            {
                let mut s = (hash_bytes(name.as_bytes()) as usize) & mask;
                while tbl[s] != u32::MAX
                {
                    s = (s + 1) & mask;
                }
                tbl[s] = *id - min_id;
            }
            for v in tbl
            {
                fwd_bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        else
        {
            let mut tbl = vec![u16::MAX; slots];
            for (name, id) in &fwd_entries
            {
                let mut s = (hash_bytes(name.as_bytes()) as usize) & mask;
                while tbl[s] != u16::MAX
                {
                    s = (s + 1) & mask;
                }
                tbl[s] = (*id - min_id) as u16;
            }
            for v in tbl
            {
                fwd_bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut rev_bytes = Vec::with_capacity(rev.len() * 4);
        for v in rev
        {
            rev_bytes.extend_from_slice(&v.to_le_bytes());
        }

        let str_file = format!("{tag}_str.txt");
        let rev_file = format!("{tag}_rev.bin");
        let fwd_file = format!("{tag}_fwd.bin");
        fs::write(out_dir.join(&str_file), blob.bytes.as_bytes()).unwrap();
        fs::write(out_dir.join(&rev_file), &rev_bytes).unwrap();
        fs::write(out_dir.join(&fwd_file), &fwd_bytes).unwrap();

        format!(
            "NameMap::Dense(DenseMap {{ strings: include_str!(concat!(env!(\"OUT_DIR\"), \"/{str_file}\")), base: {min_id}, rev: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{rev_file}\")), fwd: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{fwd_file}\")), mask: {mask}, wide: {wide} }})"
        )
    }
    else
    {
        let fwd_slots = (fwd_entries.len() * 2).next_power_of_two().max(8);
        let fwd_mask = fwd_slots - 1;
        let mut fwd_tbl = vec![(u32::MAX, 0u32); fwd_slots];
        for (name, id) in &fwd_entries
        {
            let span = blob.intern(name);
            let mut s = (hash_bytes(name.as_bytes()) as usize) & fwd_mask;
            while fwd_tbl[s].0 != u32::MAX
            {
                s = (s + 1) & fwd_mask;
            }
            fwd_tbl[s] = (span, *id);
        }
        let mut fwd_bytes = Vec::with_capacity(fwd_slots * 8);
        for (span, id) in fwd_tbl
        {
            fwd_bytes.extend_from_slice(&span.to_le_bytes());
            fwd_bytes.extend_from_slice(&id.to_le_bytes());
        }

        let rev_slots = (rev_entries.len() * 2).next_power_of_two().max(8);
        let rev_mask = rev_slots - 1;
        let mut rev_tbl = vec![(0u32, u32::MAX); rev_slots];
        for (id, name) in &rev_entries
        {
            let span = blob.intern(name);
            let mut s = (mix64(*id as u64) as usize) & rev_mask;
            while rev_tbl[s].1 != u32::MAX
            {
                s = (s + 1) & rev_mask;
            }
            rev_tbl[s] = (*id, span);
        }
        let mut rev_bytes = Vec::with_capacity(rev_slots * 8);
        for (id, span) in rev_tbl
        {
            rev_bytes.extend_from_slice(&id.to_le_bytes());
            rev_bytes.extend_from_slice(&span.to_le_bytes());
        }

        let str_file = format!("{tag}_str.txt");
        let rev_file = format!("{tag}_rev.bin");
        let fwd_file = format!("{tag}_fwd.bin");
        fs::write(out_dir.join(&str_file), blob.bytes.as_bytes()).unwrap();
        fs::write(out_dir.join(&rev_file), &rev_bytes).unwrap();
        fs::write(out_dir.join(&fwd_file), &fwd_bytes).unwrap();

        format!(
            "NameMap::Sparse(SparseMap {{ strings: include_str!(concat!(env!(\"OUT_DIR\"), \"/{str_file}\")), fwd: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{fwd_file}\")), fwd_mask: {fwd_mask}, rev: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{rev_file}\")), rev_mask: {rev_mask} }})"
        )
    }
}

fn emit_hash_map64(out_dir: &Path, tag: &str, text: &str) -> String
{
    let rows = parse_rows(text);
    if rows.is_empty()
    {
        return "HashMap64::EMPTY".to_string();
    }
    let mut seen: HashMap<u64, &str> = HashMap::new();
    let mut entries: Vec<(u64, &str)> = Vec::new();
    for (name, num) in rows
    {
        if !seen.contains_key(&num)
        {
            seen.insert(num, name);
            entries.push((num, name));
        }
    }
    let mut blob = Blob::new();
    let slots = (entries.len() * 2).next_power_of_two().max(8);
    let mask = slots - 1;
    let mut tbl = vec![(0u64, u32::MAX); slots];
    for (h, name) in entries
    {
        let span = blob.intern(name);
        let mut s = (mix64(h) as usize) & mask;
        while tbl[s].1 != u32::MAX
        {
            s = (s + 1) & mask;
        }
        tbl[s] = (h, span);
    }
    let mut bytes = Vec::with_capacity(slots * 12);
    for (h, span) in tbl
    {
        bytes.extend_from_slice(&h.to_le_bytes());
        bytes.extend_from_slice(&span.to_le_bytes());
    }
    let str_file = format!("{tag}_str.txt");
    let tbl_file = format!("{tag}_tbl.bin");
    fs::write(out_dir.join(&str_file), blob.bytes.as_bytes()).unwrap();
    fs::write(out_dir.join(&tbl_file), &bytes).unwrap();
    format!(
        "HashMap64 {{ strings: include_str!(concat!(env!(\"OUT_DIR\"), \"/{str_file}\")), slots: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{tbl_file}\")), mask: {mask} }}"
    )
}

fn main()
{
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest_dir);
    let out_dir_str = env::var("OUT_DIR").unwrap();
    let out_dir = Path::new(&out_dir_str);

    link_icon(root, out_dir);
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/iw/opcode.rs");
    println!("cargo:rerun-if-changed=src/acts/opcode.rs");

    let iw_ops_src = fs::read_to_string(root.join("src/iw/opcode.rs")).unwrap();
    let (iw_op_by_name, _iw_op_count) = parse_iw_ops(&iw_ops_src);

    let iw_games: &[(&str, &str, bool, bool)] = &[
        ("iw8", "IW8", true, false),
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
    for &(name, ident, has_token, hashed) in iw_games
    {
        let code_path = format!("data/{name}_code.txt");
        let func_path = format!("data/{name}_func.txt");
        let meth_path = format!("data/{name}_meth.txt");
        println!("cargo:rerun-if-changed={code_path}");
        println!("cargo:rerun-if-changed={func_path}");
        println!("cargo:rerun-if-changed={meth_path}");

        let code_txt = fs::read_to_string(root.join(&code_path)).unwrap();
        let func_txt = fs::read_to_string(root.join(&func_path)).unwrap();
        let meth_txt = fs::read_to_string(root.join(&meth_path)).unwrap();
        let token_txt = if has_token
        {
            let token_path = format!("data/{name}_token.txt");
            println!("cargo:rerun-if-changed={token_path}");
            fs::read_to_string(root.join(&token_path)).unwrap()
        }
        else
        {
            String::new()
        };

        let mut code_arr: Vec<Option<String>> = vec![None; 256];
        let mut id_pairs: Vec<(String, u8)> = Vec::new();
        let mut seen_op: HashMap<String, u8> = HashMap::new();
        for (op_name, num) in parse_rows(&code_txt)
        {
            if let (Some(op_ident), Ok(byte)) = (iw_op_by_name.get(op_name), u8::try_from(num))
            {
                if code_arr[byte as usize].is_none()
                {
                    code_arr[byte as usize] = Some(op_ident.clone());
                }
                if !seen_op.contains_key(op_ident)
                {
                    seen_op.insert(op_ident.clone(), byte);
                    id_pairs.push((op_ident.clone(), byte));
                }
            }
        }

        let (funcs_expr, meths_expr, fhash_expr, mhash_expr) = if hashed
        {
            (
                "NameMap::Empty".to_string(),
                "NameMap::Empty".to_string(),
                emit_hash_map64(out_dir, &format!("{name}_fhash"), &func_txt),
                emit_hash_map64(out_dir, &format!("{name}_mhash"), &meth_txt),
            )
        }
        else
        {
            (
                emit_name_map(out_dir, &format!("{name}_func"), &func_txt, 16),
                emit_name_map(out_dir, &format!("{name}_meth"), &meth_txt, 16),
                "HashMap64::EMPTY".to_string(),
                "HashMap64::EMPTY".to_string(),
            )
        };
        let tokens_expr = emit_name_map(out_dir, &format!("{name}_token"), &token_txt, 32);

        let _ = writeln!(iw_gen, "static {ident}: Tables = Tables {{");
        let _ = write!(iw_gen, "    code: [");
        for slot in &code_arr
        {
            match slot
            {
                Some(id) =>
                {
                    let _ = write!(iw_gen, "Some(Op::{id}),");
                }
                None =>
                {
                    let _ = write!(iw_gen, "None,");
                }
            }
        }
        let _ = writeln!(iw_gen, "],");
        let _ = write!(iw_gen, "    ids: build_ids(&[");
        for (id, b) in &id_pairs
        {
            let _ = write!(iw_gen, "(Op::{id}, {b}),");
        }
        let _ = writeln!(iw_gen, "]),");
        let _ = writeln!(iw_gen, "    funcs: {funcs_expr},");
        let _ = writeln!(iw_gen, "    meths: {meths_expr},");
        let _ = writeln!(iw_gen, "    tokens: {tokens_expr},");
        let _ = writeln!(iw_gen, "    func_hashes: {fhash_expr},");
        let _ = writeln!(iw_gen, "    meth_hashes: {mhash_expr},");
        let _ = writeln!(iw_gen, "}};");
        let _ = writeln!(iw_gen, "pub fn {name}() -> &'static Tables {{ &{ident} }}");
    }
    fs::write(out_dir.join("iw_tables_gen.rs"), iw_gen).unwrap();

    let acts_ops_src = fs::read_to_string(root.join("src/acts/opcode.rs")).unwrap();
    let (acts_op_by_name, _acts_op_count) = parse_acts_ops(&acts_ops_src);

    let jup_tables = [
        ("table", "TABLE", "data/jup_code.txt"),
        ("bo6", "BO6", "data/t10_bo6_code.txt"),
        ("bo6_v1", "BO6_V1", "data/t10_bo6v1_code.txt"),
        ("bo7", "BO7", "data/t11_bo7_code.txt"),
    ];
    let mut jup_gen = String::new();
    for (fn_name, ident, path) in jup_tables
    {
        println!("cargo:rerun-if-changed={path}");
        let txt = fs::read_to_string(root.join(path)).unwrap();
        let mut op_arr: Vec<Option<String>> = vec![None; 256];
        let mut first_map: HashMap<String, u8> = HashMap::new();
        let mut first_pairs: Vec<(String, u8)> = Vec::new();
        for (op_name, num) in parse_rows(&txt)
        {
            let Ok(num) = u8::try_from(num) else { continue };
            if let Some(op_ident) = acts_op_by_name.get(op_name)
            {
                match first_map.get(op_ident)
                {
                    None =>
                    {
                        first_map.insert(op_ident.clone(), num);
                        first_pairs.push((op_ident.clone(), num));
                    }
                    Some(_) => {}
                }
                if op_arr[num as usize].is_none()
                {
                    op_arr[num as usize] = Some(op_ident.clone());
                }
            }
        }
        let _ = writeln!(jup_gen, "static {ident}: Table = Table {{");
        let _ = write!(jup_gen, "    byte: build_op_map(&[");
        for (id, b) in &first_pairs
        {
            let _ = write!(jup_gen, "(Op::{id}, {b}),");
        }
        let _ = writeln!(jup_gen, "]),");
        let _ = write!(jup_gen, "    op: [");
        for slot in &op_arr
        {
            match slot
            {
                Some(id) =>
                {
                    let _ = write!(jup_gen, "Some(Op::{id}),");
                }
                None =>
                {
                    let _ = write!(jup_gen, "None,");
                }
            }
        }
        let _ = writeln!(jup_gen, "],");
        let _ = writeln!(jup_gen, "}};");
        let _ = writeln!(jup_gen, "pub fn {fn_name}() -> &'static Table {{ &{ident} }}");
    }
    fs::write(out_dir.join("jup_opcode_gen.rs"), jup_gen).unwrap();
}

fn icon_resource(ico: &[u8]) -> Vec<u8>
{
    const ICON: u32 = 3;
    const GROUP: u32 = 14;
    let mut out = vec![0; 32];
    out[4] = 32;
    out[8..12].copy_from_slice(&[255, 255, 0, 0]);
    out[12..16].copy_from_slice(&[255, 255, 0, 0]);
    let mut put = |kind: u32, id: u32, data: &[u8]| {
        for word in [data.len() as u32, 32, 0xFFFF | kind << 16, 0xFFFF | id << 16, 0, 0x1010, 0, 0]
        {
            out.extend(word.to_le_bytes());
        }
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    };
    let word = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let mut group = ico[..6].to_vec();
    for id in 1..=u16::from_le_bytes([ico[4], ico[5]])
    {
        let entry = 6 + (id as usize - 1) * 16;
        let (size, from) = (word(entry + 8), word(entry + 12));
        put(ICON, id as u32, &ico[from..from + size]);
        group.extend(&ico[entry..entry + 12]);
        group.extend(id.to_le_bytes());
    }
    put(GROUP, 1, &group);
    out
}

fn link_icon(root: &Path, out_dir: &Path)
{
    println!("cargo:rerun-if-changed=images/cinnabar.ico");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let res = out_dir.join("cinnabar.res");
    fs::write(&res, icon_resource(&fs::read(root.join("images/cinnabar.ico")).unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
