-- Copyright 2026 Anthropic PBC
-- SPDX-License-Identifier: Apache-2.0
-- Changed for Hirsel. Selected from X86Demo/ProofInfra/Proofs/{Holds,Start}.lean,
-- X86Demo/Proofs/Instructions.lean and X86User/Proofs/Interp.lean, which import Rattle's model of
-- Linux. `ret` is new.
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

theorem ofBytes_toBytes (v : U64) : Bits.ofBytes 64 v.toBytes = v :=
  Contents.read_write_place (Table.const 0#8) (loc := List.range 8) rfl List.nodup_range v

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
