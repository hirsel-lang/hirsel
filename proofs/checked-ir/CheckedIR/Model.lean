namespace CheckedIR

structure Range where
  start : Nat
  len : Nat
  deriving Repr, DecidableEq, BEq

inductive IntTy where
  | u64 | u32 | u16 | u8
  | i64 | i32 | i16 | i8
  deriving Repr, DecidableEq, BEq

def IntTy.isSigned : IntTy → Bool
  | .i64 | .i32 | .i16 | .i8 => true
  | _ => false

def IntTy.width : IntTy → Nat
  | .u8 | .i8 => 8
  | .u16 | .i16 => 16
  | .u32 | .i32 => 32
  | .u64 | .i64 => 64

def IntTy.unsignedMax (t : IntTy) : Nat :=
  2 ^ t.width - 1

inductive BinaryOp where
  | add | sub | mul | div | rem
  | shl | shr | bitAnd | bitOr | bitXor
  | min | max
  deriving Repr, DecidableEq, BEq

inductive CompareOp where
  | eq | ne | lt | le | gt | ge
  deriving Repr, DecidableEq, BEq

inductive AddressBase where
  | slot (id : Nat)
  | value (id : Nat)
  | address (id : Nat)
  deriving Repr, DecidableEq, BEq

inductive Step where
  | field (n : Nat)
  | index (v : Nat)
  | element (v : Nat)
  | byte (v : Nat)
  | deref
  deriving Repr, DecidableEq, BEq

structure AddressRow where
  base : AddressBase
  steps : Range
  deriving Repr, DecidableEq, BEq

inductive Callee where
  | direct (id : Nat)
  | taskEntry (id : Nat)
  | indirect (value : Nat)
  | closure (address : Nat)
  | runtime (range : Range) (name : String)
  deriving Repr, DecidableEq, BEq

inductive CallArg where
  | byValue (id : Nat)
  | byAddress (id : Nat)
  deriving Repr, DecidableEq, BEq

structure CallRow where
  callee : Callee
  args : Range
  results : Range
  fail : Option Nat
  deriving Repr, DecidableEq, BEq

inductive Inst where
  | const (result : Nat) (bits : UInt64)
  | binary (op : BinaryOp) (ty : IntTy) (result left right : Nat) (fail : Option Nat)
  | compare (op : CompareOp) (ty : IntTy) (result left right : Nat)
  | place (address : Nat) (fail : Option Nat)
  | read (result address : Nat)
  | locate (result address : Nat)
  | store (address value : Nat)
  | drop (address : Nat) (fail : Option Nat)
  | tick (fail : Option Nat)
  | call (callId : Nat)
  deriving Repr, DecidableEq, BEq

structure Edge where
  target : Nat
  args : Range
  deriving Repr, DecidableEq, BEq

structure Arm where
  key : UInt64
  edge : Nat
  deriving Repr, DecidableEq, BEq

inductive Cause where
  | bounds
  | unwrap (address : Option Nat)
  | fail (address : Nat)
  | assert (op : CompareOp) (text left right : Nat)
  | capacity (requested available : Nat)
  deriving Repr, DecidableEq, BEq

inductive Terminator where
  | jump (edge : Nat)
  | branch (condition yes no : Nat)
  | switch (value : Nat) (arms : Range) (otherwise : Nat)
  | raise (cause : Cause) (cleanup : Option Nat)
  | ret (values : Range)
  | propagate
  | unreachable
  deriving Repr, DecidableEq, BEq

structure Block where
  params : Range
  insts : Range
  term : Terminator
  deriving Repr, DecidableEq, BEq

structure Origin where
  site : Nat
  cleaning : Bool
  deriving Repr, DecidableEq, BEq

structure Body where
  taskBase : UInt64
  values : Nat
  sites : List String
  origins : List Origin
  raises : List Nat
  addresses : List AddressRow
  steps : List Step
  blocks : List Block
  insts : List Inst
  calls : List CallRow
  edges : List Edge
  arms : List Arm
  pool : List Nat
  args : List CallArg
  spelling : String
  deriving Repr, DecidableEq, BEq

inductive TypeDesc where
  | int (name : String) (width : Nat) (signed : Bool) (words : Nat)
  | bool (words : Nat)
  | unit (words : Nat)
  | other (name : String) (words : Nat)
  deriving Repr, DecidableEq, BEq

def TypeDesc.name : TypeDesc → String
  | .int n _ _ _ => n
  | .bool _ => "bool"
  | .unit _ => "()"
  | .other n _ => n

def TypeDesc.words : TypeDesc → Nat
  | .int _ _ _ w => w
  | .bool w => w
  | .unit w => w
  | .other _ w => w

structure ParamSig where
  name : String
  ty : TypeDesc
  mode : String
  words : Nat
  byAddress : Bool
  deriving Repr, DecidableEq, BEq

structure KnownConst where
  word : Nat
  bits : UInt64
  deriving Repr, DecidableEq, BEq

structure ResultSig where
  ty : TypeDesc
  words : Nat
  knownConstants : List KnownConst
  deriving Repr, DecidableEq, BEq

structure Signature where
  params : List ParamSig
  result : ResultSig
  waits : Bool
  noalloc : Bool
  entryParams : Nat
  deriving Repr, DecidableEq, BEq

structure BuildMeta where
  mode : String
  relink : String
  compiled : Nat
  reused : Nat
  unitCount : Nat
  sourcesSha256 : String
  shellBytes : Nat
  shellSha256 : String
  shellDescriptorSha256 : String
  imageBytes : Nat
  imageSha256 : String
  textOffset : Nat
  textBytes : Nat
  prefixBytes : Nat
  deriving Repr, DecidableEq, BEq

structure FailRecord where
  insn : Nat
  site : Nat
  deriving Repr, DecidableEq, BEq

structure MemberSection where
  role : String
  align : Nat
  start : Nat
  len : Nat
  zero : Nat
  deriving Repr, DecidableEq, BEq

/-- A semantic reference of a placed member. The bitmap leaves carry none, and the
decoder refuses any until their targets are modeled. -/
structure MemberRef where
  kind : String
  sectionIndex : Nat
  insn : Nat
  field : Nat
  width : Nat
  addend : Int
  pc : String
  targetKind : String
  targetId : Nat
  deriving Repr, DecidableEq, BEq

structure DirectCallee where
  id : Nat
  unit : String
  name : String
  deriving Repr, DecidableEq, BEq

/-- Call dependencies of a definition. Only leaves are admitted for now. -/
structure Dependencies where
  directCallees : List DirectCallee
  runtimeCallees : List String
  deriving Repr, DecidableEq, BEq

structure Member where
  origin : Nat
  revision : Nat
  codeBytes : Nat
  codeSha256 : String
  linkOffset : Nat
  sections : List MemberSection
  refs : List MemberRef
  entry : Nat
  frame : Nat
  status : Nat
  returns : List Nat
  calls : List Nat
  fails : List FailRecord
  deriving Repr, DecidableEq, BEq

structure DefinitionEvidence where
  selector : String
  functionId : Nat
  slot : Nat
  unit : String
  name : String
  package : String
  module : List String
  specialized : Bool
  reused : Bool
  bodySha256 : String
  member : Member
  dependencies : Dependencies
  signature : Signature
  body : Body
  deriving Repr, DecidableEq, BEq

structure EvidenceBundle where
  format : String
  request : Nat
  target : String
  abi : String
  backend : String
  memberSchema : Nat
  build : BuildMeta
  definitions : List DefinitionEvidence
  deriving Repr, DecidableEq, BEq

end CheckedIR
