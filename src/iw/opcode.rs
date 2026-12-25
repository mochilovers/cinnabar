macro_rules! ops {
    ($($name:ident $(= $text:literal)?),* $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Op {
            $($name),*
        }

        pub const ALL: &[Op] = &[$(Op::$name),*];
        pub const COUNT: usize = ALL.len();

        impl Op {
            pub fn name(self) -> &'static str {
                match self {
                    $(Op::$name => ops!(@name $name $($text)?)),*
                }
            }
        }
    };
    (@name $name:ident $text:literal) => {
        $text
    };
    (@name $name:ident) => {
        concat!("OP_", stringify!($name))
    };
}

ops! {
    CastFieldObject,
    SetLocalVariableFieldCached,
    plus,
    RemoveLocalVariables,
    EvalSelfFieldVariableRef,
    ScriptFarMethodChildThreadCall,
    GetGameRef,
    EvalAnimFieldVariable,
    EvalLevelFieldVariableRef,
    GetThisthread,
    greater,
    waittillmatch,
    shift_right,
    dec,
    JumpOnTrue,
    bit_or,
    equality,
    ClearLocalVariableFieldCached0,
    notify,
    GetVector,
    ScriptMethodChildThreadCallPointer,
    PreScriptCall,
    GetByte,
    ScriptFarThreadCall,
    SetSelfFieldVariableField,
    JumpOnFalseExpr,
    GetUndefined,
    jumpback,
    JumpOnTrueExpr,
    CallBuiltin0,
    CallBuiltin1,
    CallBuiltin2,
    CallBuiltin3,
    CallBuiltin4,
    CallBuiltin5,
    CallBuiltin,
    SetLocalVariableFieldCached0,
    ClearFieldVariable,
    GetLevel,
    size,
    SafeSetWaittillVariableFieldCached,
    ScriptLocalMethodThreadCall,
    AddArray,
    endon,
    EvalFieldVariable,
    shift_left,
    EvalLocalArrayRefCached0,
    Return,
    CreateLocalVariable,
    SafeSetVariableFieldCached0,
    GetBuiltinFunction,
    ScriptLocalMethodCall,
    CallBuiltinMethodPointer,
    ScriptLocalChildThreadCall,
    GetSelfObject,
    GetGame,
    SetLevelFieldVariableField,
    EvalArray,
    GetSelf,
    End,
    EvalSelfFieldVariable,
    less_equal,
    EvalLocalVariableCached0,
    EvalLocalVariableCached1,
    EvalLocalVariableCached2,
    EvalLocalVariableCached3,
    EvalLocalVariableCached4,
    EvalLocalVariableCached5,
    EvalLocalVariableCached,
    EvalNewLocalArrayRefCached0,
    ScriptChildThreadCallPointer,
    EvalLocalVariableObjectCached,
    ScriptLocalThreadCall,
    GetInteger,
    ScriptMethodCallPointer,
    checkclearparams,
    SetAnimFieldVariableField,
    waittillmatch2,
    minus,
    ScriptLocalFunctionCall2,
    GetNegUnsignedShort,
    GetNegByte,
    SafeCreateVariableFieldCached,
    greater_equal,
    vector,
    GetBuiltinMethod,
    endswitch,
    ClearArray,
    DecTop,
    CastBool,
    EvalArrayRef,
    SetNewLocalVariableFieldCached0,
    GetZero,
    wait,
    waittill,
    GetIString,
    ScriptFarFunctionCall,
    GetAnimObject,
    GetAnimTree,
    EvalLocalArrayCached,
    modulo = "OP_mod",
    ScriptFarMethodThreadCall,
    GetUnsignedShort,
    clearparams,
    ScriptMethodThreadCallPointer,
    ScriptFunctionCallPointer,
    EmptyArray,
    SafeSetVariableFieldCached,
    ClearVariableField,
    EvalFieldVariableRef,
    ScriptLocalMethodChildThreadCall,
    EvalNewLocalVariableRefCached0,
    GetFloat,
    EvalLocalVariableRefCached,
    JumpOnFalse,
    BoolComplement,
    ScriptThreadCallPointer,
    ScriptFarFunctionCall2,
    less,
    BoolNot,
    waittillFrameEnd,
    waitframe,
    GetString,
    EvalLevelFieldVariable,
    GetLevelObject,
    inc,
    CallBuiltinMethod0,
    CallBuiltinMethod1,
    CallBuiltinMethod2,
    CallBuiltinMethod3,
    CallBuiltinMethod4,
    CallBuiltinMethod5,
    CallBuiltinMethod,
    GetAnim,
    switch,
    SetVariableField,
    divide,
    GetLocalFunction,
    ScriptFarChildThreadCall,
    multiply,
    ClearLocalVariableFieldCached,
    EvalAnimFieldVariableRef,
    EvalLocalArrayRefCached,
    EvalLocalVariableRefCached0,
    bit_and,
    GetAnimation,
    GetFarFunction,
    CallBuiltinPointer,
    jump,
    voidCodepos,
    ScriptFarMethodCall,
    inequality,
    ScriptLocalFunctionCall,
    bit_ex_or,
    NOP,
    abort,
    object,
    thread_object,
    EvalLocalVariable,
    EvalLocalVariableRef,
    prof_begin,
    prof_end,
    breakpoint,
    assignmentBreakpoint,
    manualAndAssignmentBreakpoint,
    BoolNotAfterAnd,
    FormalParams,
    IsDefined,
    IsTrue,
    NativeGetLocalFunction,
    NativeLocalFunctionCall,
    NativeLocalFunctionCall2,
    NativeLocalMethodCall,
    NativeLocalFunctionThreadCall,
    NativeLocalMethodThreadCall,
    NativeLocalFunctionChildThreadCall,
    NativeLocalMethodChildThreadCall,
    NativeGetFarFunction,
    NativeFarFunctionCall,
    NativeFarFunctionCall2,
    NativeFarMethodCall,
    NativeFarFunctionThreadCall,
    NativeFarMethodThreadCall,
    NativeFarFunctionChildThreadCall,
    NativeFarMethodChildThreadCall,
    EvalNewLocalArrayRefCached0_Precompiled,
    SetNewLocalVariableFieldCached0_Precompiled,
    CreateLocalVariable_Precompiled,
    SafeCreateVariableFieldCached_Precompiled,
    FormalParams_Precompiled,
    GetStatHash,
    GetUnkxHash,
    GetEnumHash,
    GetDvarHash,
    GetUnsignedInt,
    GetNegUnsignedInt,
    GetInteger64,
    iw9_139,
    iw9_140,
    iw9_141,
    iw9_142,
    iw9_143,
    iw9_144,
    iw9_166,
}

#[cfg(test)]
impl Op
{
    pub fn by_name(name: &str) -> Option<Op>
    {
        ALL.iter().copied().find(|op| op.name() == name)
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn names_are_gsc_tools()
    {
        assert_eq!(ALL.len(), 204);
        assert_eq!(Op::modulo.name(), "OP_mod");
        assert_eq!(Op::by_name("OP_GetVector"), Some(Op::GetVector));
        assert_eq!(Op::by_name("OP_waittillFrameEnd"), Some(Op::waittillFrameEnd));
    }
}
