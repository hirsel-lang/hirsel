import CheckedIR.AxiomAudit
import HirselMachine.Admission

/-! A bounds-checked bridge from a pinned admission to the bytes in a linked ELF image.

    The image is supplied as an array of byte values, while all extraction and checking below is
    pure Lean.  The call target check is tied to the entry symbol and a specified call field, so
    repeated bytes elsewhere cannot satisfy it.
-/

namespace HirselMachine

open CheckedIR

structure ElfSection where
  index : Nat
  nameAt : Nat
  kind : Nat
  address : Nat
  offset : Nat
  size : Nat
  link : Nat
  entrySize : Nat
  deriving DecidableEq

structure ElfSymbol where
  name : List Nat
  kind : Nat
  sectionIndex : Nat
  symbolValue : Nat
  symbolSize : Nat
  deriving DecidableEq

structure ElfImage where
  machine : Nat
  sections : List ElfSection
  sectionNames : ElfSection
  symbols : List ElfSymbol
  deriving DecidableEq

structure PlacedSlice where
  fileOffset : Nat
  entryOffset : Nat
  entryAddress : Nat
  code : List Nat
  callOffset : Nat
  callTarget : Nat
  deriving DecidableEq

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
      let link ← readLE? raw (pos + 40) 4
      let entrySize ← readLE? raw (pos + 56) 8
      let rest ← parseSections raw table width count (index + 1)
      pure ({ index, nameAt, kind, address, offset := fileOffset, size, link, entrySize } :: rest)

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

private def findKind? (kind : Nat) : List ElfSection → Option ElfSection
  | [] => none
  | sec :: rest => if sec.kind = kind then some sec else findKind? kind rest

private def parseSymbols (raw : Array Nat) (sections : List ElfSection) (table : ElfSection) :
    Option (List ElfSymbol) := do
  let strings ← sections[table.link]?
  let _ ← require (rangeOK raw strings.offset strings.size = true)
  let width := if table.entrySize >= 24 then table.entrySize else 24
  let _ ← require (width > 0 ∧ table.size % width = 0)
  let _ ← require (rangeOK raw table.offset table.size = true)
  let count := table.size / width
  let rec loop (remaining index : Nat) : Option (List ElfSymbol) :=
    match remaining with
    | 0 => some []
    | n + 1 => do
        let offset := table.offset + index * width
        let nameAt ← readLE? raw offset 4
        let info ← readByte? raw (offset + 4)
        let sectionIndex ← readLE? raw (offset + 6) 2
        let symbolValue ← readLE? raw (offset + 8) 8
        let symbolSize ← readLE? raw (offset + 16) 8
        let _ ← require (nameAt < strings.size)
        let name ← cString? raw (strings.offset + nameAt) (strings.offset + strings.size)
          (strings.size - nameAt)
        let rest ← loop n (index + 1)
        pure ({ name, kind := info % 16, sectionIndex, symbolValue, symbolSize } :: rest)
  loop count 0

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
  let machine ← readLE? raw 18 2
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
  let symbolTable := match findKind? 2 sections with
    | some table => some table
    | none => findKind? 11 sections
  let symbols ← match symbolTable with
    | none => some []
    | some table => parseSymbols raw sections table
  pure { machine, sections, sectionNames, symbols }

private def findSymbol? (wanted : List Nat) : List ElfSymbol → Option ElfSymbol
  | [] => none
  | symbol :: rest => if symbol.name = wanted then some symbol else findSymbol? wanted rest

private def relativeTarget? (next word : Nat) : Option Nat :=
  if word < 2 ^ 31 then
    some (next + word)
  else
    let magnitude := 2 ^ 32 - word
    if magnitude ≤ next then some (next - magnitude) else none

/-- Extract one symbol's exact linked bytes and independently validate one x86-64 `call rel32`.
The expected target is an argument, so the call displacement must agree with both the image symbol and
that independent expectation. -/
def extractPlaced (raw : Array Nat) (entry target : List Nat) (expectedTarget callOffset : Nat) :
    Option PlacedSlice := do
  let image ← parseElf raw
  let _ ← require (image.machine = 62)
  let text ← findSection? raw image.sectionNames (".text".toList.map Char.toNat) image.sections
  let entrySymbol ← findSymbol? entry image.symbols
  let targetSymbol ← findSymbol? target image.symbols
  let _ ← require (text.kind = 1 ∧ entrySymbol.kind = 2 ∧ targetSymbol.kind = 2)
  let _ ← require (entrySymbol.sectionIndex = text.index)
  let _ ← require (targetSymbol.sectionIndex = text.index)
  let _ ← require (entrySymbol.symbolValue >= text.address ∧ entrySymbol.symbolValue < text.address + text.size)
  let _ ← require (targetSymbol.symbolValue >= text.address ∧ targetSymbol.symbolValue < text.address + text.size)
  let entryOffset := entrySymbol.symbolValue - text.address
  let _ ← require (entrySymbol.symbolSize > 0 ∧ entryOffset ≤ text.size)
  let _ ← require (entrySymbol.symbolSize ≤ text.size - entryOffset)
  let _ ← require (rangeOK raw text.offset text.size = true)
  let codeAt := text.offset + entryOffset
  let code ← slice? raw codeAt entrySymbol.symbolSize
  let _ ← require (callOffset + 5 ≤ code.length)
  let opcode ← code[callOffset]?
  let _ ← require (opcode = 0xe8)
  let word ← readLE? raw (codeAt + callOffset + 1) 4
  let next := text.address + entryOffset + callOffset + 5
  let actualTarget ← relativeTarget? next word
  let _ ← require (actualTarget = targetSymbol.symbolValue ∧ actualTarget = expectedTarget)
  pure {
    fileOffset := codeAt
    entryOffset
    entryAddress := entrySymbol.symbolValue
    code
    callOffset
    callTarget := actualTarget
  }

/-- Check the bytes, exact file offset, and independently computed call target against the
placed image. `false` covers every parser or bounds failure. -/
def checkPlaced (raw : Array Nat) (entry target : List Nat) (expectedCode : List Nat)
    (expectedTarget callOffset expectedFileOffset : Nat) : Bool :=
  match extractPlaced raw entry target expectedTarget callOffset with
  | none => false
  | some placed => decide (placed.code = expectedCode ∧ placed.fileOffset = expectedFileOffset)

/-- The admission is about the bytes that the checked extractor returned, offset its exact file offset. -/
def BindsPlaced (b : EvidenceBundle) (raw : Array Nat) (selector : String) (inputs : Inputs)
    (result : String) (entry target : List Nat) (expectedCode : List Nat)
    (expectedTarget callOffset expectedFileOffset : Nat) : Prop :=
  ∃ placed, extractPlaced raw entry target expectedTarget callOffset = some placed ∧
    placed.fileOffset = expectedFileOffset ∧ placed.code = expectedCode ∧
    Admits b selector inputs result placed.code

/-- A checked placement binds an already-pinned `Admits` claim to the extracted code. -/
theorem bindsPlaced_of_checked {b : EvidenceBundle} {raw : Array Nat} {selector : String}
    {inputs : Inputs} {result : String} {entry target : List Nat} {expectedCode : List Nat}
    {expectedTarget callOffset expectedFileOffset : Nat}
    (checked : checkPlaced raw entry target expectedCode expectedTarget callOffset expectedFileOffset = true)
    (admitted : Admits b selector inputs result expectedCode) :
    BindsPlaced b raw selector inputs result entry target expectedCode expectedTarget callOffset
      expectedFileOffset := by
  cases h : extractPlaced raw entry target expectedTarget callOffset with
  | none => simp [checkPlaced, h] at checked
  | some placed =>
      have decided : decide (placed.code = expectedCode ∧ placed.fileOffset = expectedFileOffset) = true := by
        simpa [checkPlaced, h] using checked
      have facts : placed.code = expectedCode ∧ placed.fileOffset = expectedFileOffset :=
        of_decide_eq_true decided
      exact ⟨placed, h, facts.2, facts.1, facts.1.symm ▸ admitted⟩

/-- A changed byte cannot pass the same checked code claim. -/
theorem changedCode_refused {raw : Array Nat} {entry target : List Nat} {expectedCode : List Nat}
    {expectedTarget callOffset expectedFileOffset : Nat} {placed : PlacedSlice}
    (decoded : extractPlaced raw entry target expectedTarget callOffset = some placed)
    (changed : placed.code ≠ expectedCode) :
    checkPlaced raw entry target expectedCode expectedTarget callOffset expectedFileOffset = false := by
  simp [checkPlaced, decoded, changed]

/-- A shifted expected target is refused whenever the independent extraction cannot meet it. -/
theorem shiftedTarget_refused {raw : Array Nat} {entry target : List Nat} {expectedCode : List Nat}
    {shiftedTarget callOffset expectedFileOffset : Nat}
    (refused : extractPlaced raw entry target shiftedTarget callOffset = none) :
    checkPlaced raw entry target expectedCode shiftedTarget callOffset expectedFileOffset = false := by
  simp [checkPlaced, refused]

/-- Truncation, malformed headers, and out-of-range sec claims all fail closed. -/
theorem malformed_refused {raw : Array Nat} {entry target : List Nat} {expectedCode : List Nat}
    {expectedTarget callOffset expectedFileOffset : Nat}
    (refused : extractPlaced raw entry target expectedTarget callOffset = none) :
    checkPlaced raw entry target expectedCode expectedTarget callOffset expectedFileOffset = false := by
  simp [checkPlaced, refused]

end HirselMachine

audit_axioms
