use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use super::asm::{Ctx, Temps};
use super::blocks;
use super::ir::{self, Function, Name, Script, Text, VAR_ARRAY_REF, VAR_T9_REF, VAR_VARIADIC};
use super::node::{Block, BlockKind, Names, Node, Printer, Stmt};

#[derive(Default)]
pub struct Plan
{
    pub order: Vec<usize>,
    pub autoexec: HashMap<usize, i64>,
    pub includes: Option<Vec<String>>,
}

pub struct Decompiled<'a>
{
    pub ctx: Ctx<'a>,
    pub body: Block,
    pub labels: BTreeSet<i32>,
    pub faults: Vec<String>,
}

pub fn function<'a>(script: &Script, f: &'a Function, temps: &'a Temps) -> Decompiled<'a>
{
    let mut ctx = Ctx::new(script.vm, f, temps);
    ctx.run();
    let mut body = Block {
        kind: BlockKind::Default,
        stmts: std::mem::take(&mut ctx.stmts),
    };
    blocks::shape(&mut ctx, &mut body);
    let end = match body.stmts.last()
    {
        Some(Stmt { node: Node::End, loc }) => *loc,
        _ => (f.end - f.address) as i32,
    };
    let mut faults: Vec<String> = ctx.fault.iter().cloned().collect();
    let labels = blocks::resolve(&mut body, end, &mut faults);
    Decompiled { ctx, body, labels, faults }
}

fn name_text(name: &Name, names: &Names, kind: &str) -> String
{
    match name
    {
        Name::Hash(h) => names.tmp(kind, *h),
        Name::Text(t) => String::from_utf8_lossy(t).replace('/', "\\"),
    }
}

pub fn script(script: &Script, temps: &Temps, plan: &Plan) -> Result<String, String>
{
    let names = Names {
        known: temps.known.clone(),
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
    if script.checksum != 0
    {
        let _ = writeln!(out, "// crc: 0x{:x} ({})", script.checksum, script.checksum);
    }
    out.push('\n');
    let includes: Vec<String> = match &plan.includes
    {
        Some(list) => list.clone(),
        None =>
        {
            let mut list: Vec<String> = script.includes.iter().map(|n| name_text(n, &names, "script")).collect();
            list.sort();
            list
        }
    };
    for inc in &includes
    {
        let _ = writeln!(out, "#using {inc};");
    }
    if !includes.is_empty()
    {
        out.push('\n');
    }
    let order: Vec<usize> = match plan.order.is_empty()
    {
        true => (0..script.functions.len()).collect(),
        false => plan.order.clone(),
    };
    let mut faults = Vec::new();
    let mut ns = 0u64;
    let mut tree: Option<Text> = None;
    for &i in &order
    {
        let f = &script.functions[i];
        if f.vtable
        {
            continue;
        }
        if f.ns != ns
        {
            ns = f.ns;
            let _ = writeln!(out, "#namespace {};\n", names.tmp("namespace", ns));
        }
        let d = function(script, f, temps);
        for fault in &d.faults
        {
            faults.push(format!("{}: {fault}", names.tmp("function", f.name)));
        }
        if let Some(t) = &d.ctx.anim_tree
            && tree.as_ref() != Some(t)
        {
            let quoted = match t
            {
                Text::Plain(b) => super::node::quote(b),
                other => format!("{other:?}"),
            };
            let _ = writeln!(out, "#using_animtree( {quoted} );\n");
            tree = Some(t.clone());
        }
        header(&mut out, script, f, &d, &names, plan.autoexec.get(&i).copied());
        let mut p = Printer {
            names: &names,
            out: &mut out,
            padding: 0,
            labels: &d.labels,
            written: BTreeSet::new(),
        };
        p.block(&d.body, true);
        for label in d.labels.difference(&p.written)
        {
            faults.push(format!(
                "{}: no statement for the label LOC_{label:08x}",
                names.tmp("function", f.name)
            ));
        }
        out.push('\n');
    }
    match faults.is_empty()
    {
        true => Ok(out),
        false => Err(faults.join("\n")),
    }
}

fn header(out: &mut String, script: &Script, f: &Function, d: &Decompiled, names: &Names, autoexec: Option<i64>)
{
    use super::node::{write_hex_u64, write_i64};
    if f.ns != 0
    {
        out.push_str("// Namespace ");
        names.write_tmp(out, "namespace", f.ns);
        if f.file_ns != 0 && script.vm != ir::Vm::T7
        {
            let sep = if script.vm.iw() { " / " } else { "/" };
            let kind = if f.flags & ir::EVENT != 0 { "event" } else { "namespace" };
            out.push_str(sep);
            names.write_tmp(out, kind, f.file_ns);
        }
        out.push('\n');
    }
    out.push_str("// Params ");
    write_i64(out, f.params as i64);
    if f.flags != 0
    {
        out.push_str(", eflags: 0x");
        write_hex_u64(out, f.raw_flags as u64);
        if f.flags & ir::LINKED != 0
        {
            out.push_str(" linked");
        }
        if f.flags & ir::CLASS_LINKED != 0
        {
            out.push_str(" class_linked");
        }
        if f.flags & ir::VE != 0
        {
            out.push_str(" variadic");
        }
    }
    out.push_str("\n// Checksum 0x");
    write_hex_u64(out, f.checksum as u64);
    out.push_str(", Offset: 0x");
    write_hex_u64(out, f.address as u64);
    out.push_str("\n// Size: 0x");
    write_hex_u64(out, (f.end - f.address) as u64);
    out.push_str("\nfunction ");
    if f.flags & ir::PRIVATE != 0
    {
        out.push_str("private ");
    }
    if f.flags & ir::AUTOEXEC != 0
    {
        match autoexec
        {
            Some(n) =>
            {
                out.push_str("autoexec(");
                write_i64(out, n);
                out.push_str(") ");
            }
            None => out.push_str("autoexec "),
        }
    }
    if f.flags & ir::EVENT != 0
    {
        out.push_str("event_handler[");
        names.write_tmp(out, "event", f.file_ns);
        out.push_str("] ");
    }
    names.write_tmp(out, "function", f.name);
    let params = d.ctx.params();
    if params.is_empty()
    {
        out.push_str("()\n");
        return;
    }
    out.push_str("( ");
    let mut first = true;
    for local in params.iter().rev()
    {
        if local.flags & 0x80 != 0 && !d.ctx.defaults.contains_key(&local.name)
        {
            continue;
        }
        if !first
        {
            out.push_str(", ");
        }
        first = false;
        if local.flags & VAR_VARIADIC != 0
        {
            out.push_str("...");
        }
        else
        {
            if local.flags & VAR_ARRAY_REF != 0
            {
                out.push('&');
            }
            else if local.flags & VAR_T9_REF != 0 && script.vm != ir::Vm::T8(0x36)
            {
                out.push('*');
            }
            names.write_tmp(out, "var", local.name);
        }
        if let Some(def) = d.ctx.defaults.get(&local.name)
        {
            out.push_str(" = ");
            let mut p = Printer {
                names,
                out,
                padding: 0,
                labels: &d.labels,
                written: BTreeSet::new(),
            };
            p.write_expr(def);
        }
    }
    out.push_str(" )\n");
}
