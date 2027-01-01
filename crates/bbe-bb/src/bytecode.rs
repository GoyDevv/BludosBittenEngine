use crate::value::Value;
use std::collections::HashMap;

#[repr(u8)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum Op {
    LoadNil = 0,
    LoadBool = 1,
    LoadI16 = 2,
    LoadK = 3,
    Move = 4,
    AddII = 5,
    SubII = 6,
    MulII = 7,
    DivII = 8,
    ModII = 9,
    NegI = 10,
    AddFF = 11,
    SubFF = 12,
    MulFF = 13,
    DivFF = 14,
    NegF = 15,
    Not = 16,
    EqII = 17,
    LtII = 18,
    LeII = 19,
    EqFF = 20,
    LtFF = 21,
    LeFF = 22,
    Jmp = 23,
    JmpIfFalse = 24,
    ForStepI = 25,
    Call = 26,
    Ret = 27,
    RetVoid = 28,
    NewList = 29,
    ListGet = 30,
    ListSet = 31,
    ListLen = 32,
    Vec3New = 33,
    Vec3Add = 34,
    Vec3Sub = 35,
    Vec3MulS = 36,
    Vec3Dot = 37,
    Vec3Field = 38,
    BuiltinSqrt = 39,
    BuiltinAbs = 40,
    ForPrepI = 41,
    AddImmI = 42,
    LtJmpI = 43,
    LeJmpI = 44,
    EqJmpI = 45,
    LtImmJmpI = 46,
    LeImmJmpI = 47,
    BuiltinSin = 48,
    BuiltinCos = 49,
    HostCall = 50,
    LoadStr = 51,
    ListPush = 52,
    ListPop = 53,
    StrLen = 54,
    StrConcat = 55,
    EqStr = 56,
}

#[repr(u8)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum HostFn {
    MoveNode = 0,
    SetPos = 1,
    RotateNode = 2,
    SetRot = 3,
    SetScale = 4,
    GetPosX = 5,
    GetPosY = 6,
    GetPosZ = 7,
    SetTime = 8,
    LogValue = 9,
    PlaySound = 10,
    InputX = 11,
    InputY = 12,
    IsPressed = 13,
    SetUiValue = 14,
    SetUiProgress = 15,
    SetVelocity = 16,
    ApplyImpulse = 17,
    EmitParticles = 18,
    LoadScene = 19,
    SetVisible = 20,
    Elapsed = 21,
    Rand = 22,
    PlayAnim = 23,
    StopAnim = 24,
    SetAnimSpeed = 25,
    MathTan = 26,
    MathAtan2 = 27,
    MathAsin = 28,
    MathAcos = 29,
    MathFloor = 30,
    MathCeil = 31,
    MathRound = 32,
    MathMin = 33,
    MathMax = 34,
    MathClamp = 35,
    MathLerp = 36,
    MathPow = 37,
    MathDegToRad = 38,
    MathRadToDeg = 39,
    MathSign = 40,
    MoveAndSlide = 41,
    IsOnFloor = 42,
    IsOnWall = 43,
    IsOnCeiling = 44,
    ApplyForce = 45,
    ApplyTorque = 46,
    SetAngularVelocity = 47,
    GetVelX = 48,
    GetVelY = 49,
    GetVelZ = 50,
    RaycastDist = 51,
    RaycastNode = 52,
    SpherecastDist = 53,
    GetRotX = 54,
    GetRotY = 55,
    GetRotZ = 56,
    GetForwardX = 57,
    GetForwardY = 58,
    GetForwardZ = 59,
    GetRightX = 60,
    GetRightY = 61,
    GetRightZ = 62,
    FindNode = 63,
    GetParent = 64,
    SetActiveCamera = 65,
    GetJoystickX = 66,
    GetJoystickY = 67,
    IsButtonPressed = 68,
    SetUiText = 69,
    SetUiColor = 70,
    SetUiPos = 71,
    LogText = 72,
    GetSelfId = 73,
    SetVar = 74,
    GetVar = 75,
    GetUpX = 76,
    GetUpY = 77,
    GetUpZ = 78,
    GetScaleX = 79,
    GetScaleY = 80,
    GetScaleZ = 81,
    Dist3D = 82,
    LookAt = 83,
    IsButtonClicked = 84,
    SetFov = 85,
    NavMoveTo = 86,
    NavStop = 87,
    NavRemaining = 88,
    PhysicsExplosion = 89,
    JointSetMotor = 90,
    HotelGenerate = 91,
    CoopPlaceProp = 92,
    CoopSnapPhoto = 93,
    QualitySetPreset = 94,
    SetLightEnabled = 95,
    SetLightIntensity = 96,
    SetLightColor = 97,
    SetLightRange = 98,
    RestartScene = 99,
    StopSound = 100,
    PlaySound3d = 101,
    GrabProp = 102,
    UpdateHeldProp = 103,
    ReleaseProp = 104,
    AiRegister = 105,
    AiNotifySound = 106,
    AiSetPeek = 107,
    AiGetState = 108,
    IsActionDown = 109,
    IsActionJustPressed = 110,
    ActionStrength = 111,
    IsKeyDown = 112,
    IsKeyJustPressed = 113,
    NavAddLink = 114,
    SaveVar = 115,
    LoadVar = 116,
    HasSaveVar = 117,
    DeleteSaveVar = 118,
    SaveStr = 119,
    LoadStr = 120,
    TweenPos = 121,
    TweenRot = 122,
    TweenScale = 123,
    StopTweens = 124,
    AnimCreate = 125,
    AnimAddKeyPos = 126,
    AnimAddKeyRot = 127,
    AnimAddKeyScale = 128,
    AnimPlayScripted = 129,
    SpawnPrimitive = 130,
    CloneNode = 131,
    DestroyNode = 132,
    SetParent = 133,
    GetChildCount = 134,
    GetChild = 135,
    SetMaterialColor = 136,
    SetMaterialPbr = 137,
    SetEmissive = 138,
    SetFog = 139,
    SetPostfxParam = 140,
    SetSkyExposure = 141,
    ToStr = 142,
    StrContains = 143,
    RandRange = 144,
    TimerSet = 145,
    TimerLeft = 146,
    TimerDone = 147,
    EmitSignal = 148,
    HasSignal = 149,
    GetSignal = 150,
    CameraShake = 151,
    Vibrate = 152,
    GetDt = 153,
    GetUiProgress = 154,
    GetUiChecked = 155,
    SetUiChecked = 156,
    PlayUiAnim = 157,
    StopUiAnim = 158,
    SetGiEnabled = 159,
    GetGiEnabled = 160,
    SetGiPreset = 161,
    SetGiIntensity = 162,
    GetGiIntensity = 163,
    SetGiBounce = 164,
    GetGiBounce = 165,
    SetGiMultiBounce = 166,
    GetGiMultiBounce = 167,
    SetGiSky = 168,
    GetGiSky = 169,
    SetGiSunBounce = 170,
    GetGiSunBounce = 171,
    SetGiGround = 172,
    GetGiGround = 173,
    SetGiAlbedo = 174,
    GetGiAlbedo = 175,
    SetGiAmbient = 176,
    GetGiAmbient = 177,
    SetGiRange = 178,
    GetGiRange = 179,
    GetMouseDx = 180,
    GetMouseDy = 181,
}

#[inline]
pub const fn encode_abc(op: Op, a: u8, b: u8, c: u8) -> u32 {
    ((op as u32) << 24) | ((a as u32) << 16) | ((b as u32) << 8) | (c as u32)
}

#[inline]
pub const fn encode_abx(op: Op, a: u8, bx: u16) -> u32 {
    ((op as u32) << 24) | ((a as u32) << 16) | (bx as u32)
}

#[inline]
pub const fn encode_asbx(op: Op, a: u8, sbx: i16) -> u32 {
    encode_abx(op, a, sbx as u16)
}

#[inline]
pub const fn decode_op(ins: u32) -> u8 {
    (ins >> 24) as u8
}

#[inline]
pub const fn decode_a(ins: u32) -> usize {
    ((ins >> 16) & 0xFF) as usize
}

#[inline]
pub const fn decode_b(ins: u32) -> usize {
    ((ins >> 8) & 0xFF) as usize
}

#[inline]
pub const fn decode_c(ins: u32) -> usize {
    (ins & 0xFF) as usize
}

#[inline]
pub const fn decode_bx(ins: u32) -> usize {
    (ins & 0xFFFF) as usize
}

#[inline]
pub const fn decode_sbx(ins: u32) -> isize {
    ((ins & 0xFFFF) as u16 as i16) as isize
}

#[derive(Clone, Debug)]
pub struct FunctionProto {
    pub name: String,
    pub arity: u8,
    pub max_regs: u8,
    pub code: Vec<u32>,
    /// 1-indexed source line number for each bytecode instruction in `code`.
    pub lines: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct CompiledModule {
    pub constants: Vec<Value>,
    pub string_constants: Vec<String>,
    pub functions: Vec<FunctionProto>,
    pub fn_lookup: HashMap<String, u16>,
    pub version: u64,
}
