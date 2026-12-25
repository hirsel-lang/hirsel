import HirselMachine.Borrow

/-! The statements that let a build use code because of a theorem. Hirsel pins this module's
export. An author proves `Implements`, about what a definition computes. For each build, Hirsel
applies that proof to the definition that the build has, reads the arguments of the `Admits` that
comes out, and has all of it rechecked. -/

namespace HirselMachine
open CheckedIR

/-- The target whose calling convention `Entry` and `Returned` state. -/
def target : String := "x86_64-unknown-linux-gnu"

inductive Inputs where
  | words (arity : Nat)
  | bytes

/-- The bytes `code` may stand in for the definition that `b` holds for `selector`. -/
def Admits (b : EvidenceBundle) (selector : String) (inputs : Inputs) (result : String)
    (code : List Nat) : Prop :=
  b.target = target ∧ (∀ n ∈ code, n < 256) ∧
  match inputs with
  | .bytes => Scans b selector result (code.map (BitVec.ofNat 8))
  | .words arity => ∃ clobbers steps,
      Candidate.Refines ⟨code.map (BitVec.ofNat 8), clobbers, steps⟩ b selector arity result

/-- `b` without its places in a source file. They only say where a failure is reported, and no
definition that can fail satisfies `Admits`. -/
def placeless (b : Body) : Body := { b with sites := [], origins := [], raises := [] }

/-- The definition that `b` holds for `selector` is valid, places included, and computes as
`subject` does. -/
def fits (b : EvidenceBundle) (selector : String) (inputs : Inputs) (result : String)
    (subject : Body) : Bool :=
  b.target == target &&
  match Decode.findDefinition b selector with
  | .error _ => false
  | .ok ev =>
    match inputs with
    | .bytes => Borrow.valid ev selector && decide (placeless ev.body = subject)
    | .words arity =>
      match validateDefinition ev selector (List.replicate arity "u64") result with
      | .error _ => false
      | .ok vb => decide (placeless vb.body = subject ∧ vb.extra = 0)

/-- The bytes `code` may stand in for every definition of `selector` that computes as `subject`
does. -/
def Implements (subject : Body) (selector : String) (inputs : Inputs) (result : String)
    (code : List Nat) : Prop :=
  ∀ b, fits b selector inputs result subject = true → Admits b selector inputs result code

end HirselMachine
