use crate::{FxMap, Include, Read};

use super::lexer::{Said, alnum_b, said};

fn space(c: u8) -> bool {
    matches!(c, b' ' | b'\t'..=b'\r')
}

fn blank(c: &mut u8) {
    if !space(*c) {
        *c = b' ';
    }
}

fn idf_size(s: &[u8], from: usize) -> usize {
    s[from..].iter().take_while(|&&c| alnum_b(c)).count()
}

fn line_of(s: &[u8], at: usize) -> usize {
    1 + s[..at.min(s.len())].iter().filter(|&&c| c == b'\n').count()
}

pub struct Preprocessor<'a> {
    pub defines: FxMap<Vec<u8>, Vec<u8>>,
    pub dev_as_comment: bool,
    depth: usize,
    read: Read<'a>,
    lenient: bool,
}

impl<'a> Preprocessor<'a> {
    pub fn new(names: &[&str], read: Read<'a>, lenient: bool, dev_as_comment: bool) -> Self {
        let mut defines = FxMap::default();
        for name in names {
            defines.insert(name.as_bytes().to_vec(), Vec::new());
        }

        Preprocessor {
            defines,
            dev_as_comment,
            depth: 0,
            read,
            lenient,
        }
    }

    fn comments(&self, s: &mut [u8], errors: &mut Vec<Said>) -> bool {
        let n = s.len();
        let at = |s: &[u8], i: usize| s.get(i).copied().unwrap_or(0);
        let mut i = 0;
        while i < n && s[i] != 0 {
            let c = s[i];
            if c == b'"' {
                i += 1;
                while i != n {
                    if s[i] == b'\\' {
                        i += 1;
                        if i == n {
                            break;
                        }
                    } else if s[i] == b'"' {
                        i += 1;
                        break;
                    }

                    i += 1;
                }
            } else if c == b'/' && at(s, i + 1) == b'/' {
                blank(&mut s[i]);
                i += 1;

                loop {
                    blank(&mut s[i]);
                    i += 1;

                    if i == n || s[i] == b'\n' {
                        break;
                    }
                }
            } else if c == b'/' && (at(s, i + 1) == b'*' || (self.dev_as_comment && at(s, i + 1) == b'#')) {
                let close = match at(s, i + 1) {
                    b'*' => b'*',
                    _ => b'#',
                };

                let start = i;
                blank(&mut s[i]);
                i += 1;

                loop {
                    blank(&mut s[i]);
                    i += 1;

                    if i == n || (s[i] == close && at(s, i + 1) == b'/') {
                        break;
                    }
                }

                if i == n {
                    let words = match close {
                        b'*' => "no end for multiline comments",
                        _ => "no end for dev block",
                    };

                    errors.push(said(line_of(s, start), 1, words));

                    return false;
                }

                blank(&mut s[i]);
                i += 1;
                blank(&mut s[i]);
                i += 1;
            } else {
                i += 1;
            }
        }

        true
    }

    fn replace(&self, s: &mut Vec<u8>, start: usize, end: &mut usize) {
        if self.defines.is_empty() {
            return;
        }

        let mut first_byte = [false; 128];
        for k in self.defines.keys() {
            if let Some(&b) = k.first()
                && b < 128
            {
                first_byte[b as usize] = true;
            }
        }

        let mut i = start;
        while i < *end {
            let b = s[i];
            if !alnum_b(b) {
                i += 1;
                continue;
            }

            let len = idf_size(s, i);
            if b >= 128 || !first_byte[b as usize] {
                i += len + 1;
                continue;
            }

            let Some(with) = self.defines.get(&s[i..i + len]) else {
                i += len + 1;
                continue;
            };

            if with.len() <= len {
                s[i..i + with.len()].copy_from_slice(with);
                for j in with.len()..len {
                    blank(&mut s[i + j]);
                }

                i += len + 1;
                continue;
            }

            s[i..i + len].copy_from_slice(&with[..len]);
            let rest = with[len..].to_vec();
            s.splice(i + len..i + len, rest);
            *end = s.len();
            i += with.len() + 1;
        }
    }

    pub fn run(&mut self, s: &mut Vec<u8>, errors: &mut Vec<Said>) -> bool {
        if !self.comments(s, errors) {
            return false;
        }

        self.depth += 1;
        let ok = self.lines(s, errors);
        self.depth -= 1;

        ok
    }

    fn lines(&mut self, s: &mut Vec<u8>, errors: &mut Vec<Said>) -> bool {
        if self.depth == 10 {
            errors.push(said(1, 1, "preprocessor depth too high, cyclic #insert?"));

            return false;
        }

        let mut start = 0usize;
        let mut index = 0usize;
        let before = errors.len();
        let mut erase: Vec<bool> = Vec::new();
        while start < s.len() {
            index += 1;
            let mut next = s[start..].iter().position(|&c| c == b'\n').map_or(s.len(), |p| start + p);
            while start < next && space(s[start]) {
                start += 1;
            }

            let kept = erase.last().is_none_or(|&e| !e);
            if start == next || s[start] != b'#' {
                if kept {
                    if start < next {
                        self.replace(s, start, &mut next);
                    }

                    start = next + 1;
                    continue;
                }

                s[start..next].iter_mut().for_each(blank);
                start = next + 1;
                continue;
            }

            let cut = usize::from(start < next && s[next - 1] == b'\r');
            let line: Vec<u8> = s[start..next - cut].to_vec();
            let only_space_after = |at: usize| line.get(at..).is_none_or(|rest| rest.iter().all(|&c| space(c)));
            if line.starts_with(b"#ifdef") || line.starts_with(b"#ifndef") {
                let not = line.starts_with(b"#ifndef");
                let (word, rest) = match not {
                    true => ("#ifndef", &line[7..]),
                    false => ("#ifdef", &line[6..]),
                };

                match trim_define(rest, false) {
                    _ if rest.first().is_none_or(|&c| !space(c)) => {
                        errors.push(said(index, 1, format!("{word} should be used with a parameter")));
                    }
                    None => {
                        errors.push(said(index, 1, format!("{word} should be used with one valid parameter")));
                    }
                    Some(name) => {
                        let forced = erase.last().copied().unwrap_or(false);
                        let held = self.defines.contains_key(name);
                        erase.push(forced || (held == not));
                    }
                }
            } else if line.starts_with(b"#else") {
                if !only_space_after(5) {
                    errors.push(said(index, 1, "#else can't have parameters"));
                } else if let Some(current) = erase.pop() {
                    let parent_erased = erase.last().copied().unwrap_or(false);
                    erase.push(parent_erased || !current);
                } else {
                    errors.push(said(index, 1, "usage of #else without start if"));
                }
            } else if line.starts_with(b"#endif") {
                if !only_space_after(6) {
                    errors.push(said(index, 1, "#endif can't have parameters"));
                } else if erase.pop().is_none() {
                    errors.push(said(index, 1, "usage of #endif without start if"));
                }
            } else if kept {
                if line.starts_with(b"#define") {
                    let mut at = 7;
                    while at < line.len() && space(line[at]) {
                        at += 1;
                    }

                    if at == line.len() || at == 7 {
                        errors.push(said(index, 1, "#define should be used with a parameter"));
                    } else {
                        let define = &line[at..];
                        let len = idf_size(define, 0);
                        let value: Vec<u8> = define[len..].iter().copied().take_while(|&c| c != 0).collect();
                        self.defines.insert(define[..len].to_vec(), value);
                    }
                } else if line.starts_with(b"#error") {
                    let from = if line.len() > 6 { 7 } else { 6 };
                    errors.push(said(index, 1, String::from_utf8_lossy(&line[from..]).into_owned()));
                } else if line.starts_with(b"#warning") {
                } else if line.starts_with(b"#insert") {
                    if let Some(text) = self.insert(&line[7..], index, errors) {
                        let flat: Vec<u8> = text.into_iter().map(|c| if c == b'\r' || c == b'\n' { b' ' } else { c }).collect();
                        let len = flat.len();
                        s.splice(start..next, flat);
                        start += len + 1;
                        continue;
                    }
                } else if !line.starts_with(b"#region") && !line.starts_with(b"#endregion") {
                    self.replace(s, start, &mut next);
                    start = next + 1;
                    continue;
                }
            }

            s[start..next].iter_mut().for_each(blank);
            start = next + 1;
        }

        if !erase.is_empty() {
            errors.push(said(index.max(1), 1, "end of file before the end of all the if"));
        }

        errors.len() == before
    }

    fn insert(&mut self, rest: &[u8], line: usize, errors: &mut Vec<Said>) -> Option<Vec<u8>> {
        if rest.first().is_none_or(|&c| !space(c)) {
            errors.push(said(line, 1, "#insert should be used with a parameter"));

            return None;
        }

        let Some(name) = trim_define(rest, true) else {
            errors.push(said(line, 1, "#insert should be used with one valid parameter"));

            return None;
        };

        let mut end = name.len();
        while end > 0 && (name[end - 1] == b';' || space(name[end - 1])) {
            end -= 1;
        }

        let name = String::from_utf8_lossy(&name[..end]).into_owned();
        let text = match (self.read)(&name) {
            Include::Source(text) => text,
            Include::Missing if self.lenient => return None,
            Include::Refused(words) => {
                errors.push(said(line, 1, format!("can't read insert '{name}': {words}")));

                return None;
            }
            _ => {
                errors.push(said(line, 1, format!("can't read insert '{name}'")));

                return None;
            }
        };

        let mut data = text.into_bytes();
        let mut inner = Vec::new();
        if !self.run(&mut data, &mut inner) {
            for e in inner {
                errors.push(said(line, 1, format!("[{name}:{}] {}", e.pos.line, e.said)));
            }

            errors.push(said(line, 1, format!("can't parse insert '{name}'")));

            return None;
        }

        Some(data)
    }
}

fn trim_define(text: &[u8], inner: bool) -> Option<&[u8]> {
    let start = text.iter().position(|&c| !space(c))?;
    let end = text.iter().rposition(|&c| !space(c))? + 1;
    let value = &text[start..end];

    match !inner && value.iter().any(|&c| space(c)) {
        true => None,
        false => Some(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pre(text: &str) -> (String, Vec<Said>) {
        let none = |_: &str| Include::Missing;
        let mut p = Preprocessor::new(crate::jup::vm::MWIII.defines, &none, false, false);
        let mut data = format!("{text}\n").into_bytes();
        let mut errors = Vec::new();
        p.run(&mut data, &mut errors);

        (String::from_utf8(data).unwrap(), errors)
    }

    #[test]
    fn preprocessor_keeps_acts_rules() {
        let (out, errors) = pre("#define AB 5\nx = AB;\n// note\n#ifdef _JUP\ny = 1;\n#else\ny = 2;\n#endif");
        assert!(errors.is_empty(), "{errors:?}");

        let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
        assert_eq!(lines[1], "x =  5;");
        assert_eq!(lines[2], "");
        assert_eq!(lines[4], "y = 1;");
        assert_eq!(lines[6], "");

        let (out, _) = pre("#define LONG 123456\nx = LONG;\n#define B 2\nB;");
        assert!(out.contains("#define B 2"), "{out}");

        let (_, errors) = pre("#ifdef X\n");
        assert_eq!(errors[0].said, "end of file before the end of all the if");

        let (_, errors) = pre("a /* b");
        assert_eq!(errors[0].said, "no end for multiline comments");
    }
}
