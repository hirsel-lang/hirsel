import Lean

set_option warningAsError true

/- One arbitrary funded pool. Its owner serializes durable reservations and
observes actual charges (including both legs and retries). Only proven unused
units return. Unknown charges stay stranded. The worker key is the
single-use funded ordinal, retired even on return. A reusable reservation
is indexed by its occurrence in the owner history. PoolDelta projects away
the fixed pool and cause. Production I/O observation is separate. -/
namespace FleetCapacity

variable {ι : Type}

structure Entry (ι : Type) where
  key : ι
  units : Nat

structure Pool (ι : Type) where
  free : Nat
  spent : Nat
  active : List (Entry ι)
  stranded : List (Entry ι)
  retired : List (Entry ι)

def initial (fund : Nat) : Pool ι := ⟨fund, 0, [], [], []⟩

def units (xs : List (Entry ι)) := (xs.map Entry.units).sum

def keys (s : Pool ι) := (s.active ++ s.stranded ++ s.retired).map Entry.key

inductive Bucket where
  | available | reserved | spent | stranded

structure PoolDelta (ι : Type) where
  reservation : ι
  source : Bucket
  target : Bucket
  units : Nat

structure Balance where
  available : Int
  reserved : Int
  spent : Int
  stranded : Int

def totals (s : Pool ι) : Balance :=
  ⟨s.free, units s.active, s.spent, units s.stranded⟩

def credit (b : Balance) (n : Int) : Bucket → Balance
  | .available => {b with available := b.available + n}
  | .reserved => {b with reserved := b.reserved + n}
  | .spent => {b with spent := b.spent + n}
  | .stranded => {b with stranded := b.stranded + n}

def applyDelta (b : Balance) (d : PoolDelta ι) : Balance :=
  credit (credit b (-↑d.units) d.source) d.units d.target

def lose (e : Entry ι) : PoolDelta ι := ⟨e.key, .reserved, .stranded, e.units⟩

theorem foldLoss (es : List (Entry ι)) (b : Balance) :
    (es.map lose).foldl applyDelta b =
      {b with reserved := b.reserved - units es, stranded := b.stranded + units es} := by
  induction es generalizing b with
  | nil => simp [units]
  | cons e es ih =>
    rw [List.map_cons, List.foldl_cons, ih]
    simp [applyDelta, credit, lose, units]
    omega

inductive Step (replayReturn : Bool) : Pool ι → List (PoolDelta ι) → Pool ι → Prop
  | reserve (s : Pool ι) (e : Entry ι) (fresh : e.key ∉ keys s)
      (positive : 0 < e.units) (funded : e.units ≤ s.free) :
      Step replayReturn s [⟨e.key, .available, .reserved, e.units⟩]
        {s with free := s.free - e.units, active := e :: s.active}
  | settle (s : Pool ι) (e : Entry ι) (rest : List (Entry ι)) (charge : Nat)
      (owns : s.active.Perm (e :: rest)) (bound : charge ≤ e.units) :
      Step replayReturn s [⟨e.key, .reserved, .spent, charge⟩,
                           ⟨e.key, .reserved, .available, e.units - charge⟩]
        {s with free := s.free + (e.units - charge), spent := s.spent + charge,
                active := rest, retired := e :: s.retired}
  | crash (s : Pool ι) :
      Step replayReturn s (s.active.map lose)
        {s with active := [], stranded := s.active ++ s.stranded}
  | reconcile (s : Pool ι) (e : Entry ι) (rest : List (Entry ι)) (charge : Nat)
      (owns : s.stranded.Perm (e :: rest)) (bound : charge ≤ e.units) :
      Step replayReturn s [⟨e.key, .stranded, .spent, charge⟩,
                           ⟨e.key, .stranded, .available, e.units - charge⟩]
        {s with free := s.free + (e.units - charge), spent := s.spent + charge,
                stranded := rest, retired := e :: s.retired}
  | refuse (s : Pool ι) : Step replayReturn s [] s
  | deliver (s : Pool ι) : Step replayReturn s [] s
  | replay (s : Pool ι) (e : Entry ι) (old : e ∈ s.retired) (fault : replayReturn = true) :
      Step replayReturn s [⟨e.key, .stranded, .available, e.units⟩] {s with free := s.free + e.units}

def Partition (fund : Nat) (s : Pool ι) :=
  s.free + units s.active + s.spent + units s.stranded = fund ∧ (keys s).Nodup

theorem removeUnits {xs ys : List (Entry ι)} {e : Entry ι} (h : xs.Perm (e :: ys)) :
    units xs = e.units + units ys := by
  simpa [units] using (h.map Entry.units).sum_nat

theorem preserve {fund : Nat} {s t : Pool ι} {d : List (PoolDelta ι)}
    (inv : Partition fund s) (h : Step false s d t) :
    Partition fund t ∧ d.foldl applyDelta (totals s) = totals t := by
  obtain ⟨balance, unique⟩ := inv
  cases h with
  | reserve e fresh positive funded =>
    refine ⟨⟨?_, List.nodup_cons.mpr ⟨fresh, unique⟩⟩, ?_⟩ <;>
      simp [units, applyDelta, credit, totals] at * <;> omega
  | settle e rest charge owns bound =>
    have u := removeUnits owns
    have perm := ((owns.append_right s.stranded).append_right s.retired).trans
      (List.perm_middle (a := e) (l₁ := rest ++ s.stranded) (l₂ := s.retired)).symm
    refine ⟨⟨?_, (perm.map Entry.key).nodup unique⟩, ?_⟩ <;>
      simp [applyDelta, credit, totals] <;> omega
  | reconcile e rest charge owns bound =>
    have u := removeUnits owns
    have perm := ((owns.append_right s.retired).trans
      (List.perm_middle (a := e) (l₁ := rest) (l₂ := s.retired)).symm).append_left s.active
    refine ⟨⟨?_, ?_⟩, ?_⟩
    · simp; omega
    · simp only [keys, List.append_assoc] at unique ⊢
      exact (perm.map Entry.key).nodup unique
    · simp [applyDelta, credit, totals]; omega
  | crash =>
    refine ⟨⟨?_, unique⟩, ?_⟩
    · simp [units] at *; omega
    · rw [foldLoss]; simp [totals, units]; omega
  | replay _ _ fault => contradiction
  | refuse | deliver => exact ⟨⟨balance, unique⟩, rfl⟩

inductive Trace (fault : Bool) (fund : Nat) : List (PoolDelta ι) → Pool ι → Prop
  | start : Trace fault fund [] (initial fund)
  | next {ds s d t} : Trace fault fund ds s → Step fault s d t → Trace fault fund (ds ++ d) t

theorem ConservedCapacity {fund : Nat} {ds : List (PoolDelta ι)} {s : Pool ι}
    (h : Trace false fund ds s) :
    Partition fund s ∧ ds.foldl applyDelta (totals (initial (ι := ι) fund)) = totals s := by
  induction h with
  | start => simp [Partition, initial, units, keys]
  | next _ step ih =>
    obtain ⟨inv, delta⟩ := preserve ih.1 step
    exact ⟨inv, by rw [List.foldl_append, ih.2]; exact delta⟩

theorem ReplayReturnNegative :
    ∃ ds, ∃ s : Pool Unit, Trace true 1 ds s ∧ ¬ Partition 1 s := by
  let e : Entry Unit := ⟨(), 1⟩
  have reserved := Trace.next (fault := true) .start
    (Step.reserve (initial 1) e (by simp [keys, initial]) (by simp [e]) (by simp [e, initial]))
  have lost := Trace.next reserved (.crash _)
  have returned := Trace.next lost (.reconcile _ e [] 0 (by exact .refl _) (Nat.zero_le _))
  exact ⟨_, _, .next returned (.replay _ e (by simp) rfl), by simp [Partition, initial, units, e]⟩

end FleetCapacity
