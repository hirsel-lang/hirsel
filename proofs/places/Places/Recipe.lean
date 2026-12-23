import Places.RecipeWalk

namespace Places.Recipe

abbrev Digest := Nat
abbrev Archive := Digest × Nat
abbrev Table := List (String × Archive)

inductive Object
  | group (hash : Digest)
  | body (hash : Digest)
  | annex (hash : Digest)
  | value (hash : Digest)
  | leaf (hash : Digest)
  | archive (pin : Archive)
deriving DecidableEq, Repr

structure ABI where
  identity : String
  signature : Digest
deriving DecidableEq

inductive Address
  | member (group ordinal : Nat)
  | foreign (table : Table) (identity header symbol : String)
  | builtin (number : Nat)
deriving DecidableEq

inductive Binding
  | internal (ordinal : Nat)
  | external (address : Address)
  | builtin (number : Nat)
  | value (hash : Digest)
deriving DecidableEq

inductive Slot
  | call (abi : ABI)
  | constant (typeHash : Digest)
deriving DecidableEq

structure Member where
  body : Digest
  bindings : List Binding := []

structure Group where
  hash : Digest
  members : List Member

inductive Kind
  | capability (tag : Nat)
  | foreign (definition : String)
deriving DecidableEq

structure Grant where
  ordinal : Nat
  kind : Kind
  archive : Option Archive := none
deriving DecidableEq

structure Body where
  hash : Digest
  annex : Digest
  abi : ABI
  slots : List Slot := []
  parameters : List (Nat × Kind) := []
  replayEntry : Bool := false
  visible : Bool := false
  waits : Bool := false
  adapter : Bool := false

structure Function where
  identity : String
  name : String
  header : String

structure Leaf where
  hash : Digest
  symbols : String
  table : Table
  functions : List Function

def Leaf.address (l : Leaf) (f : Function) :=
  Address.foreign l.table f.identity f.header (l.symbols ++ f.name)

inductive Role
  | serve | replay | publish
deriving DecidableEq

structure Export where
  name : String
  role : Role
  address : Address
  abi : ABI
  grants : List Grant := []
deriving DecidableEq

structure Input where
  exports : List Export
  groups : List Group
  bodies : List Body
  values : List Digest := []
  leaves : List Leaf := []
  archives : List Archive := []
  target : String
  builtin : Nat → Option ABI
  headerSignature : String → Digest
  headerInterface : String → String
  typedHash : Digest → Digest → Option Digest

namespace Input

def listed (r : Input) : List Object :=
  r.groups.map (fun g => .group g.hash) ++
  r.bodies.flatMap (fun b => [.body b.hash, .annex b.annex]) ++
  r.values.map .value ++ r.leaves.map (fun l => .leaf l.hash) ++ r.archives.map .archive

def group (r : Input) (h : Digest) := r.groups.find? (·.hash == h)
def body (r : Input) (h : Digest) := r.bodies.find? (·.hash == h)

def member (r : Input) : Address → Option Member
  | .member g i => (r.group g).bind (·.members[i]?)
  | _ => none

def foreign (r : Input) (a : Address) :=
  r.leaves.find? fun l => l.functions.any fun f => l.address f == a

def resolve (r : Input) (a : Address) : Option ABI :=
  match a with
  | .member .. => ((r.member a).bind fun m => r.body m.body).map (·.abi)
  | .foreign _ id header _ => (r.foreign a).map fun _ => ⟨id, r.headerSignature header⟩
  | .builtin n => r.builtin n

def groupsAt (r : Input) := r.groups.map (·.hash)

def edge (r : Input) (u v : Digest) : Bool :=
  (r.group u).any fun g => g.members.any fun m => m.bindings.any fun
    | .external (.member h i) => h == v && (r.member (.member h i)).isSome
    | _ => false

inductive Site
  | group (g : Digest)
  | member (g i : Nat)
  | slot (g i j : Nat)
  | grant (ordinal : Nat)
deriving DecidableEq

abbrev Use := Site × Object

def selected (r : Input) (l : Leaf) := (l.table.lookup r.target).map Object.archive

def slotUses (r : Input) (g i j : Nat) (b : Binding) : List Use :=
  let site := Site.slot g i j
  match b with
  | .value h => [(site, .value h)]
  | .external (.member h _) => [(site, .group h)]
  | .internal _ => [(site, .group g)]
  | .external a =>
    match r.foreign a with
    | some l => (site, .leaf l.hash) :: (r.selected l).toList.map (site, ·)
    | none => []
  | .builtin _ => []

def groupUses (r : Input) (h : Digest) : List Use :=
  (.group h, .group h) :: (r.group h).toList.flatMap fun g =>
    g.members.zipIdx.flatMap fun (m, i) =>
      let site := Site.member h i
      (site, .body m.body) ::
        ((r.body m.body).toList.map (fun b => (site, .annex b.annex)) ++
         m.bindings.zipIdx.flatMap fun (b, j) => r.slotUses h i j b)

def grants (e : Export) : List Use :=
  e.grants.filterMap fun g => g.archive.map fun p => (.grant g.ordinal, .archive p)

def root (e : Export) : Option Digest :=
  match e.address with
  | .member h _ => some h
  | _ => none

def uses (r : Input) (e : Export) : List Use :=
  grants e ++ (root e).toList.flatMap fun h =>
    (walk r.groupsAt r.edge h).flatMap r.groupUses

def bindings (r : Input) : List (Export × Use) :=
  r.exports.flatMap fun e => (r.uses e).map (e, ·)

def required (r : Input) : List Object := (r.bindings.map (·.2.2)).eraseDups

def called (r : Input) (a : Address) : Bool :=
  r.groups.any fun g => g.members.any fun m => m.bindings.contains (.external a)

def unresolved (r : Input) : Bool :=
  r.leaves.any (fun l => (r.selected l).isNone) ||
  r.groups.any fun g => r.required.contains (.group g.hash) &&
    g.members.any fun m => m.bindings.any fun
    | .external (.member h i) => (r.member (.member h i)).isNone
    | .external a => (r.foreign a).isNone
    | _ => false

def validSlot (r : Input) (g : Digest) (s : Slot) (b : Binding) : Bool :=
  match s, b with
  | .call abi, .internal i => r.resolve (.member g i) == some abi
  | .call abi, .external (.member h i) => g != h && r.resolve (.member h i) == some abi
  | .call abi, .external a@(.foreign ..) => r.resolve a == some abi
  | .call abi, .builtin n => r.resolve (.builtin n) == some abi
  | .constant t, .value h => r.typedHash h t == some h
  | _, _ => false

def validGroup (r : Input) (g : Group) : Bool :=
  let nodes := List.range g.members.length
  let internalEdge := fun i j => g.members[i]?.any fun m => m.bindings.contains (.internal j)
  !nodes.isEmpty &&
  nodes.all (fun i => nodes.all fun j => (walk nodes internalEdge i).contains j) &&
  !(r.groupsAt.any fun h => r.edge g.hash h && (walk r.groupsAt r.edge h).contains g.hash) &&
  g.members.all fun m => (r.body m.body).any fun b =>
    b.slots.length == m.bindings.length &&
    (b.slots.zip m.bindings).all fun (s, a) => r.validSlot g.hash s a

def validGrant (r : Input) (grant : Grant) : Bool :=
  match grant.kind with
  | .capability _ => grant.archive.isNone
  | .foreign id =>
    let leaves := r.leaves.filter fun l =>
      l.functions.any fun f => r.headerInterface f.header == id
    if leaves.isEmpty then grant.archive.isNone
    else leaves.all fun l => grant.archive == l.table.lookup r.target

def validExport (r : Input) (e : Export) : Bool :=
  ((r.member e.address).bind fun m => r.body m.body).any fun b =>
    b.abi == e.abi &&
    match e.role with
    | .serve =>
      b.parameters.length == e.grants.length &&
      b.parameters.zipIdx.all fun ((bits, kind), i) =>
        bits == 64 && e.grants.any fun grant =>
          grant.ordinal == i && grant.kind == kind && r.validGrant grant
    | .replay => e.grants.isEmpty && r.leaves.isEmpty && b.replayEntry &&
        b.parameters.isEmpty && !b.waits && b.visible
    | .publish => e.grants.isEmpty && b.visible && !b.waits && b.parameters.isEmpty && b.adapter

def targets (r : Input) : List Address :=
  (r.groups.flatMap fun g => g.members.zipIdx.map fun (_, i) => .member g.hash i) ++
  (r.leaves.flatMap fun l => l.functions.map l.address) ++
  (r.groups.flatMap fun g => g.members.flatMap fun m => m.bindings.filterMap fun
    | .builtin n => some (.builtin n)
    | _ => none)

def unique (r : Input) : Bool :=
  (r.leaves.map (·.symbols)).eraseDups.length == r.leaves.length &&
  r.targets.all fun a => r.targets.all fun b =>
    a == b || (r.resolve a).map (·.identity) != (r.resolve b).map (·.identity)

inductive Verdict
  | Accept | Missing | Extra | Conflict | Binding
deriving DecidableEq, Repr

def rootsValid (r : Input) : Bool :=
  (r.exports.map (·.name)).eraseDups.length == r.exports.length &&
  (r.exports.filter (·.role == .serve)).map (·.name) == ["main"] &&
  r.exports.all fun e => (r.member e.address).isSome

def judge (r : Input) : Verdict :=
  if !r.rootsValid then .Conflict
  else if r.unresolved || !r.required.all (r.listed.contains ·) then .Missing
  else if !r.listed.all (r.required.contains ·) ||
    r.leaves.any (fun l => l.functions.any fun f => !r.called (l.address f)) then .Extra
  else if !r.exports.all r.validExport || !r.groups.all r.validGroup then .Binding
  else if !r.unique then .Conflict
  else .Accept

end Input
end Places.Recipe
