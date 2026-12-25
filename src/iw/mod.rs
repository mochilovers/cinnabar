pub mod assembler;
pub mod compiler;
pub mod decompiler;
pub mod disassembler;
pub mod opcode;
pub mod printer;
pub mod scope;
pub mod tables;
pub mod tree;

use crate::fault::{Done, Fault};
use crate::front::Front;
use crate::front::ast::Program;
use crate::{Backend, Build, Compiled, Includes, Mistake, Read};
use opcode::Op;
use tables::Tables;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine
{
    Iw5,
    Iw6,
    Iw7,
    Iw8,
    Iw9,
    S1,
    S2,
    S4,
    H1,
    H2,
}

#[derive(Clone, Copy, Debug)]
pub struct Props
{
    pub str4: bool,
    pub tok4: bool,
    pub waitframe: bool,
    pub params: bool,
    pub boolfuncs: bool,
    pub boolnotand: bool,
    pub offs8: bool,
    pub offs9: bool,
    pub hash: bool,
    pub farcall: bool,
    pub foreach: bool,
    pub extension: bool,
    pub dev2: bool,
    pub measured: bool,
}

const PLAIN: Props = Props
{
    str4: false,
    tok4: false,
    waitframe: false,
    params: false,
    boolfuncs: false,
    boolnotand: false,
    offs8: false,
    offs9: false,
    hash: false,
    farcall: false,
    foreach: false,
    extension: false,
    dev2: false,
    measured: false,
};

const MEASURED: Props = Props { measured: true, ..PLAIN };

pub struct Spec
{
    pub engine: Engine,
    pub props: Props,
    pub str_count: u32,
    pub label: &'static str,
    tables: fn() -> &'static Tables,
}

pub static IW8: Spec = Spec {
    engine: Engine::Iw8,
    props: Props {
        str4: true,
        tok4: true,
        waitframe: true,
        params: true,
        boolfuncs: true,
        boolnotand: true,
        offs8: false,
        offs9: true,
        hash: false,
        farcall: false,
        foreach: false,
        extension: true,
        dev2: false,
        measured: false,
    },
    str_count: 58048,
    label: "IW8",
    tables: tables::iw8,
};

pub static IW9: Spec = Spec {
    engine: Engine::Iw9,
    props: Props {
        str4: true,
        tok4: false,
        waitframe: true,
        params: true,
        boolfuncs: true,
        boolnotand: true,
        offs8: false,
        offs9: false,
        hash: true,
        farcall: true,
        foreach: true,
        extension: false,
        dev2: false,
        measured: false,
    },
    str_count: 0,
    label: "IW9",
    tables: tables::iw9,
};

pub static S4: Spec = Spec {
    engine: Engine::S4,
    props: Props {
        str4: true,
        tok4: true,
        waitframe: true,
        params: true,
        boolfuncs: true,
        boolnotand: true,
        offs8: true,
        offs9: false,
        hash: false,
        farcall: false,
        foreach: false,
        extension: true,
        dev2: false,
        measured: false,
    },
    str_count: 0x110F3,
    label: "S4",
    tables: tables::s4,
};

pub static IW5: Spec = Spec {
    engine: Engine::Iw5,
    props: MEASURED,
    str_count: 33386,
    label: "IW5",
    tables: tables::iw5,
};

pub static IW6: Spec = Spec {
    engine: Engine::Iw6,
    props: Props { str4: true, ..MEASURED },
    str_count: 38305,
    label: "IW6",
    tables: tables::iw6,
};

pub static IW7: Spec = Spec {
    engine: Engine::Iw7,
    props: Props {
        str4: true,
        tok4: true,
        offs9: true,
        ..MEASURED
    },
    str_count: 0x13FCC,
    label: "IW7",
    tables: tables::iw7,
};

pub static S1: Spec = Spec {
    engine: Engine::S1,
    props: Props {
        str4: true,
        waitframe: true,
        dev2: true,
        ..MEASURED
    },
    str_count: 0xA7DC,
    label: "S1",
    tables: tables::s1,
};

pub static S2: Spec = Spec {
    engine: Engine::S2,
    props: Props {
        str4: true,
        waitframe: true,
        boolnotand: true,
        offs8: true,
        dev2: true,
        ..MEASURED
    },
    str_count: 0xACEE,
    label: "S2",
    tables: tables::s2,
};

pub static H1: Spec = Spec {
    engine: Engine::H1,
    props: Props {
        str4: true,
        waitframe: true,
        dev2: true,
        ..MEASURED
    },
    str_count: 42989,
    label: "H1",
    tables: tables::h1,
};

pub static H2: Spec = Spec {
    engine: Engine::H2,
    props: Props {
        str4: true,
        waitframe: true,
        offs8: true,
        dev2: true,
        ..MEASURED
    },
    str_count: 54743,
    label: "H2",
    tables: tables::h2,
};

impl Spec
{
    pub fn tables(&self) -> &'static Tables
    {
        (self.tables)()
    }

    pub fn opcode_size(&self, op: Op) -> Done<u32>
    {
        let p = &self.props;
        let size = match op
        {
            Op::CastFieldObject
            | Op::plus
            | Op::GetGameRef
            | Op::GetThisthread
            | Op::greater
            | Op::shift_right
            | Op::dec
            | Op::bit_or
            | Op::equality
            | Op::ClearLocalVariableFieldCached0
            | Op::notify
            | Op::PreScriptCall
            | Op::GetUndefined
            | Op::SetLocalVariableFieldCached0
            | Op::GetLevel
            | Op::size
            | Op::AddArray
            | Op::endon
            | Op::shift_left
            | Op::EvalLocalArrayRefCached0
            | Op::Return
            | Op::SafeSetVariableFieldCached0
            | Op::GetSelfObject
            | Op::GetGame
            | Op::EvalArray
            | Op::GetSelf
            | Op::End
            | Op::less_equal
            | Op::EvalLocalVariableCached0
            | Op::EvalLocalVariableCached1
            | Op::EvalLocalVariableCached2
            | Op::EvalLocalVariableCached3
            | Op::EvalLocalVariableCached4
            | Op::EvalLocalVariableCached5
            | Op::ScriptMethodCallPointer
            | Op::checkclearparams
            | Op::waittillmatch2
            | Op::minus
            | Op::greater_equal
            | Op::vector
            | Op::ClearArray
            | Op::DecTop
            | Op::CastBool
            | Op::EvalArrayRef
            | Op::GetZero
            | Op::wait
            | Op::waittill
            | Op::GetAnimObject
            | Op::modulo
            | Op::clearparams
            | Op::ScriptFunctionCallPointer
            | Op::EmptyArray
            | Op::BoolComplement
            | Op::less
            | Op::BoolNot
            | Op::waittillFrameEnd
            | Op::waitframe
            | Op::GetLevelObject
            | Op::inc
            | Op::GetAnim
            | Op::SetVariableField
            | Op::divide
            | Op::multiply
            | Op::EvalLocalVariableRefCached0
            | Op::bit_and
            | Op::voidCodepos
            | Op::inequality
            | Op::bit_ex_or
            | Op::BoolNotAfterAnd
            | Op::IsDefined
            | Op::IsTrue => 1,
            Op::SetLocalVariableFieldCached
            | Op::RemoveLocalVariables
            | Op::waittillmatch
            | Op::ScriptMethodChildThreadCallPointer
            | Op::GetByte
            | Op::SafeSetWaittillVariableFieldCached
            | Op::CallBuiltinMethodPointer
            | Op::EvalLocalVariableCached
            | Op::ScriptChildThreadCallPointer
            | Op::EvalLocalVariableObjectCached
            | Op::GetNegByte
            | Op::GetAnimTree
            | Op::EvalLocalArrayCached
            | Op::ScriptMethodThreadCallPointer
            | Op::SafeSetVariableFieldCached
            | Op::EvalLocalVariableRefCached
            | Op::ScriptThreadCallPointer
            | Op::ClearLocalVariableFieldCached
            | Op::EvalLocalArrayRefCached
            | Op::CallBuiltinPointer
            | Op::FormalParams => 2,
            Op::JumpOnTrue
            | Op::JumpOnFalseExpr
            | Op::jumpback
            | Op::JumpOnTrueExpr
            | Op::CallBuiltin0
            | Op::CallBuiltin1
            | Op::CallBuiltin2
            | Op::CallBuiltin3
            | Op::CallBuiltin4
            | Op::CallBuiltin5
            | Op::GetBuiltinFunction
            | Op::GetNegUnsignedShort
            | Op::GetBuiltinMethod
            | Op::endswitch
            | Op::GetUnsignedShort
            | Op::JumpOnFalse
            | Op::CallBuiltinMethod0
            | Op::CallBuiltinMethod1
            | Op::CallBuiltinMethod2
            | Op::CallBuiltinMethod3
            | Op::CallBuiltinMethod4
            | Op::CallBuiltinMethod5 => 3,
            Op::CallBuiltin
            | Op::ScriptLocalMethodCall
            | Op::ScriptLocalFunctionCall2
            | Op::ScriptFarFunctionCall2
            | Op::CallBuiltinMethod
            | Op::GetLocalFunction
            | Op::ScriptLocalFunctionCall => 4,
            Op::ScriptLocalMethodThreadCall
            | Op::ScriptLocalChildThreadCall
            | Op::ScriptLocalThreadCall
            | Op::GetInteger
            | Op::ScriptLocalMethodChildThreadCall
            | Op::GetFloat
            | Op::switch
            | Op::jump
            | Op::GetUnkxHash
            | Op::GetUnsignedInt
            | Op::GetNegUnsignedInt => 5,
            Op::GetStatHash | Op::GetEnumHash | Op::GetDvarHash | Op::GetInteger64 => 9,
            Op::GetFarFunction | Op::ScriptFarFunctionCall | Op::ScriptFarMethodCall => match p.farcall
            {
                true => 5,
                false => 4,
            },
            Op::ScriptFarThreadCall | Op::ScriptFarChildThreadCall | Op::ScriptFarMethodThreadCall | Op::ScriptFarMethodChildThreadCall =>
            {
                match p.farcall
                {
                    true => 6,
                    false => 5,
                }
            }
            Op::CreateLocalVariable
            | Op::EvalNewLocalArrayRefCached0
            | Op::SafeCreateVariableFieldCached
            | Op::SetNewLocalVariableFieldCached0 => match p.hash
            {
                true => 9,
                false => 2,
            },
            Op::EvalSelfFieldVariableRef
            | Op::EvalAnimFieldVariable
            | Op::EvalLevelFieldVariableRef
            | Op::SetSelfFieldVariableField
            | Op::ClearFieldVariable
            | Op::EvalFieldVariable
            | Op::SetAnimFieldVariableField
            | Op::SetLevelFieldVariableField
            | Op::EvalSelfFieldVariable
            | Op::EvalFieldVariableRef
            | Op::EvalLevelFieldVariable
            | Op::EvalAnimFieldVariableRef => match (p.hash, p.tok4)
            {
                (true, _) => 9,
                (false, true) => 5,
                (false, false) => 3,
            },
            Op::GetString | Op::GetIString => match p.str4
            {
                true => 5,
                false => 3,
            },
            Op::GetAnimation => match p.str4
            {
                true => 9,
                false => 5,
            },
            Op::GetVector => 13,
            _ => return Err(Fault::bare(format!("couldn't resolve instruction size for '{}'", op.name()))),
        };
        Ok(size)
    }

    pub fn token_id(&self, name: &str) -> Done<u32>
    {
        if let Some(hex) = name.strip_prefix("_id_")
        {
            return tables::parse_hex(hex, 32)
                .map(|v| v as u32)
                .ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")));
        }
        Ok(self.tables().token(name).unwrap_or(0))
    }

    pub fn func_id(&self, name: &str) -> Done<u16>
    {
        if let Some(hex) = name.strip_prefix("_func_")
        {
            return tables::parse_hex(hex, 32)
                .map(|v| v as u16)
                .ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")));
        }
        self.tables()
            .func(name)
            .ok_or_else(|| Fault::bare(format!("couldn't resolve builtin function id for {name}")))
    }

    pub fn meth_id(&self, name: &str) -> Done<u16>
    {
        if let Some(hex) = name.strip_prefix("_meth_")
        {
            return tables::parse_hex(hex, 32)
                .map(|v| v as u16)
                .ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")));
        }
        self.tables()
            .meth(name)
            .ok_or_else(|| Fault::bare(format!("couldn't resolve builtin method id for {name}")))
    }

    pub fn front(&self, dev: bool) -> Front
    {
        Front {
            dev,
            waitframe: self.props.waitframe,
            boolfuncs: self.props.boolfuncs,
            foreach: self.props.foreach,
            dev2: self.props.dev2,
            measured: self.props.measured,
        }
    }

    pub fn compile(&self, program: &Program, includes: &Includes, dev: bool) -> Done<Compiled>
    {
        let funcs = compiler::Compiler::new(self, includes, dev).compile(program)?;
        let (bytecode, stack, devmap) = assembler::assemble(self, &funcs, dev)?;
        Ok(Compiled { bytecode, stack, devmap })
    }
}

impl Backend for Spec
{
    fn build(
        &self,
        source: &str,
        name: &str,
        build: Build,
        _defines: &[crate::Define],
        includes: Read,
        lenient: bool,
    ) -> Result<Compiled, Mistake>
    {
        crate::gsc_tool(self, source, name, build, includes, lenient)
    }

    fn listing(&self, compiled: &Compiled) -> String
    {
        disassembler::listing(self, compiled)
    }

    fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)>
    {
        vec![
            (".gscbin", crate::gscbin(&compiled.bytecode, &compiled.stack)),
            (".gscmap", compiled.devmap.clone()),
        ]
    }

    fn decompile(&self, compiled: &Compiled) -> Result<String, String>
    {
        decompiler::source(self, compiled)
    }
}
