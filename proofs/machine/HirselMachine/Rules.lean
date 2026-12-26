-- Copyright 2026 Anthropic PBC
-- SPDX-License-Identifier: Apache-2.0
-- Changed for Hirsel. Selected from X86Demo/ProofInfra/Proofs/{Holds,Start}.lean,
-- X86Demo/Proofs/Instructions.lean and X86User/Proofs/Interp.lean, which import Rattle's model of
-- Linux. `ret` is new. The byte identity adapts X86/Proofs/Encode/Address.lean.
import X86Demo.ProofInfra.Bytes
import X86Demo.ProofInfra.Proofs.Insn
import X86Demo.ProofInfra.Proofs.Linear
import X86.Proofs.Bytes
import X86User.Exec.SystemRegs

/-! Bytes at linear addresses, and a load from the stack. -/

namespace X86.User
variable {space : AddressSpace} {f : Footprint} {m : Contents} {kind : AccessKind} {la : Nat}
  {bytes : List Byte}

theorem UserConfig.userMode (h : UserConfig) (root : Nat) : UserMode h (h.systemRegs root) := by
  constructor <;> dsimp only [systemRegs] <;>
    first | trivial | exact id | exact fun _ => rfl | exact ⟨_, rfl⟩ | nofun

theorem PointsTo.slice (h : PointsTo space f m kind la bytes) (k len : Nat) :
    PointsTo space f m kind (la + k) ((bytes.drop k).take len) := by
  refine ⟨fun j b found => ?_⟩
  rw [List.getElem?_take] at found
  split at found
  · rw [List.getElem?_drop] at found
    rw [Nat.add_assoc]
    exact h.byte (k + j) b found
  · cases found

theorem PointsTo.head (h : PointsTo space f m kind la bytes) (more : 0 < bytes.length) :
    ∃ a, space.lookup kind la = some a ∧ f.allows kind a :=
  have ⟨a, found, _, allowed⟩ := h.byte 0 _ (List.getElem?_eq_getElem more)
  ⟨a, found, allowed⟩

theorem AddressSpace.mem_loc {a : PAddr} {size : Nat} (inside : a ∈ space.loc kind la size) :
    ∃ k, k < size ∧ space.lookup kind (la + k) = some a := by
  have ⟨x, inRange, found⟩ := List.mem_filterMap.1 inside
  have ⟨k, within, e⟩ := List.mem_range'.1 inRange
  rw [e, Nat.one_mul] at found
  exact ⟨k, within, found⟩

theorem PointsTo.seen {seen : Contents} (h : PointsTo space f m .read la bytes)
    (same : f.Same m seen) : (space.loc .read la bytes.length).map seen.get = bytes := by
  induction bytes generalizing la with
  | nil => rfl
  | cons b bytes ih =>
    have ⟨a, found, value, allowed⟩ := h.byte 0 b rfl
    have rest : PointsTo space f m .read (la + 1) bytes :=
      ⟨fun k c at_k => by rw [Nat.add_assoc, Nat.add_comm 1]; exact h.byte (k + 1) c at_k⟩
    rw [List.length_cons, show space.loc .read la (bytes.length + 1) = a :: _ from
      List.filterMap_cons_some found, List.map_cons, same a allowed, value]
    exact congrArg _ (ih rest)

theorem ofBytes_toBytes (v : U64) : Bits.ofBytes 64 v.toBytes = v := by
  have lanes (n i : Nat) : ((List.range' i n).map (v.lane 8)).foldr
      (fun b value => b.toNat + 256 * value) 0 = v.toNat / 2 ^ (8 * i) % 2 ^ (8 * n) := by
    induction n generalizing i with
    | zero => exact (Nat.mod_one _).symm
    | succ n ih =>
      rw [List.range'_succ, List.map_cons, List.foldr_cons, ih, Bits.toNat_lane, Nat.mul_succ 8 n,
        Nat.add_comm (8 * n), Nat.pow_add, Nat.mod_mul, Nat.div_div_eq_div_mul,
        Nat.mul_succ 8 i, Nat.pow_add]
  unfold Bits.ofBytes Bits.ofList Bits.toBytes
  rw [List.range_eq_range', lanes, show 8 * (64 / 8) = 64 from rfl, Nat.div_one,
    Nat.mod_eq_of_lt v.isLt]
  exact BitVec.ofNat_toNat ..

namespace WpEnv
open Insn
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {r : Regs}

/-- Eight aligned bytes are in one page, and are accessed at once. -/
theorem Runs.slot {la : U64} {kind bytes Q seg} (flat : Segmentation.longModeBase r seg = 0#64) (o : Ordinary s.config r) (plain : Plain x.saved.user)
    (restarts : s.Restarts x) (held : PointsTo s.space s.footprint x.mem kind la.toNat bytes)
    (size : bytes.length = 8) (aligned : la.toNat % 8 = 0) (low : la.toNat < 2 ^ 47)
    (k : ∀ loc, loc = s.space.loc kind la.toNat bytes.length → loc.length = 8 →
      (∀ cpu, Physical.tears cpu .ordinary (loc.headD 0) loc.length = .ret false) → Q loc r x) :
    s.Runs (Sem.locate seg la 8 kind) r x Q := by
  have span : Span la 8 := ⟨by omega, by omega⟩
  have ⟨a, (found : s.space.lookup kind la.toNat = some a), _⟩ := held.head (by omega)
  refine .bind (.done (o.linearAligned (.flat flat span) span) ?_)
  refine .bind (.done (o.programAccess _) ?_)
  rw [Physical.locate, show min 8 (pageBytes - la.toNat % pageBytes) = 8 by unfold pageBytes; omega,
    ite_eq_left (by rfl), Physical.locateLines, ite_eq_left (leb_iff.2 (by unfold lineBytes; omega))]
  obtain ⟨m, mapped, rfl⟩ := Option.map_eq_some_iff.1 found
  refine .lift (.bind (.translate plain low found restarts (k _ ?_ rfl fun cpu => ?_)))
  · have next j (within : j < 8) : s.space.lookup kind (la.toNat + j) =
        some (m.frame * pageBytes + la.toNat % pageBytes + j) := by
      have page : (la.toNat + j) / pageBytes = la.toNat / pageBytes := by unfold pageBytes; omega
      rw [AddressSpace.lookup, page, mapped, Option.map_some]
      exact congrArg some (by unfold pageBytes PAddr; omega)
    simp [size, AddressSpace.loc, List.range'_succ, Nat.add_assoc, next, found]
  · have whole : Physical.within 8 (m.frame * pageBytes + la.toNat % pageBytes) 8 = true :=
      leb_iff.2 (by unfold pageBytes; omega)
    simp [Physical.tears, Physical.tearing, List.range'_succ, whole]
    rfl

theorem stackOffset {env d} (o : Ordinary s.config r) :
    Sem.stackOffset d env r = .ret (r.gpr.get .rsp + d, r) := by
  refine bind_done rfl ?_
  rw [show Sem.stackBits r = 64 by simp [Sem.stackBits, o.long]]
  simp [pure, Bits.zext, Bits.slice]

theorem moveStack {env d} (o : Ordinary s.config r) : Sem.moveStack d env r =
    .ret ((), { r with gpr := r.gpr.set .rsp (r.gpr.get .rsp + d) }) := by
  refine bind_done rfl (bind_done rfl ?_)
  rw [show Sem.stackBits r = 64 by simp [Sem.stackBits, o.long]]
  simp [Bits.splice, Bits.zext, Bits.slice, ← BitVec.xor_assoc]
  rfl

variable {sp v : U64} (plain : Plain x.saved.user) (restarts : s.Restarts x)
  (aligned : sp.toNat % 8 = 0) (low : sp.toNat < 2 ^ 47)
include plain restarts aligned low

theorem Runs.loadSlot {Q seg} (flat : Segmentation.longModeBase r seg = 0#64)
    (o : Ordinary s.config r)
    (held : PointsTo s.space s.footprint x.mem .read sp.toNat v.toBytes) (k : Q v r x) :
    s.Runs (Sem.locate seg sp 8 .read) r x fun loc r y => s.Runs (Sem.load 64 loc) r y Q := by
  refine .slot flat o plain restarts held rfl aligned low fun loc here eight whole => ?_
  refine .bind (.done rfl (.lift ?_))
  rw [Physical.load, Physical.split, whole]
  have permitted : s.space.Permits .read loc := here ▸ fun _ inside =>
    (AddressSpace.mem_loc inside).elim fun _ found => ⟨_, found.2⟩
  refine ⟨trivial, .inl ⟨permitted, fun seen same => ?_⟩⟩
  have value : v = 0#64 ||| Bits.zext 64 (seen.read (8 * loc.length) loc) <<< 0 := by
    rw [Contents.read, eight, here, held.seen same, ofBytes_toBytes]
    simp [Bits.zext]
  rwa [value] at k

/-- Without a shadow stack, `ret` pops the return address and goes there. -/
theorem Computes.ret {Q} (rsp : a.gpr.get .rsp = sp) (near : v.toNat < 2 ^ 47)
    (held : PointsTo s.space s.footprint x.mem .read sp.toNat v.toBytes)
    (k : Q { a.set .rsp (sp + 8#64) with rip := v } x.mem) :
    s.Computes (.branch (.ret .b64 0#16)) a x Q := by
  rintro r o rfl
  subst rsp
  have noShadow : r.shadowActive = false := by
    simp [Regs.shadowActive, Regs.shadowEnabled, o.enforcement, CetControl.ofBits, Bits.bit]
  have move (t : Table Gpr U64) : Ordinary s.config { r with gpr := t } :=
    ⟨{ o.user with }, o.system, o.hidden⟩
  refine .bind (.done rfl (.bind (.bind (.done rfl ?_))))
  rw [noShadow]
  refine .bind (.done (stackOffset o) (.bind ?_))
  rw [BitVec.add_zero]
  refine .mono (.loadSlot plain restarts aligned low rfl o held ?_) fun _ _ _ => .bind
  refine .bind (.done (moveStack o) ?_)
  have same : { (intRegs r.user).set .rsp (r.gpr.get .rsp + 8#64) with rip := v } =
      { intRegs r.user with
        rip := v
        gpr := (r.gpr.set .rsp (r.gpr.get .rsp + 8#64)).set .rsp
          ((r.gpr.set .rsp (r.gpr.get .rsp + 8#64)).get .rsp + 0#64) } := by
    simp only [IntRegs.set, intRegs]
    congr 1
    ext1 j
    simp only [Table.get_set]
    split <;> simp_all
  have k := (congrArg (Q · x.mem) same).mp k
  have o := move (r.gpr.set .rsp (r.gpr.get .rsp + 8#64))
  exact .done rfl (.bind (.jump (target := v) o near
    (.done (moveStack (s := s) (Ordinary.setRip o v)) ⟨rfl, _, rfl, k⟩)))

end WpEnv
end X86.User

/-! Product rule selected from Rattle. See Rattle/LICENSE and Rattle/NOTICE. -/
-- Copyright 2026 Anthropic PBC
-- SPDX-License-Identifier: Apache-2.0
-- Changed for Hirsel. Selected from X86Demo/Proofs/Instructions.lean, which imports Rattle's model
-- of Linux. `imul` also keeps the direction flag here.
/-! The product of two registers. -/

namespace X86.User.WpEnv
open X86.Insn X86.Sem
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {g src : Gpr} {y z : U64}

theorem Runs.undefineProduct {r : Regs} {u n operands Q}
    (k : ∀ f, f.df = r.flags.df → Q () { r with flags := f } x) :
    s.Runs (Sem.undefine u (n := n) operands [.pf, .af, .zf, .sf]) r x Q := by
  refine .bind ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine .bind (.done rfl (.bind (.done rfl ?_)))
    generalize Flags.ofBits _ = own
    refine k _ ?_
    rfl
  · refine ⟨trivial, fun _ _ => ⟨trivial, fun _ _ => ⟨trivial, fun _ _ => ⟨trivial, fun _ _ =>
      k _ ?_⟩⟩⟩⟩
    rfl

theorem low_product (a b : U64) : Bits.slice (Sign.product .signed a b) 0 64 = a * b := by
  simp only [Bits.slice, Sign.product, Sign.extend, Bits.sext, Bits.zext, BitVec.ushiftRight_zero]
  rw [BitVec.setWidth_mul _ _ (by omega)]
  congr 1 <;> (ext i hi; simp [BitVec.getLsbD_signExtend, hi]; omega)

theorem Computes.imul {Q : IntRegs → Contents → Prop} (left : a.gpr.get g = y)
    (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df → Q { a.set g (y * z) with flags := f } x.mem) :
    s.Computes (.arithmetic (.imul .b64 (.inPlace g) (.reg (.low src)) .set)) a x Q := by
  subst left right
  rintro r _ rfl
  refine .bind (.done rfl ?_)
  refine .bind (.done rfl (.bind (.done rfl (.bind (.bind (.bind (.done rfl
    (.undefineProduct fun f same => ?_))))))))
  simp only [← low_product] at k
  refine ⟨rfl, _, rfl, k _ ?_⟩
  exact same

end X86.User.WpEnv

/-! Register rules for the machine proofs. -/

/-! Rules for register instructions, proved from Rattle's `Instr.dispatch`. They keep the direction
flag, which Rattle's own rules leave open. -/

namespace X86.User.WpEnv
open X86.Insn X86.Sem
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {g src : Gpr} {Q : IntRegs → Contents → Prop}
  {y z : U64}

theorem Computes.leaDisp {seg base disp} (left : a.gpr.get base = y)
    (k : Q (a.set g (y + disp)) x.mem) :
    s.Computes (.move (.lea .b64 g ⟨seg, .regs (some base) none, disp, .b64⟩)) a x Q := by
  subst left
  rintro r _ rfl
  have e : AddrOrigin.value r (.regs (some base) none) + disp = r.gpr.get base + disp := by
    simp [AddrOrigin.value]
  change Q ((intRegs r.user).set g (r.gpr.get base + disp)) x.mem at k
  rw [← e] at k
  exact ⟨rfl, _, rfl, k⟩

theorem Computes.xor (left : a.gpr.get g = y) (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df → Q { a.set g (y ^^^ z) with flags := f } x.mem) :
    s.Computes (alu .xor .b64 g src) a x Q := by
  subst left right
  rintro r _ rfl
  refine ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine ⟨rfl, _, rfl, k _ ?_⟩
    rfl
  · refine ⟨trivial, fun _ _ => ⟨rfl, _, rfl, k _ ?_⟩⟩
    rfl

/-- `mov r32, r32` clears the upper half, as every write of 32 bits does. -/
theorem Computes.low (right : a.gpr.get src = y)
    (k : Q (a.set g (Bits.zext 64 (Bits.zext 32 y))) x.mem) :
    s.Computes (.move (.mov .b32 (.reg (.low g) (.reg (.low src))))) a x Q := by
  subst right
  rintro r _ rfl
  exact ⟨rfl, _, rfl, k⟩

theorem Computes.mask {bits : BitVec 32} (left : a.gpr.get g = y)
    (k : ∀ f, f.df = a.flags.df →
      Q { a.set g (Bits.zext 64 (Bits.zext 32 y &&& bits)) with flags := f } x.mem) :
    s.Computes (.arithmetic (.alu .and .b32 (.inPlace (.reg (.low g) (.imm bits))) .set)) a x
      Q := by
  subst left
  rintro r _ rfl
  refine ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine ⟨rfl, _, rfl, k _ ?_⟩
    rfl
  · refine ⟨trivial, fun _ _ => ⟨rfl, _, rfl, k _ ?_⟩⟩
    rfl

theorem Computes.add (left : a.gpr.get g = y) (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df →
      Q { a.set g (Bits.zext 64 (Bits.zext 32 y + Bits.zext 32 z)) with flags := f } x.mem) :
    s.Computes (alu .add .b32 g src) a x Q := by
  subst left right
  rintro r _ rfl
  refine ⟨rfl, _, rfl, k _ ?_⟩
  rfl

/-- `xor r32, r32` clears all 64 bits. -/
theorem Computes.clear (k : ∀ f, f.df = a.flags.df →
      Q { a.set g 0#64 with flags := f } x.mem) :
    s.Computes (alu .xor .b32 g g) a x Q := by
  rintro r _ rfl
  have e : Bits.zext 64 (AluOp.apply (Bits.zext 32 (r.gpr.get g)) (Bits.zext 32 (r.gpr.get g)) .xor)
      = 0#64 := by simp [Bits.zext, AluOp.apply]
  rw [← e] at k
  refine ⟨trivial, fun free _ => ?_⟩
  cases free
  · refine ⟨rfl, _, rfl, k _ ?_⟩
    rfl
  · refine ⟨trivial, fun _ _ => ⟨rfl, _, rfl, k _ ?_⟩⟩
    rfl

/-- The borrow out of a subtraction. -/
theorem borrow (a b : BitVec 64) :
    BitVec.getLsbD ((~~~a &&& b) ||| ((~~~a ||| b) &&& (a - b))) 63 = true ↔
      BitVec.toNat a < BitVec.toNat b := by
  have := a.isLt
  have := b.isLt
  have top (x : BitVec 64) : x.getLsbD 63 = decide (2 ^ 63 ≤ x.toNat) :=
    (BitVec.msb_eq_getLsbD_last x).symm.trans (BitVec.msb_eq_decide x)
  simp only [BitVec.getLsbD_or, BitVec.getLsbD_and, BitVec.getLsbD_not]
  rw [top a, top b, top (a - b), BitVec.toNat_sub]
  simp only [Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_true', decide_eq_true_eq,
    decide_eq_false_iff_not]
  omega

theorem carry_eq_ult (a b : U64) (f : Flags) : (compareFlags a b f).cf = Bits.ult a b :=
  Bool.eq_iff_iff.2 ((borrow a b).trans (iff_of_eq Nat.blt_eq).symm)

theorem Computes.cmp (left : a.gpr.get g = y) (right : a.gpr.get src = z)
    (k : ∀ f, f.df = a.flags.df → f.cf = Bits.ult y z → f.zf = (y - z == 0#64) →
      Q { a with flags := f } x.mem) :
    s.Computes (.arithmetic (.cmp .b64 (.reg (.low g) (.reg (.low src))))) a x Q := by
  subst left right
  rintro r _ rfl
  refine ⟨rfl, _, rfl, k _ ?_ ?_ ?_⟩
  · rfl
  · exact carry_eq_ult _ _ _
  · rfl

/-- `setcc r8` replaces the low byte only, so the register must be clear before. -/
theorem Computes.setcc {cond} (clear : a.gpr.get g = 0#64)
    (k : Q (a.set g (Bits.ofBool 64 (cond.holds a.flags))) x.mem) :
    s.Computes (.bitOps (.setcc cond (.reg (.low g)))) a x Q := by
  have e : (a.gpr.get g).splice 0 (Bits.ofBool 8 (cond.holds a.flags)) =
      Bits.ofBool 64 (cond.holds a.flags) := by
    rw [clear]
    cases cond.holds a.flags <;> decide
  rw [← e] at k
  rintro r _ rfl
  exact ⟨rfl, _, rfl, k⟩

end X86.User.WpEnv
