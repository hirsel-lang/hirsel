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

/- One worker run. Each row owns an independently reusable warm instance
(possibly zero) and an immutable profile. The row position scopes its serial
and generation. Returned tokens are proof history, not worker storage. -/

variable {D : Type}

structure Profile (D : Type) where
  warm : D → Nat
  live : D → Nat
  start : D → Nat
  retained : D → Nat

def Profile.hold (p : Profile D) (d : D) := p.live d + p.start d + p.retained d

inductive Phase where
  | idle | held | starting | running | retained
  deriving DecidableEq

inductive Token where
  | hold (serial : Nat)
  | start (generation : Nat)
  | live (generation : Nat)
  | retained (generation : Nat)
  deriving DecidableEq

def Token.amount (p : Profile D) : Token → D → Nat
  | .hold _ => p.hold
  | .start _ => p.start
  | .live _ => p.live
  | .retained _ => p.retained

structure Credit (D : Type) where
  profile : Profile D
  phase : Phase := .idle
  serial : Nat := 0
  generation : Nat := 0
  returned : List Token := []

def charge (c : Credit D) (d : D) :=
  let p := c.profile
  match c.phase with
  | .idle => p.warm d
  | .held => p.warm d + p.hold d
  | .starting => p.warm d + p.live d + p.retained d + p.start d
  | .running => p.warm d + p.live d + p.retained d
  | .retained => p.warm d + p.retained d

def closed (c : Credit D) : Token → Prop
  | .hold s => s < c.serial ∨ (s = c.serial ∧ c.phase ≠ .held)
  | .start g => g < c.generation ∨ (g = c.generation ∧ c.phase ≠ .starting)
  | .live g => g < c.generation ∨
      (g = c.generation ∧ c.phase ≠ .starting ∧ c.phase ≠ .running)
  | .retained g => g < c.generation ∨
      (g = c.generation ∧ (c.phase = .idle ∨ c.phase = .held))

def SingleUse (c : Credit D) :=
  c.returned.Nodup ∧ ∀ t ∈ c.returned, closed c t

structure Epoch where
  owner : Nat
  session : Nat
  deriving DecidableEq

inductive Report where
  | started | drained | release

inductive Frame where
  | skip | mint
  | offer (epoch : Epoch) (serial : Nat) (redeem : Bool)
  | child (generation : Nat) (report : Report)

inductive Command where
  | skip | mint | withdraw | redeem | started | drained | release

def checkFrame (e : Epoch) (c : Credit D) : Frame → Command
  | .skip => .skip
  | .mint => .mint
  | .offer epoch serial redeem =>
    if epoch = e ∧ serial = c.serial then
      if redeem then .redeem else .withdraw
    else .skip
  | .child g r =>
    if g = c.generation then
      match r with
      | .started => .started
      | .drained => .drained
      | .release => .release
    else .skip

structure Effect (D : Type) where
  after : Credit D
  debit : D → Nat := fun _ => 0
  refund : D → Nat := fun _ => 0

def pay (c : Credit D) (phase : Phase) (ts : List Token) : Effect D :=
  { after := {c with phase, returned := ts ++ c.returned}
    refund := fun d => (ts.map fun t => t.amount c.profile d).sum }

def applyCommand (c : Credit D) (cmd : Command) : Effect D :=
  match c.phase, cmd with
  | .idle, .mint =>
    { after := {c with phase := .held, serial := c.serial + 1}, debit := c.profile.hold }
  | .held, .withdraw => pay c .idle [.hold c.serial]
  | .held, .redeem =>
    { after := {c with phase := .starting, generation := c.generation + 1} }
  | .starting, .started => pay c .running [.start c.generation]
  | .starting, .drained => pay c .retained [.start c.generation, .live c.generation]
  | .running, .drained => pay c .retained [.live c.generation]
  | .retained, .release => pay c .idle [.retained c.generation]
  | _, _ => { after := c }

theorem StaleEpoch (c : Credit D) (e old : Epoch) (s : Nat) (r : Bool) (h : old ≠ e) :
    applyCommand c (checkFrame e c (.offer old s r)) = { after := c } := by
  simp [checkFrame, h, applyCommand]

theorem StaleGeneration (c : Credit D) (e : Epoch) (g : Nat) (r : Report)
    (h : g ≠ c.generation) :
    applyCommand c (checkFrame e c (.child g r)) = { after := c } := by
  simp [checkFrame, h, applyCommand]

theorem balanceRow (c : Credit D) (cmd : Command) (d : D) :
    let a := applyCommand c cmd
    charge c d + a.debit d = charge a.after d + a.refund d := by
  obtain ⟨p, phase, s, g, ts⟩ := c
  cases phase <;> cases cmd <;>
    simp [applyCommand, charge, pay, Token.amount, Profile.hold] <;> omega

theorem singleRow (c : Credit D) (cmd : Command) (h : SingleUse c) :
    SingleUse (applyCommand c cmd).after := by
  obtain ⟨p, phase, s, g, ts⟩ := c
  obtain ⟨unique, prior⟩ := h
  have absent : ∀ t, ¬ closed (Credit.mk p phase s g ts) t → t ∉ ts :=
    fun t hn ht => hn (prior t ht)
  cases phase <;> cases cmd <;>
    simp [SingleUse, applyCommand, pay, unique, List.nodup_cons, closed] <;>
    first | exact prior | skip
  all_goals
    repeat' apply And.intro
    all_goals first
      | apply absent; simp [closed]
      | intro t ht; have old := prior t ht; cases t <;> simp [closed] at old ⊢ <;> omega

inductive Desk where
  | deliver | restart | handoff

def advance (e : Epoch) : Desk → Epoch
  | .deliver => e
  | .restart => {e with session := e.session + 1}
  | .handoff => {e with owner := e.owner + 1}

def dispatch (e : Epoch) (action : Desk) (input : Credit D × Frame) : Effect D :=
  let (c, f) := input
  applyCommand c (match action with
    | .deliver => checkFrame e c f
    | .restart | .handoff => .withdraw)

theorem DeskFence (c : Credit D) (f : Frame) (e : Epoch) (a : Desk) (h : a ≠ .deliver) :
    advance e a ≠ e ∧ dispatch e a (c, f) =
      if c.phase = .held then pay c .idle [.hold c.serial] else { after := c } := by
  obtain ⟨p, phase, s, g, ts⟩ := c
  obtain ⟨o, k⟩ := e
  cases a <;> cases phase <;> simp [advance, dispatch, applyCommand] at *

def total {α : Type} (xs : List α) (cost : α → D → Nat) (d : D) :=
  (xs.map fun x => cost x d).sum

theorem balanceBatch (e : Epoch) (a : Desk) (inputs : List (Credit D × Frame)) (d : D) :
    let effects := inputs.map (dispatch e a)
    total (inputs.map Prod.fst) charge d + total effects Effect.debit d =
      total (effects.map Effect.after) charge d + total effects Effect.refund d := by
  induction inputs with
  | nil => simp [total]
  | cons x xs ih =>
    obtain ⟨c, f⟩ := x
    have row : charge c d + (dispatch e a (c, f)).debit d =
        charge (dispatch e a (c, f)).after d + (dispatch e a (c, f)).refund d :=
      balanceRow c _ d
    simp only [total, List.map_cons, List.sum_cons] at ih ⊢
    omega

structure Ledger (D : Type) where
  epoch : Epoch
  rows : List (Credit D)
  free : D → Nat
  charged : D → Nat

def commit (s : Ledger D) (a : Desk) (effects : List (Effect D)) : Ledger D :=
  { epoch := advance s.epoch a
    rows := effects.map Effect.after
    free := fun d => s.free d - total effects Effect.debit d + total effects Effect.refund d
    charged := fun d => s.charged d + total effects Effect.debit d - total effects Effect.refund d }

/- A worker serializes conflicting frames. A batch may also process one
frame per independent row against a single pre-debit budget. -/
inductive History (fund : D → Nat) : Ledger D → Prop
  | init (ps : List (Profile D)) (fits : ∀ d, total ps Profile.warm d ≤ fund d) :
      History fund ⟨⟨0, 0⟩, ps.map (fun p => {profile := p}),
        fun d => fund d - total ps Profile.warm d, total ps Profile.warm⟩
  | next {s} (prior : History fund s) (a : Desk) (inputs : List (Credit D × Frame))
      (rows : inputs.map Prod.fst = s.rows)
      (fits : ∀ d, total (inputs.map (dispatch s.epoch a)) Effect.debit d ≤ s.free d) :
      History fund (commit s a (inputs.map (dispatch s.epoch a)))

theorem ComponentwiseConservation {fund : D → Nat} {s : Ledger D} (h : History fund s) (d : D) :
    s.free d + s.charged d = fund d ∧ s.charged d = total s.rows charge d := by
  induction h with
  | init ps fits =>
    constructor
    · exact Nat.sub_add_cancel (fits d)
    · simp [total, charge, Function.comp_def]
  | @next s _ a inputs rows fits ih =>
    have batch := balanceBatch s.epoch a inputs d
    have funded := fits d
    simp only [rows, commit] at batch ⊢
    omega

theorem NoDoubleRefund {fund : D → Nat} {s : Ledger D} (h : History fund s) :
    ∀ c ∈ s.rows, SingleUse c := by
  induction h with
  | init => simp [SingleUse]
  | @next s _ a inputs rows _ ih =>
    intro c hc
    obtain ⟨effect, he, rfl⟩ := List.mem_map.mp hc
    obtain ⟨⟨before, f⟩, hm, rfl⟩ := List.mem_map.mp he
    have old : before ∈ s.rows := rows ▸ List.mem_map.mpr ⟨(before, f), hm, rfl⟩
    exact singleRow before _ (ih _ old)

end FleetCapacity
