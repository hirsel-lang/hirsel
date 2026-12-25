import CheckedIR.AxiomAudit
import HirselMachine.Projection
import HirselMachine.ScanIR
import HirselMachine.ScanWitness

namespace HirselMachine
open CheckedIR X86

theorem scanAdmitted : Implements scanSubject "scan.first" .bytes "u64"
    [72, 139, 79, 8, 72, 139, 63, 49, 192, 72, 57, 200, 116, 12, 64, 56, 52, 7,
      116, 6, 72, 141, 64, 1, 117, 239, 49, 210, 195] := by
  intro b holds
  obtain ⟨machine, ev, found, _, _, same, valid⟩ := fits_checked holds
  refine ⟨machine, by decide, rfl, ev, found, valid, fun xs byte small => ?_⟩
  refine ⟨returns_of_placeless_eq ?_ (scanIR xs byte small),
    scanSteps byte xs + 3, fun _ _ _ _ _ _ _ _ e borrow => scan_runs e borrow small⟩
  rw [← same]
  rfl

end HirselMachine

audit_axioms
