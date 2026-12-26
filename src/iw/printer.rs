use crate::front::ast::{Bin, Mode};
use crate::iw::Spec;
use crate::iw::tree::*;
use crate::text::write_spaces;

pub fn dump(spec: &Spec, program: &Program) -> String {
    let mut p = Printer {
        out: String::with_capacity(program.decls.len() * 256 + 128),
        indent: 0,
        foreach: spec.props.foreach,
        measured: spec.props.measured,
    };

    p.out.push_str("// ");
    p.out.push_str(spec.label);
    p.out.push_str(" GSC SOURCE\n// after gsc-tool by xensik\n");

    for decl in &program.decls {
        p.out.push('\n');
        match decl {
            Decl::UsingTree(name) => {
                p.out.push_str("#using_animtree(");
                write_literal(&mut p.out, name);
                p.out.push_str(");\n");
            }
            Decl::Function(f) => p.function(f),
        }
    }

    p.out
}

struct Printer {
    out: String,
    indent: usize,
    foreach: bool,
    measured: bool,
}

pub fn write_literal(out: &mut String, text: &str) {
    out.push('"');
    let bytes = text.as_bytes();
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'\\' => "\\\\",
            b'"' => "\\\"",
            b'\n' => "\\n",
            b'\t' => "\\t",
            b'\r' => "\\r",
            _ => continue,
        };

        if start < i {
            out.push_str(&text[start..i]);
        }

        out.push_str(esc);
        start = i + 1;
    }

    if start < text.len() {
        out.push_str(&text[start..]);
    }

    out.push('"');
}

fn write_backslash(out: &mut String, path: &str) {
    if !path.as_bytes().contains(&b'/') {
        out.push_str(path);

        return;
    }

    let bytes = path.as_bytes();
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'/' {
            if start < i {
                out.push_str(&path[start..i]);
            }

            out.push('\\');
            start = i + 1;
        }
    }

    if start < path.len() {
        out.push_str(&path[start..]);
    }
}

impl Printer {
    fn spaces(&mut self, n: usize) {
        write_spaces(&mut self.out, n);
    }

    fn wrapped(&mut self, word: &str, inner: &Expr) {
        self.out.push_str(word);
        self.out.push_str("( ");
        self.expr(inner);
        self.out.push_str(" )");
    }

    fn function(&mut self, f: &Function) {
        self.indent = 0;
        self.out.push_str(&f.name);
        self.out.push('(');

        for (i, param) in f.params.iter().enumerate() {
            self.out.push(' ');
            self.out.push_str(param);
            self.out.push(if i + 1 == f.params.len() { ' ' } else { ',' });
        }

        self.out.push_str(")\n");
        self.comp(&f.body);
        self.out.push('\n');
    }

    fn comp(&mut self, list: &[Stmt]) {
        self.spaces(self.indent);
        self.out.push_str("{\n");
        self.list(list);
        self.out.push('\n');
        self.spaces(self.indent);
        self.out.push('}');
    }

    fn list(&mut self, list: &[Stmt]) {
        let mut last_special = false;
        self.indent += 4;

        for (i, entry) in list.iter().enumerate() {
            if (i != 0 && entry.is_special()) || last_special {
                self.out.push('\n');
            }

            if !matches!(entry.kind, S::Comp(_)) {
                self.spaces(self.indent);
            }

            self.stmt(entry);
            if i + 1 != list.len() {
                self.out.push('\n');
            }

            last_special = entry.is_special();
        }

        self.indent -= 4;
    }

    fn for_head(&mut self, init: &Stmt, test: &Expr, iter: &Stmt) {
        let empty = |s: &Stmt| match &s.kind {
            S::Empty => true,
            S::Expr(e) => matches!(e.kind, E::Empty),
            _ => false,
        };

        self.out.push_str("for (");
        if !empty(init) {
            self.out.push(' ');
            self.stmt(init);
            self.out.pop();
        }

        self.out.push(';');
        if !matches!(test.kind, E::Empty) {
            self.out.push(' ');
            self.expr(test);
        }

        self.out.push(';');
        if !empty(iter) {
            self.out.push(' ');
            self.stmt(iter);
            self.out.pop();
            self.out.push(' ');
        }

        self.out.push_str(")\n");
    }

    fn base(&mut self, obj: &Expr, size: bool) {
        let wrap = match obj.kind {
            E::Complement(_) | E::Not(_) | E::Binary(..) | E::Ternary(..) | E::Assign(..) | E::Increment(_) | E::Decrement(_) => true,
            E::Str(_) | E::IStr(_) => !size,
            E::Integer(_)
            | E::Float(_)
            | E::Undefined
            | E::EmptyArray
            | E::AddArray(_)
            | E::Animtree
            | E::Animation(_)
            | E::Reference { .. }
            | E::IsDefined(_)
            | E::IsTrue(_) => true,
            _ => false,
        };

        match wrap {
            true => self.wrapped("", obj),
            false => self.expr(obj),
        }
    }

    fn key(&mut self, key: &Expr) {
        let at = self.out.len();
        self.expr(key);

        let text = &self.out[at..];
        if text.starts_with('[') && (self.measured || !text.starts_with("[[")) {
            self.out.insert_str(at, "( ");
            self.out.push_str(" )");
        }
    }

    fn body(&mut self, body: &Stmt) {
        match &body.kind {
            S::Comp(_) => self.stmt(body),
            _ => {
                self.indent += 4;
                self.spaces(self.indent);
                self.stmt(body);
                self.indent -= 4;
            }
        }
    }

    fn case_body(&mut self, body: &[Stmt]) {
        self.out.push(':');
        if !body.is_empty() {
            self.out.push('\n');
            self.list(body);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            S::List(list) => self.list(list),
            S::Comp(list) => self.comp(list),
            S::Expr(e) => {
                match &e.kind {
                    E::Increment(_) | E::Decrement(_) | E::Assign(..) | E::Call(_) | E::Method(..) => self.expr(e),
                    _ => {}
                }

                self.out.push(';');
            }
            S::Endon(on) => {
                self.expr(&on.obj);
                self.out.push_str(" endon( ");
                self.expr(&on.event);
                self.out.push_str(" );");
            }
            S::Notify(on) => self.event(on, " notify( "),
            S::Waittill(on) => self.event(on, " waittill( "),
            S::Waittillmatch(on) => self.event(on, " waittillmatch( "),
            S::Wait(time) => match time.kind {
                E::Float(_) | E::Integer(_) => {
                    self.out.push_str("wait ");
                    self.expr(time);
                    self.out.push(';');
                }
                E::Paren(_) => {
                    self.out.push_str("wait");
                    self.expr(time);
                    self.out.push(';');
                }
                _ => {
                    self.wrapped("wait", time);
                    self.out.push(';');
                }
            },
            S::Waittillframeend => self.out.push_str("waittillframeend;"),
            S::Waitframe => self.out.push_str("waitframe();"),
            S::If { test, body } => {
                self.condition("if", test);
                self.body(body);
            }
            S::IfElse { test, then, other } => {
                self.condition("if", test);
                self.body(then);
                self.out.push('\n');
                self.spaces(self.indent);
                self.out.push_str("else");

                match &other.kind {
                    S::If { .. } | S::IfElse { .. } => {
                        self.out.push(' ');
                        self.stmt(other);
                    }
                    _ => {
                        self.out.push('\n');
                        self.body(other);
                    }
                }
            }
            S::While { test, body } => {
                match test.kind {
                    E::Empty => self.out.push_str("while ( true )\n"),
                    _ => self.condition("while", test),
                }

                self.body(body);
            }
            S::DoWhile { test, body } => {
                self.out.push_str("do\n");
                self.body(body);
                self.out.push('\n');
                self.spaces(self.indent);

                match test.kind {
                    E::Empty => self.out.push_str("while ( true )"),
                    _ => {
                        self.out.push_str("while (");
                        self.expr(test);
                        self.out.push_str(" );");
                    }
                }
            }
            S::For { init, test, iter, body } => {
                self.for_head(init, test, iter);
                self.body(body);
            }
            S::Foreach(each) => {
                self.out.push_str("foreach ( ");
                if each.use_key {
                    self.expr(if self.foreach { &each.index } else { &each.key });
                    self.out.push_str(", ");
                }

                self.expr(&each.value);
                self.out.push_str(" in ");
                self.expr(&each.container);
                self.out.push_str(" )\n");
                self.body(&each.body);
            }
            S::Switch { test, body } => {
                self.condition("switch", test);
                self.comp(body);
            }
            S::Case { value, body } => {
                self.out.push_str("case ");
                self.expr(value);
                self.case_body(body);
            }
            S::Default { body } => {
                self.out.push_str("default");
                self.case_body(body);
            }
            S::Break => self.out.push_str("break;"),
            S::Continue => self.out.push_str("continue;"),
            S::Return(value) => match value.kind {
                E::Empty => self.out.push_str("return;"),
                _ => {
                    self.out.push_str("return ");
                    self.expr(value);
                    self.out.push(';');
                }
            },
            S::Create(index) => self.out.push_str(&format!("__asm_var_create( {index} )")),
            S::Remove(index) => self.out.push_str(&format!("__asm_var_remove( {index} )")),
            S::Clear(index) => self.out.push_str(&format!("__asm_var_clear( {index} )")),
            S::Jmp(to) => self.out.push_str(&format!("__asm_jmp( loc_{to:X} )")),
            S::JmpBack(to) => self.out.push_str(&format!("__asm_jmp_back( loc_{to:X} )")),
            S::JmpCond { to, .. } => self.out.push_str(&format!("__asm_jmp_cond( loc_{to:X} )")),
            S::JmpSwitch { to, .. } => self.out.push_str(&format!("__asm_switch( loc_{to:X} )")),
            S::JmpEndswitch(_) => self.out.push_str("__asm_endswitch()"),
            S::Empty => {}
        }
    }

    fn condition(&mut self, word: &str, test: &Expr) {
        self.out.push_str(word);
        self.out.push_str(" ( ");
        self.expr(test);
        self.out.push_str(" )\n");
    }

    fn event(&mut self, on: &Event, word: &str) {
        self.expr(&on.obj);
        self.out.push_str(word);
        self.expr(&on.event);

        match on.args.is_empty() {
            true => self.out.push(' '),
            false => {
                self.out.push(',');
                self.args(&on.args);
            }
        }

        self.out.push_str(");");
    }

    fn args(&mut self, args: &[Expr]) {
        for (i, arg) in args.iter().enumerate() {
            self.out.push(' ');
            self.expr(arg);
            self.out.push(if i + 1 == args.len() { ' ' } else { ',' });
        }
    }

    fn call(&mut self, call: &Call) {
        self.out.push_str(match (call.mode, &call.kind) {
            (Mode::Thread, _) => "thread ",
            (Mode::ChildThread, _) => "childthread ",
            (Mode::Builtin, CallKind::Pointer { .. }) => "call ",
            (Mode::Normal | Mode::Builtin, _) => "",
        });

        let args = match &call.kind {
            CallKind::Function { path, name, args } => {
                if !path.is_empty() {
                    write_backslash(&mut self.out, path);
                    self.out.push_str("::");
                }

                self.out.push_str(name);

                args
            }
            CallKind::Pointer { func, args } => {
                self.out.push_str("[[ ");
                self.expr(func);
                self.out.push_str(" ]]");

                args
            }
        };

        self.out.push('(');
        self.args(args);
        self.out.push(')');
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            E::Empty => {}
            E::Increment(lvalue) => {
                self.expr(lvalue);
                self.out.push_str("++");
            }
            E::Decrement(lvalue) => {
                self.expr(lvalue);
                self.out.push_str("--");
            }
            E::Assign(pair) => {
                self.expr(&pair[0]);
                self.out.push_str(" = ");
                self.expr(&pair[1]);
            }
            E::Ternary(parts) => {
                let [test, yes, no] = &**parts;
                self.expr(test);
                self.out.push_str(" ? ");
                self.expr(yes);
                self.out.push_str(" : ");
                self.expr(no);
            }
            E::Binary(op, pair) => {
                self.expr(&pair[0]);
                self.out.push_str(operator(*op));
                self.expr(&pair[1]);
            }
            E::Not(value) => {
                self.out.push('!');
                self.expr(value);
            }
            E::Complement(value) => {
                self.out.push('~');
                self.expr(value);
            }
            E::Call(call) => self.call(call),
            E::Method(obj, call) => {
                self.base(obj, false);
                self.out.push(' ');
                self.call(call);
            }
            E::AddArray(list) => {
                self.out.push('[');
                self.args(list);
                self.out.push(']');
            }
            E::IsDefined(value) => self.wrapped("isdefined", value),
            E::IsTrue(value) => self.wrapped("istrue", value),
            E::Reference { path, name } => {
                write_backslash(&mut self.out, path);
                self.out.push_str("::");
                self.out.push_str(name);
            }
            E::Tuple { list, .. } => {
                self.out.push('[');
                for (i, entry) in list.iter().enumerate() {
                    self.expr(entry);
                    if i + 1 != list.len() {
                        self.out.push_str(", ");
                    }
                }

                self.out.push(']');
            }
            E::Array(pair) => {
                self.base(&pair[0], false);
                self.out.push('[');
                self.key(&pair[1]);
                self.out.push(']');
            }
            E::Field(obj, field) => {
                self.base(obj, false);
                self.out.push('.');
                self.out.push_str(field);
            }
            E::Size(obj) => {
                self.base(obj, true);
                self.out.push_str(".size");
            }
            E::Paren(value) => self.wrapped("", value),
            E::ThisThread => self.out.push_str("thisthread"),
            E::EmptyArray => self.out.push_str("[]"),
            E::Undefined => self.out.push_str("undefined"),
            E::Game => self.out.push_str("game"),
            E::SelfKw => self.out.push_str("self"),
            E::Anim => self.out.push_str("anim"),
            E::Level => self.out.push_str("level"),
            E::Animation(name) => {
                self.out.push('%');
                self.out.push_str(name);
            }
            E::Animtree => self.out.push_str("#animtree"),
            E::Identifier(name) | E::Integer(name) | E::Float(name) => self.out.push_str(name),
            E::IStr(text) => {
                self.out.push('&');
                write_literal(&mut self.out, text);
            }
            E::Str(text) => write_literal(&mut self.out, text),
            E::Vector(parts) => {
                let [x, y, z] = &**parts;
                self.out.push_str("( ");
                self.expr(x);
                self.out.push_str(", ");
                self.expr(y);
                self.out.push_str(", ");
                self.expr(z);
                self.out.push_str(" )");
            }
            E::VarCreate { index, .. } => self.out.push_str(&format!("__asm_var_create( {index} )")),
            E::VarAccess(index) => self.out.push_str(&format!("__asm_var_access( {index} )")),
        }
    }
}

fn operator(op: Bin) -> &'static str {
    match op {
        Bin::Or => " || ",
        Bin::And => " && ",
        Bin::Eq => " == ",
        Bin::Ne => " != ",
        Bin::Le => " <= ",
        Bin::Ge => " >= ",
        Bin::Lt => " < ",
        Bin::Gt => " > ",
        Bin::Add => " + ",
        Bin::Sub => " - ",
        Bin::Mul => " * ",
        Bin::Div => " / ",
        Bin::Mod => " % ",
        Bin::Shl => " << ",
        Bin::Shr => " >> ",
        Bin::BitOr => " | ",
        Bin::BitAnd => " & ",
        Bin::BitExOr => " ^ ",
    }
}
