pub use crate::acts::opcode::Op;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    None,
    U8,
    U16,
    U32,
    U64,
    F32,
    Jump,
    Vector,
    Far,
    FarParams,
    Builtin,
    Params,
    Hashes,
    Switch,
    Cases,
    Bytes(u8),
}

impl Op {
    pub fn operand(self) -> Operand {
        use Op::*;

        match self {
            EvalLocalVariableCached
            | EvalLocalVariableRefCached
            | SetLocalVariableCached
            | IwClearFieldVariableRef
            | IwSetWaittillVariableFieldCached
            | GetByte
            | GetNegByte
            | IwGetAnimationTree
            | IwEvalLocalVariableObjectCached
            | IwEvalArrayCachedField
            | IwEvalLocalArrayCached => Operand::U8,
            GetUnsignedShort | GetNegUnsignedShort | IwGetBuiltinFunction | IwGetBuiltinMethod | IwWaitTillMatch => Operand::U16,
            GetUnsignedInteger | GetNegUnsignedInteger | GetString | IwGetIString | IwGetTagHash => Operand::U32,
            GetFloat => Operand::F32,
            GetLongInteger
            | NegUnsignedLongInteger
            | GetHash
            | IwGetDVarHash
            | IwGetResourceHash
            | IwGetAnimation
            | EvalFieldVariable
            | ClearFieldVariable
            | EvalFieldVariableRef
            | IwAddToStruct
            | IwGetLocalizedHash
            | T10GetScrHash
            | SatGetOmnVarHash
            | IwRegisterVariable
            | IwEvalLevelFieldVariable
            | IwEvalLevelFieldVariableRef
            | IwEvalAnimFieldVar
            | IwEvalAnimFieldVarRef
            | IwEvalSelfFieldVar
            | IwEvalSelfFieldVarRef
            | IwSetLevelFieldVariable
            | IwSetAnimFieldVar
            | IwSetSelfFieldVar => Operand::U64,
            Jump | JumpOnFalse | JumpOnTrue | JumpOnDefined | JumpOnFalseExpr | JumpOnTrueExpr | JumpOnDefinedExpr | DevblockBegin => {
                Operand::Jump
            }
            GetVector => Operand::Vector,
            ScriptFunctionCall | ScriptMethodCall | GetResolveFunction => Operand::Far,
            ScriptThreadCall | ScriptThreadCallEndOn | ScriptMethodThreadCall | ScriptMethodThreadCallEndOn => Operand::FarParams,
            CallBuiltinFunction | CallBuiltinMethod => Operand::Builtin,
            ScriptThreadCallPointer
            | ScriptThreadCallPointerEndOn
            | ScriptMethodThreadCallPointer
            | ScriptMethodThreadCallPointerEndOn
            | IwBuiltinFunctionCallPointer
            | IwBuiltinMethodCallPointer => Operand::Params,
            SafeCreateLocalVariables | IwRegisterMultipleVariables => Operand::Hashes,
            EndOn => Operand::Params,
            IwSwitch => Operand::Switch,
            IwEndSwitch => Operand::Cases,
            T10Try | T10TryEnd => Operand::Bytes(2),
            T9EvalLocalVariableCachedDouble => Operand::Bytes(2),
            T10EvalLocalVariableCachedTriple => Operand::Bytes(3),
            T10GetVector2 => Operand::Bytes(8),
            T10GetVector4 => Operand::Bytes(16),
            _ => Operand::None,
        }
    }

    pub fn operand_without_counts(self) -> Operand {
        match self.operand() {
            Operand::FarParams => Operand::Far,
            Operand::Builtin => Operand::U16,
            Operand::Params if self != Op::EndOn => Operand::None,
            other => other,
        }
    }
}

pub const CASE: usize = 12;
pub const CASE_DEFAULT: u8 = 0;
pub const CASE_INT: u8 = 1;
pub const CASE_TEXT: u8 = 2;
pub const CASE_HASH: u8 = 4;
pub const CASE_TAG: u8 = 5;
pub const CASE_ASSET: u8 = 6;
pub const CASE_DVAR: u8 = 7;
pub const NO_CASE: u64 = 0xddef_deff_deff_deff;

const fn build_op_map(pairs: &[(Op, u16)]) -> [Option<u16>; Op::COUNT] {
    let mut map = [None; Op::COUNT];
    let mut i = 0;
    while i < pairs.len() {
        let (op, id) = pairs[i];
        map[op as usize] = Some(id);
        i += 1;
    }

    map
}

pub struct Table {
    id: [Option<u16>; Op::COUNT],
    op: &'static [Option<Op>],
}

include!(concat!(env!("OUT_DIR"), "/jup_opcode_gen.rs"));

impl Table {
    #[inline]
    pub fn id(&self, op: Op) -> Option<u16> {
        self.id[op as usize]
    }

    #[inline]
    pub fn byte(&self, op: Op) -> Option<u8> {
        self.id(op).map(|id| id as u8)
    }

    #[inline]
    pub fn has(&self, op: Op) -> bool {
        self.id[op as usize].is_some()
    }

    #[inline]
    pub fn op(&self, id: impl Into<u16>) -> Option<Op> {
        self.op.get(id.into() as usize).copied().flatten()
    }

    pub fn ids(&self) -> impl Iterator<Item = (u16, Op)> {
        (0..).zip(self.op).filter_map(|(id, op)| op.map(|op| (id, op)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_acts_8b_ones() {
        let t = table();
        assert_eq!(t.byte(Op::CheckClearParams), Some(0x39));
        assert_eq!(t.byte(Op::SafeCreateLocalVariables), Some(0x4d));
        assert_eq!(t.byte(Op::IwRegisterMultipleVariables), Some(0x79));
        assert_eq!(t.byte(Op::PreScriptCall), Some(0x69));
        assert_eq!(t.byte(Op::End), Some(0x63));
        assert_eq!(t.byte(Op::GetString), Some(0x38));
        assert_eq!(t.byte(Op::IwGetLevel), Some(0x2f));
        assert_eq!(t.byte(Op::IwNotify), Some(0x7b));
        assert_eq!(t.byte(Op::CallBuiltinFunction), Some(0x92));
        assert_eq!(t.byte(Op::ScriptFunctionCall), Some(0x90));
        assert_eq!(t.byte(Op::GetResolveFunction), Some(0x6c));
        assert_eq!(t.byte(Op::Jump), Some(0x80));
        assert_eq!(t.byte(Op::DevblockBegin), Some(0x75));
        assert_eq!(t.byte(Op::BoolNot), Some(0x1a));
        assert_eq!(t.op(0x53u8), Some(Op::BoolNot));

        for op in [
            Op::GetSignedByte,
            Op::GetShort,
            Op::GetInteger,
            Op::Nop,
            Op::SuperEqual,
            Op::CastCanon,
            Op::IwRegisterVariable,
        ] {
            assert!(!t.has(op), "{op:?}");
        }
    }
}
