import Hirsel.Model.Core
import Hirsel.Model.Seq

namespace Hirsel.Model

/-- A Hirsel `Map[K, V]` represented as an insertion-ordered association list (SEM-5). -/
structure HMap (K V : Type) where
  entries : List (K × V)
  deriving Repr

def HMap.empty : HMap K V := ⟨[]⟩

def HMap.noDupAux [BEq K] : List (K × V) → Prop
  | [] => True
  | (k, _) :: rest => (∀ p ∈ rest, (p.1 == k) = false) ∧ HMap.noDupAux rest

def HMap.noDup [BEq K] (m : HMap K V) : Prop :=
  HMap.noDupAux m.entries

/-- Well-formedness of a `Map[K, V]`: fits under the 2^57 byte address limit and has unique keys. -/
def wfMap [BEq K] (entrySize : Nat) (m : HMap K V) : Prop :=
  wfLen entrySize m.entries.length ∧ m.noDup

def mapLen (m : HMap K V) : UInt64 :=
  m.entries.length.toUInt64

def mapIsEmpty (m : HMap K V) : Bool :=
  m.entries.isEmpty

def mapGet [BEq K] (m : HMap K V) (k : K) : Option V :=
  match m.entries.find? (fun p => p.1 == k) with
  | some (_, v) => some v
  | none => none

def mapContains [BEq K] (m : HMap K V) (k : K) : Bool :=
  m.entries.any (fun p => p.1 == k)

def replaceEntry [BEq K] : List (K × V) → K → V → Option (V × List (K × V))
  | [], _, _ => none
  | (k', v') :: rest, k, v =>
    if k' == k then some (v', (k', v) :: rest)
    else match replaceEntry rest k v with
      | some (old, rest') => some (old, (k', v') :: rest')
      | none => none

def HMap.insertPure [BEq K] (m : HMap K V) (k : K) (v : V) : HMap K V :=
  match replaceEntry m.entries k v with
  | some (_, es) => ⟨es⟩
  | none => ⟨m.entries ++ [(k, v)]⟩

/-- Builds a deduplicated insertion-ordered map by inserting entries in order. -/
def HMap.fromEntries [BEq K] (es : List (K × V)) : HMap K V :=
  es.foldl (fun acc (k, v) => acc.insertPure k v) HMap.empty

def mapInsert [BEq K] (entrySize : Nat) (m : HMap K V) (k : K) (v : V) : Prog (HMap K V) :=
  match replaceEntry m.entries k v with
  | some (_, es) => pure ⟨es⟩
  | none =>
    if fits entrySize (m.entries.length + 1) then pure ⟨m.entries ++ [(k, v)]⟩
    else throw .capacity

def mapInsertPrev [BEq K] (entrySize : Nat) (m : HMap K V) (k : K) (v : V) :
    Prog (Option V × HMap K V) :=
  match replaceEntry m.entries k v with
  | some (old, es) => pure (some old, ⟨es⟩)
  | none =>
    if fits entrySize (m.entries.length + 1) then pure (none, ⟨m.entries ++ [(k, v)]⟩)
    else throw .capacity

def removeEntry [BEq K] : List (K × V) → K → Option V × List (K × V)
  | [], _ => (none, [])
  | (k', v') :: rest, k =>
    if k' == k then (some v', rest)
    else
      let (res, rest') := removeEntry rest k
      (res, (k', v') :: rest')

def mapRemove [BEq K] (m : HMap K V) (k : K) : Option V × HMap K V :=
  let (res, es) := removeEntry m.entries k
  (res, ⟨es⟩)

def mapReserve (entrySize : Nat) (m : HMap K V) (additional : UInt64) : Prog (HMap K V) :=
  if fits entrySize (m.entries.length + additional.toNat) then pure m
  else throw .capacity

def mapUpdateAux [BEq K] (k : K) (f : σ → V → Prog ((R × V) × σ)) (st : σ) :
    List (K × V) → Prog (Option R × List (K × V) × σ)
  | [] => pure (none, [], st)
  | (k', v') :: rest =>
    if k' == k then do
      let ((r, v''), st') ← f st v'
      pure (some r, (k', v'') :: rest, st')
    else do
      let (res, rest', st') ← mapUpdateAux k f st rest
      pure (res, (k', v') :: rest', st')

def mapUpdate [BEq K] (m : HMap K V) (k : K) (f : σ → V → Prog ((R × V) × σ)) (st : σ) :
    Prog (Option R × HMap K V × σ) := do
  let (res, es, st') ← mapUpdateAux k f st m.entries
  pure (res, ⟨es⟩, st')

def mapUpdateRefAux [BEq K] (k : K) (f : σ → V → Refusals → Prog ((R × V × Refusals) × σ))
    (st : σ) (hr : Refusals) :
    List (K × V) → Prog (Option R × List (K × V) × σ × Refusals)
  | [] => pure (none, [], st, hr)
  | (k', v') :: rest =>
    if k' == k then do
      let ((r, v'', hr'), st') ← f st v' hr
      pure (some r, (k', v'') :: rest, st', hr')
    else do
      let (res, rest', st', hr') ← mapUpdateRefAux k f st hr rest
      pure (res, (k', v') :: rest', st', hr')

def mapUpdateRef [BEq K] (m : HMap K V) (k : K)
    (f : σ → V → Refusals → Prog ((R × V × Refusals) × σ)) (st : σ) (hr : Refusals) :
    Prog (Option R × HMap K V × σ × Refusals) := do
  let (res, es, st', hr') ← mapUpdateRefAux k f st hr m.entries
  pure (res, ⟨es⟩, st', hr')

def mapUpdateOrInsertAux [BEq K] (k : K) (f : σ → V → Prog ((R × V) × σ)) (st : σ) :
    List (K × V) → Prog (Option (R × List (K × V) × σ))
  | [] => pure none
  | (k', v') :: rest =>
    if k' == k then do
      let ((r, v''), st') ← f st v'
      pure (some (r, (k', v'') :: rest, st'))
    else do
      match ← mapUpdateOrInsertAux k f st rest with
      | some (r, rest', st') => pure (some (r, (k', v') :: rest', st'))
      | none => pure none

def mapUpdateOrInsert [BEq K] (entrySize : Nat) (m : HMap K V) (k : K) (initial : V)
    (f : σ → V → Prog ((R × V) × σ)) (st : σ) :
    Prog (R × HMap K V × σ) := do
  match ← mapUpdateOrInsertAux k f st m.entries with
  | some (r, es, st') => pure (r, ⟨es⟩, st')
  | none =>
    if !fits entrySize (m.entries.length + 1) then throw .capacity
    else do
      let ((r, v''), st') ← f st initial
      pure (r, ⟨m.entries ++ [(k, v'')]⟩, st')

def mapUpdateOrInsertRefAux [BEq K] (k : K)
    (f : σ → V → Refusals → Prog ((R × V × Refusals) × σ)) (st : σ) (hr : Refusals) :
    List (K × V) → Prog (Option (R × List (K × V) × σ × Refusals))
  | [] => pure none
  | (k', v') :: rest =>
    if k' == k then do
      let ((r, v'', hr'), st') ← f st v' hr
      pure (some (r, (k', v'') :: rest, st', hr'))
    else do
      match ← mapUpdateOrInsertRefAux k f st hr rest with
      | some (r, rest', st', hr') => pure (some (r, (k', v') :: rest', st', hr'))
      | none => pure none

def mapUpdateOrInsertRef [BEq K] (entrySize : Nat) (m : HMap K V) (k : K) (initial : V)
    (f : σ → V → Refusals → Prog ((R × V × Refusals) × σ)) (st : σ) (hr : Refusals) :
    Prog (R × HMap K V × σ × Refusals) := do
  match ← mapUpdateOrInsertRefAux k f st hr m.entries with
  | some (r, es, st', hr') => pure (r, ⟨es⟩, st', hr')
  | none =>
    if !fits entrySize (m.entries.length + 1) then throw .capacity
    else do
      let ((r, v'', hr'), st') ← f st initial hr
      pure (r, ⟨m.entries ++ [(k, v'')]⟩, st', hr')

open Lean.Order in
theorem mapUpdateAux_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (k : K) (f : γ → σ → V → Prog ((R × V) × σ)) (st : σ) (es : List (K × V))
    (h : monotone f) : monotone fun x => mapUpdateAux k (f x) st es := by
  induction es with
  | nil => intro x y _; exact PartialOrder.rel_refl
  | cons hd tl ih =>
    cases hd with | mk k' v' =>
    intro x y hxy
    simp only [mapUpdateAux]
    split
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy st v')) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (ih x y hxy)) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl

open Lean.Order in
@[partial_fixpoint_monotone]
theorem mapUpdate_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (m : HMap K V) (k : K) (f : γ → σ → V → Prog ((R × V) × σ)) (st : σ)
    (h : monotone f) : monotone fun x => mapUpdate m k (f x) st := by
  intro x y hxy
  simp only [mapUpdate]
  refine PartialOrder.rel_trans (MonoBind.bind_mono_left (mapUpdateAux_mono k f st m.entries h x y hxy)) ?_
  apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl

open Lean.Order in
theorem mapUpdateRefAux_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (k : K) (f : γ → σ → V → Refusals → Prog ((R × V × Refusals) × σ)) (st : σ) (hr : Refusals)
    (es : List (K × V)) (h : monotone f) :
    monotone fun x => mapUpdateRefAux k (f x) st hr es := by
  induction es with
  | nil => intro x y _; exact PartialOrder.rel_refl
  | cons hd tl ih =>
    cases hd with | mk k' v' =>
    intro x y hxy
    simp only [mapUpdateRefAux]
    split
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy st v' hr)) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (ih x y hxy)) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl

open Lean.Order in
@[partial_fixpoint_monotone]
theorem mapUpdateRef_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (m : HMap K V) (k : K) (f : γ → σ → V → Refusals → Prog ((R × V × Refusals) × σ))
    (st : σ) (hr : Refusals) (h : monotone f) :
    monotone fun x => mapUpdateRef m k (f x) st hr := by
  intro x y hxy
  simp only [mapUpdateRef]
  refine PartialOrder.rel_trans (MonoBind.bind_mono_left (mapUpdateRefAux_mono k f st hr m.entries h x y hxy)) ?_
  apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl

open Lean.Order in
theorem mapUpdateOrInsertAux_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (k : K) (f : γ → σ → V → Prog ((R × V) × σ)) (st : σ) (es : List (K × V))
    (h : monotone f) : monotone fun x => mapUpdateOrInsertAux k (f x) st es := by
  induction es with
  | nil => intro x y _; exact PartialOrder.rel_refl
  | cons hd tl ih =>
    cases hd with | mk k' v' =>
    intro x y hxy
    simp only [mapUpdateOrInsertAux]
    split
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy st v')) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (ih x y hxy)) ?_
      apply MonoBind.bind_mono_right; intro r; cases r <;> exact PartialOrder.rel_refl

open Lean.Order in
@[partial_fixpoint_monotone]
theorem mapUpdateOrInsert_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (entrySize : Nat) (m : HMap K V) (k : K) (initial : V)
    (f : γ → σ → V → Prog ((R × V) × σ)) (st : σ)
    (h : monotone f) : monotone fun x => mapUpdateOrInsert entrySize m k initial (f x) st := by
  intro x y hxy
  simp only [mapUpdateOrInsert]
  refine PartialOrder.rel_trans
    (MonoBind.bind_mono_left (mapUpdateOrInsertAux_mono k f st m.entries h x y hxy)) ?_
  apply MonoBind.bind_mono_right
  intro r
  cases r with
  | some _ => exact PartialOrder.rel_refl
  | none =>
    cases fits entrySize (m.entries.length + 1) with
    | false => exact PartialOrder.rel_refl
    | true =>
      simp only [Bool.not_true, Bool.false_eq_true, ite_false]
      refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy st initial)) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl

open Lean.Order in
theorem mapUpdateOrInsertRefAux_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (k : K) (f : γ → σ → V → Refusals → Prog ((R × V × Refusals) × σ)) (st : σ) (hr : Refusals)
    (es : List (K × V)) (h : monotone f) :
    monotone fun x => mapUpdateOrInsertRefAux k (f x) st hr es := by
  induction es with
  | nil => intro x y _; exact PartialOrder.rel_refl
  | cons hd tl ih =>
    cases hd with | mk k' v' =>
    intro x y hxy
    simp only [mapUpdateOrInsertRefAux]
    split
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy st v' hr)) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl
    · refine PartialOrder.rel_trans (MonoBind.bind_mono_left (ih x y hxy)) ?_
      apply MonoBind.bind_mono_right; intro r; cases r <;> exact PartialOrder.rel_refl

open Lean.Order in
@[partial_fixpoint_monotone]
theorem mapUpdateOrInsertRef_mono {γ : Sort u} [PartialOrder γ] [BEq K]
    (entrySize : Nat) (m : HMap K V) (k : K) (initial : V)
    (f : γ → σ → V → Refusals → Prog ((R × V × Refusals) × σ)) (st : σ) (hr : Refusals)
    (h : monotone f) :
    monotone fun x => mapUpdateOrInsertRef entrySize m k initial (f x) st hr := by
  intro x y hxy
  simp only [mapUpdateOrInsertRef]
  refine PartialOrder.rel_trans
    (MonoBind.bind_mono_left (mapUpdateOrInsertRefAux_mono k f st hr m.entries h x y hxy)) ?_
  apply MonoBind.bind_mono_right
  intro r
  cases r with
  | some _ => exact PartialOrder.rel_refl
  | none =>
    cases fits entrySize (m.entries.length + 1) with
    | false => exact PartialOrder.rel_refl
    | true =>
      simp only [Bool.not_true, Bool.false_eq_true, ite_false]
      refine PartialOrder.rel_trans (MonoBind.bind_mono_left (h x y hxy st initial hr)) ?_
      apply MonoBind.bind_mono_right; intro _; exact PartialOrder.rel_refl

end Hirsel.Model
