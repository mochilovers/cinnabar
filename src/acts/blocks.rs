use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use super::asm::Ctx;
use super::node::*;
use super::unset::Reads;

pub fn shape(ctx: &mut Ctx, block: &mut Block) {
    default_params(ctx, &mut block.stmts);
    dev_blocks(&mut block.stmts);
    switch_tables(&mut block.stmts);
    foreach(ctx, &mut block.stmts);
    loops(&mut block.stmts, &mut Vec::new());

    let mut targets = BTreeSet::new();
    visit_jumps(&block.stmts, &mut |j| {
        targets.insert(j.target);
    });

    special(ctx, &mut block.stmts, &targets);
    for_loops(&mut block.stmts);
    switch_chains(ctx, &mut block.stmts, &mut Vec::new());
    ifs(&mut block.stmts, &mut Vec::new());
    bool_return(ctx, &mut block.stmts);
}

#[inline]
fn inside(stmt: &mut Stmt, pass: &mut dyn FnMut(&mut Vec<Stmt>)) {
    stmt.node.visit_blocks_mut(|b| pass(&mut b.stmts));
}

#[derive(Clone, Copy)]
pub struct Frame {
    brk: i32,
    cont: Option<i32>,
}

fn frame_of(node: &Node) -> Option<Frame> {
    match node {
        Node::While { brk, cont, .. } | Node::DoWhile { brk, cont, .. } | Node::For { brk, cont, .. } | Node::Foreach { brk, cont, .. } => {
            Some(Frame {
                brk: *brk,
                cont: Some(*cont),
            })
        }
        Node::Switch { brk, .. } => Some(Frame { brk: *brk, cont: None }),
        _ => None,
    }
}

fn special_target(frames: &[Frame], target: i32) -> bool {
    frames.last().is_some_and(|f| f.brk == target) || frames.iter().rev().find_map(|f| f.cont) == Some(target)
}

#[inline]
fn inside_framed(stmt: &mut Stmt, frames: &mut Vec<Frame>, pass: &mut dyn FnMut(&mut Vec<Stmt>, &mut Vec<Frame>)) {
    let frame = frame_of(&stmt.node);
    if let Some(f) = frame {
        frames.push(f);
    }

    stmt.node.visit_blocks_mut(|b| pass(&mut b.stmts, frames));
    if frame.is_some() {
        frames.pop();
    }
}

fn default_params(ctx: &mut Ctx, stmts: &mut Vec<Stmt>) {
    let params: Vec<u64> = ctx.params().iter().map(|p| p.name).collect();
    let mut header = 0;
    while header + 1 < stmts.len() {
        let Some(j) = stmts[header].node.jump() else { break };
        let name = match (j.kind, j.cond.as_deref()) {
            (JumpKind::OnTrue, Some(Node::IsDefined(v))) => v.var(),
            (JumpKind::OnDefined, Some(v)) => v.var(),
            _ => None,
        };

        let Some(name) = name else { break };
        let Node::Set { sides, op: None, .. } = &stmts[header + 1].node else {
            break;
        };

        if sides[0].var() != Some(name) || !params.contains(&name) || ctx.defaults.contains_key(&name) {
            break;
        }

        if stmts.get(header + 2).is_some_and(|s| s.loc != j.target) {
            break;
        }

        let later = params.iter().take_while(|param| **param != name).copied();
        let mut reads = Reads {
            locals: later.chain([name]).collect(),
            ..Reads::default()
        };

        reads.node(&sides[1]);
        if ctx.vm.iw() && !reads.unset.is_empty() {
            break;
        }

        ctx.defaults.insert(name, sides[1].clone());
        header += 2;
    }

    stmts.drain(..header);
}

fn dev_blocks(stmts: &mut Vec<Stmt>) {
    let mut i = 0;
    while i < stmts.len() {
        inside(&mut stmts[i], &mut dev_blocks);
        let end = match &stmts[i].node {
            Node::Jump(j) if j.kind == JumpKind::Dev && j.target > j.at => j.target,
            _ => {
                i += 1;
                continue;
            }
        };

        let mut dev = Block::new(BlockKind::Dev);
        let mut end_idx = i + 1;
        while end_idx < stmts.len() && stmts[end_idx].loc < end {
            end_idx += 1;
        }

        dev.stmts = stmts.drain(i + 1..end_idx).collect();
        if stmts.get(i + 1).is_some_and(|s| s.loc == end) {
            dev.stmts.push(Stmt::mark("emptypos_enddev", end));
        }

        for inner in &mut dev.stmts {
            if inner.node.jump().is_some_and(|j| j.kind == JumpKind::Dev && j.target > j.at) {
                inner.node = Node::Empty("emptypos_dev");
            }
        }

        stmts[i].node = Node::Block(dev);
        i += 1;
    }
}

fn switch_tables(stmts: &mut Vec<Stmt>) {
    let mut i = 0;
    while i < stmts.len() {
        inside(&mut stmts[i], &mut switch_tables);
        let Node::SwitchPre { value, cases, end } = &stmts[i].node else {
            i += 1;
            continue;
        };

        let (value, end) = ((**value).clone(), *end);
        let mut cases = cases.clone();
        cases.sort_by_key(|(_, at)| *at);

        let mut out = Vec::new();
        for (n, (case, at)) in cases.iter().enumerate() {
            let until = cases.get(n + 1).map_or(end, |(_, next)| *next);
            let mut block = Block::new(BlockKind::Padding);
            let mut end_idx = i + 1;
            while end_idx < stmts.len() && stmts[end_idx].loc < until && stmts[end_idx].loc >= *at {
                end_idx += 1;
            }

            block.stmts = stmts.drain(i + 1..end_idx).collect();
            if n + 1 < cases.len() && stmts.get(i + 1).is_some() {
                block.stmts.push(Stmt::mark("emptypos_switchnext", until));
            }

            switch_tables(&mut block.stmts);
            out.push((case.clone(), block));
        }

        stmts[i].node = Node::Switch {
            value: Rc::new(value),
            cases: out,
            brk: end,
        };

        i += 1;
    }
}

fn call_to(node: &Node, name: u64) -> Option<&[Node]> {
    match node {
        Node::Call {
            kind: CallKind::Function,
            flags: 0,
            operands,
        } => match operands.first() {
            Some(Node::FuncRef { func, .. }) if *func == name => Some(&operands[1..]),
            _ => None,
        },
        _ => None,
    }
}

fn set_of(node: &Node) -> Option<(u64, &Node, bool)> {
    match node {
        Node::Set { sides, op: None, cached } => Some((sides[0].var()?, &sides[1], *cached)),
        _ => None,
    }
}

struct Each {
    key: Option<u64>,
    value: u64,
    body: Range<usize>,
    end: usize,
    brk: i32,
    cont: i32,
    mark: i32,
}

fn foreach(ctx: &mut Ctx, stmts: &mut Vec<Stmt>) {
    let mut i = 0;
    while i < stmts.len() {
        inside(&mut stmts[i], &mut |s| foreach(ctx, s));
        let each = match ctx.vm.foreach_calls() {
            true => foreach_keys(ctx, stmts, i).or_else(|| foreach_iw(ctx, stmts, i)),
            false => foreach_t8(ctx, stmts, i),
        };

        let (Some(each), Some((_, array, _))) = (each, set_of(&stmts[i].node)) else {
            i += 1;
            continue;
        };

        let array = Rc::new(array.clone());
        let after = each.end - each.body.len();
        let mut body = cut(stmts, each.body, BlockKind::Default, "emptypos_foreachcontinue", each.mark);
        stmts.drain(i + 1..after);
        foreach(ctx, &mut body.stmts);

        stmts[i].node = Node::Foreach {
            key: each.key,
            value: each.value,
            array,
            body,
            brk: each.brk,
            cont: each.cont,
        };
    }
}

fn cut(stmts: &mut Vec<Stmt>, range: Range<usize>, kind: BlockKind, mark: &'static str, loc: i32) -> Block {
    let mut block = Block::new(kind);
    block.stmts.reserve_exact(range.len() + 1);
    block.stmts.extend(stmts.drain(range));
    block.stmts.push(Stmt::mark(mark, loc));

    block
}

#[inline]
fn index_at(stmts: &[Stmt], from: usize, loc: i32) -> usize {
    from + stmts[from..].partition_point(|s| s.loc < loc)
}

fn foreach_iw(ctx: &Ctx, stmts: &[Stmt], i: usize) -> Option<Each> {
    let first = ctx.temps.getfirstarraykey;
    let next = ctx.temps.getnextarraykey;
    if i + 4 > stmts.len() {
        return None;
    }

    let Some((arr, _, true)) = set_of(&stmts[i].node) else {
        return None;
    };

    let Some((key, init, true)) = set_of(&stmts[i + 1].node) else {
        return None;
    };

    if !call_to(init, first).is_some_and(|a| a.len() == 1 && a[0].var() == Some(arr)) {
        return None;
    }

    let cond = stmts[i + 2].node.jump()?;
    let it = stmts[i + 2].loc;
    if cond.kind != JumpKind::OnFalse || !matches!(cond.cond.as_deref(), Some(Node::IsDefined(k)) if k.var() == Some(key)) {
        return None;
    }

    let Some((value, item, true)) = set_of(&stmts[i + 3].node) else {
        return None;
    };

    if !matches!(item, Node::Index(parts) if parts[0].var() == Some(arr) && parts[1].var() == Some(key)) {
        return None;
    }

    let brk = cond.target;
    let end = index_at(stmts, i + 4, brk);
    if end >= stmts.len() || stmts[end].loc != brk || end < i + 6 {
        return None;
    }

    let Some((k2, step, true)) = set_of(&stmts[end - 2].node) else {
        return None;
    };

    if k2 != key || !call_to(step, next).is_some_and(|a| a.len() == 2 && a[0].var() == Some(arr) && a[1].var() == Some(key)) {
        return None;
    }

    if !matches!(stmts[end - 1].node.jump(), Some(j) if j.kind == JumpKind::Goto && j.target == it) {
        return None;
    }

    let clears = |at: usize, name: u64| match stmts.get(at).and_then(|s| set_of(&s.node)) {
        Some((cleared, Node::Undefined, false)) => cleared == name,
        _ => false,
    };

    let cleared = clears(end, key) && clears(end + 1, arr);
    let refs = ctx.refs.get(&key).copied().unwrap_or(0);
    let unread = ctx.temps.each_keys.contains(&key) && refs <= 5 + i32::from(cleared);
    let cont = stmts[end - 2].loc;

    Some(Each {
        key: (!ctx.temps.is_rnd(key) && !unread).then_some(key),
        value,
        body: i + 4..end - 2,
        end: if cleared { end + 2 } else { end },
        brk,
        cont,
        mark: cont,
    })
}

fn foreach_keys(ctx: &Ctx, stmts: &[Stmt], i: usize) -> Option<Each> {
    if i + 7 > stmts.len() {
        return None;
    }

    let (arr, _, _) = set_of(&stmts[i].node)?;
    let defined = match stmts[i + 1].node.jump() {
        Some(j) if j.kind == JumpKind::OnFalse && j.target > j.at => j,
        _ => return None,
    };

    if !matches!(defined.cond.as_deref(), Some(Node::IsDefined(a)) if a.var() == Some(arr)) {
        return None;
    }

    let (keys, init, _) = set_of(&stmts[i + 2].node)?;
    if !call_to(init, ctx.temps.getarraykeys).is_some_and(|a| a.len() == 1 && a[0].var() == Some(arr)) {
        return None;
    }

    let (at, zero, _) = set_of(&stmts[i + 3].node)?;
    if zero.int() != Some(0) {
        return None;
    }

    match stmts[i + 4].node.jump() {
        Some(j) if j.kind == JumpKind::OnFalse && matches!(j.cond.as_deref(), Some(Node::Binary { op: "<", .. })) => {}
        _ => return None,
    }

    let (key, item, _) = set_of(&stmts[i + 5].node)?;
    if !matches!(item, Node::Index(parts) if parts[0].var() == Some(keys) && parts[1].var() == Some(at)) {
        return None;
    }

    let (value, item, _) = set_of(&stmts[i + 6].node)?;
    if !matches!(item, Node::Index(parts) if parts[0].var() == Some(arr) && parts[1].var() == Some(key)) {
        return None;
    }

    let cont = match stmts.get(i + 7).map(|s| &s.node) {
        Some(Node::Jump(j)) if j.kind == JumpKind::OnFalse => j.target,
        Some(Node::If { .. }) => stmts.get(i + 8)?.loc,
        _ => return None,
    };

    let inc = index_at(stmts, i + 8, cont);
    if inc + 2 > stmts.len() || !matches!(stmts[inc].node, Node::Delta { .. }) {
        return None;
    }

    if !matches!(stmts[inc + 1].node.jump(), Some(j) if j.kind == JumpKind::Goto) {
        return None;
    }

    let names = [arr, keys, at, key, value];
    let mut end = inc + 2;
    while end < stmts.len() && matches!(set_of(&stmts[end].node), Some((n, Node::Undefined, false)) if names.contains(&n)) {
        end += 1;
    }

    let brk = stmts.get(inc + 2).map(|s| s.loc)?;
    let cont = stmts[inc].loc;
    let key = (ctx.refs.get(&key).copied().unwrap_or(0) > 3).then_some(key);

    Some(Each {
        key,
        value,
        body: i + 8..inc,
        end,
        brk,
        cont,
        mark: cont,
    })
}

fn foreach_t8(ctx: &Ctx, stmts: &[Stmt], i: usize) -> Option<Each> {
    let t9 = matches!(ctx.vm, super::ir::Vm::T9(_));
    let size = if t9 { 4 } else { 3 };
    if i + 2 + size >= stmts.len() {
        return None;
    }

    set_of(&stmts[i].node)?;
    let (it, init, _) = set_of(&stmts[i + 1].node)?;
    if !matches!(
        init,
        Node::Mult {
            kind: MultKind::FirstArray,
            ..
        }
    ) {
        return None;
    }

    let cond = stmts[i + 2].node.jump()?;
    let cond_loc = stmts[i + 2].loc;
    if cond.kind != JumpKind::OnFalse {
        return None;
    }

    let (key, value, head) = match t9 {
        true => {
            let (key, _, _) = set_of(&stmts[i + 3].node)?;
            let (value, _, _) = set_of(&stmts[i + 4].node)?;
            set_of(&stmts[i + 5].node)?;

            (key, value, 6)
        }
        false => {
            let (value, _, _) = set_of(&stmts[i + 3].node)?;
            let next_ok = match &stmts[i + 4].node {
                Node::Mult {
                    kind: MultKind::NextArray, ..
                } => true,
                Node::Set { sides, .. } => matches!(
                    sides[1],
                    Node::Mult {
                        kind: MultKind::NextArray,
                        ..
                    }
                ),
                _ => false,
            };

            if !next_ok {
                return None;
            }

            (it, value, 5)
        }
    };

    let brk = cond.target;
    let end = index_at(stmts, i + head, brk);
    if end > stmts.len() || end < i + head + 2 {
        return None;
    }

    let back = match &stmts[end - 1].node {
        Node::End | Node::Return(_) => true,
        n => matches!(n.jump(), Some(j) if j.kind == JumpKind::Goto && (j.target == cond_loc || j.target == brk)),
    };

    if !back {
        return None;
    }

    let (last, cont, mark) = match set_of(&stmts[end - 2].node) {
        Some(_) => (end - 2, stmts[end - 2].loc, stmts[end - 2].loc),
        None => (end, stmts[end - 1].loc, stmts.get(end).map_or(brk, |s| s.loc)),
    };

    let refs = ctx.refs.get(&key).copied().unwrap_or(0);
    let used = match t9 {
        true => refs > 1 || ctx.temps.acts && !ctx.temps.is_rnd(key),
        false => refs > 5,
    };

    Some(Each {
        key: used.then_some(key),
        value,
        body: i + head..last,
        end,
        brk,
        cont,
        mark,
    })
}

fn visit_jumps(stmts: &[Stmt], f: &mut impl FnMut(&Jump)) {
    for s in stmts {
        if let Node::Jump(j) = &s.node {
            f(j);
        }

        s.node.visit_blocks(|b| visit_jumps(&b.stmts, f));
    }
}

fn has_jump(stmts: &[Stmt], pred: &impl Fn(&Jump) -> bool) -> bool {
    for s in stmts {
        if let Node::Jump(j) = &s.node
            && pred(j)
        {
            return true;
        }

        let mut hit = false;
        s.node.visit_blocks(|b| {
            if !hit && has_jump(&b.stmts, pred) {
                hit = true;
            }
        });

        if hit {
            return true;
        }
    }

    false
}

pub fn jump_condition(j: &Jump, reversed: bool) -> Node {
    let cond = j.cond.as_deref().cloned().unwrap_or(Node::Word("<error cond>"));

    match (j.kind, reversed) {
        (JumpKind::GreaterThan | JumpKind::LessThan, true) => match cond {
            Node::Binary { sides, .. } => {
                let op = if j.kind == JumpKind::GreaterThan { "<" } else { ">" };

                Node::Binary { op, sides, boolish: true }
            }
            other => other,
        },
        (JumpKind::OnDefined, true) => Node::not(Node::IsDefined(Rc::new(cond))),
        (JumpKind::OnDefined, false) => Node::IsDefined(Rc::new(cond)),
        (JumpKind::OnTrue, true) => Node::not(cond),
        (JumpKind::OnFalse, false) => Node::not(cond),
        _ => cond,
    }
}

fn loops(stmts: &mut Vec<Stmt>, frames: &mut Vec<Frame>) {
    let mut i = 0;
    while i < stmts.len() {
        inside_framed(&mut stmts[i], frames, &mut loops);
        let start = match stmts[i].node.jump() {
            Some(j)
                if j.back()
                    && j.kind != JumpKind::Dev
                    && j.kind != JumpKind::EndSwitch
                    && !(j.kind == JumpKind::Goto && special_target(frames, j.target)) =>
            {
                j.target
            }
            _ => {
                i += 1;
                continue;
            }
        };

        let k = (i..stmts.len())
            .filter(|&m| stmts[m].node.jump().is_some_and(|j| j.target == start))
            .max()
            .unwrap_or(i);

        let Some(s) = (0..=k).find(|&m| stmts[m].loc >= start).filter(|&m| stmts[m].loc == start) else {
            i += 1;
            continue;
        };

        let end_jump = stmts[k].node.jump().cloned().expect("a jump");
        let end_loc = stmts[k].loc;
        let brk = stmts.get(k + 1).map_or(i32::MAX, |n| n.loc);
        match end_jump.kind {
            JumpKind::Goto => {
                let cond = match stmts[s].node.jump() {
                    Some(c) if c.kind.conditional() && c.target == brk && s < k => Some(jump_condition(c, true).into_bool()),
                    _ => None,
                };

                let first = s + usize::from(cond.is_some());
                if (first..k).any(|m| stmts[m].node.jump().is_some_and(|j| j.kind.conditional() && j.target == brk)) {
                    i += 1;
                    continue;
                }

                let body = cut(stmts, first..k, BlockKind::Default, "emptypos_inf_end", end_loc);
                let at_start = cond.is_none() && has_jump(&body.stmts, &|j| j.target == start && !j.kind.conditional());
                let cont = match cond.is_some() || at_start {
                    true => start,
                    false => end_loc,
                };

                let node = Node::While {
                    cond: cond.map(Rc::new),
                    body,
                    at_start,
                    brk,
                    cont,
                };

                if first > s {
                    stmts.remove(s);
                }

                stmts[s] = Stmt { node, loc: start };
                inside_framed(&mut stmts[s], frames, &mut loops);
                i = s + 1;
            }
            kind if kind.conditional() => {
                let cond = jump_condition(&end_jump, false).into_bool();
                let body = cut(stmts, s..k, BlockKind::Default, "emptypos_whileend", end_loc);
                stmts[s] = Stmt {
                    node: Node::DoWhile {
                        cond: Rc::new(cond),
                        body,
                        brk,
                        cont: end_loc,
                    },
                    loc: start,
                };

                inside_framed(&mut stmts[s], frames, &mut loops);
                i = s + 1;
            }
            _ => i += 1,
        }
    }
}

fn special(ctx: &mut Ctx, stmts: &mut Vec<Stmt>, targets: &BTreeSet<i32>) {
    let mut i = 0;
    while i < stmts.len() {
        inside(&mut stmts[i], &mut |s| special(ctx, s, targets));
        if ctx.vm.iw() && i > 0 && unpack(ctx, stmts, i, targets) {
            continue;
        }

        if let Node::Block(db) = &stmts[i].node
            && db.kind == BlockKind::Dev
            && let Some(only) = db.only()
            && let Node::Call {
                kind: CallKind::Function,
                flags,
                operands,
            } = &only.node
            && let Some(Node::FuncRef { func, ns: 0, .. }) = operands.get(usize::from(flags & SELF_CALL != 0))
            && ctx.temps.dev_calls.contains(&(func & DEV_MASK))
        {
            stmts[i].node = only.node.clone();
        }

        i += 1;
    }

    for s in stmts.iter_mut() {
        set_ops(&mut s.node);
    }
}

const DEV_MASK: u64 = 0x0FFF_FFFF_FFFF_FFFF;

fn set_ops(node: &mut Node) {
    if let Node::Set { sides, op: op @ None, .. } = node
        && let Node::Binary { op: bop, sides: parts, .. } = &sides[1]
        && matches!(*bop, "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<<" | ">>")
        && sides[0].same(&parts[0])
    {
        let bop = *bop;
        let right = &mut Rc::make_mut(sides)[1];
        let Node::Binary { sides: parts, .. } = std::mem::replace(right, Node::Undefined) else {
            unreachable!()
        };

        [_, *right] = Rc::unwrap_or_clone(parts);
        *op = Some(bop);
    }

    node.visit_children_mut(set_ops);
}

fn unpack(ctx: &mut Ctx, stmts: &mut Vec<Stmt>, i: usize, targets: &BTreeSet<i32>) -> bool {
    let Some((t, _, _)) = set_of(&stmts[i - 1].node) else {
        return false;
    };

    let Some(&refs) = ctx.refs.get(&t) else { return false };
    if refs <= 1 || i + refs as usize - 1 > stmts.len() {
        return false;
    }

    let n = refs as usize - 1;
    if stmts[i..i + n].iter().any(|s| targets.contains(&s.loc)) {
        return false;
    }

    let mut latest = n;
    for s in &stmts[i..i + n] {
        let Some((_, right, _)) = set_of(&s.node) else { return false };
        let Node::Index(parts) = right else { return false };
        if parts[0].var() != Some(t) || parts[1].int() != Some(latest as i64 - 1) {
            return false;
        }

        latest -= 1;
    }

    let mut names = Vec::new();
    for j in (i..i + n).rev() {
        let Some((name, _, _)) = set_of(&stmts[j].node) else { return false };
        names.push((
            Some(Node::Int {
                value: names.len() as i64,
                boolish: false,
            }),
            Node::Var(name),
        ));
    }

    stmts.drain(i..i + n);
    if let Node::Set { sides, .. } = &mut stmts[i - 1].node {
        Rc::make_mut(sides)[0] = Node::Array(names);
    }

    true
}

fn switch_chains(ctx: &mut Ctx, stmts: &mut Vec<Stmt>, frames: &mut Vec<Frame>) {
    let mut i = 0;
    while i < stmts.len() {
        inside_framed(&mut stmts[i], frames, &mut |s, f| switch_chains(ctx, s, f));
        if !switch_chain(ctx, stmts, i, frames) {
            i += 1;
        }
    }
}

fn switch_chain(ctx: &Ctx, stmts: &mut Vec<Stmt>, i: usize, frames: &[Frame]) -> bool {
    let Some((t, value, _)) = set_of(&stmts[i].node) else {
        return false;
    };

    if !ctx.temps.is_rnd(t) {
        return false;
    }

    let mut j = i + 1;
    let mut cases: Vec<(Node, i32)> = Vec::new();
    while let Some(jump) = stmts.get(j).and_then(|s| s.node.jump()) {
        match (jump.kind, jump.cond.as_deref()) {
            (JumpKind::OnTrue, Some(Node::Binary { op: "==", sides, .. })) if sides[1].var() == Some(t) && jump.target > jump.at => {
                cases.push((sides[0].clone(), jump.target));
                j += 1;
            }
            _ => break,
        }
    }

    let Some(goto) = stmts
        .get(j)
        .and_then(|s| s.node.jump())
        .filter(|g| g.kind == JumpKind::Goto && g.target > g.at)
    else {
        return false;
    };

    let default = goto.target;
    j += 1;

    let Some(body_start) = stmts.get(j).map(|s| s.loc) else {
        return false;
    };

    if !cases.is_sorted_by_key(|c| c.1) || cases.iter().any(|c| c.1 < body_start) || default < body_start {
        return false;
    }

    let end = chain_end(&stmts[..i], &stmts[j..], &cases, default, frames);
    let e = index_at(stmts, j, end);
    if !(e == stmts.len() || stmts[e].loc == end) {
        return false;
    }

    let mut labels: Vec<(Option<Node>, i32)> = cases.into_iter().map(|(v, at)| (Some(v), at)).collect();
    if default != end || labels.is_empty() {
        let at = labels.iter().position(|(_, l)| *l > default).unwrap_or(labels.len());
        labels.insert(at, (None, default));
    }

    let value = value.clone();
    let body: Vec<Stmt> = stmts.drain(j..e).collect();
    let mut body_it = body.into_iter().peekable();
    let mut out = Vec::with_capacity(labels.len());
    for n in 0..labels.len() {
        let until = labels.get(n + 1).map_or(end, |l| l.1);
        let mut block = Block::new(BlockKind::Padding);
        while body_it.peek().is_some_and(|s| s.loc < until) {
            block.stmts.push(body_it.next().unwrap());
        }

        block.stmts.push(Stmt::mark("emptypos_switchnext", until));
        out.push((labels[n].0.clone(), block));
    }

    stmts.drain(i + 1..j);
    stmts[i].node = Node::Switch {
        value: Rc::new(value),
        cases: out,
        brk: end,
    };

    true
}

fn chain_end(before: &[Stmt], body: &[Stmt], cases: &[(Node, i32)], default: i32, frames: &[Frame]) -> i32 {
    let cont = frames.iter().rev().find_map(|f| f.cont);
    let last = cases.iter().map(|c| c.1).max().unwrap_or(default).max(default);
    let mut end = last;
    let mut continued = None;
    for stmt in body {
        if stmt.loc >= end {
            break;
        }

        visit_jumps(std::slice::from_ref(stmt), &mut |j| {
            if j.kind.conditional() || j.target <= end || !body.iter().any(|s| s.loc == j.target) {
                return;
            }

            match cont == Some(j.target) {
                true => continued = cont,
                false => end = j.target,
            }
        });
    }

    let (upper, tail) = body.split_at(index_at(body, 0, last));
    let breaks = upper.iter().enumerate().any(|(n, s)| {
        let follows_return = n > 0 && matches!(upper[n - 1].node, Node::End | Node::Return(_));
        let ends_a_case = upper.get(n + 1).is_none_or(|next| cases.iter().any(|c| c.1 == next.loc));

        s.node.jump().is_some_and(|j| !j.kind.conditional() && j.target == last) && (!follows_return || ends_a_case)
    });

    if end != last || breaks {
        return end;
    }

    let closings = tail.array_windows().filter_map(|[s, next]| {
        let closes = s.node.jump().is_some_and(|j| j.kind == JumpKind::Goto && j.target == next.loc);

        closes.then_some(next.loc)
    });

    let closed = |to: i32| {
        let within = &tail[..index_at(tail, 0, to)];
        let leaves = has_jump(within, &|j| j.target > to && (j.kind.conditional() || cont != Some(j.target)));

        !leaves && !has_jump(before, &|j| j.target >= last && j.target < to)
    };

    continued.into_iter().chain(closings).find(|&to| closed(to)).unwrap_or(end)
}

fn delta_on(node: &Node, name: u64) -> bool {
    match node {
        Node::Delta { target, .. } => target.var() == Some(name),
        Node::Set { sides, .. } => sides[0].var() == Some(name),
        _ => false,
    }
}

fn for_loops(stmts: &mut [Stmt]) {
    for i in 0..stmts.len() {
        inside(&mut stmts[i], &mut |s| for_loops(s));
        if i > 0 {
            for_loop(stmts, i);
        }
    }
}

fn for_loop(stmts: &mut [Stmt], i: usize) {
    let Node::While { body, at_start: false, .. } = &stmts[i].node else {
        return;
    };

    let Some((name, _, _)) = set_of(&stmts[i - 1].node) else {
        return;
    };

    let start = stmts[i].loc;
    let Some(last) = body.stmts.iter().rposition(|s| !matches!(s.node, Node::Empty(_))) else {
        return;
    };

    let past = body.stmts.get(last + 1).map(|s| s.loc);
    if !delta_on(&body.stmts[last].node, name) || has_jump(&body.stmts, &|j| j.target == start || Some(j.target) == past) {
        return;
    }

    if has_jump(&stmts[..i], &|j| j.target == start) {
        return;
    }

    let Node::While { cond, mut body, brk, .. } = std::mem::replace(&mut stmts[i].node, Node::End) else {
        unreachable!()
    };

    let step = std::mem::replace(&mut body.stmts[last].node, Node::Empty("for_continue"));
    let step_loc = body.stmts[last].loc;
    let init = std::mem::replace(&mut stmts[i - 1].node, Node::Empty("for_init"));
    stmts[i].node = Node::For {
        init: Rc::new(init),
        cond,
        step: Rc::new(step),
        body,
        brk,
        cont: step_loc,
    };
}

fn ifs(stmts: &mut Vec<Stmt>, frames: &mut Vec<Frame>) {
    let mut i = 0;
    while i < stmts.len() {
        inside_framed(&mut stmts[i], frames, &mut ifs);
        let j = match stmts[i].node.jump() {
            Some(j) if j.kind.conditional() && j.target > j.at => j.clone(),
            _ => {
                i += 1;
                continue;
            }
        };

        let e = index_at(stmts, i + 1, j.target);
        if e >= stmts.len() || stmts[e].loc != j.target {
            i += 1;
            continue;
        }

        let mut otherwise = None;
        let mut then_end = e;
        let over = match stmts[e - 1].node.jump() {
            Some(g)
                if e > i + 1
                    && g.kind == JumpKind::Goto
                    && g.target >= j.target
                    && !special_target(frames, g.target)
                    && !has_jump(&stmts[i + 1..e - 1], &|x| x.target == j.target) =>
            {
                Some(g.target)
            }
            _ => None,
        };

        if let Some(over) = over {
            let e2 = index_at(stmts, e, over);
            if e2 < stmts.len() && stmts[e2].loc == over {
                let mut block = cut(stmts, e..e2, BlockKind::Padding, "emptypos_elselast", over);
                ifs(&mut block.stmts, frames);
                otherwise = Some(block);
                then_end = e - 1;
            }
        }

        let (mark, loc) = match otherwise.is_some() {
            true => ("emptypos_ifend1", stmts[then_end].loc),
            false => ("emptypos_ifend2", j.target),
        };

        let mut then = cut(stmts, i + 1..then_end, BlockKind::Padding, mark, loc);
        if otherwise.is_some() {
            stmts.remove(i + 1);
        }

        ifs(&mut then.stmts, frames);
        let cond = jump_condition(&j, true).into_bool();
        stmts[i].node = Node::If {
            cond: Rc::new(cond),
            then,
            otherwise,
        };

        i += 1;
    }
}

fn bool_return(_ctx: &mut Ctx, stmts: &mut [Stmt]) {
    fn walk(stmts: &[Stmt], any: &mut bool) -> bool {
        for s in stmts {
            match &s.node {
                Node::End => return false,
                Node::Return(v) => {
                    *any = true;
                    if !v.boolish(true) {
                        return false;
                    }
                }
                _ => {}
            }

            let mut ok = true;
            s.node.visit_blocks(|b| {
                if ok && !walk(&b.stmts, any) {
                    ok = false;
                }
            });

            if !ok {
                return false;
            }
        }

        true
    }

    fn convert(stmts: &mut [Stmt]) {
        for s in stmts.iter_mut() {
            if let Node::Return(v) = &mut s.node {
                let inner = std::mem::replace(Rc::make_mut(v), Node::Undefined);
                *v = Rc::new(inner.into_bool());
            }

            s.node.visit_blocks_mut(|b| convert(&mut b.stmts));
        }
    }

    let body = match stmts.split_last_mut() {
        Some((last, rest)) if matches!(last.node, Node::End) => rest,
        _ => stmts,
    };

    let mut any = false;
    if walk(body, &mut any) && any {
        convert(body);
    }
}

pub fn resolve(block: &mut Block, end: i32, faults: &mut Vec<String>) -> BTreeSet<i32> {
    let mut labels = BTreeSet::new();
    let mut frames = vec![Frame { brk: end, cont: None }];
    resolve_in(&mut block.stmts, &mut frames, &mut labels, faults);

    labels
}

fn resolve_in(stmts: &mut [Stmt], frames: &mut Vec<Frame>, labels: &mut BTreeSet<i32>, faults: &mut Vec<String>) {
    for s in stmts.iter_mut() {
        if let Some(j) = s.node.jump_mut() {
            match j.kind {
                JumpKind::Goto | JumpKind::EndSwitch => {
                    let breaks = frames.last().map(|f| f.brk);
                    let continues = frames.iter().rev().find_map(|f| f.cont);
                    j.special = match (breaks == Some(j.target), continues == Some(j.target)) {
                        (true, _) => Special::Break,
                        (_, true) => Special::Continue,
                        _ => {
                            labels.insert(j.target);
                            j.kind = JumpKind::Goto;

                            Special::None
                        }
                    };
                }
                JumpKind::Dev => {
                    labels.insert(j.target);
                }
                _ => faults.push(format!("a conditional jump at {:#x} to {:#x} was left unshaped", j.at, j.target)),
            }
        }

        inside_framed(s, frames, &mut |s, f| resolve_in(s, f, labels, faults));
    }
}
