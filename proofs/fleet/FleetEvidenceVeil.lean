module

public import Veil

set_option warningAsError true
set_option veil.violationIsError true
set_option veil.smt.trust false

/- A slot includes incarnation. The window identifies a controller epoch and
observation interval. Authenticated reports bind the target and both legs,
including every path change. Completeness, stable dependency identities and
physical domain separation are producer assumptions. Only the tested target
is excluded from the dependency union. -/
veil module FleetEvidenceVeil

type slot
type window
type report
type domain
type dependency

immutable function host : slot → domain
immutable function witness : report → slot
immutable function subject : report → slot
immutable function observed : report → window
immutable relation authenticated : report → Bool
immutable relation complete : report → Bool
immutable relation timeout : report → Bool
immutable relation uses : report → dependency → Bool

individual target : slot
individual current : window
individual healthy : Bool
relation past : window → Bool
relation negative : report → Bool
relation counted : report → report → Bool

#gen_state

after_init {
  healthy := false
  past WW := false
  negative R := false
  counted R S := false
}

action laterOrRestart (nextWindow : window) (nextTarget : slot) {
  require nextWindow ≠ current ∧ ¬ past nextWindow
  past current := true
  current := nextWindow
  target := nextTarget
  healthy := false
  negative R := false
  counted R S := false
}

action receiveTimeout (r : report) {
  require authenticated r ∧ timeout r ∧ complete r
  require observed r = current ∧ subject r = target
  require ∃ d, uses r d
  negative r := true
}

action receiveSuccess (r : report) {
  require authenticated r ∧ ¬ timeout r
  require observed r = current ∧ subject r = target
  healthy := true
  counted R S := false
}

action assess (a b : report) {
  require ¬ healthy ∧ negative a ∧ negative b
  require host (witness a) ≠ host (witness b)
  require host (witness a) ≠ host target ∧ host (witness b) ≠ host target
  require ∀ d, ¬ (uses a d ∧ uses b d)
  counted a b := true
}

action refuse (r : report) {
  require ¬ authenticated r ∨ observed r ≠ current ∨ subject r ≠ target ∨ ¬ complete r
  healthy := healthy
}

action deliverResult {
  healthy := healthy
}

invariant [FreshVotes]
  ∀ r, negative r → authenticated r ∧ timeout r ∧ complete r ∧
    observed r = current ∧ subject r = target ∧ ∃ d, uses r d

safety [IndependentEvidence]
  ∀ a b, counted a b → ¬ healthy ∧ negative a ∧ negative b ∧
    witness a ≠ witness b ∧ host (witness a) ≠ host (witness b) ∧
    host (witness a) ≠ host target ∧ host (witness b) ≠ host target ∧
    ∀ d, ¬ (uses a d ∧ uses b d)

#gen_spec
#check_invariants
#gen_theorems

end FleetEvidenceVeil
