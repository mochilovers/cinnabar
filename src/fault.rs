use crate::Mistake;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub file: u16,
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub begin: Pos,
    pub end: Pos,
}

#[derive(Clone, Debug)]
pub struct Fault {
    pub pos: Option<Pos>,
    pub said: String,
}

impl Fault {
    pub fn at(pos: Pos, said: impl Into<String>) -> Fault {
        Fault {
            pos: Some(pos),
            said: said.into(),
        }
    }

    pub fn bare(said: impl Into<String>) -> Fault {
        Fault {
            pos: None,
            said: said.into(),
        }
    }

    pub fn or_at(mut self, pos: Pos) -> Fault {
        if self.pos.is_none() {
            self.pos = Some(pos);
        }

        self
    }
}

pub type Done<T> = Result<T, Fault>;

#[derive(Default)]
pub struct Files {
    names: Vec<String>,
    sites: Vec<Option<Pos>>,
}

impl Files {
    pub fn new(main: &str) -> Files {
        Files {
            names: vec![main.to_string()],
            sites: vec![None],
        }
    }

    pub fn add(&mut self, name: &str, site: Option<Pos>) -> u16 {
        self.names.push(name.to_string());
        self.sites.push(site);

        u16::try_from(self.names.len() - 1).unwrap_or(u16::MAX)
    }

    pub fn name(&self, file: u16) -> &str {
        self.names.get(file as usize).map_or("", String::as_str)
    }

    pub fn root(&self, pos: Pos) -> Pos {
        let mut at = pos;
        for _ in 0..self.names.len() {
            match self.sites.get(at.file as usize).copied().flatten() {
                Some(site) if at.file != 0 => at = site,
                _ => break,
            }
        }

        at
    }
}

pub fn mistake(fault: Fault, files: &Files) -> Mistake {
    let pos = fault.pos.unwrap_or(Pos { file: 0, line: 1, col: 1 });
    if pos.file == 0 {
        return Mistake {
            line: pos.line as usize,
            col: pos.col as usize,
            said: fault.said,
        };
    }

    let root = files.root(pos);
    let said = format!("{} (in {} at {}:{})", fault.said, files.name(pos.file), pos.line, pos.col);

    Mistake {
        line: root.line as usize,
        col: root.col as usize,
        said,
    }
}
