#![allow(dead_code)]

use std::path::PathBuf;

use cinnabar::{Build, Context, Game};

pub fn folder(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
}

pub fn read(from: &str, file: &str) -> Option<String> {
    std::fs::read_to_string(folder(from).join(file)).ok()
}

pub fn scripts(from: &str) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(folder(from))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|f| f.ends_with(".gsc"))
        .collect();

    files.sort();

    files
}

pub fn words(text: &str) -> Vec<String> {
    let parts = text.split(|c: char| c.is_whitespace() || c == ';');
    let paths = parts.filter(|part| part.contains('\\')).flat_map(|part| {
        let stem = part.trim_start_matches('&').split("::").next().unwrap();

        [stem.to_string(), format!("{stem}.gsc")]
    });

    let names = text
        .split(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
        .chain(text.split('"'));

    paths.chain(names.map(str::to_string)).collect()
}

pub fn knowing(game: Game, text: &str) -> Context {
    let mut context = Context::new(game);
    context.learn(words(text));

    context
}

pub struct Row {
    pub file: String,
    pub game: Game,
    pub kind: String,
    pub build: Build,
    pub rest: String,
}

pub fn rows(golden: &str) -> Vec<Row> {
    let golden = std::fs::read_to_string(folder(golden)).unwrap();
    let lines = golden.lines().filter(|l| !l.starts_with('#') && !l.is_empty());

    lines
        .map(|line| {
            let parts: Vec<&str> = line.splitn(4, ' ').collect();

            Row {
                file: parts[0].to_string(),
                game: Game::from_name(parts[1]).unwrap(),
                kind: parts[2].to_string(),
                build: match parts[2] {
                    "dev" => Build::Dev,
                    _ => Build::Prod,
                },
                rest: parts[3].to_string(),
            }
        })
        .collect()
}

pub fn sum(bytes: &[u8]) -> String {
    let fnv = bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    });

    format!("{} {fnv:016x}", bytes.len())
}
