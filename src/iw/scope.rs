use crate::text::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Abort {
    #[default]
    None = 0,
    Continue = 1,
    Break = 2,
    Return = 3,
}

#[derive(Clone, Debug)]
pub struct Var {
    pub name: Text,
    pub create: u8,
    pub init: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub abort: Abort,
    pub loc_cont: Text,
    pub loc_break: Text,
    pub create_count: u32,
    pub public_count: u32,
    pub parent: usize,
    pub leaves: bool,
    pub breaks: bool,
    pub dead: bool,
    pub vars: Vec<Var>,
}

impl Scope {
    pub fn find(&self, start: usize, name: &str) -> Option<usize> {
        self.vars.iter().skip(start).position(|v| v.name == name).map(|i| i + start)
    }

    pub fn depth(&self, at: usize) -> u8 {
        self.create_count.wrapping_sub(1).wrapping_sub(at as u32) as u8
    }
}

pub fn transfer(arena: &mut [Scope], parent: usize, child: usize) {
    let vars = std::mem::take(&mut arena[parent].vars);
    let create = arena[parent].create_count;
    let loc_break = arena[parent].loc_break.clone();
    let loc_cont = arena[parent].loc_cont.clone();
    let c = &mut arena[child];
    c.abort = Abort::None;
    c.loc_break = loc_break;
    c.loc_cont = loc_cont;

    let mut i = 0usize;
    while (i as u32) < c.public_count || (i as u32) < create {
        let Some(var) = vars.get(i) else {
            break;
        };

        match c.find(i, &var.name) {
            None => {
                c.public_count += 1;
                let at = i.min(c.vars.len());
                c.vars.insert(at, var.clone());
            }
            Some(pos) => {
                if pos > i {
                    c.vars[i..=pos].rotate_right(1);
                }

                c.vars[i].init = var.init;
                if c.public_count <= pos as u32 {
                    c.public_count += 1;
                }
            }
        }

        i += 1;
    }

    c.create_count = create;
    arena[parent].vars = vars;
}

pub fn copy(arena: &mut [Scope], parent: usize, child: usize) {
    let vars = arena[parent].vars.clone();
    let create = arena[parent].create_count;
    let c = &mut arena[child];
    c.vars = vars;
    c.create_count = create;
    c.public_count = 0;
    c.parent = parent;
}

pub fn append(arena: &mut [Scope], parent: usize, childs: &[usize]) {
    let Some(first) = childs.first() else {
        return;
    };

    let vars = std::mem::take(&mut arena[*first].vars);
    for var in &vars {
        if arena[parent].find(0, &var.name).is_some() {
            continue;
        }

        let every = childs[1..].iter().all(|c| c == first || arena[*c].find(0, &var.name).is_some());
        if every {
            arena[parent].vars.push(var.clone());
        }
    }

    arena[*first].vars = vars;
}

pub fn merge(arena: &mut [Scope], parent: usize, childs: &[usize]) {
    let vars = std::mem::take(&mut arena[parent].vars);
    for &child in childs {
        arena[child].public_count = vars.len() as u32;
        order(&mut arena[child], &vars);
    }

    arena[parent].vars = vars;
}

fn order(child: &mut Scope, vars: &[Var]) {
    for (j, var) in vars.iter().enumerate() {
        match child.find(j, &var.name) {
            None => {
                let at = j.min(child.vars.len());
                child.vars.insert(at, var.clone());
            }
            Some(pos) if pos > j => child.vars[j..=pos].rotate_right(1),
            Some(_) => {}
        }
    }
}

pub fn mark_breaks(arena: &mut [Scope], parent: usize, childs: &[usize]) {
    for &child in childs {
        let mut at = child;
        while at != parent && !arena[at].breaks {
            arena[at].breaks = true;
            at = arena[at].parent;
        }
    }
}

pub fn order_kept(arena: &mut [Scope], from: usize, child: usize) {
    let vars = std::mem::take(&mut arena[from].vars);
    let count = vars.len().min(arena[from].public_count as usize);
    order(&mut arena[child], &vars[..count]);
    arena[from].vars = vars;
}

pub fn init_one(arena: &mut [Scope], parent: usize, child: usize) {
    let count = arena[child].create_count;
    let p = &mut arena[parent];
    p.create_count = count;

    for var in p.vars.iter_mut().take(count as usize) {
        var.init = true;
    }
}

pub fn init_many(arena: &mut [Scope], parent: usize, childs: &[usize]) {
    let Some(count) = childs.iter().map(|c| arena[*c].public_count).min() else {
        return;
    };

    arena[parent].create_count = count;
    for i in 0..count as usize {
        let held = arena[parent].vars.get(i).is_some_and(|v| v.init);
        if held || i >= arena[parent].vars.len() {
            continue;
        }

        let every = childs.iter().all(|c| arena[*c].vars.get(i).is_some_and(|v| v.init));
        if every {
            arena[parent].vars[i].init = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str, create: u8, init: bool) -> Var {
        Var {
            name: name.into(),
            create,
            init,
        }
    }

    #[test]
    fn transfer_puts_parent_first() {
        let mut arena = vec![Scope::default(), Scope::default()];
        arena[0].vars = vec![var("a", 0, true), var("b", 1, true)];
        arena[0].create_count = 2;
        arena[1].vars = vec![var("c", 2, false), var("b", 1, false)];
        transfer(&mut arena, 0, 1);
        let names: Vec<&str> = arena[1].vars.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, vec!["a", "b", "c"]);
        assert!(arena[1].vars[1].init);
        assert_eq!(arena[1].create_count, 2);
    }

    #[test]
    fn append_keeps_what_all_made() {
        let mut arena = vec![Scope::default(), Scope::default(), Scope::default()];
        arena[1].vars = vec![var("x", 0, false), var("y", 1, false)];
        arena[2].vars = vec![var("y", 1, false)];
        append(&mut arena, 0, &[1, 2]);
        assert_eq!(arena[0].vars.len(), 1);
        assert_eq!(arena[0].vars[0].name, "y");
    }
}
