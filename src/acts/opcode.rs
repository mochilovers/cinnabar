macro_rules! ops {
    ($($op:ident = $name:literal,)*) => {
        #[repr(u16)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Op { $($op,)* }

        impl Op {
            pub const ALL: &'static [Op] = &[$(Op::$op,)*];
            pub const COUNT: usize = Self::ALL.len();

            pub fn name(self) -> &'static str {
                match self { $(Op::$op => $name,)* }
            }
        }
    };
}

ops! {
    Abort = "Abort",
    AddToArray = "AddToArray",
    AddToStruct = "AddToStruct",
    AutoBreakpoint = "AutoBreakpoint",
    BitAnd = "Bit_And",
    BitOr = "Bit_Or",
    BitXor = "Bit_Xor",
    BoolComplement = "BoolComplement",
    BoolNot = "BoolNot",
    Breakpoint = "Breakpoint",
    CallBuiltinFunction = "CallBuiltinFunction",
    CallBuiltinMethod = "CallBuiltinMethod",
    CastAndEvalFieldVariable = "CastAndEvalFieldVariable",
    CastBool = "CastBool",
    CastCanon = "CastCanon",
    CastFieldObject = "CastFieldObject",
    CheckClearParams = "CheckClearParams",
    ClassFunctionCall = "ClassFunctionCall",
    ClassFunctionThreadCall = "ClassFunctionThreadCall",
    ClassFunctionThreadCallEndOn = "ClassFunctionThreadCallEndOn",
    ClearArray = "ClearArray",
    ClearFieldVariable = "ClearFieldVariable",
    ClearFieldVariableOnStack = "ClearFieldVariableOnStack",
    ClearParams = "ClearParams",
    CreateArray = "CreateArray",
    CreateStruct = "CreateStruct",
    Dec = "Dec",
    DecTop = "DecTop",
    DevOpcode = "DevOp",
    DevblockBegin = "DevblockBegin",
    Divide = "Divide",
    EmptyArray = "EmptyArray",
    End = "End",
    EndOn = "EndOn",
    EndOnCallback = "EndOnCallback",
    EndSwitch = "EndSwitch",
    Equal = "Equal",
    ErrorBreakpoint = "ErrorBreakpoint",
    EvalArray = "EvalArray",
    EvalArrayRef = "EvalArrayRef",
    EvalFieldObjectFromRef = "EvalFieldObjectFromRef",
    EvalFieldVariable = "EvalFieldVariable",
    EvalFieldVariableOnStack = "EvalFieldVariableOnStack",
    EvalFieldVariableOnStackRef = "EvalFieldVariableOnStackRef",
    EvalFieldVariableRef = "EvalFieldVariableRef",
    EvalGlobalObjectFieldVariable = "EvalGlobalObjectFieldVariable",
    EvalLocalVariableCached = "EvalLocalVariableCached",
    EvalLocalVariableCachedDebug = "EvalLocalVariableCachedDebug",
    EvalLocalVariableCachedSafe = "EvalLocalVariableCachedSafe",
    EvalLocalVariableDefined = "EvalLocalVariableDefined",
    EvalLocalVariableRefCached = "EvalLocalVariableRefCached",
    EvalLocalVariableRefCachedDebug = "EvalLocalVariableRefCachedDebug",
    EvalSelfFieldVariable = "EvalSelfFieldVariable",
    FirstArrayKey = "FirstArrayKey",
    FirstArrayKeyCached = "FirstArrayKeyCached",
    GetAnimGRef = "GetAnimGRef",
    GetByte = "GetByte",
    GetClasses = "GetClasses",
    GetClassesObject = "GetClassesObject",
    GetFloat = "GetFloat",
    GetFunction = "GetFunction",
    GetGlobal = "GetGlobal",
    GetGlobalObject = "GetGlobalObject",
    GetHash = "GetHash",
    GetHash32 = "GetHash32",
    GetInteger = "GetInteger",
    GetLongInteger = "GetLongInteger",
    GetNegByte = "GetNegByte",
    GetNegUnsignedInteger = "GetNegUnsignedInteger",
    GetNegUnsignedShort = "GetNegUnsignedShort",
    GetObjectType = "GetObjectType",
    GetResolveFunction = "GetResolveFunction",
    GetSelf = "GetSelf",
    GetSelfObject = "GetSelfObject",
    GetShort = "GetShort",
    GetSignedByte = "GetSignedByte",
    GetString = "GetString",
    GetTime = "GetTime",
    GetUIntPtr = "GetUIntPtr",
    GetUndefined = "GetUndefined",
    GetUnsignedInteger = "GetUnsignedInteger",
    GetUnsignedShort = "GetUnsignedShort",
    GetVector = "GetVector",
    GetWorld = "GetWorld",
    GetWorldObject = "GetWorldObject",
    GetZero = "GetZero",
    GreaterThan = "GreaterThan",
    GreaterThanOrEqualTo = "GreaterThanOrEqualTo",
    IgnoreWaittillVariableFieldCached = "IgnoreWaittillVariableFieldCached",
    Inc = "Inc",
    InvalidOpCode = "InvalidOpCode",
    IsDefined = "IsDefined",
    IwAddToStruct = "IW_AddToStruct",
    IwAppendToArray = "IW_AppendToArray",
    IwBuiltinFunctionCallPointer = "IW_BuiltinFunctionCallPointer",
    IwBuiltinMethodCallPointer = "IW_BuiltinMethodCallPointer",
    IwClearFieldVariableRef = "IW_ClearFieldVariableRef",
    IwEndSwitch = "IW_EndSwitch",
    IwEvalAnimFieldVar = "IW_EvalAnimFieldVar",
    IwEvalAnimFieldVarRef = "IW_EvalAnimFieldVarRef",
    IwEvalArrayCachedField = "IW_EvalArrayCachedField",
    IwEvalLevelFieldVariable = "IW_EvalLevelFieldVariable",
    IwEvalLevelFieldVariableRef = "IW_EvalLevelFieldVariableRef",
    IwEvalLocalArrayCached = "IW_EvalLocalArrayCached",
    IwEvalLocalVariableCached0 = "IW_EvalLocalVariableCached0",
    IwEvalLocalVariableCached1 = "IW_EvalLocalVariableCached1",
    IwEvalLocalVariableCached2 = "IW_EvalLocalVariableCached2",
    IwEvalLocalVariableCached3 = "IW_EvalLocalVariableCached3",
    IwEvalLocalVariableCached4 = "IW_EvalLocalVariableCached4",
    IwEvalLocalVariableCached5 = "IW_EvalLocalVariableCached5",
    IwEvalLocalVariableObjectCached = "IW_EvalLocalVariableObjectCached",
    IwEvalSelfFieldVar = "IW_EvalSelfFieldVar",
    IwEvalSelfFieldVarRef = "IW_EvalSelfFieldVarRef",
    IwGetAnim = "IW_GetAnim",
    IwGetAnimation = "IW_GetAnimation",
    IwGetAnimationTree = "IW_GetAnimationTree",
    IwGetBuiltinFunction = "IW_GetBuiltinFunction",
    IwGetBuiltinMethod = "IW_GetBuiltinMethod",
    IwGetDVarHash = "IW_GetDVarHash",
    IwGetEmptyUnkE = "IW_GetEmptyUnkE",
    IwGetGame = "IW_GetGame",
    IwGetGameRef = "IW_GetGameRef",
    IwGetIString = "IW_GetIString",
    IwGetLevel = "IW_GetLevel",
    IwGetLocalizedHash = "IW_GetLocalizedHash",
    IwGetLocal = "IW_GetLocal",
    IwGetLevelGRef = "IW_GetLevelGRef",
    IwGetPositionRef = "IW_GetPositionRef",
    IwGetResourceHash = "IW_GetResourceHash",
    IwGetTagHash = "IW_GetTagHash",
    IwGetThread = "IW_GetThread",
    IwIsTrue = "IW_IsTrue",
    IwJump32 = "IW_Jump32",
    IwJumpBack = "IW_JumpBack",
    IwNotify = "IW_Notify",
    IwRegisterMultipleVariables = "IW_RegisterMultipleVariables",
    IwRegisterVariable = "IW_RegisterVariable",
    IwSetAnimFieldVar = "IW_SetAnimFieldVar",
    IwSetLevelFieldVariable = "IW_SetLevelFieldVariable",
    IwSetSelfFieldVar = "IW_SetSelfFieldVar",
    IwSetWaittillVariableFieldCached = "IW_SetWaittillVariableFieldCached",
    IwSingleEndon = "IW_SingleEndon",
    IwSingleWaitTill = "IW_SingleWaitTill",
    IwSwitch = "IW_Switch",
    IwVoidCodePos = "IW_VoidCodePos",
    IwWaitFrame = "IW_WaitFrame",
    IwWaitTillMatch = "IW_WaitTillMatch",
    Jump = "Jump",
    JumpOnDefined = "JumpOnDefined",
    JumpOnDefinedExpr = "JumpOnDefinedExpr",
    JumpOnFalse = "JumpOnFalse",
    JumpOnFalseExpr = "JumpOnFalseExpr",
    JumpOnGreaterThan = "JumpOnGreaterThan",
    JumpOnLessThan = "JumpOnLessThan",
    JumpOnTrue = "JumpOnTrue",
    JumpOnTrueExpr = "JumpOnTrueExpr",
    JumpPush = "JumpPush",
    LessThan = "LessThan",
    LessThanOrEqualTo = "LessThanOrEqualTo",
    Minus = "Minus",
    Modulus = "Modulus",
    Multiply = "Multiply",
    NextArrayKey = "NextArrayKey",
    Nop = "Nop",
    NotEqual = "NotEqual",
    Notify = "Notify",
    NotifyBreakpoint = "NotifyBreakpoint",
    PixBeginEvent = "PixBeginEvent",
    PixEndEvent = "PixEndEvent",
    Plus = "Plus",
    PreScriptCall = "PreScriptCall",
    ProfileStart = "ProfileStart",
    ProfileStop = "ProfileStop",
    PushEntityVar = "PushEntityVar",
    PushVar = "PushVar",
    Return = "Return",
    SafeCreateLocalVariables = "SafeCreateLocalVariables",
    SafeDecTop = "SafeDecTop",
    SatEndon = "SAT_Endon",
    SatGetOmnVarHash = "SAT_GetOmnVarHash",
    ScriptFunctionCall = "ScriptFunctionCall",
    ScriptFunctionCallPointer = "ScriptFunctionCallPointer",
    ScriptMethodCall = "ScriptMethodCall",
    ScriptMethodCallPointer = "ScriptMethodCallPointer",
    ScriptMethodThreadCall = "ScriptMethodThreadCall",
    ScriptMethodThreadCallEndOn = "ScriptMethodThreadCallEndOn",
    ScriptMethodThreadCallPointer = "ScriptMethodThreadCallPointer",
    ScriptMethodThreadCallPointerEndOn = "ScriptMethodThreadCallPointerEndOn",
    ScriptThreadCall = "ScriptThreadCall",
    ScriptThreadCallEndOn = "ScriptThreadCallEndOn",
    ScriptThreadCallPointer = "ScriptThreadCallPointer",
    ScriptThreadCallPointerEndOn = "ScriptThreadCallPointerEndOn",
    SetLocalVariableCached = "SetLocalVariableCached",
    SetLocalVariableCachedOnStack = "SetLocalVariableCachedOnStack",
    SetNextArrayKeyCached = "SetNextArrayKeyCached",
    SetVariableField = "SetVariableField",
    SetVariableFieldRef = "SetVariableFieldRef",
    ShiftLeft = "ShiftLeft",
    ShiftRight = "ShiftRight",
    SizeOf = "SizeOf",
    SuperEqual = "SuperEqual",
    SuperNotEqual = "SuperNotEqual",
    Switch = "Switch",
    T10ArrayContainsKey = "T10_ArrayContainsKey",
    T10EvalLocalVariableCachedTriple = "T10_EvalLocalVariableCachedTriple",
    T10FlatArgs = "T10_FlatArgs",
    T10GetScrHash = "T10_GetScrHash",
    T10GetVector2 = "T10_GetVector2",
    T10GetVector4 = "T10_GetVector4",
    T10GreaterThanOrSuperEqualTo = "T10_GreaterThanOrSuperEqualTo",
    T10LowerThanOrSuperEqualTo = "T10_LowerThanOrSuperEqualTo",
    T10Try = "T10_Try",
    T10TryEnd = "T10_TryEnd",
    T10Vector4 = "T10_Vector4",
    T7ProfileStart = "T7_ProfileStart",
    T8cGetLazyFunction = "T8C_GetLazyFunction",
    T9DecLocalVariableCached = "T9_DecLocalVariableCached",
    T9EndOnCallbackParam = "T9_EndOnCallbackParam",
    T9EvalArrayCached = "T9_EvalArrayCached",
    T9EvalFieldVariableFromGlobalObject = "T9_EvalFieldVariableFromGlobalObject",
    T9EvalFieldVariableFromObjectCached = "T9_EvalFieldVariableFromObjectCached",
    T9EvalFieldVariableFromObjectFromRef = "T9_EvalFieldVariableFromObjectFromRef",
    T9EvalLocalVariableCachedDouble = "T9_EvalLocalVariableCachedDouble",
    T9GetVarRef = "T9_GetVarRef",
    T9IncLocalVariableCached = "T9_IncLocalVariableCached",
    T9IteratorKey = "T9_IteratorKey",
    T9IteratorNext = "T9_IteratorNext",
    T9IteratorVal = "T9_IteratorVal",
    T9SetFieldVariableFromObjectFromRef = "T9_SetFieldVariableFromObjectFromRef",
    T9SetVariableFieldFromEvalArrayRef = "T9_SetVariableFieldFromEvalArrayRef",
    ThreadEndBreakpoint = "ThreadEndBreakpoint",
    Undefined = "Undefined",
    Unknown10e = "Unknown10e",
    Unknown126 = "Unknown126",
    Unknown35 = "Unknown35",
    Unknown38 = "Unknown38",
    Unknown9e = "Unknown9e",
    Unknownc7 = "Unknownc7",
    Vector = "Vector",
    VectorConstant = "VectorConstant",
    VectorScale = "VectorScale",
    Wait = "Wait",
    Wait2 = "Wait2",
    WaitFrame = "WaitFrame",
    WaitTill = "WaitTill",
    WaitTillFrameEnd = "WaitTillFrameEnd",
    WaitTillMatch = "WaitTillMatch",
    WaitTillMatch2 = "WaitTillMatch2",
    WaitTillMatchTimeout = "WaitTillMatchTimeout",
    WaittillTimeout = "WaittillTimeout",
    WatchBreakpoint = "WatchBreakpoint",
}

impl Op
{
    pub fn by_name(name: &str) -> Option<Op>
    {
        static NAMES: std::sync::OnceLock<std::collections::HashMap<&'static str, Op>> = std::sync::OnceLock::new();
        NAMES
            .get_or_init(|| Op::ALL.iter().map(|op| (op.name(), *op)).collect())
            .get(name)
            .copied()
    }
}

pub struct Map
{
    by_value: std::collections::HashMap<u16, Op>,
}

impl Map
{
    pub fn parse(text: &str) -> Map
    {
        let mut by_value = std::collections::HashMap::new();
        for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let mut words = line.split_ascii_whitespace();
            let Some(op) = words.next().and_then(Op::by_name) else { continue };
            for value in words
            {
                if let Ok(v) = u16::from_str_radix(value.trim_start_matches("0x"), 16)
                {
                    by_value.insert(v, op);
                }
            }
        }
        Map { by_value }
    }

    pub fn op(&self, value: u16) -> Option<Op>
    {
        self.by_value.get(&value).copied()
    }

    #[cfg(test)]
    pub fn value(&self, op: Op) -> Option<u16>
    {
        self.by_value.iter().filter(|(_, o)| **o == op).map(|(v, _)| *v).min()
    }
}
