/-!
Protocol header-redaction policy across inert Place relay boundaries, modelling the request and
response header filtering in `core/programs/runner/runner-front-policy.hirsel`,
`core/programs/runner/edge-policy-schema.hirsel`, and `core/std/http_connection_fields.hirsel`.

What is proved:
- ASCII case-folding (`asciiLower`) and directional sensitive-header stripping (`stripSensitive`)
  are idempotent.
- Request relays (`relayRequest`) strip every request-sensitive header (`cookie`,
  `proxy-authorization`, and all hop-by-hop headers) regardless of ASCII casing or route-policy
  additions, while preserving non-sensitive caller headers (`authorization`,
  `sec-websocket-protocol`, etc.).
- Response relays (`relayResponse`) strip every origin-state-mutating response header
  (`set-cookie`, `clear-site-data`, `strict-transport-security`, `nel`, `report-to`,
  `reporting-endpoints`, `alt-svc`, `accept-ch`, `critical-ch`, `origin-agent-cluster`,
  `service-worker-allowed`, `content-security-policy-report-only`, and all hop-by-hop headers)
  regardless of ASCII casing or route-policy additions, and guarantee that any
  `content-security-policy` or `x-content-type-options` in the emitted response can only be the
  host's exact inert stamp (`"sandbox"` / `"nosniff"` when `status ≥ 200`).
- Multi-hop relay composition preserves both boundary invariants.
- Negative controls show that conflating the request and response predicates, omitting ASCII
  case-folding, or appending unvalidated route-policy headers after stripping each leak sensitive
  headers across the relay boundary.
-/

namespace Places.RelayPolicy

/-- An HTTP header field with raw wire name and value. -/
structure Header where
  name : String
  value : String
  deriving DecidableEq, Repr

/-- Traffic direction across a Place relay boundary. -/
inductive Direction where
  | request
  | response
  deriving DecidableEq, Repr

/-- ASCII uppercase-to-lowercase conversion on a single character. -/
def asciiLowerChar (c : Char) : Char :=
  if 'A' ≤ c ∧ c ≤ 'Z' then Char.ofNat (c.toNat + 32) else c

/-- Canonical ASCII lowercasing of a header field name. -/
def asciiLower (s : String) : String :=
  String.ofList (s.toList.map asciiLowerChar)

theorem asciiLowerChar_idem (c : Char) : asciiLowerChar (asciiLowerChar c) = asciiLowerChar c := by
  unfold asciiLowerChar
  by_cases h : 'A' ≤ c ∧ c ≤ 'Z'
  · simp only [h, and_self, ↓reduceIte]
    have hlo : 65 ≤ c.toNat := h.1
    have hhi : c.toNat ≤ 90 := h.2
    have hlt : c.toNat + 32 < 0xd800 := by omega
    have hvalid : (c.toNat + 32).isValidChar := Or.inl hlt
    have hval : (Char.ofNat (c.toNat + 32)).toNat = c.toNat + 32 := by
      unfold Char.ofNat
      split
      · rfl
      · contradiction
    have hnot : ¬ ('A' ≤ Char.ofNat (c.toNat + 32) ∧ Char.ofNat (c.toNat + 32) ≤ 'Z') := by
      intro ⟨_, hle⟩
      have hle' : (Char.ofNat (c.toNat + 32)).toNat ≤ 90 := hle
      omega
    simp [hnot]
  · simp [h]

theorem asciiLower_idem (s : String) : asciiLower (asciiLower s) = asciiLower s := by
  unfold asciiLower
  rw [String.toList_ofList, List.map_map]
  have hcomp : asciiLowerChar ∘ asciiLowerChar = asciiLowerChar := by
    funext c; exact asciiLowerChar_idem c
  rw [hcomp]

/-- Hop-by-hop and proxy-auth headers stripped in both directions (`h2_is_hop_by_hop` +
`http_connection_fields.is_hop_by_hop`). Expects an ASCII-lowercased header name. -/
def isHopByHop (lower : String) : Bool :=
  lower == "connection" ||
  lower == "keep-alive" ||
  lower == "proxy-connection" ||
  lower == "transfer-encoding" ||
  lower == "upgrade" ||
  lower == "te" ||
  lower == "proxy-authorization" ||
  lower == "proxy-authenticate"

/-- Request-side sensitive headers stripped when relaying a request to an inert Place
(`inert_relay_request` + relay hop-by-hop removal). Notably preserves `authorization` and
`sec-websocket-protocol`, which the caller explicitly targets at the Place. -/
def isRequestSensitive (lower : String) : Bool :=
  lower == "cookie" || isHopByHop lower

/-- Response headers unconditionally overwritten by the host's inert stamp
(`inert_relay_stamp_field`). -/
def isResponseStamp (lower : String) : Bool :=
  lower == "set-cookie" ||
  lower == "clear-site-data" ||
  lower == "content-security-policy" ||
  lower == "x-content-type-options"

/-- Response headers that could mutate host-origin browser state if forwarded from a relayed
Place (`inert_relay_state_field`). -/
def isResponseOriginState (lower : String) : Bool :=
  isResponseStamp lower ||
  lower == "strict-transport-security" ||
  lower == "nel" ||
  lower == "report-to" ||
  lower == "reporting-endpoints" ||
  lower == "alt-svc" ||
  lower == "accept-ch" ||
  lower == "critical-ch" ||
  lower == "origin-agent-cluster" ||
  lower == "service-worker-allowed" ||
  lower == "content-security-policy-report-only"

/-- Response-side sensitive headers stripped from relayed Place responses. -/
def isResponseSensitive (lower : String) : Bool :=
  isResponseOriginState lower || isHopByHop lower

/-- Directional sensitive-header predicate. -/
def sensitiveFor : Direction → String → Bool
  | .request => isRequestSensitive
  | .response => isResponseSensitive

/-- Route-policy header allowlist (`edge_field_allowed` combined with inert-relay non-escalation):
a compiled edge policy may never supply request-sensitive, response-origin-state, hop-by-hop, or
reserved authority headers. -/
def isEdgeFieldAllowed (lower : String) : Bool :=
  !isRequestSensitive lower &&
  !isResponseSensitive lower &&
  lower != "authorization" &&
  lower != "host" &&
  lower != "expect" &&
  lower != "trailer" &&
  lower != "content-encoding" &&
  lower != "content-range" &&
  lower != "retry-after" &&
  lower != "hirsel-result"

/-- Host-controlled inert sandbox stamp added to relayed responses with `status ≥ 200`
(`inert_relay_stamp`). -/
def inertResponseStamp (status : Nat) : List Header :=
  if status ≥ 200 then
    [⟨"Content-Security-Policy", "sandbox"⟩, ⟨"X-Content-Type-Options", "nosniff"⟩]
  else
    []

/-- Filter out all headers sensitive for `dir`, matching case-insensitively via `asciiLower`. -/
def stripSensitive (dir : Direction) (hs : List Header) : List Header :=
  hs.filter fun h => !sensitiveFor dir (asciiLower h.name)

/-- Filter route-policy additions through `isEdgeFieldAllowed`. -/
def filterPolicyAdds (adds : List Header) : List Header :=
  adds.filter fun h => isEdgeFieldAllowed (asciiLower h.name)

/-- Relayed request head: strip request-sensitive headers from incoming request and validated
route-policy additions. -/
def relayRequest (hs : List Header) (policyAdds : List Header) : List Header :=
  stripSensitive .request hs ++ filterPolicyAdds policyAdds

/-- Relayed response head: strip response-sensitive headers from Place response and validated
route-policy additions, then append the host-controlled inert stamp. -/
def relayResponse (status : Nat) (hs : List Header) (policyAdds : List Header) : List Header :=
  stripSensitive .response hs ++ filterPolicyAdds policyAdds ++ inertResponseStamp status

/-! ## Core Theorems -/

/-- Stripping sensitive headers is idempotent in either direction. -/
theorem stripSensitive_idem (dir : Direction) (hs : List Header) :
    stripSensitive dir (stripSensitive dir hs) = stripSensitive dir hs := by
  induction hs with
  | nil => rfl
  | cons h rest ih =>
    unfold stripSensitive at ih ⊢
    cases hc : (!sensitiveFor dir (asciiLower h.name)) <;> simp [hc, ih]

theorem edgeFieldAllowed_not_requestSensitive {lower : String}
    (h : isEdgeFieldAllowed lower = true) : isRequestSensitive lower = false := by
  unfold isEdgeFieldAllowed at h
  cases hr : isRequestSensitive lower <;> simp [hr] at h ⊢

theorem edgeFieldAllowed_not_responseSensitive {lower : String}
    (h : isEdgeFieldAllowed lower = true) : isResponseSensitive lower = false := by
  unfold isEdgeFieldAllowed at h
  cases hr : isResponseSensitive lower <;> simp [hr] at h ⊢

/-- **Request Relay Non-Leakage**:
Every header crossing `relayRequest` satisfies `isRequestSensitive (asciiLower h.name) = false`.
In particular, no `Cookie`, `Proxy-Authorization`, or hop-by-hop header of ANY ASCII casing ever
crosses into the relayed Place, regardless of route-policy additions. -/
theorem relayRequest_strips_sensitive (hs policyAdds : List Header) :
    ∀ h ∈ relayRequest hs policyAdds,
      isRequestSensitive (asciiLower h.name) = false ∧
      asciiLower h.name ≠ "cookie" ∧
      asciiLower h.name ≠ "proxy-authorization" ∧
      isHopByHop (asciiLower h.name) = false := by
  intro h hmem
  unfold relayRequest stripSensitive filterPolicyAdds at hmem
  rw [List.mem_append] at hmem
  have hnot : isRequestSensitive (asciiLower h.name) = false := by
    rcases hmem with h1 | h2
    · have hf := (List.mem_filter.mp h1).2
      simp only [sensitiveFor, Bool.not_eq_true'] at hf
      exact hf
    · exact edgeFieldAllowed_not_requestSensitive (List.mem_filter.mp h2).2
  refine ⟨hnot, ?_, ?_, ?_⟩
  · intro heq
    rw [heq] at hnot
    simp [isRequestSensitive] at hnot
  · intro heq
    rw [heq] at hnot
    simp [isRequestSensitive, isHopByHop] at hnot
  · cases hh : isHopByHop (asciiLower h.name) with
    | false => rfl
    | true => simp [isRequestSensitive, hh] at hnot

/-- Non-sensitive caller headers (including `Authorization` and `Sec-WebSocket-Protocol`) pass
through `relayRequest` untouched. -/
theorem relayRequest_preserves_safe (hs policyAdds : List Header) {h : Header}
    (hmem : h ∈ hs) (hsafe : isRequestSensitive (asciiLower h.name) = false) :
    h ∈ relayRequest hs policyAdds := by
  unfold relayRequest stripSensitive
  apply List.mem_append_left
  exact List.mem_filter.mpr ⟨hmem, by simp [sensitiveFor, hsafe]⟩

/-- **Response Relay Origin-Isolation Theorem**:
No origin-controlled state-mutating header (`Set-Cookie`, `Clear-Site-Data`,
`Strict-Transport-Security`, `NEL`, `Report-To`, `Reporting-Endpoints`, `Alt-Svc`, `Accept-CH`,
`Critical-CH`, `Origin-Agent-Cluster`, `Service-Worker-Allowed`,
`Content-Security-Policy-Report-Only`) or hop-by-hop header of ANY ASCII casing ever crosses
`relayResponse`; and any `Content-Security-Policy` or `X-Content-Type-Options` in the emitted
response can only be the host's exact inert stamp (`"sandbox"` / `"nosniff"` when `status ≥ 200`). -/
theorem relayResponse_strips_origin_state (status : Nat) (hs policyAdds : List Header) :
    ∀ h ∈ relayResponse status hs policyAdds,
      asciiLower h.name ≠ "set-cookie" ∧
      asciiLower h.name ≠ "clear-site-data" ∧
      asciiLower h.name ≠ "strict-transport-security" ∧
      isHopByHop (asciiLower h.name) = false ∧
      (isResponseOriginState (asciiLower h.name) = true →
        status ≥ 200 ∧
        (h = ⟨"Content-Security-Policy", "sandbox"⟩ ∨
         h = ⟨"X-Content-Type-Options", "nosniff"⟩)) := by
  intro h hmem
  unfold relayResponse stripSensitive filterPolicyAdds at hmem
  rw [List.mem_append, List.mem_append] at hmem
  rcases hmem with (h1 | h2) | hstamp
  · have hnot : isResponseSensitive (asciiLower h.name) = false := by
      have hf := (List.mem_filter.mp h1).2
      simp only [sensitiveFor, Bool.not_eq_true'] at hf
      exact hf
    have hno_orig : isResponseOriginState (asciiLower h.name) = false := by
      cases ho : isResponseOriginState (asciiLower h.name) with
      | false => rfl
      | true => simp [isResponseSensitive, ho] at hnot
    have hno_hop : isHopByHop (asciiLower h.name) = false := by
      cases hh : isHopByHop (asciiLower h.name) with
      | false => rfl
      | true => simp [isResponseSensitive, hh] at hnot
    refine ⟨?_, ?_, ?_, hno_hop, fun ho => by rw [hno_orig] at ho; cases ho⟩
    · intro heq; rw [heq] at hno_orig; simp [isResponseOriginState, isResponseStamp] at hno_orig
    · intro heq; rw [heq] at hno_orig; simp [isResponseOriginState, isResponseStamp] at hno_orig
    · intro heq; rw [heq] at hno_orig; simp [isResponseOriginState] at hno_orig
  · have hnot : isResponseSensitive (asciiLower h.name) = false :=
      edgeFieldAllowed_not_responseSensitive (List.mem_filter.mp h2).2
    have hno_orig : isResponseOriginState (asciiLower h.name) = false := by
      cases ho : isResponseOriginState (asciiLower h.name) with
      | false => rfl
      | true => simp [isResponseSensitive, ho] at hnot
    have hno_hop : isHopByHop (asciiLower h.name) = false := by
      cases hh : isHopByHop (asciiLower h.name) with
      | false => rfl
      | true => simp [isResponseSensitive, hh] at hnot
    refine ⟨?_, ?_, ?_, hno_hop, fun ho => by rw [hno_orig] at ho; cases ho⟩
    · intro heq; rw [heq] at hno_orig; simp [isResponseOriginState, isResponseStamp] at hno_orig
    · intro heq; rw [heq] at hno_orig; simp [isResponseOriginState, isResponseStamp] at hno_orig
    · intro heq; rw [heq] at hno_orig; simp [isResponseOriginState] at hno_orig
  · unfold inertResponseStamp at hstamp
    split at hstamp
    · next hge =>
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hstamp
      rcases hstamp with rfl | rfl
      · refine ⟨by decide, by decide, by decide, by decide, fun _ => ⟨hge, .inl rfl⟩⟩
      · refine ⟨by decide, by decide, by decide, by decide, fun _ => ⟨hge, .inr rfl⟩⟩
    · simp at hstamp

/-- Chaining two relays preserves request non-leakage and response origin isolation. -/
theorem relay_compose_boundary (status : Nat) (reqHs respHs adds1 adds2 : List Header) :
    (∀ h ∈ relayRequest (relayRequest reqHs adds1) adds2,
      isRequestSensitive (asciiLower h.name) = false) ∧
    (∀ h ∈ relayResponse status (relayResponse status respHs adds1) adds2,
      asciiLower h.name ≠ "set-cookie" ∧
      isHopByHop (asciiLower h.name) = false ∧
      (isResponseOriginState (asciiLower h.name) = true →
        status ≥ 200 ∧
        (h = ⟨"Content-Security-Policy", "sandbox"⟩ ∨
         h = ⟨"X-Content-Type-Options", "nosniff"⟩))) := by
  refine ⟨fun h hm => (relayRequest_strips_sensitive _ _ h hm).1, fun h hm => ?_⟩
  have hr := relayResponse_strips_origin_state status _ adds2 h hm
  exact ⟨hr.1, hr.2.2.2.1, hr.2.2.2.2⟩

/-! ## Negative Controls: Why Predicate Separation, Case-Folding, and Policy Filtering Are Needed -/

/-- **Negative Control 1 (`request_predicate_leaks_set_cookie`)**:
Applying the *request* redaction predicate to a *response* leaks `Set-Cookie` across the relay. -/
theorem request_predicate_leaks_set_cookie :
    let h : Header := ⟨"Set-Cookie", "__Host-session=kid; Path=/"⟩
    h ∈ stripSensitive .request [h] ∧ h ∉ stripSensitive .response [h] := by
  decide

/-- **Negative Control 2 (`response_predicate_leaks_cookie`)**:
Applying the *response* redaction predicate to a *request* leaks `Cookie` across the relay. -/
theorem response_predicate_leaks_cookie :
    let h : Header := ⟨"Cookie", "session=secret"⟩
    h ∈ stripSensitive .response [h] ∧ h ∉ stripSensitive .request [h] := by
  decide

/-- **Negative Control 3 (`case_sensitive_strip_leaks_mixed_case`)**:
Checking raw header names without ASCII lowercasing leaks mixed-case `Set-Cookie` across the
response relay, whereas `stripSensitive .response` catches it. -/
theorem case_sensitive_strip_leaks_mixed_case :
    let h : Header := ⟨"Set-Cookie", "sid=1"⟩
    let buggyStrip (hs : List Header) := hs.filter fun f => !isResponseSensitive f.name
    h ∈ buggyStrip [h] ∧ h ∉ stripSensitive .response [h] := by
  decide

/-- **Negative Control 4 (`unvalidated_post_strip_addition_leaks`)**:
Appending an unvalidated route-policy header *after* stripping can re-inject `set-cookie`,
whereas `relayResponse` filters route-policy additions through `isEdgeFieldAllowed`. -/
theorem unvalidated_post_strip_addition_leaks :
    let badAdd : Header := ⟨"set-cookie", "hijack=1"⟩
    badAdd ∈ (stripSensitive .response [] ++ [badAdd]) ∧
    badAdd ∉ relayResponse 200 [] [badAdd] := by
  decide

end Places.RelayPolicy
