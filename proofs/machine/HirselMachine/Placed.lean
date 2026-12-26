import CheckedIR.AxiomAudit
import CheckedIR.Decode
import HirselMachine.Admission

/-! A bounds-checked bridge from an admission to the bytes that a loader maps from a linked ELF image.

The image is an array of byte values, and all extraction and checking below is pure Lean. The
build's evidence says where a definition lies in `.text.hirsel`. The program headers, which are all
that a loader reads, must map exactly those bytes at the entry address, to read and execute only.
-/

namespace HirselMachine

open CheckedIR

structure ElfSection where
  nameAt : Nat
  kind : Nat
  address : Nat
  offset : Nat
  size : Nat
  deriving DecidableEq

/-- One `PT_LOAD` program header. -/
structure LoadSegment where
  flags : Nat
  offset : Nat
  address : Nat
  fileSize : Nat
  memorySize : Nat
  deriving DecidableEq

structure ElfImage where
  machine : Nat
  loads : List LoadSegment
  sections : List ElfSection
  sectionNames : ElfSection

structure PlacedSlice where
  fileOffset : Nat
  entryAddress : Nat
  code : List Nat
  loads : List LoadSegment

/-! ### What a loader maps -/

def pageSize : Nat := 4096

/-- The flags `PF_R` and `PF_X` without `PF_W`. -/
def readExecute : Nat := 5

def LoadSegment.firstPage (seg : LoadSegment) : Nat := seg.address / pageSize * pageSize

def LoadSegment.endPage (seg : LoadSegment) : Nat :=
  (seg.address + seg.memorySize + pageSize - 1) / pageSize * pageSize

/-- One mapped address. `byte` is `none` where the page holds more than the segment's file bytes. -/
structure Mapped where
  byte : Option Nat
  access : Nat
  deriving DecidableEq

/-- What lies at `address` once every segment is mapped in order. A segment maps whole pages, and
replaces what an earlier one mapped there. -/
def mapped (raw : Array Nat) (address : Nat) : List LoadSegment → Option Mapped
  | [] => none
  | seg :: later =>
    match mapped raw address later with
    | some found => some found
    | none =>
      if seg.firstPage ≤ address ∧ address < seg.endPage then
        some {
          byte :=
            if seg.address ≤ address ∧ address < seg.address + seg.fileSize then
              raw[seg.offset + (address - seg.address)]?
            else none
          access := seg.flags % 8 }
      else none

/-! ### Reading the image -/

private def require (p : Prop) [Decidable p] : Option Unit :=
  if p then some () else none

private def readByte? (raw : Array Nat) (offset : Nat) : Option Nat :=
  match raw[offset]? with
  | some byte => if byte < 256 then some byte else none
  | none => none

private def readLE? (raw : Array Nat) (offset width : Nat) : Option Nat :=
  match width with
  | 0 => some 0
  | n + 1 => do
      let byte ← readByte? raw (offset + n)
      let lower ← readLE? raw offset n
      pure (lower + byte * 256 ^ n)

def rangeOK (raw : Array Nat) (offset len : Nat) : Bool :=
  decide (offset ≤ raw.size ∧ len ≤ raw.size - offset)

private def slice? (raw : Array Nat) (offset len : Nat) : Option (List Nat) :=
  match len with
  | 0 => some []
  | n + 1 => do
      let byte ← readByte? raw offset
      let rest ← slice? raw (offset + 1) n
      pure (byte :: rest)

private def cString? (raw : Array Nat) (offset limit fuel : Nat) : Option (List Nat) :=
  match fuel with
  | 0 => none
  | n + 1 =>
      if offset >= limit then none
      else do
        let byte ← readByte? raw offset
        if byte = 0 then some []
        else do
          let rest ← cString? raw (offset + 1) limit n
          pure (byte :: rest)

private def parseSections (raw : Array Nat) (table width : Nat) : Nat → Nat → Option (List ElfSection)
  | 0, _ => some []
  | count + 1, index => do
      let pos := table + index * width
      let nameAt ← readLE? raw pos 4
      let kind ← readLE? raw (pos + 4) 4
      let address ← readLE? raw (pos + 16) 8
      let fileOffset ← readLE? raw (pos + 24) 8
      let size ← readLE? raw (pos + 32) 8
      let rest ← parseSections raw table width count (index + 1)
      pure ({ nameAt, kind, address, offset := fileOffset, size } :: rest)

private def sectionsValid (raw : Array Nat) : List ElfSection → Bool
  | [] => true
  | sec :: rest =>
      (sec.kind == 8 || rangeOK raw sec.offset sec.size) && sectionsValid raw rest

private def sectionName? (raw : Array Nat) (names : ElfSection) (sec : ElfSection) :
    Option (List Nat) := do
  let _ ← require (rangeOK raw names.offset names.size = true)
  let _ ← require (sec.nameAt < names.size)
  let offset := names.offset + sec.nameAt
  cString? raw offset (names.offset + names.size) (names.size - sec.nameAt)

private def findSection? (raw : Array Nat) (names : ElfSection) (wanted : List Nat) :
    List ElfSection → Option ElfSection
  | [] => none
  | sec :: rest => do
      let name ← sectionName? raw names sec
      if name = wanted then some sec else findSection? raw names wanted rest

private def headerSize : Nat := 56

/-- A segment that Linux maps: its bytes are in the file, offset and address agree within a page,
and it ends in the lower half of the address space. -/
private def loadValid (raw : Array Nat) (seg : LoadSegment) : Bool :=
  rangeOK raw seg.offset seg.fileSize &&
    decide (seg.fileSize ≤ seg.memorySize ∧ seg.offset % pageSize = seg.address % pageSize ∧
      seg.address + seg.memorySize ≤ 2 ^ 47)

private def parseLoads (raw : Array Nat) (table : Nat) : Nat → Nat → Option (List LoadSegment)
  | 0, _ => some []
  | count + 1, index => do
      let pos := table + index * headerSize
      let kind ← readLE? raw pos 4
      let flags ← readLE? raw (pos + 4) 4
      let offset ← readLE? raw (pos + 8) 8
      let address ← readLE? raw (pos + 16) 8
      let fileSize ← readLE? raw (pos + 32) 8
      let memorySize ← readLE? raw (pos + 40) 8
      let rest ← parseLoads raw table count (index + 1)
      let seg : LoadSegment := { flags, offset, address, fileSize, memorySize }
      if kind = 1 then
        if loadValid raw seg = true then some (seg :: rest) else none
      else some rest

private def parseElf (raw : Array Nat) : Option ElfImage := do
  let _ ← require (raw.size >= 64)
  let magic0 ← readByte? raw 0
  let magic1 ← readByte? raw 1
  let magic2 ← readByte? raw 2
  let magic3 ← readByte? raw 3
  let elfClass ← readByte? raw 4
  let data ← readByte? raw 5
  let _ ← require (magic0 = 0x7f ∧ magic1 = 0x45 ∧ magic2 = 0x4c ∧ magic3 = 0x46)
  let _ ← require (elfClass = 2 ∧ data = 1)
  let kind ← readLE? raw 16 2
  -- An executable at fixed addresses, or one that is moved as a whole by a number of pages.
  let _ ← require (kind = 2 ∨ kind = 3)
  let machine ← readLE? raw 18 2
  let headers ← readLE? raw 32 8
  let headerWidth ← readLE? raw 54 2
  let headerCount ← readLE? raw 56 2
  -- Linux refuses another header size. 0xffff says that the count is elsewhere.
  let _ ← require (headerWidth = headerSize ∧ 0 < headerCount ∧ headerCount < 0xffff)
  let _ ← require (rangeOK raw headers (headerCount * headerSize) = true)
  let loads ← parseLoads raw headers headerCount 0
  let table ← readLE? raw 40 8
  let width ← readLE? raw 58 2
  let rawCount ← readLE? raw 60 2
  let rawNames ← readLE? raw 62 2
  let _ ← require (width >= 64)
  let _ ← require (table <= raw.size ∧ 64 ≤ raw.size - table)
  let count ← if rawCount = 0 then readLE? raw (table + 32) 8 else some rawCount
  let names ← if rawNames = 0xffff then readLE? raw (table + 40) 4 else some rawNames
  let _ ← require (count > 0 ∧ names < count)
  let _ ← require (count ≤ (raw.size - table) / width)
  let sections ← parseSections raw table width count 0
  let _ ← require (sectionsValid raw sections = true)
  let sectionNames ← sections[names]?
  let _ ← require (sectionNames.kind = 3)
  pure { machine, loads, sections, sectionNames }

private def relativeTarget? (next word : Nat) : Option Nat :=
  if word < 2 ^ 31 then
    some (next + word)
  else
    let magnitude := 2 ^ 32 - word
    if magnitude ≤ next then some (next - magnitude) else none

/-! ### The placement -/

private def LoadSegment.covers (seg : LoadSegment) (offset size : Nat) : Bool :=
  decide (seg.offset ≤ offset ∧ offset + size ≤ seg.offset + seg.fileSize)

private def LoadSegment.clearOf (seg : LoadSegment) (address size : Nat) : Bool :=
  decide (seg.endPage ≤ address ∨ address + size ≤ seg.firstPage)

/-- Exactly one segment covers the file range. It maps the range at `address`, to read and execute
only, and no other segment has a page there. -/
private def mapsCode (loads : List LoadSegment) (offset address size : Nat) : Bool :=
  match loads.filter (·.covers offset size) with
  | [seg] =>
      decide (seg.flags % 8 = readExecute ∧ seg.address + (offset - seg.offset) = address ∧
        seg.fileSize ≤ seg.memorySize) &&
      loads.all fun other => decide (other = seg) || other.clearOf address size
  | _ => false

/-- The code that evidence `b` places for `selector`, once the sections and the program headers of
the image agree with it, and the `call rel32` at `callAddress` reaches it. -/
def extractPlaced (raw : Array Nat) (b : EvidenceBundle) (selector : String) (callAddress : Nat) :
    Option PlacedSlice := do
  let image ← parseElf raw
  let _ ← require (image.machine = 62)
  let ev ← (Decode.findDefinition b selector).toOption
  let text ← findSection? raw image.sectionNames (".text.hirsel".toList.map Char.toNat) image.sections
  let _ ← require (text.kind = 1 ∧ text.offset = b.build.textOffset ∧ text.size = b.build.textBytes)
  let start := b.build.prefixBytes + ev.member.linkOffset
  let size := ev.member.codeBytes
  let _ ← require (ev.member.entry = 0 ∧ 0 < size ∧ start + size ≤ text.size)
  let fileOffset := text.offset + start
  let entryAddress := text.address + start
  let _ ← require (mapsCode image.loads fileOffset entryAddress size = true)
  let code ← slice? raw fileOffset size
  let _ ← require (text.address ≤ callAddress ∧ callAddress + 5 ≤ text.address + text.size)
  let callOffset := text.offset + (callAddress - text.address)
  let opcode ← readByte? raw callOffset
  let _ ← require (opcode = 0xe8)
  let word ← readLE? raw (callOffset + 1) 4
  let target ← relativeTarget? (callAddress + 5) word
  let _ ← require (target = entryAddress)
  pure { fileOffset, entryAddress, code, loads := image.loads }

/-- Whether the image places `expectedCode` for `selector`. `false` covers every parser, bounds or
mapping failure. -/
def checkPlaced (raw : Array Nat) (b : EvidenceBundle) (selector : String) (callAddress : Nat)
    (expectedCode : List Nat) : Bool :=
  match extractPlaced raw b selector callAddress with
  | none => false
  | some placed => decide (placed.code = expectedCode)

/-- The admission is about the bytes that the image places for `selector`. The program headers map
each of them at its address from the entry on, to read and execute and not to write. -/
def BindsPlaced (b : EvidenceBundle) (raw : Array Nat) (selector : String) (inputs : Inputs)
    (result : String) (callAddress : Nat) (expectedCode : List Nat) : Prop :=
  ∃ placed, extractPlaced raw b selector callAddress = some placed ∧
    placed.code = expectedCode ∧ Admits b selector inputs result placed.code ∧
    ∀ (i : Nat) (inside : i < placed.code.length),
      raw[placed.fileOffset + i]? = some placed.code[i] ∧
      mapped raw (placed.entryAddress + i) placed.loads =
        some { byte := some placed.code[i], access := readExecute }

private theorem slice_spec {raw : Array Nat} {len : Nat} : ∀ {offset : Nat} {code : List Nat},
    slice? raw offset len = some code →
      code.length = len ∧ ∀ (i : Nat) (h : i < code.length), raw[offset + i]? = some code[i] := by
  induction len with
  | zero => intro offset code h; simp [slice?] at h; subst h; simp
  | succ n ih =>
    intro offset code h
    simp only [slice?, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
      Option.some.injEq] at h
    obtain ⟨byte, hbyte, rest, hrest, rfl⟩ := h
    obtain ⟨hlen, hget⟩ := ih hrest
    refine ⟨by simp [hlen], ?_⟩
    intro i hi
    cases i with
    | zero =>
      unfold readByte? at hbyte
      split at hbyte
      · rename_i found hfound
        split at hbyte
        · simpa using hfound.trans hbyte
        · simp at hbyte
      · simp at hbyte
    | succ i =>
      have := hget i (by simpa using hi)
      simpa [Nat.add_assoc, Nat.add_comm 1 i] using this

private theorem mapped_clear {raw : Array Nat} {address : Nat} : ∀ {loads : List LoadSegment},
    (∀ seg ∈ loads, ¬ (seg.firstPage ≤ address ∧ address < seg.endPage)) →
      mapped raw address loads = none
  | [], _ => rfl
  | seg :: later, h => by
    simp [mapped, mapped_clear fun s hs => h s (List.mem_cons_of_mem _ hs),
      h seg List.mem_cons_self]

private theorem mapped_only {raw : Array Nat} {address : Nat} {seg : LoadSegment}
    (here : seg.firstPage ≤ address ∧ address < seg.endPage) : ∀ {loads : List LoadSegment},
    seg ∈ loads →
    (∀ other ∈ loads, other = seg ∨ ¬ (other.firstPage ≤ address ∧ address < other.endPage)) →
      mapped raw address loads = mapped raw address [seg]
  | first :: later, hmem, h => by
    by_cases hlater : seg ∈ later
    · have ih := mapped_only (raw := raw) here hlater fun s hs => h s (List.mem_cons_of_mem _ hs)
      rw [mapped, ih]
      simp [mapped, here]
    · have hfirst : seg = first := by simpa [hlater] using hmem
      subst hfirst
      have hnone : mapped raw address later = none := mapped_clear fun s hs =>
        (h s (List.mem_cons_of_mem _ hs)).resolve_left fun e => hlater (e ▸ hs)
      simp [mapped, hnone]

private theorem mapsCode_spec {raw : Array Nat} {loads : List LoadSegment}
    {offset address size : Nat} (checked : mapsCode loads offset address size = true)
    {i : Nat} (inside : i < size) :
    mapped raw (address + i) loads = some { byte := raw[offset + i]?, access := readExecute } := by
  unfold mapsCode at checked
  split at checked
  case h_2 => simp at checked
  case h_1 seg only =>
    have hseg : seg ∈ loads.filter (·.covers offset size) := by simp [only]
    obtain ⟨hmem, hcovers⟩ := List.mem_filter.mp hseg
    simp only [LoadSegment.covers, decide_eq_true_eq] at hcovers
    simp only [Bool.and_eq_true, decide_eq_true_eq, List.all_eq_true, Bool.or_eq_true,
      LoadSegment.clearOf] at checked
    obtain ⟨⟨hflags, haddress, hmemory⟩, hothers⟩ := checked
    have here : seg.firstPage ≤ address + i ∧ address + i < seg.endPage := by
      simp only [LoadSegment.firstPage, LoadSegment.endPage, pageSize]
      omega
    rw [mapped_only here hmem fun other hother => (hothers other hother).imp_right fun h => by omega]
    have hfile : seg.address ≤ address + i ∧ address + i < seg.address + seg.fileSize := by omega
    have hat : seg.offset + (address + i - seg.address) = offset + i := by omega
    simp [mapped, here, hfile, hat, hflags]

private theorem extractPlaced_spec {raw : Array Nat} {b : EvidenceBundle} {selector : String}
    {callAddress : Nat} {placed : PlacedSlice}
    (found : extractPlaced raw b selector callAddress = some placed) :
    ∀ (i : Nat) (inside : i < placed.code.length),
      raw[placed.fileOffset + i]? = some placed.code[i] ∧
      mapped raw (placed.entryAddress + i) placed.loads =
        some { byte := some placed.code[i], access := readExecute } := by
  simp only [extractPlaced, require, Option.bind_eq_bind, Option.bind_eq_some_iff, Option.pure_def,
    Option.some.injEq] at found
  obtain ⟨image, -, _, -, ev, -, text, -, _, -, _, -, _, maps, code, sliced, _, -, _, -, _, -, _, -,
    _, -, _, -, rfl⟩ := found
  intro i inside
  obtain ⟨hlen, hget⟩ := slice_spec sliced
  have hmaps : mapsCode image.loads (text.offset + (b.build.prefixBytes + ev.member.linkOffset))
      (text.address + (b.build.prefixBytes + ev.member.linkOffset)) ev.member.codeBytes = true := by
    split at maps
    · assumption
    · simp at maps
  have hbyte := hget i inside
  exact ⟨hbyte, hbyte ▸ mapsCode_spec hmaps (hlen ▸ inside)⟩

/-- A checked placement binds an already-pinned `Admits` claim to the code that a loader maps. -/
theorem bindsPlaced_of_checked {b : EvidenceBundle} {raw : Array Nat} {selector : String}
    {inputs : Inputs} {result : String} {callAddress : Nat} {expectedCode : List Nat}
    (checked : checkPlaced raw b selector callAddress expectedCode = true)
    (admitted : Admits b selector inputs result expectedCode) :
    BindsPlaced b raw selector inputs result callAddress expectedCode := by
  cases h : extractPlaced raw b selector callAddress with
  | none => simp [checkPlaced, h] at checked
  | some placed =>
      have same : placed.code = expectedCode := by simpa [checkPlaced, h] using checked
      exact ⟨placed, h, same, same.symm ▸ admitted, extractPlaced_spec h⟩

end HirselMachine

audit_axioms
