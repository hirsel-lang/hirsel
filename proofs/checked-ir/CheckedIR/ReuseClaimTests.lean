import CheckedIR.ReuseClaim

/-!
The v2 text the exporter writes, read by the decoder and checked against a claim. The numbers all
differ, so a field read under another's name shows.
-/

namespace CheckedIR.Reuse.Tests

private def fields (relink : String) (compiled reused imageBytes : Nat) (sha : String) :
    List (String × String) :=
  [("mode", "\"standalone\""), ("relink", s!"\"{relink}\""), ("compiled", s!"{compiled}"),
   ("reused", s!"{reused}"), ("unit_count", "13"), ("sources_sha256", "\"5e\""),
   ("shell_bytes", "14"), ("shell_sha256", "\"51\""), ("shell_descriptor_sha256", "\"5d\""),
   ("image_bytes", s!"{imageBytes}"), ("image_sha256", s!"\"{sha}\""), ("text_offset", "15"),
   ("text_bytes", "16"), ("prefix_bytes", "17")]

private def text (build : List (String × String)) (format : String := "hirsel.evidence.v2")
    (target : String := "x86_64-unknown-linux-gnu") (abi : String := "hirsel-x86-64-v1") :
    String :=
  let body := String.intercalate "," (build.map fun (k, v) => s!"\"{k}\":{v}")
  s!"\{\"format\":\"{format}\",\"request\":7,\"target\":\"{target}\",\"abi\":\"{abi}\",\"backend\":\"direct\"," ++
    s!"\"member_schema\":8,\"build\":\{{body}},\"definitions\":[]}"

private def bundle (relink : String) (compiled reused imageBytes : Nat) (sha : String) :
    EvidenceBundle where
  format := "hirsel.evidence.v2"
  request := 7
  target := "x86_64-unknown-linux-gnu"
  abi := "hirsel-x86-64-v1"
  backend := "direct"
  memberSchema := 8
  build := {
    mode := "standalone", relink, compiled, reused, unitCount := 13, sourcesSha256 := "5e"
    shellBytes := 14, shellSha256 := "51", shellDescriptorSha256 := "5d", imageBytes
    imageSha256 := sha, textOffset := 15, textBytes := 16, prefixBytes := 17 }
  definitions := []

private def refused {A : Type} : Except String A → Bool
  | .ok _ => false
  | .error _ => true

private def cold := fields "full" 12 0 90 "aa"
private def warm := fields "repaired" 2 10 90 "aa"
private def edited := fields "repaired" 1 11 91 "ab"

#guard Decode.decodeEvidence (text warm) matches .ok _
#guard (Decode.decodeEvidence (text warm)).toOption = some (bundle "repaired" 2 10 90 "aa")
#guard warm.all fun field => refused (Decode.decodeEvidence (text (warm.filter (· != field))))
#guard refused (Decode.decodeEvidence (text warm "hirsel.evidence.v3"))
#guard refused (Decode.decodeEvidence (text warm "hirsel.evidence.v2" "aarch64-unknown-linux-gnu"))
#guard refused (Decode.decodeEvidence (text warm "hirsel.evidence.v2" "x86_64-unknown-linux-gnu" "hirsel-x86-64-v2"))
#guard refused (Decode.decodeInst (.obj [("kind", .str "binary"), ("op", .str "future")]))
#guard refused (Decode.decodeInst (.obj [("kind", .str "unsupported")]))
#guard refused (Decode.decodeEvidence "{\"format\":\"hirsel.evidence.v2\"")

/-- An image is given here by its length and SHA-256. -/
private def measure : Measure (Nat × String) := ⟨(·.1), (·.2)⟩

private def claim := bundle "repaired" 2 10 90 "aa"

#guard !refused (accept measure claim (text warm) (90, "aa"))
-- The evidence of one build beside the image of the next, and the reverse.
#guard refused (accept measure claim (text warm) (91, "ab"))
#guard refused (accept measure claim (text edited) (90, "aa"))
-- The evidence and image of the next build, offered under the earlier claim.
#guard refused (accept measure claim (text edited) (91, "ab"))
-- A cold build of the same image is another build.
#guard refused (accept measure claim (text cold) (90, "aa"))
-- An image of the same length, and one with the same digest.
#guard refused (accept measure claim (text warm) (90, "ab"))
#guard refused (accept measure claim (text warm) (91, "aa"))

end CheckedIR.Reuse.Tests

audit_axioms
