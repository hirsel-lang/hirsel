import Lean

set_option warningAsError true

namespace Git

abbrev Name := List UInt8
abbrev Path := List Name

structure Entry (width : Nat) where
  mode : Nat
  oid : Fin width → UInt8

inductive Tree (width : Nat) where
  | node (entry : Entry width) (children : Name → Option (Tree width))

variable {w : Nat}

abbrev Forest (w : Nat) := Name → Option (Tree w)
abbrev Rehash (w : Nat) := Forest w → Entry w

def children : Option (Tree w) → Forest w
  | none => fun _ => none
  | some (.node _ f) => f

def lookup (t : Option (Tree w)) : Path → Option (Tree w)
  | [] => t
  | a :: p => lookup (children t a) p

noncomputable def rebuild (hash : Rehash w) (f : Forest w) : Option (Tree w) := by
  classical
  exact if ∀ a, f a = none then none else some (.node (hash f) f)

theorem children_rebuild (hash : Rehash w) (f : Forest w) :
    children (rebuild hash f) = f := by
  unfold rebuild
  split
  · next h => funext a; exact (h a).symm
  · rfl

structure Edit (w : Nat) where
  path : Path
  replacement : Option (Tree w)

noncomputable def edit (hash : Rehash w) (t value : Option (Tree w)) :
    Path → Option (Tree w)
  | [] => value
  | a :: p => rebuild hash fun b =>
      if b = a then edit hash (children t a) value p else children t b

theorem atEdit (hash : Rehash w) (t value : Option (Tree w)) (p : Path) :
    lookup (edit hash t value p) p = value := by
  induction p generalizing t with
  | nil => rfl
  | cons a p ih => simp only [edit, lookup, children_rebuild, ite_true, ih]

def separate (p q : Path) := ¬ p <+: q ∧ ¬ q <+: p

theorem untouched (hash : Rehash w) (t value : Option (Tree w)) (p q : Path)
    (h : separate p q) : lookup (edit hash t value p) q = lookup t q := by
  induction p generalizing t q with
  | nil => exact False.elim (h.1 ⟨q, rfl⟩)
  | cons a p ih =>
    cases q with
    | nil => exact False.elim (h.2 ⟨_, rfl⟩)
    | cons b q =>
      simp only [edit, lookup, children_rebuild]
      split
      · next eq =>
        subst b
        apply ih
        constructor
        · rintro ⟨r, hr⟩
          exact h.1 ⟨r, congrArg (List.cons a) hr⟩
        · rintro ⟨r, hr⟩
          exact h.2 ⟨r, congrArg (List.cons a) hr⟩
      · rfl

theorem untouchedBatch (hash : Rehash w) (t : Option (Tree w)) (es : List (Edit w))
    (q : Path) (h : ∀ e ∈ es, separate e.path q) :
    lookup (es.foldl (fun u e => edit hash u e.replacement e.path) t) q = lookup t q := by
  induction es generalizing t with
  | nil => rfl
  | cons e es ih =>
    rw [List.foldl_cons, ih _ (fun x hx => h x (List.mem_cons_of_mem _ hx))]
    exact untouched hash t e.replacement e.path q (h e (by simp))

end Git
