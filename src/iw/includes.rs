use std::collections::HashSet;

use crate::fault::{Done, Fault};
use crate::front::ast::{Decl, Program};
use crate::front::{self, Front};
use crate::iw::disassembler;
use crate::iw::names::{Dialect, canon};
use crate::text::Text;
use crate::{Include, Job};

#[derive(Default)]
pub struct Includes {
    pub files: Vec<Included>,
    pub unread: Vec<Text>,
}

pub struct Included {
    pub path: Text,
    pub funcs: Vec<Text>,
}

pub fn functions(program: &Program) -> Vec<Text> {
    program
        .decls
        .iter()
        .filter_map(|d| match d {
            Decl::Function(f) => Some(f.name.value.clone()),
            _ => None,
        })
        .collect()
}

pub fn read(spec: Dialect, program: &Program, front: Front, defines: &str, job: &Job) -> Done<Includes> {
    let mut out = Includes::default();
    let mut seen = HashSet::new();
    for inc in &program.includes {
        if !seen.insert(inc.path.as_str()) {
            return Err(Fault::at(inc.pos, format!("duplicated include file {}", inc.path)));
        }

        let file = format!("{}{}", inc.path, job.end());
        let fail = |said: String| Fault::at(inc.pos, format!("parsing include file '{}': {said}", inc.path));
        let funcs = match (job.includes)(&file) {
            Include::Source(text) => {
                let (parsed, files) = front::parse(&inc.path, &text, front, job.includes, defines, job.options.lenient);
                let parsed = parsed.map_err(|f| {
                    let at = f.pos.map_or_default(|p| format!(" at {}:{}:{}", files.name(p.file), p.line, p.col));

                    fail(format!("{}{at}", f.said))
                })?;

                functions(&parsed)
            }
            Include::Compiled(compiled) => disassembler::functions(spec, &compiled).map_err(|f| fail(f.said))?,
            Include::Functions(names) => names.into_iter().map(canon).collect(),
            Include::Refused(said) => return Err(fail(said)),
            Include::Missing if job.options.lenient => {
                out.unread.push(inc.path.clone());
                continue;
            }
            Include::Missing => return Err(fail(format!("couldn't open {file}"))),
        };

        out.files.push(Included {
            path: inc.path.clone(),
            funcs,
        });
    }

    Ok(out)
}
