import HirselMachine.PowerOfTwo
import HirselMachine.Rattle.Product

/-! A replacement for `order.total` in [`example`](../example). The definition multiplies each count
by the price and adds the products. The code adds the counts and multiplies once. -/

namespace X86.User.WpEnv
open X86.Insn X86.Sem
variable {s : WpEnv} {a : IntRegs} {x : InstrState} {g src : Gpr} {Q : IntRegs → Contents → Prop}
  {y z : U64}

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

end X86.User.WpEnv

namespace HirselMachine
open X86 X86.User X86.Insn X86.User.WpEnv

/-- [`total.s`](total.s), as GNU `as` makes it. -/
def totalCode : List Byte :=
  [137, 248, 129, 230, 255, 255, 255, 127, 129, 226, 255, 255, 255, 127, 1, 214, 72, 15, 175, 198,
    49, 210, 195].map (BitVec.ofNat 8)

/-- The low 32 bits of the price times the low 31 bits of each count. -/
def total (price first second : Nat) : Nat :=
  price % 2 ^ 32 * (first % 2 ^ 31) + price % 2 ^ 32 * (second % 2 ^ 31)

theorem total_lt (price first second : Nat) : total price first second < 2 ^ 64 := by
  have p := Nat.mod_lt price (show 0 < 2 ^ 32 by decide)
  have a := Nat.mul_le_mul (Nat.le_pred_of_lt p)
    (Nat.le_pred_of_lt (Nat.mod_lt first (show 0 < 2 ^ 31 by decide)))
  have b := Nat.mul_le_mul (Nat.le_pred_of_lt p)
    (Nat.le_pred_of_lt (Nat.mod_lt second (show 0 < 2 ^ 31 by decide)))
  unfold total
  simp only [Nat.pred_eq_sub_one] at a b
  omega

/-- What the code makes of a count. -/
def count (x : U64) : U64 := Bits.zext 64 (Bits.zext 32 x &&& 0x7fffffff#32)

theorem count_toNat (x : BitVec 64) : BitVec.toNat (count x) = BitVec.toNat x % 2 ^ 31 := by
  have low := Nat.and_two_pow_sub_one_eq_mod (BitVec.toNat x % 2 ^ 32) 31
  simp only [count, Bits.zext, BitVec.toNat_setWidth, BitVec.toNat_and, BitVec.toNat_ofNat]
  rw [show 2147483647 % 2 ^ 32 = 2 ^ 31 - 1 by decide, low]
  omega

theorem sum_toNat (x y : BitVec 64) :
    BitVec.toNat (Bits.zext 64 (Bits.zext 32 x + Bits.zext 32 y)) =
      (BitVec.toNat x + BitVec.toNat y) % 2 ^ 32 := by
  rw [Bits.zext, BitVec.toNat_setWidth]
  erw [BitVec.toNat_add]
  rw [Bits.zext, Bits.zext, BitVec.toNat_setWidth, BitVec.toNat_setWidth]
  omega

/-- The code computes `total`, by distributivity. -/
theorem code_total (price first second : BitVec 64) :
    (Bits.zext 64 (Bits.zext 32 price) *
        Bits.zext 64 (Bits.zext 32 (count first) + Bits.zext 32 (count second)) : BitVec 64) =
      BitVec.ofNat 64 (total (BitVec.toNat price) (BitVec.toNat first) (BitVec.toNat second)) := by
  refine BitVec.eq_of_toNat_eq ?_
  rw [BitVec.toNat_mul, BitVec.toNat_ofNat, total, ← Nat.mul_add]
  congr 2
  rw [sum_toNat, count_toNat, count_toNat]
  omega

/-- From every entry the code returns `total` after seven instructions. -/
theorem total_runs {M : Host} {base sp back : U64} {price first second : UInt64} {r : Regs}
    {m : Contents} (e : Entry M totalCode base sp back [price, first, second] r m) :
    Exec M 7 (Returned sp back
      (BitVec.ofNat 64 (total price.toNat first.toNat second.toNat)) [.rsi] r m) r m := by
  obtain ⟨_, ⟨⟩, rdi⟩ := e.arguments 0 price rfl
  obtain ⟨_, ⟨⟩, rsi⟩ := e.arguments 1 first rfl
  obtain ⟨_, ⟨⟩, rdx⟩ := e.arguments 2 second rfl
  have at_start : r.rip = base + Bits.ofNat 64 0 := by
    rw [e.rip]
    exact (BitVec.add_zero _).symm
  refine .step 0 2 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow at_start (by decide)
    fun _ _ => .low (g := .rax) rdi ?_
  refine .next 2 6 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow (by decide)
    fun _ _ _ _ _ _ => .mask (g := .rsi) (bits := 0x7fffffff#32)
      ((get_other (by decide)).trans rsi) fun f1 d1 => ?_
  refine .next 8 6 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow (by decide)
    fun _ _ _ _ _ _ => .mask (g := .rdx) (bits := 0x7fffffff#32)
      ((get_other (by decide)).trans ((get_other (by decide)).trans rdx)) fun f2 d2 => ?_
  refine .next 14 2 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow (by decide)
    fun _ _ _ _ _ _ => .add (g := .rsi) (src := .rdx)
      ((get_other (by decide)).trans get_same) get_same fun f3 d3 => ?_
  refine .next 16 4 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow (by decide)
    fun _ _ _ _ _ _ => .imul (g := .rax) (src := .rsi)
      ((get_other (by decide)).trans ((get_other (by decide)).trans ((get_other (by decide)).trans
        get_same))) get_same fun f4 d4 => ?_
  refine .next 20 2 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow (by decide)
    fun _ _ _ _ _ _ => .clear (g := .rdx) fun f5 d5 => ?_
  refine .next 22 1 (decodes_of (by kernel_rfl)) e.ordinary e.code e.codeLow (by decide)
    fun s saved pages own plain restarts => .ret (sp := sp) (v := back) plain restarts e.aligned
      e.stackLow ((get_other (by decide)).trans ((get_other (by decide)).trans ((get_other
        (by decide)).trans ((get_other (by decide)).trans ((get_other (by decide)).trans
        ((get_other (by decide)).trans e.rsp)))))) e.backLow
      (by rw [pages, own]; exact e.returnAddress) ?_
  refine ⟨rfl, get_same, ?_, ?_, fun g out => ?_, d5.trans (d4.trans (d3.trans (d2.trans d1))), rfl,
    _, rfl⟩
  · exact (get_other (by decide)).trans ((get_other (by decide)).trans (get_same.trans
      (code_total _ _ _)))
  · exact (get_other (by decide)).trans get_same
  · simp only [List.mem_cons, List.not_mem_nil, or_false, not_or] at out
    obtain ⟨rax, rdx, rsp, rsi⟩ := out
    exact (get_other rsp).trans ((get_other rdx).trans ((get_other rax).trans ((get_other rsi).trans
      ((get_other rdx).trans ((get_other rsi).trans (get_other rax))))))

end HirselMachine
