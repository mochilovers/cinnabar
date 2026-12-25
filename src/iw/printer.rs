use crate::front::ast::{Bin, Mode};
use crate::iw::Spec;
use crate::iw::tree::*;

pub fn dump(spec: &Spec, program: &Program) -> String
{
    let mut p = Printer {
        out: String::with_capacity(program.decls.len() * 256 + 128),
        indent: 0,
        foreach: spec.props.foreach,
        measured: spec.props.measured,
    };
    p.out.push_str("// ");
    p.out.push_str(spec.label);
    p.out.push_str(" GSC SOURCE\n// after gsc-tool by xensik\n");
    for decl in &program.decls
    {
        p.out.push('\n');
        match decl
        {
            Decl::UsingTree(name) =>
            {
                p.out.push_str("#using_animtree(");
                write_literal(&mut p.out, name);
                p.out.push_str(");\n");
            }
            Decl::Function(f) => p.function(f),
        }
    }
    p.out
}

struct Printer
{
    out: String,
    indent: usize,
    foreach: bool,
    measured: bool,
}

fn write_literal(out: &mut String, text: &str)
{
    out.push('"');
    let bytes = text.as_bytes();
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate()
    {
        let esc = match b
        {
            b'\\' => "\\\\",
            b'"' => "\\\"",
            b'\n' => "\\n",
            b'\t' => "\\t",
            b'\r' => "\\r",
            _ => continue,
        };
        if start < i
        {
            out.push_str(&text[start..i]);
        }
        out.push_str(esc);
        start = i + 1;
    }
    if start < text.len()
    {
        out.push_str(&text[start..]);
    }
    out.push('"');
}

fn write_backslash(out: &mut String, path: &str)
{
    if !path.as_bytes().contains(&b'/')
    {
        out.push_str(path);
        return;
    }
    let bytes = path.as_bytes();
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate()
    {
        if b == b'/'
        {
            if start < i
            {
                out.push_str(&path[start..i]);
            }
            out.push('\\');
            start = i + 1;
        }
    }
    if start < path.len()
    {
        out.push_str(&path[start..]);
    }
}

const SPACES: &str = "                                                                ";

impl Printer
{
    #[inline]
    fn spaces(&mut self, mut n: usize)
    {
        while n >= SPACES.len()
        {
            self.out.push_str(SPACES);
            n -= SPACES.len();
        }
        if n > 0
        {
            self.out.push_str(&SPACES[..n]);
        }
    }

    fn function(&mut self, f: &Function)
    {
        self.indent = 0;
        self.out.push_str(&f.name);
        self.out.push('(');
        for (i, param) in f.params.iter().enumerate()
        {
            self.out.push(' ');
            self.out.push_str(param);
            self.out.push(if i + 1 == f.params.len() { ' ' } else { ',' });
        }
        self.out.push_str(")\n");
        self.comp(&f.body);
        self.out.push('\n');
    }

    fn comp(&mut self, list: &[Stmt])
    {
        self.spaces(self.indent);
        self.out.push_str("{\n");
        self.list(list);
        self.out.push('\n');
        self.spaces(self.indent);
        self.out.push('}');
    }

    fn list(&mut self, list: &[Stmt])
    {
        let mut last_special = false;
        self.indent += 4;
        for (i, entry) in list.iter().enumerate()
        {
            if (i != 0 && entry.is_special()) || last_special
            {
                self.out.push('\n');
            }
            if !matches!(entry.kind, S::Comp(_))
            {
                self.spaces(self.indent);
            }
            self.stmt(entry);
            if i + 1 != list.len()
            {
                self.out.push('\n');
            }
            last_special = entry.is_special();
        }
        self.indent -= 4;
    }

    fn for_main(&mut self, init: &Stmt, test: &Expr, iter: &Stmt)
    {
        let empty = |s: &Stmt| match &s.kind
        {
            S::Empty => true,
            S::Expr(e) => matches!(e.kind, E::Empty),
            _ => false,
        };
        self.out.push_str("for (");
        if !empty(init)
        {
            self.out.push(' ');
            self.stmt(init);
            self.out.pop();
        }
        self.out.push(';');
        if !matches!(test.kind, E::Empty)
        {
            self.out.push(' ');
            self.expr(test);
        }
        self.out.push(';');
        if !empty(iter)
        {
            self.out.push(' ');
            self.stmt(iter);
            self.out.pop();
            self.out.push(' ');
        }
        self.out.push_str(")\n");
    }

    fn base(&mut self, obj: &Expr, size: bool)
    {
        let wrap = match obj.kind
        {
            E::Complement(_) | E::Not(_) | E::Binary(..) | E::Ternary(..) | E::Assign(..) | E::Increment(_) | E::Decrement(_) => true,
            E::Str(_) | E::IStr(_) => self.measured && !size,
            E::Integer(_)
            | E::Float(_)
            | E::Undefined
            | E::EmptyArray
            | E::AddArray(_)
            | E::Animtree
            | E::Animation(_)
            | E::Reference { .. }
            | E::IsDefined(_)
            | E::IsTrue(_) => self.measured,
            _ => false,
        };
        match wrap
        {
            true =>
            {
                self.out.push_str("( ");
                self.expr(obj);
                self.out.push_str(" )");
            }
            false => self.expr(obj),
        }
    }

    fn body(&mut self, body: &Stmt)
    {
        match &body.kind
        {
            S::Comp(_) => self.stmt(body),
            _ =>
            {
                self.indent += 4;
                self.spaces(self.indent);
                self.stmt(body);
                self.indent -= 4;
            }
        }
    }

    fn stmt(&mut self, stmt: &Stmt)
    {
        match &stmt.kind
        {
            S::List(list) => self.list(list),
            S::Comp(list) => self.comp(list),
            S::Expr(e) =>
            {
                match &e.kind
                {
                    E::Increment(_) | E::Decrement(_) | E::Assign(..) | E::Call(_) | E::Method(..) => self.expr(e),
                    _ => {}
                }
                self.out.push(';');
            }
            S::Endon { obj, event } =>
            {
                self.expr(obj);
                self.out.push_str(" endon( ");
                self.expr(event);
                self.out.push_str(" );");
            }
            S::Notify { obj, event, args } => self.event(obj, " notify( ", event, args),
            S::Waittill { obj, event, args } => self.event(obj, " waittill( ", event, args),
            S::Waittillmatch { obj, event, args } => self.event(obj, " waittillmatch( ", event, args),
            S::Wait(time) => match time.kind
            {
                E::Float(_) | E::Integer(_) =>
                {
                    self.out.push_str("wait ");
                    self.expr(time);
                    self.out.push(';');
                }
                E::Paren(_) =>
                {
                    self.out.push_str("wait");
                    self.expr(time);
                    self.out.push(';');
                }
                _ =>
                {
                    self.out.push_str("wait( ");
                    self.expr(time);
                    self.out.push_str(" );");
                }
            },
            S::Waittillframeend => self.out.push_str("waittillframeend;"),
            S::Waitframe => self.out.push_str("waitframe();"),
            S::If { test, body } =>
            {
                self.condition("if", test);
                self.body(body);
            }
            S::IfElse { test, then, other } =>
            {
                self.condition("if", test);
                self.body(then);
                self.out.push('\n');
                self.spaces(self.indent);
                self.out.push_str("else");
                match &other.kind
                {
                    S::Comp(_) =>
                    {
                        self.out.push('\n');
                        self.stmt(other);
                    }
                    S::If { .. } | S::IfElse { .. } =>
                    {
                        self.out.push(' ');
                        self.stmt(other);
                    }
                    _ =>
                    {
                        self.indent += 4;
                        self.out.push('\n');
                        self.spaces(self.indent);
                        self.stmt(other);
                        self.indent -= 4;
                    }
                }
            }
            S::While { test, body } =>
            {
                match test.kind
                {
                    E::Empty => self.out.push_str("while ( true )\n"),
                    _ => self.condition("while", test),
                }
                self.body(body);
            }
            S::DoWhile { test, body } =>
            {
                self.out.push_str("do\n");
                self.body(body);
                self.out.push('\n');
                self.spaces(self.indent);
                match test.kind
                {
                    E::Empty => self.out.push_str("while ( true )"),
                    _ =>
                    {
                        self.out.push_str("while (");
                        self.expr(test);
                        self.out.push_str(" );");
                    }
                }
            }
            S::For { init, test, iter, body } if self.measured =>
            {
                self.for_main(init, test, iter);
                self.body(body);
            }
            S::For { init, test, iter, body } =>
            {
                match test.kind
                {
                    E::Empty => self.out.push_str("for (;;)\n"),
                    _ =>
                    {
                        self.out.push_str("for ( ");
                        self.stmt(init);
                        self.out.pop();
                        self.out.push_str("; ");
                        self.expr(test);
                        self.out.push_str("; ");
                        self.stmt(iter);
                        self.out.pop();
                        self.out.push_str(" )\n");
                    }
                }
                self.body(body);
            }
            S::Foreach {
                container,
                value,
                index,
                key,
                body,
                use_key,
                ..
            } =>
            {
                self.out.push_str("foreach ( ");
                if *use_key
                {
                    self.expr(if self.foreach { index } else { key });
                    self.out.push_str(", ");
                }
                self.expr(value);
                self.out.push_str(" in ");
                self.expr(container);
                self.out.push_str(" )\n");
                self.body(body);
            }
            S::Switch { test, body } =>
            {
                self.condition("switch", test);
                self.comp(body);
            }
            S::Case { value, body } =>
            {
                self.out.push_str("case ");
                self.expr(value);
                self.out.push(':');
                if !body.is_empty()
                {
                    self.out.push('\n');
                    self.list(body);
                }
            }
            S::Default { body } =>
            {
                self.out.push_str("default:");
                if !body.is_empty()
                {
                    self.out.push('\n');
                    self.list(body);
                }
            }
            S::Break => self.out.push_str("break;"),
            S::Continue => self.out.push_str("continue;"),
            S::Return(value) => match value.kind
            {
                E::Empty => self.out.push_str("return;"),
                _ =>
                {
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

    fn condition(&mut self, word: &str, test: &Expr)
    {
        self.out.push_str(word);
        self.out.push_str(" ( ");
        self.expr(test);
        self.out.push_str(" )\n");
    }

    fn event(&mut self, obj: &Expr, word: &str, event: &Expr, args: &[Expr])
    {
        self.expr(obj);
        self.out.push_str(word);
        self.expr(event);
        match args.is_empty()
        {
            true => self.out.push(' '),
            false =>
            {
                self.out.push(',');
                self.args(args);
            }
        }
        self.out.push_str(");");
    }

    fn args(&mut self, args: &[Expr])
    {
        for (i, arg) in args.iter().enumerate()
        {
            self.out.push(' ');
            self.expr(arg);
            self.out.push(if i + 1 == args.len() { ' ' } else { ',' });
        }
    }

    fn call(&mut self, call: &Call)
    {
        match &call.kind
        {
            CallKind::Function { path, name, args } =>
            {
                match call.mode
                {
                    Mode::Thread => self.out.push_str("thread "),
                    Mode::ChildThread => self.out.push_str("childthread "),
                    Mode::Normal | Mode::Builtin => {}
                }
                if !path.is_empty()
                {
                    write_backslash(&mut self.out, path);
                    self.out.push_str("::");
                }
                self.out.push_str(name);
                self.out.push('(');
                self.args(args);
                self.out.push(')');
            }
            CallKind::Pointer { func, args } =>
            {
                match call.mode
                {
                    Mode::Builtin => self.out.push_str("call "),
                    Mode::Thread => self.out.push_str("thread "),
                    Mode::ChildThread => self.out.push_str("childthread "),
                    Mode::Normal => {}
                }
                self.out.push_str("[[ ");
                self.expr(func);
                self.out.push_str(" ]](");
                self.args(args);
                self.out.push(')');
            }
        }
    }

    fn expr(&mut self, e: &Expr)
    {
        match &e.kind
        {
            E::Empty => {}
            E::Increment(lvalue) =>
            {
                self.expr(lvalue);
                self.out.push_str("++");
            }
            E::Decrement(lvalue) =>
            {
                self.expr(lvalue);
                self.out.push_str("--");
            }
            E::Assign(lvalue, rvalue) =>
            {
                self.expr(lvalue);
                self.out.push_str(" = ");
                self.expr(rvalue);
            }
            E::Ternary(test, yes, no) =>
            {
                self.expr(test);
                self.out.push_str(" ? ");
                self.expr(yes);
                self.out.push_str(" : ");
                self.expr(no);
            }
            E::Binary(op, lvalue, rvalue) =>
            {
                self.expr(lvalue);
                self.out.push_str(operator(*op));
                self.expr(rvalue);
            }
            E::Not(value) =>
            {
                self.out.push('!');
                self.expr(value);
            }
            E::Complement(value) =>
            {
                self.out.push('~');
                self.expr(value);
            }
            E::Call(call) => self.call(call),
            E::Method(obj, call) =>
            {
                self.base(obj, false);
                self.out.push(' ');
                self.call(call);
            }
            E::AddArray(list) =>
            {
                self.out.push('[');
                self.args(list);
                self.out.push(']');
            }
            E::IsDefined(value) =>
            {
                self.out.push_str("isdefined( ");
                self.expr(value);
                self.out.push_str(" )");
            }
            E::IsTrue(value) =>
            {
                self.out.push_str("istrue( ");
                self.expr(value);
                self.out.push_str(" )");
            }
            E::Reference { path, name } =>
            {
                write_backslash(&mut self.out, path);
                self.out.push_str("::");
                self.out.push_str(name);
            }
            E::Tuple { list, .. } =>
            {
                self.out.push('[');
                for (i, entry) in list.iter().enumerate()
                {
                    self.expr(entry);
                    if i + 1 != list.len()
                    {
                        self.out.push_str(", ");
                    }
                }
                self.out.push(']');
            }
            E::Array(obj, key) =>
            {
                self.base(obj, false);
                self.out.push('[');
                self.expr(key);
                self.out.push(']');
            }
            E::Field(obj, field) =>
            {
                self.base(obj, false);
                self.out.push('.');
                self.out.push_str(field);
            }
            E::Size(obj) =>
            {
                self.base(obj, true);
                self.out.push_str(".size");
            }
            E::Paren(value) =>
            {
                self.out.push_str("( ");
                self.expr(value);
                self.out.push_str(" )");
            }
            E::ThisThread => self.out.push_str("thisthread"),
            E::EmptyArray => self.out.push_str("[]"),
            E::Undefined => self.out.push_str("undefined"),
            E::Game => self.out.push_str("game"),
            E::SelfKw => self.out.push_str("self"),
            E::Anim => self.out.push_str("anim"),
            E::Level => self.out.push_str("level"),
            E::Animation(name) =>
            {
                self.out.push('%');
                self.out.push_str(name);
            }
            E::Animtree => self.out.push_str("#animtree"),
            E::Identifier(name) | E::Integer(name) | E::Float(name) => self.out.push_str(name),
            E::IStr(text) =>
            {
                self.out.push('&');
                write_literal(&mut self.out, text);
            }
            E::Str(text) => write_literal(&mut self.out, text),
            E::Vector(x, y, z) =>
            {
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

fn operator(op: Bin) -> &'static str
{
    match op
    {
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
