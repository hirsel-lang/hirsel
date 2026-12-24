import HirselMachine.Run
import X86.Config.Profile

/-! `Exec` is not met by default: it always leaves an outcome that its postcondition describes, and
two postconditions of one run hold together. -/

namespace HirselMachine
open X86 X86.User X86.Insn X86.User.WpEnv
variable {α : Type} {h : UserConfig} {space : AddressSpace} {f : Footprint}
  {Q Q' : α → InstrState → Prop} {E E' : Exception → InstrState → Prop}

theorem choice_answer (p : Policy) : ∃ b, p.admits b := by
  cases p
  · exact ⟨false, rfl⟩
  · exact ⟨false, rfl⟩
  · exact ⟨true, rfl⟩

theorem msr_answer (h : UserConfig) (index : Bits 32) : ∃ v, h.admitsMsr index v := by
  unfold UserConfig.admitsMsr
  cases h.fixedMsr index with
  | none => exact ⟨none, rfl⟩
  | some x => exact ⟨some x.value, by simp⟩

theorem wp_and (t : Prog α) (x : InstrState) (a : Wp h space f Q E t x)
    (b : Wp h space f Q' E' t x) :
    Wp h space f (fun v y => Q v y ∧ Q' v y) E t x := by
  induction t generalizing x with
  | ret v => exact ⟨a, b⟩
  | exit e => cases e <;> first | exact a
  | ask q k ih =>
    refine ⟨a.1, ?_⟩
    replace a := a.2
    replace b := b.2
    cases q with
    | any bound => exact fun v le => ih v x (a v le) (b v le)
    | choice d => exact fun v ok => ih v x (a v ok) (b v ok)
    | translate la acc =>
      exact ⟨ih _ x a.1 b.1, fun c => ih _ _ (a.2.1 c) (b.2.1 c),
        fun p may => ih _ x (a.2.2 p may) (b.2.2 p may)⟩
    | fetch loc => exact ⟨a.1, ih _ x a.2 b.2⟩
    | load loc =>
      rcases a with ⟨p, a⟩ | a <;> rcases b with ⟨p', b⟩ | b
      · exact .inl ⟨p, fun seen same => ih _ x (a seen same) (b seen same)⟩
      · exact .inl ⟨p, fun seen same => ih _ x (a seen same) (b _)⟩
      · exact .inl ⟨p', fun seen same => ih _ x (a _) (b seen same)⟩
      · exact .inr fun v => ih v x (a v) (b v)
    | store n bytes => exact ⟨a.1, ih _ _ a.2 b.2⟩
    | rmw n loc g => exact ⟨a.1, fun seen same => ih _ _ (a.2 seen same) (b.2 seen same)⟩
    | fence n => exact ih _ x a b
    | persist g => exact ih _ _ a b
    | platform q => cases q <;> first | exact a.elim | exact fun v => ih v x (a v) (b v) |
        exact fun v ok => ih v x (a v ok) (b v ok)
    | changeTlb _ | readApic | writeApic _ | translatePhysical _ _ | virt _ =>
      exact fun v => ih v x (a v) (b v)

/-- If exceptions come only from delayed translations, a weakest precondition with no delay so far
holds only of a postcondition that some result meets. The proof follows the run on which every
request gets an answer and no translation is delayed. -/
theorem wp_outcome (delays : ∀ e y, E e y → y.delayed = true) (t : Prog α)
    (x : InstrState) (prompt : x.delayed = false) (w : Wp h space f Q E t x) :
    ∃ v y, Q v y := by
  induction t generalizing x with
  | ret v => exact ⟨v, x, w⟩
  | exit e =>
    cases e with
    | raise e => have := delays _ _ w; simp [prompt] at this
    | _ => exact w.elim
  | ask q k ih =>
    have modelled := w.1
    replace w := w.2
    cases q with
    | any bound => exact ih _ x prompt (w 0 (Nat.zero_le _))
    | choice d => obtain ⟨b, ok⟩ := choice_answer (h.cfg.profile d); exact ih _ x prompt (w b ok)
    | translate la acc => exact ih _ x prompt w.1
    | fetch loc => exact ih _ x prompt w.2
    | load loc =>
      rcases w with ⟨_, w⟩ | w
      · exact ih _ x prompt (w x.mem fun _ _ => rfl)
      · exact ih _ x prompt (w (x.mem.read _ loc))
    | store n bytes => exact ih () (x.write bytes) prompt w.2
    | rmw n loc g => exact ih _ (x.write _) prompt (w.2 x.mem fun _ _ => rfl)
    | fence n => exact ih _ x prompt w
    | persist g => exact ih () { x with saved := g x.saved } prompt w
    | platform q =>
      cases q with
      | readMsr index => obtain ⟨v, ok⟩ := msr_answer h index; exact ih _ x prompt (w v ok)
      | clock | random => exact w.elim
      | _ => exact modelled.elim
    | changeTlb v => exact ih _ x prompt (w ())
    | _ => exact modelled.elim

variable {M : Host} {n : Nat} {P P' : Regs → Contents → Prop} {r : Regs} {m : Contents}

theorem Exec.and (a : Exec M n P r m) (b : Exec M n P' r m) :
    Exec M n (fun r' m' => P r' m' ∧ P' r' m') r m := by
  induction n generalizing r m with
  | zero => exact ⟨a, b⟩
  | succ n ih =>
    intro cpu
    exact Wp.mono (s := M.env cpu r m) (wp_and _ _ (a cpu) (b cpu)) fun _ _ both =>
      ⟨both.1.1, ih both.1.2 both.2.2⟩

/-- `Exec` holds of a postcondition only if some state meets it. -/
theorem Exec.outcome (cpu : CpuModel) (a : Exec M n P r m) :
    ∃ r' m', P r' m' := by
  induction n generalizing r m with
  | zero => exact ⟨r, m, a⟩
  | succ n ih =>
    obtain ⟨r', y, _, rest⟩ := wp_outcome (fun e y raised => by rw [raised.2]) _ _ rfl (a cpu)
    exact ih rest

end HirselMachine
