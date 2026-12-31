use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use super::asm::{Ctx, Temps};
use super::blocks;
use super::ir::{self, Function, Name, Script, Text, VAR_ARRAY_REF, VAR_T9_REF, VAR_VARIADIC};
use super::node::{Block, BlockKind, Names, Node, Printer, Stmt, write_text};
use super::opcode::Op;
use super::unset::Reads;
use crate::names::Heard;
use crate::{FxMap, FxSet};

#[derive(Default)]
pub struct Plan {
    pub order: Vec<usize>,
    pub autoexec: HashMap<usize, i64>,
    pub includes: Option<Vec<(String, Option<String>)>>,
}

pub struct Decompiled<'a> {
    pub ctx: Ctx<'a>,
    pub body: Block,
    pub labels: BTreeSet<i32>,
    pub faults: Vec<String>,
}

pub fn function<'a>(script: &Script, f: &'a Function, temps: &'a Temps) -> Decompiled<'a> {
    let mut ctx = Ctx::new(script.vm, f, temps);
    ctx.run();

    let mut body = Block {
        kind: BlockKind::Default,
        stmts: std::mem::take(&mut ctx.stmts),
    };

    blocks::shape(&mut ctx, &mut body);
    let end = match body.stmts.last() {
        Some(Stmt { node: Node::End, loc }) => *loc,
        _ => (f.end - f.address) as i32,
    };

    let mut faults: Vec<String> = ctx.fault.iter().cloned().collect();
    let labels = blocks::resolve(&mut body, end, &mut faults);

    if script.vm.iw() {
        let mut reads = Reads {
            locals: ctx.locals().collect(),
            set: ctx.params().iter().map(|local| local.name).collect(),
            ..Reads::default()
        };

        reads.block(&body);
        body.stmts.splice(..0, reads.starts());
    }

    Decompiled { ctx, body, labels, faults }
}

fn name_text(name: &Name, names: &Names, kind: &str) -> String {
    match name {
        Name::Hash(h) => names.tmp(kind, *h),
        Name::Text(t) => String::from_utf8_lossy(t).replace('/', "\\"),
    }
}

fn files(script: &Script, names: &Names) -> FxMap<u64, String> {
    let own = match script.name {
        Name::Hash(hash) => hash,
        Name::Text(_) => 0,
    };

    let spaces: FxSet<u64> = script.functions.iter().map(|f| f.ns).collect();
    let mut told = false;
    let mut files = FxMap::default();
    for f in script.functions.iter().filter(|_| matches!(script.vm, ir::Vm::Jup(_))) {
        files.entry(f.file_ns).or_insert_with(|| {
            let path = names.file(own, f.file_ns);
            told |= f.file_ns != 0 && (path.is_some() || !spaces.contains(&f.file_ns));

            path.unwrap_or_else(|| format!("namespace_{:x}", f.file_ns))
        });
    }

    match told {
        true => files,
        false => FxMap::default(),
    }
}

pub fn script(script: &Script, temps: &Temps, plan: &Plan, known: Heard) -> Result<String, String> {
    let names = Names {
        vm: script.vm,
        temps: &temps.known,
        paths: &[],
        known,
    };

    let insts: usize = script.functions.iter().map(|f| f.insts.len()).sum();
    let mut out = String::with_capacity((insts * 12).max(256));
    let _ = writeln!(
        out,
        "// {} (size: {} bytes / 0x{:x})",
        name_text(&script.name, &names, "script"),
        script.size,
        script.size
    );

    let _ = writeln!(out, "// magic .... 0x{:x} vm: {} (pc)", script.magic, script.vm.word());
    if script.checksum != 0 {
        let _ = writeln!(out, "// crc: 0x{:x} ({})", script.checksum, script.checksum);
    }

    out.push('\n');
    let includes: Vec<(String, Option<String>)> = match &plan.includes {
        Some(list) => list.clone(),
        None => {
            let mut list: Vec<String> = script.includes.iter().map(|n| name_text(n, &names, "script")).collect();
            list.sort();

            list.into_iter().map(|text| (text, None)).collect()
        }
    };

    for (inc, path) in &includes {
        let _ = match path {
            Some(path) => writeln!(out, "#using {inc}; // {path}"),
            None => writeln!(out, "#using {inc};"),
        };
    }

    if !includes.is_empty() {
        out.push('\n');
    }

    let paths = includes
        .iter()
        .map(|(inc, path)| path.as_ref().unwrap_or(inc).as_str())
        .filter(|inc| inc.contains('\\'));

    let paths: Vec<(u64, &str)> = paths.map(|inc| (script.vm.field_way().hash(inc), inc)).collect();
    let names = Names { paths: &paths, ..names };
    let order: Vec<usize> = match plan.order.is_empty() {
        true => (0..script.functions.len()).collect(),
        false => plan.order.clone(),
    };

    let files = files(script, &names);
    let mut faults = Vec::new();
    let bare = files.is_empty() && script.functions.iter().all(|f| f.ns == 0);
    let mut file = 0u64;
    let mut ns = bare.then_some(0);
    let mut tree: Option<Text> = None;
    for &i in &order {
        let f = &script.functions[i];
        let class = |f: &Function| f.insts.iter().any(|inst| inst.op == Op::T9SetVariableFieldFromEvalArrayRef);

        if f.vtable && !(temps.acts && class(f)) {
            continue;
        }

        if let Some(name) = files.get(&f.file_ns)
            && f.file_ns != file
        {
            file = f.file_ns;
            let _ = writeln!(out, "#file {name};\n");
        }

        if ns != Some(f.ns) {
            ns = Some(f.ns);
            file = if file == 0 { f.ns } else { file };
            let _ = match f.ns {
                0 => writeln!(out, "#namespace namespace_0;\n"),
                _ => writeln!(out, "#namespace {};\n", names.tmp("namespace", f.ns)),
            };
        }

        if f.vtable {
            let _ = writeln!(out, "class {}\n{{\n}}\n", names.tmp("var", f.name));
            continue;
        }

        let d = function(script, f, temps);
        for fault in &d.faults {
            faults.push(format!("{}: {fault}", names.tmp("function", f.name)));
        }

        if let Some(t) = &d.ctx.anim_tree
            && tree.as_ref() != Some(t)
        {
            out.push_str("#using_animtree( ");
            write_text(&mut out, t);
            out.push_str(" );\n\n");
            tree = Some(t.clone());
        }

        header(&mut out, script, f, &d, &names, plan.autoexec.get(&i).copied());
        let mut p = Printer {
            names: &names,
            out: &mut out,
            padding: 0,
            labels: &d.labels,
            written: BTreeSet::new(),
            dev_end: None,
        };

        p.block(&d.body, true);
        for label in d.labels.difference(&p.written) {
            faults.push(format!(
                "{}: no statement for the label LOC_{label:08x}",
                names.tmp("function", f.name)
            ));
        }

        out.push('\n');
    }

    let unsaid = script.functions.iter().find(|f| f.file_ns != 0).filter(|_| file == 0);
    if let Some(name) = unsaid.and_then(|f| files.get(&f.file_ns)) {
        let _ = writeln!(out, "#file {name};\n");
    }

    match faults.is_empty() {
        true => Ok(out),
        false => Err(faults.join("\n")),
    }
}

fn header(out: &mut String, script: &Script, f: &Function, d: &Decompiled, names: &Names, autoexec: Option<i64>) {
    use super::node::{write_hex_u64, write_i64};

    if f.ns != 0 {
        out.push_str("// Namespace ");
        names.write_tmp(out, "namespace", f.ns);

        if f.file_ns != 0 && script.vm != ir::Vm::T7 {
            let sep = if script.vm.iw() { " / " } else { "/" };
            let kind = if f.flags & ir::EVENT != 0 { "event" } else { "namespace" };
            out.push_str(sep);
            names.write_tmp(out, kind, f.file_ns);
        }

        out.push('\n');
    }

    out.push_str("// Params ");
    write_i64(out, f.params as i64);

    if f.flags != 0 {
        out.push_str(", eflags: 0x");
        write_hex_u64(out, f.raw_flags as u64);

        if f.flags & ir::LINKED != 0 {
            out.push_str(" linked");
        }

        if f.flags & ir::CLASS_LINKED != 0 {
            out.push_str(" class_linked");
        }

        if f.flags & ir::VE != 0 {
            out.push_str(" variadic");
        }
    }

    out.push_str("\n// Checksum 0x");
    write_hex_u64(out, f.checksum);
    out.push_str(", Offset: 0x");
    write_hex_u64(out, f.address as u64);
    out.push_str("\n// Size: 0x");
    write_hex_u64(out, (f.end - f.address) as u64);
    out.push_str("\nfunction ");

    if f.flags & ir::PRIVATE != 0 {
        out.push_str("private ");
    }

    if f.flags & ir::AUTOEXEC != 0 {
        match autoexec {
            Some(n) => {
                out.push_str("autoexec(");
                write_i64(out, n);
                out.push_str(") ");
            }
            None => out.push_str("autoexec "),
        }
    }

    if f.flags & ir::EVENT != 0 {
        out.push_str("event_handler[");
        names.write_tmp(out, "event", f.file_ns);
        out.push_str("] ");
    }

    names.write_tmp(out, "function", f.name);
    let params = d.ctx.params();
    if params.is_empty() {
        out.push_str("()\n");

        return;
    }

    out.push_str("( ");
    let mut first = true;
    for local in params.iter().rev() {
        if local.flags & 0x80 != 0 && !d.ctx.defaults.contains_key(&local.name) {
            continue;
        }

        if !first {
            out.push_str(", ");
        }

        first = false;
        if local.flags & VAR_VARIADIC != 0 {
            out.push_str("...");
        } else {
            if local.flags & VAR_ARRAY_REF != 0 {
                out.push('&');
            } else if local.flags & VAR_T9_REF != 0 && script.vm != ir::Vm::T8(0x36) {
                out.push('*');
            }

            names.write_tmp(out, "var", local.name);
        }

        if let Some(def) = d.ctx.defaults.get(&local.name) {
            out.push_str(" = ");
            let mut p = Printer {
                names,
                out,
                padding: 0,
                labels: &d.labels,
                written: BTreeSet::new(),
                dev_end: None,
            };

            p.write_expr(def);
        }
    }

    out.push_str(" )\n");
}
