use crate::FxSet;

use super::node::{Block, BlockKind, Node, Stmt};

#[derive(Default)]
pub struct Reads {
    pub locals: FxSet<u64>,
    pub set: FxSet<u64>,
    pub unset: Vec<u64>,
    pub dev_only: FxSet<u64>,
    pub dev: bool,
}

impl Reads {
    pub fn block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.node(&stmt.node);
        }
    }

    pub fn starts(self) -> impl Iterator<Item = Stmt> {
        self.unset.into_iter().map(|name| Stmt {
            node: Node::set(Node::Var(name), Node::Undefined),
            loc: -1,
        })
    }

    fn all<'a>(&mut self, nodes: impl IntoIterator<Item = &'a Node>) {
        nodes.into_iter().for_each(|node| self.node(node));
    }

    fn sets(&mut self, name: u64) {
        match self.dev {
            true => {
                if self.set.insert(name) {
                    self.dev_only.insert(name);
                }
            }
            false => {
                self.set.insert(name);
                self.dev_only.remove(&name);
            }
        }
    }

    fn place(&mut self, n: &Node) {
        match n {
            Node::Var(name) => self.sets(*name),
            Node::Index(parts) => {
                self.node(&parts[1]);
                self.place(&parts[0]);
            }
            Node::Array(items) => items.iter().for_each(|(_, value)| self.place(value)),
            other => self.node(other),
        }
    }

    pub fn node(&mut self, n: &Node) {
        match n {
            Node::Var(name) => {
                let fresh = !self.set.contains(name) || (!self.dev && self.dev_only.contains(name));
                if self.locals.contains(name) && fresh {
                    self.set.insert(*name);
                    self.dev_only.remove(name);
                    self.unset.push(*name);
                }
            }
            Node::Access(parts) | Node::SafeAccess(parts) => {
                self.node(&parts[0]);
                if !matches!(parts[1], Node::Var(_)) {
                    self.node(&parts[1]);
                }
            }
            Node::Vector(parts) => self.all(&**parts),
            Node::Ternary(parts) => self.all(&**parts),
            Node::Index(parts) | Node::Binary { sides: parts, .. } => self.all(&**parts),
            Node::VarRef(a) | Node::Named(a) | Node::Unary { operand: a, .. } | Node::Delta { target: a, .. } => self.node(a),
            Node::IsDefined(a) | Node::IsFalse { value: a, .. } | Node::IsType { value: a, .. } | Node::Return(a) => self.node(a),
            Node::Array(items) => items.iter().for_each(|(key, value)| {
                self.all(key);
                self.node(value);
            }),
            Node::Struct(items) => self.all(items.iter().map(|(_, value)| value)),
            Node::Mult {
                name: "waittill", args, ..
            } => {
                let (read, set) = args.split_at(args.len().min(2));
                self.all(read);
                set.iter().for_each(|name| self.place(name));
            }
            Node::Call { operands: parts, .. } | Node::Mult { args: parts, .. } => self.all(parts),
            Node::Set { sides, op, .. } => {
                self.node(&sides[1]);
                match op {
                    Some(_) => self.node(&sides[0]),
                    None => self.place(&sides[0]),
                }
            }
            Node::WaittillSet { names, call } => {
                self.node(call);
                names.iter().for_each(|name| self.place(name));
            }
            Node::New { call: Some(call), .. } => self.node(call),
            Node::Jump(jump) => self.all(jump.cond.as_deref()),
            Node::Block(block) => {
                let around = self.dev;
                self.dev |= block.kind == BlockKind::Dev;
                self.block(block);
                self.dev = around;
            }
            Node::If { cond, then, otherwise } => {
                self.node(cond);
                self.block(then);
                otherwise.iter().for_each(|block| self.block(block));
            }
            Node::While { cond, body, .. } => {
                self.all(cond.as_deref());
                self.block(body);
            }
            Node::DoWhile { cond, body, .. } => {
                self.block(body);
                self.node(cond);
            }
            Node::For {
                init, cond, step, body, ..
            } => {
                self.node(init);
                self.all(cond.as_deref());
                self.block(body);
                self.node(step);
            }
            Node::Foreach {
                key, value, array, body, ..
            } => {
                key.iter().chain([value]).for_each(|name| self.sets(*name));
                self.node(array);
                self.block(body);
            }
            Node::Switch { value, cases, .. } => {
                self.node(value);
                for (case, block) in cases {
                    self.all(case);
                    self.block(block);
                }
            }
            _ => {}
        }
    }
}
