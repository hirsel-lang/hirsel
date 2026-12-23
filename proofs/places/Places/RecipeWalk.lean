import Init

namespace Places.Recipe

/-- Edges are followed only to nodes in the decoded directory. -/
inductive Path (nodes : List Nat) (edge : Nat → Nat → Bool) (root : Nat) : Nat → Prop
  | start : Path nodes edge root root
  | step {u v} : Path nodes edge root u → v ∈ nodes → edge u v → Path nodes edge root v

private def adjacent (edge : Nat → Nat → Bool) (seen : List Nat) (v : Nat) :=
  seen.any (fun u => edge u v)

private def expand (edge : Nat → Nat → Bool) (seen todo : List Nat) : Nat → List Nat
  | 0 => seen
  | n+1 =>
    match todo.find? (adjacent edge seen) with
    | none => seen
    | some v => expand edge (v :: seen) (todo.erase v) n

def walk (nodes : List Nat) (edge : Nat → Nat → Bool) (root : Nat) :=
  expand edge [root] nodes (nodes.length + 1)

private theorem expand_exact (nodes : List Nat) (edge : Nat → Nat → Bool) (root : Nat)
    (n : Nat) (seen todo : List Nat) (room : todo.length < n) (start : root ∈ seen)
    (sound : ∀ u ∈ seen, Path nodes edge root u)
    (sub : ∀ u ∈ todo, u ∈ nodes)
    (cover : ∀ u ∈ nodes, u ∈ seen ∨ u ∈ todo) (v : Nat) :
    v ∈ expand edge seen todo n ↔ Path nodes edge root v := by
  induction n generalizing seen todo with
  | zero => omega
  | succ n ih =>
    rw [expand]
    split
    next stop =>
      refine ⟨sound v, ?_⟩
      intro path
      clear ih
      induction path with
      | start => exact start
      | @step a b _ hb ab ha =>
        exact (cover b hb).resolve_right fun h =>
          List.find?_eq_none.mp stop b h (List.any_eq_true.mpr ⟨a, ha, ab⟩)
    next b found =>
      have hb := List.mem_of_find?_eq_some found
      have hadj := List.find?_some found
      unfold adjacent at hadj
      obtain ⟨a, ha, ab⟩ := List.any_eq_true.mp hadj
      apply ih
      · have := List.length_pos_of_mem hb
        rw [List.length_erase_of_mem hb]
        omega
      · exact List.mem_cons_of_mem _ start
      · intro u hu
        rcases List.mem_cons.mp hu with rfl | h
        · exact .step (sound a ha) (sub _ hb) ab
        · exact sound _ h
      · exact fun u h => sub u (List.mem_of_mem_erase h)
      · intro u hu
        by_cases eq : u = b
        · exact .inl (List.mem_cons.mpr (.inl eq))
        · rw [List.mem_erase_of_ne eq]
          exact (cover u hu).imp_left (List.mem_cons_of_mem _)

theorem walk_exact (nodes : List Nat) (edge : Nat → Nat → Bool) (root v : Nat) :
    v ∈ walk nodes edge root ↔ Path nodes edge root v := by
  apply expand_exact
  · omega
  · simp
  · simpa using (Path.start (nodes := nodes) (edge := edge) (root := root))
  · exact fun _ h => h
  · exact fun _ h => .inr h

end Places.Recipe
