/-
Grants: approvals and single-use grants for one agent.

Read from `crates/app/src/messaging.rs` (`hold_for_person`, `ask_owner`, `act_on_block`,
`use_grant`) and `crates/store/src/lib.rs` (`insert_approval_grant`,
`take_approval_grant`). Any number of commands, approvals, grants and callers; callers
interleave one store statement at a time.

The store's consume (`take_approval_grant`, store lib.rs:3565) is one statement:

  UPDATE approval_grants SET used_at = $3
  WHERE id = (SELECT g.id ... WHERE g.agent_id = $1 AND g.command_hash = $2
                AND g.used_at IS NULL AND g.expires_at > $3
              ORDER BY g.created_at, g.id FOR UPDATE OF g SKIP LOCKED LIMIT 1)
  RETURNING id

The row is locked as it is picked, a concurrent caller skips it, and Postgres re-checks
`used_at IS NULL` on a row that changed under it, so the pick-and-mark is atomic per grant.
It is not literally `UPDATE ... WHERE used_at IS NULL RETURNING` (the outer UPDATE does
not repeat the check), but the `FOR UPDATE` subquery gives the same single-use effect. So
`step` takes a grant in one step.
-/
namespace RoundTable.Grants

/-- `GRANT_FOR` (messaging.rs:33), one hour, in abstract time units. -/
def GRANT_FOR : Nat := 60

def upd {β : Type} (f : Nat → β) (a : Nat) (v : β) : Nat → β :=
  fun x => if x = a then v else f x

theorem upd_same {β : Type} (f : Nat → β) (a : Nat) (v : β) : upd f a v a = v := by
  simp [upd]

theorem upd_other {β : Type} (f : Nat → β) (a : Nat) (v : β) (x : Nat) (h : x ≠ a) :
    upd f a v x = f x := by
  simp [upd, h]

structure State where
  now : Nat
  /-- Approvals posted in the owner's personal room, numbered 0..nAppr-1. -/
  nAppr : Nat
  apprCmd : Nat → Nat
  /-- none: pending; some true: approved; some false: denied. -/
  decision : Nat → Option Bool
  /-- `ask_owner` with `client_id = "held:<hash>"`: the approval a command's hold maps to. -/
  heldFor : Nat → Option Nat
  /-- `approval_grants` rows, numbered 0..nGrants-1. -/
  nGrants : Nat
  gAppr : Nat → Nat
  gCmd : Nat → Nat
  gExp : Nat → Nat
  /-- `used_at IS NOT NULL`. -/
  used : Nat → Bool
  /-- Ghost: how many calls ran on each grant, and when. -/
  uses : Nat → Nat
  spentAt : Nat → Option Nat

def State.init : State :=
  { now := 0, nAppr := 0, apprCmd := fun _ => 0, decision := fun _ => none,
    heldFor := fun _ => none, nGrants := 0, gAppr := fun _ => 0, gCmd := fun _ => 0,
    gExp := fun _ => 0, used := fun _ => false, uses := fun _ => 0, spentAt := fun _ => none }

def usable (s : State) (cmd i : Nat) : Bool :=
  decide (s.gCmd i = cmd ∧ s.used i = false ∧ s.now < s.gExp i)

/-- `take_approval_grant`: the oldest unused, unexpired grant for the command. -/
def take (s : State) (cmd : Nat) : Option Nat :=
  (List.range s.nGrants).find? (usable s cmd)

theorem take_spec (s : State) (cmd i : Nat) (h : take s cmd = some i) :
    i < s.nGrants ∧ s.gCmd i = cmd ∧ s.used i = false ∧ s.now < s.gExp i := by
  unfold take at h
  have hm := List.mem_of_find?_eq_some h
  have hp := List.find?_some h
  rw [List.mem_range] at hm
  have hp' := of_decide_eq_true hp
  exact ⟨hm, hp'.1, hp'.2.1, hp'.2.2⟩

/-- Spend grant `i`, as the one statement does: marked used, and the call runs. -/
def spend (s : State) (i : Nat) : State :=
  { s with used := upd s.used i true, uses := upd s.uses i (s.uses i + 1),
           spentAt := upd s.spentAt i (some s.now) }

inductive Action
  /-- An agent's call that needs a person (`hold_for_person`) or `use_grant`, from any of
  its sessions. -/
  | call (caller cmd : Nat)
  /-- The room's owner or a moderator decides (`act_on_block`); the decision key
  `DECISION_KEY_PREFIX + approval id` lets only one decision land. -/
  | approve (a : Nat)
  | deny (a : Nat)
  | tick

def step (s : State) : Action → State
  | .call _ cmd =>
    match take s cmd with
    | some i => spend s i
    | none =>
      match s.heldFor cmd with
      -- Held again, naming the approval it already has (same client_id).
      | some _ => s
      | none => { s with nAppr := s.nAppr + 1, apprCmd := upd s.apprCmd s.nAppr cmd,
                         heldFor := upd s.heldFor cmd (some s.nAppr) }
  | .approve a =>
    if a < s.nAppr ∧ s.decision a = none then
      { s with decision := upd s.decision a (some true), nGrants := s.nGrants + 1,
               gAppr := upd s.gAppr s.nGrants a, gCmd := upd s.gCmd s.nGrants (s.apprCmd a),
               gExp := upd s.gExp s.nGrants (s.now + GRANT_FOR) }
    else s
  | .deny a =>
    if a < s.nAppr ∧ s.decision a = none then
      { s with decision := upd s.decision a (some false) }
    else s
  | .tick => { s with now := s.now + 1 }

/-! ## Invariant -/

abbrev Inv (s : State) : Prop :=
  -- single use
  (∀ i, s.uses i ≤ 1) ∧
  (∀ i, s.used i = false → s.uses i = 0) ∧
  -- runs only on a real grant, and every grant comes from an approval a person approved
  (∀ i, 0 < s.uses i → i < s.nGrants) ∧
  (∀ i, i < s.nGrants →
    s.gAppr i < s.nAppr ∧ s.decision (s.gAppr i) = some true ∧ s.gCmd i = s.apprCmd (s.gAppr i)) ∧
  -- runs only before the grant expires
  (∀ i t, s.spentAt i = some t → i < s.nGrants ∧ t < s.gExp i) ∧
  -- each approval is the one its command's hold maps to
  (∀ a, a < s.nAppr → s.heldFor (s.apprCmd a) = some a) ∧
  -- at most one grant per command, ever
  (∀ i j, i < s.nGrants → j < s.nGrants → s.gCmd i = s.gCmd j → i = j)

theorem init_inv : Inv State.init := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro i; exact Nat.zero_le _
  · intro i _; rfl
  · intro i h; exact absurd h (Nat.lt_irrefl 0)
  · intro i h; exact absurd h (Nat.not_lt_zero i)
  · intro i t h; cases h
  · intro a h; exact absurd h (Nat.not_lt_zero a)
  · intro i j h; exact absurd h (Nat.not_lt_zero i)

theorem spend_inv (s : State) (cmd k : Nat) (h : Inv s) (hk : take s cmd = some k) :
    Inv (spend s k) := by
  obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h
  obtain ⟨hkn, _, hku, hke⟩ := take_spec s cmd k hk
  have hk0 : s.uses k = 0 := h2 k hku
  refine ⟨?_, ?_, ?_, h4, ?_, h6, h7⟩
  · intro i
    show upd s.uses k (s.uses k + 1) i ≤ 1
    by_cases hi : i = k
    · rw [hi, upd_same]; omega
    · rw [upd_other _ _ _ _ hi]; exact h1 i
  · intro i hu
    show upd s.uses k (s.uses k + 1) i = 0
    by_cases hi : i = k
    · rw [hi] at hu
      have : upd s.used k true k = false := hu
      rw [upd_same] at this; cases this
    · rw [upd_other _ _ _ _ hi]
      have : upd s.used k true i = false := hu
      rw [upd_other _ _ _ _ hi] at this
      exact h2 i this
  · intro i hu
    show i < s.nGrants
    by_cases hi : i = k
    · rw [hi]; exact hkn
    · have : 0 < upd s.uses k (s.uses k + 1) i := hu
      rw [upd_other _ _ _ _ hi] at this
      exact h3 i this
  · intro i t ht
    have ht' : upd s.spentAt k (some s.now) i = some t := ht
    show i < s.nGrants ∧ t < s.gExp i
    by_cases hi : i = k
    · rw [hi] at ht' ⊢
      rw [upd_same] at ht'
      injection ht' with ht''
      subst ht''
      exact ⟨hkn, hke⟩
    · rw [upd_other _ _ _ _ hi] at ht'
      exact h5 i t ht'

theorem ask_inv (s : State) (cmd : Nat) (h : Inv s) (hn : s.heldFor cmd = none) :
    Inv { s with nAppr := s.nAppr + 1, apprCmd := upd s.apprCmd s.nAppr cmd,
                 heldFor := upd s.heldFor cmd (some s.nAppr) } := by
  obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h
  refine ⟨h1, h2, h3, ?_, h5, ?_, h7⟩
  · intro i hi
    obtain ⟨a1, a2, a3⟩ := h4 i hi
    have hne : s.gAppr i ≠ s.nAppr := Nat.ne_of_lt a1
    refine ⟨Nat.lt_succ_of_lt a1, a2, ?_⟩
    show s.gCmd i = upd s.apprCmd s.nAppr cmd (s.gAppr i)
    rw [upd_other _ _ _ _ hne]; exact a3
  · intro a ha
    show upd s.heldFor cmd (some s.nAppr) (upd s.apprCmd s.nAppr cmd a) = some a
    by_cases hai : a = s.nAppr
    · subst hai; rw [upd_same, upd_same]
    · have ha' : a < s.nAppr := by
        have : a < s.nAppr + 1 := ha
        omega
      rw [upd_other _ _ _ _ hai]
      by_cases hc : s.apprCmd a = cmd
      · have := h6 a ha'
        rw [hc, hn] at this
        cases this
      · rw [upd_other _ _ _ _ hc]; exact h6 a ha'

theorem approve_inv (s : State) (a : Nat) (h : Inv s) (ha : a < s.nAppr)
    (hd : s.decision a = none) :
    Inv { s with decision := upd s.decision a (some true), nGrants := s.nGrants + 1,
                 gAppr := upd s.gAppr s.nGrants a, gCmd := upd s.gCmd s.nGrants (s.apprCmd a),
                 gExp := upd s.gExp s.nGrants (s.now + GRANT_FOR) } := by
  obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h
  -- No grant exists yet for this command: its approval would be `a`, still pending.
  have hfresh : ∀ i, i < s.nGrants → s.gCmd i ≠ s.apprCmd a := by
    intro i hi he
    obtain ⟨a1, a2, a3⟩ := h4 i hi
    have e1 := h6 (s.gAppr i) a1
    have e2 := h6 a ha
    rw [← a3, he, e2] at e1
    have : a = s.gAppr i := Option.some.inj e1
    rw [← this, hd] at a2
    cases a2
  -- An approved approval is not `a`.
  have hnea : ∀ i, i < s.nGrants → s.gAppr i ≠ a := by
    intro i hi he
    have := (h4 i hi).2.1
    rw [he, hd] at this
    cases this
  refine ⟨h1, h2, ?_, ?_, ?_, h6, ?_⟩
  · intro i hu; exact Nat.lt_succ_of_lt (h3 i hu)
  · intro i hi
    show upd s.gAppr s.nGrants a i < s.nAppr ∧
      upd s.decision a (some true) (upd s.gAppr s.nGrants a i) = some true ∧
      upd s.gCmd s.nGrants (s.apprCmd a) i = s.apprCmd (upd s.gAppr s.nGrants a i)
    by_cases hin : i = s.nGrants
    · subst hin
      rw [upd_same, upd_same, upd_same]
      exact ⟨ha, rfl, rfl⟩
    · have hi' : i < s.nGrants := by
        have : i < s.nGrants + 1 := hi
        omega
      rw [upd_other _ _ _ _ hin, upd_other _ _ _ _ hin, upd_other _ _ _ _ (hnea i hi')]
      exact h4 i hi'
  · intro i t ht
    obtain ⟨hi, hte⟩ := h5 i t ht
    have hin : i ≠ s.nGrants := Nat.ne_of_lt hi
    refine ⟨Nat.lt_succ_of_lt hi, ?_⟩
    show t < upd s.gExp s.nGrants (s.now + GRANT_FOR) i
    rw [upd_other _ _ _ _ hin]; exact hte
  · intro i j hi hj he
    have he' : upd s.gCmd s.nGrants (s.apprCmd a) i = upd s.gCmd s.nGrants (s.apprCmd a) j := he
    have hi' : i < s.nGrants + 1 := hi
    have hj' : j < s.nGrants + 1 := hj
    by_cases hin : i = s.nGrants <;> by_cases hjn : j = s.nGrants
    · rw [hin, hjn]
    · subst hin
      have hj2 : j < s.nGrants := by omega
      rw [upd_same, upd_other _ _ _ _ hjn] at he'
      exact absurd he'.symm (hfresh j hj2)
    · subst hjn
      have hi2 : i < s.nGrants := by omega
      rw [upd_same, upd_other _ _ _ _ hin] at he'
      exact absurd he' (hfresh i hi2)
    · rw [upd_other _ _ _ _ hin, upd_other _ _ _ _ hjn] at he'
      exact h7 i j (by omega) (by omega) he'

theorem deny_inv (s : State) (a : Nat) (h : Inv s) (hd : s.decision a = none) :
    Inv { s with decision := upd s.decision a (some false) } := by
  obtain ⟨h1, h2, h3, h4, h5, h6, h7⟩ := h
  refine ⟨h1, h2, h3, ?_, h5, h6, h7⟩
  intro i hi
  obtain ⟨a1, a2, a3⟩ := h4 i hi
  have hne : s.gAppr i ≠ a := by
    intro he; rw [he, hd] at a2; cases a2
  refine ⟨a1, ?_, a3⟩
  show upd s.decision a (some false) (s.gAppr i) = some true
  rw [upd_other _ _ _ _ hne]; exact a2

theorem step_preserves (s : State) (act : Action) (h : Inv s) : Inv (step s act) := by
  cases act with
  | call c cmd =>
    simp only [step]
    split
    · next k hk => exact spend_inv s cmd k h hk
    · split
      · exact h
      · next hn => exact ask_inv s cmd h hn
  | approve a =>
    simp only [step]
    split
    · next hc => exact approve_inv s a h hc.1 hc.2
    · exact h
  | deny a =>
    simp only [step]
    split
    · next hc => exact deny_inv s a h hc.2
    · exact h
  | tick => exact h

inductive Reachable : State → Prop
  | init : Reachable State.init
  | step (s : State) (act : Action) : Reachable s → Reachable (step s act)

theorem reachable_inv (s : State) (h : Reachable s) : Inv s := by
  induction h with
  | init => exact init_inv
  | step s act _ ih => exact step_preserves s act ih

/-! ## The rules, one theorem each -/

/-- A grant is used at most once, however the callers interleave. -/
theorem grant_used_at_most_once (s : State) (h : Reachable s) (i : Nat) : s.uses i ≤ 1 :=
  (reachable_inv s h).1 i

/-- Nothing runs without approval: a grant that ran was minted by an approval a person
approved. -/
theorem runs_only_when_approved (s : State) (h : Reachable s) (i : Nat) (hu : 0 < s.uses i) :
    s.decision (s.gAppr i) = some true := by
  obtain ⟨_, _, h3, h4, _⟩ := reachable_inv s h
  exact (h4 i (h3 i hu)).2.1

/-- A denied request never runs. -/
theorem denied_never_runs (s : State) (h : Reachable s) (a i : Nat)
    (hd : s.decision a = some false) (hu : 0 < s.uses i) : s.gAppr i ≠ a := by
  intro he
  have := runs_only_when_approved s h i hu
  rw [he, hd] at this
  cases this

/-- An expired grant never runs: every spend happened before the grant's expiry. -/
theorem expired_never_runs (s : State) (h : Reachable s) (i t : Nat)
    (ht : s.spentAt i = some t) : t < s.gExp i :=
  ((reachable_inv s h).2.2.2.2.1 i t ht).2

/-- A decision is final: once decided, no step changes it. -/
theorem decision_final (s : State) (act : Action) (a : Nat) (b : Bool)
    (hd : s.decision a = some b) : (step s act).decision a = some b := by
  cases act with
  | call c cmd =>
    simp only [step]
    split
    · exact hd
    · split
      · exact hd
      · exact hd
  | approve x =>
    simp only [step]
    split
    · next hc =>
      have hne : a ≠ x := by intro he; rw [he, hc.2] at hd; cases hd
      show upd s.decision x (some true) a = some b
      rw [upd_other _ _ _ _ hne]; exact hd
    · exact hd
  | deny x =>
    simp only [step]
    split
    · next hc =>
      have hne : a ≠ x := by intro he; rw [he, hc.2] at hd; cases hd
      show upd s.decision x (some false) a = some b
      rw [upd_other _ _ _ _ hne]; exact hd
    · exact hd
  | tick => exact hd

/-- Finding: a command is granted at most once in the agent's life. The hold reuses the
approval keyed `held:<hash>` (messaging.rs:245), and that approval, once decided, cannot be
decided again (messaging.rs:881), so after the one grant is spent the same call is held
forever against the old, decided approval. -/
theorem one_grant_per_command (s : State) (h : Reachable s) (i j : Nat)
    (hi : i < s.nGrants) (hj : j < s.nGrants) (he : s.gCmd i = s.gCmd j) : i = j :=
  (reachable_inv s h).2.2.2.2.2.2 i j hi hj he

/-! ## Teeth -/

/-- A consume done as a read and then a write, with no lock and no re-check of
`used_at IS NULL`. Two callers read the same grant before either writes, and both run. -/
def readGrant (s : State) (cmd : Nat) : Option Nat := take s cmd

example :
    let s1 := step (step State.init (.call 1 7)) (.approve 0)   -- held, then approved
    let i1 := (readGrant s1 7).getD 99                           -- caller 1 reads
    let i2 := (readGrant s1 7).getD 99                           -- caller 2 reads
    (spend (spend s1 i1) i2).uses 0 = 2 := by                    -- both write: two runs
  decide

/-- The finding, concretely: held, approved, spent; the same call again is held against the
same approval (no new one), and that approval cannot be approved again. -/
example :
    let s2 := step (step (step State.init (.call 1 7)) (.approve 0)) (.call 1 7)
    let s3 := step s2 (.call 1 7)
    s2.uses 0 = 1 ∧ s3.nAppr = 1 ∧ (step s3 (.approve 0)).nGrants = 1 := by
  decide

end RoundTable.Grants
