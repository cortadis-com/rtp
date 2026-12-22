/-
RTP v2 turns, the progress half: offers cannot cycle forever, a thread nobody takes goes
to a person, and a crashed holder cannot block a thread. The model is in
`RoundTable/V2/Turns.lean`.
-/
import RoundTable.V2.Turns

namespace RoundTable.V2

open RoundTable.Leads (Agent firstLeader)

/-! ## Offers cannot cycle forever -/

/-- What is left to offer: places in line plus nomination hops. -/
def measure (s : State) : Nat := s.queue.length + (MAX_HOPS - s.hops)

theorem advance_total (s : State) : (advance s).total = s.total := by
  unfold advance
  split <;> rfl

theorem advance_offers (s : State) : s.offers ≤ (advance s).offers := by
  unfold advance
  split
  · exact Nat.le_refl _
  · exact Nat.le_succ _

theorem advance_now (s : State) : (advance s).now = s.now := by
  unfold advance
  split <;> rfl

theorem move_total (s : State) (a : Agent) (m : Move) : (move s a m).1.total = s.total := by
  cases m <;> simp only [move] <;> split <;> (try split) <;> simp [advance_total]

theorem move_offers (s : State) (a : Agent) (m : Move) : s.offers ≤ (move s a m).1.offers := by
  cases m <;> simp only [move] <;> split <;> (try split) <;>
    simp [advance_offers, Nat.le_succ]

theorem move_now (s : State) (a : Agent) (m : Move) : (move s a m).1.now = s.now := by
  cases m <;> simp only [move] <;> split <;> (try split) <;> simp [advance_now]

theorem expire_total (s : State) : (expire s).total = s.total := by
  unfold expire
  split <;> (try split) <;> simp [advance_total]

theorem expire_offers (s : State) : s.offers ≤ (expire s).offers := by
  unfold expire
  split <;> (try split) <;> simp [advance_offers]

theorem expire_now (s : State) : (expire s).now = s.now := by
  unfold expire
  split <;> (try split) <;> simp [advance_now]

theorem step_total (s : State) (act : Action) : (step s act).1.total = s.total := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · simp only [step, if_pos hh]; exact move_total s a m
    · simp only [step, if_neg hh]
  | tick k =>
    show (expire { s with now := s.now + k }).total = s.total
    rw [expire_total]

theorem step_offers (s : State) (act : Action) : s.offers ≤ (step s act).1.offers := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · simp only [step, if_pos hh]; exact move_offers s a m
    · simp only [step, if_neg hh]; exact Nat.le_refl _
  | tick k =>
    show s.offers ≤ (expire { s with now := s.now + k }).offers
    exact expire_offers { s with now := s.now + k }

theorem step_now (s : State) (act : Action) : s.now ≤ (step s act).1.now := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · simp only [step, if_pos hh]; rw [move_now]; exact Nat.le_refl _
    · simp only [step, if_neg hh]; exact Nat.le_refl _
  | tick k =>
    show s.now ≤ (expire { s with now := s.now + k }).now
    rw [expire_now]
    exact Nat.le_add_right _ _

theorem reachable_total (q : List Agent) (s : State) (h : Reachable q s) :
    s.total = q.length + MAX_HOPS := by
  induction h with
  | init =>
    show (advance (State.start q)).total = q.length + MAX_HOPS
    rw [advance_total]
    rfl
  | step s act _ ih => rw [step_total, ih]

/-- A bound on offers: a thread with a line of `q` agents makes at most
`q.length + MAX_HOPS` offers, whatever happens. -/
theorem offers_bounded (q : List Agent) (s : State) (h : Reachable q s) :
    s.offers ≤ q.length + MAX_HOPS := by
  have hb := (reachable_inv q s h).2.2.1
  rw [← reachable_total q s h]
  obtain ⟨hsum, _⟩ := hb
  omega

/-- No step raises the measure, and every step that makes an offer lowers it: offers
cannot cycle forever. -/
theorem measure_decreases (q : List Agent) (s : State) (h : Reachable q s) (act : Action) :
    measure (step s act).1 ≤ measure s ∧
      (s.offers < (step s act).1.offers → measure (step s act).1 < measure s) := by
  have hb := (reachable_inv q s h).2.2.1
  have hb' := (reachable_inv q _ (.step s act h)).2.2.1
  have ht := step_total s act
  have ho := step_offers s act
  obtain ⟨hsum, _⟩ := hb
  obtain ⟨hsum', _⟩ := hb'
  unfold measure
  constructor
  · omega
  · intro _
    omega

/-! ## Escalation to a person -/

/-- The holder of a standing offer passes: it declines (`true`), or says nothing until the
offer runs out (`false`). -/
def pass (declines : Bool) (s : State) : State :=
  match s.status with
  | .offered a n e =>
    if declines then (step s (.agent a (.decline n))).1
    else (step s (.tick (e - s.now))).1
  | _ => s

theorem pass_advances (declines : Bool) (s : State) (a : Agent) (n e : Nat)
    (hst : s.status = .offered a n e) :
    ∃ t : State, t.queue = s.queue ∧ pass declines s = advance t := by
  have hh : holder s = some a := by simp [holder, hst]
  cases declines with
  | true =>
    refine ⟨s, rfl, ?_⟩
    simp [pass, hst, step, hh, move]
  | false =>
    refine ⟨{ s with now := s.now + (e - s.now) }, rfl, ?_⟩
    have hle : e ≤ s.now + (e - s.now) := by omega
    simp [pass, hst, step, expire, hle]

/-- When every agent in line declines or lets its offer run out, in any mix, the thread
escalates to a person. -/
theorem escalates_when_all_pass :
    ∀ (passes : List Bool) (s : State), (∃ a n e, s.status = .offered a n e) →
      passes.length = s.queue.length + 1 →
      (passes.foldl (fun t d => pass d t) s).status = .escalated := by
  intro passes
  induction passes with
  | nil =>
    intro s _ hl
    simp at hl
  | cons d rest ih =>
    intro s ⟨a, n, e, hst⟩ hl
    obtain ⟨t, htq, hp⟩ := pass_advances d s a n e hst
    show (rest.foldl (fun t d => pass d t) (pass d s)).status = .escalated
    rw [hp]
    cases hq : t.queue with
    | nil =>
      have hr : rest = [] := by
        rw [htq] at hq
        rw [hq] at hl
        simp at hl
        exact List.eq_nil_of_length_eq_zero hl
      rw [hr]
      simp [advance, hq]
    | cons x q =>
      apply ih
      · exact ⟨x, t.offers, t.now + OFFER, by simp [advance, hq]⟩
      · rw [htq] at hq
        rw [hq] at hl
        simp [advance, hq] at hl ⊢
        rw [← htq, hq] at *
        simp at hl
        omega

/-- The first offer goes to the agent v1 would make the run's first leader. -/
theorem first_offer_to_v1_leader (mentions : List Agent) (sender : Agent) (rest : List Agent) :
    (State.init (line mentions sender rest)).status =
      .offered (firstLeader mentions sender) 0 (0 + OFFER) := rfl

/-! ## A crashed holder cannot block a thread -/

/-- An action that is not a move by `a`. -/
def Quiet (a : Agent) (act : Action) : Prop := ∀ m, act ≠ .agent a m

def run : State → List Action → State
  | s, [] => s
  | s, act :: rest => run (step s act).1 rest

/-- While `a` holds the thread until `e` and the clock is short of `e`, or else the clock is
past `e` and every hold ends after `e`. -/
def Released (a : Agent) (e : Nat) (s : State) : Prop :=
  (holds s = some (a, e) ∧ s.now < e) ∨ (e ≤ s.now ∧ ∀ x f, holds s = some (x, f) → e < f)

theorem holds_holder (s : State) (a : Agent) (e : Nat) (h : holds s = some (a, e)) :
    holder s = some a := by
  cases hst : s.status with
  | offered x n f =>
    simp [holds, hst] at h
    simp [holder, hst, h.1]
  | owned x f =>
    simp [holds, hst] at h
    simp [holder, hst, h.1]
  | escalated => simp [holds, hst] at h
  | done => simp [holds, hst] at h

theorem advance_holds (s : State) (x : Agent) (f : Nat) (h : holds (advance s) = some (x, f)) :
    s.now < f := by
  cases hq : s.queue with
  | nil => simp [advance, hq, holds] at h
  | cons y q =>
    simp [advance, hq, holds] at h
    rw [← h.2]
    exact Nat.lt_add_of_pos_right offer_pos

/-- A move makes no new hold that ends by now: any hold after it was there before, or ends
in the future. -/
theorem move_fresh (s : State) (a : Agent) (m : Move) (x : Agent) (f : Nat)
    (h : holds (move s a m).1 = some (x, f)) : holds s = some (x, f) ∨ s.now < f := by
  cases m with
  | accept n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n ∧ s.now < e
      · simp only [move, hst, if_pos hc] at h
        simp [holds] at h
        rw [← h.2]
        exact Or.inr (Nat.lt_add_of_pos_right lease_pos)
      · simp only [move, hst, if_neg hc] at h
        exact Or.inl h
    | owned b e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h
  | decline n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n
      · simp only [move, hst, if_pos hc] at h
        exact Or.inr (advance_holds s x f h)
      · simp only [move, hst, if_neg hc] at h
        exact Or.inl h
    | owned b e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h
  | renew =>
    cases hst : s.status with
    | owned b e =>
      by_cases hc : s.now < e
      · simp only [move, hst, if_pos hc] at h
        simp [holds] at h
        rw [← h.2]
        exact Or.inr (Nat.lt_add_of_pos_right lease_pos)
      · simp only [move, hst, if_neg hc] at h
        exact Or.inl h
    | offered b k e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h
  | release =>
    cases hst : s.status with
    | owned b e =>
      simp only [move, hst] at h
      exact Or.inr (advance_holds s x f h)
    | offered b k e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h
  | finish =>
    cases hst : s.status with
    | owned b e =>
      simp only [move, hst] at h
      simp [holds] at h
    | offered b k e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h
  | nominate to =>
    cases hst : s.status with
    | owned b e =>
      by_cases hc : to ≠ a ∧ s.hops < MAX_HOPS ∧ s.handedBy ≠ some to
      · simp only [move, hst, if_pos hc] at h
        simp [holds] at h
        rw [← h.2]
        exact Or.inr (Nat.lt_add_of_pos_right offer_pos)
      · simp only [move, hst, if_neg hc] at h
        exact Or.inl h
    | offered b k e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h

theorem tick_fresh (s : State) (k : Nat) (x : Agent) (f : Nat)
    (h : holds (step s (.tick k)).1 = some (x, f)) :
    holds s = some (x, f) ∨ s.now + k < f := by
  have ht : (step s (.tick k)).1 = expire { s with now := s.now + k } := rfl
  rw [ht] at h
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : e ≤ s.now + k
    · simp only [expire, hst, if_pos hc] at h
      exact Or.inr (advance_holds _ x f h)
    · simp only [expire, hst, if_neg hc] at h
      left
      simp only [holds, hst] at h ⊢
      exact h
  | owned b e =>
    by_cases hc : e ≤ s.now + k
    · simp only [expire, hst, if_pos hc] at h
      exact Or.inr (advance_holds _ x f h)
    · simp only [expire, hst, if_neg hc] at h
      left
      simp only [holds, hst] at h ⊢
      exact h
  | escalated =>
    simp only [expire, hst] at h
    simp [holds, hst] at h
  | done =>
    simp only [expire, hst] at h
    simp [holds, hst] at h

theorem tick_keeps (s : State) (k : Nat) (a : Agent) (e : Nat) (hh : holds s = some (a, e))
    (hk : s.now + k < e) : holds (step s (.tick k)).1 = some (a, e) := by
  have ht : (step s (.tick k)).1 = expire { s with now := s.now + k } := rfl
  rw [ht]
  have hn : ¬ e ≤ s.now + k := Nat.not_le.mpr hk
  cases hst : s.status with
  | offered b n f =>
    simp [holds, hst] at hh
    rw [← hh.2] at hn
    simp only [expire, hst, if_neg hn]
    simp only [holds, hst]
    rw [hh.1, hh.2]
  | owned b f =>
    simp [holds, hst] at hh
    rw [← hh.2] at hn
    simp only [expire, hst, if_neg hn]
    simp only [holds, hst]
    rw [hh.1, hh.2]
  | escalated => simp [holds, hst] at hh
  | done => simp [holds, hst] at hh

theorem tick_expires (s : State) (k : Nat) (a : Agent) (e : Nat) (hh : holds s = some (a, e))
    (hk : e ≤ s.now + k) (x : Agent) (f : Nat) (h : holds (step s (.tick k)).1 = some (x, f)) :
    s.now + k < f := by
  have ht : (step s (.tick k)).1 = expire { s with now := s.now + k } := rfl
  rw [ht] at h
  cases hst : s.status with
  | offered b n g =>
    simp [holds, hst] at hh
    rw [← hh.2] at hk
    simp only [expire, hst, if_pos hk] at h
    exact advance_holds _ x f h
  | owned b g =>
    simp [holds, hst] at hh
    rw [← hh.2] at hk
    simp only [expire, hst, if_pos hk] at h
    exact advance_holds _ x f h
  | escalated => simp [holds, hst] at hh
  | done => simp [holds, hst] at hh

theorem released_step (a : Agent) (e : Nat) (s : State) (act : Action)
    (hr : Released a e s) (hq : Quiet a act) : Released a e (step s act).1 := by
  rcases hr with ⟨hh, hlt⟩ | ⟨hle, hall⟩
  · cases act with
    | agent x m =>
      have hxa : x ≠ a := fun hx => hq m (by rw [hx])
      have hho := holds_holder s a e hh
      have hn : ¬ holder s = some x := by
        rw [hho]
        intro hx
        exact hxa (Option.some.inj hx).symm
      have eq : (step s (.agent x m)).1 = s := by simp only [step, if_neg hn]
      rw [eq]
      exact Or.inl ⟨hh, hlt⟩
    | tick k =>
      by_cases hk : s.now + k < e
      · left
        refine ⟨tick_keeps s k a e hh hk, ?_⟩
        show (expire { s with now := s.now + k }).now < e
        rw [expire_now]
        exact hk
      · right
        have hk' : e ≤ s.now + k := Nat.le_of_not_lt hk
        have hn : (step s (.tick k)).1.now = s.now + k := by
          show (expire { s with now := s.now + k }).now = s.now + k
          rw [expire_now]
        refine ⟨by rw [hn]; exact hk', ?_⟩
        intro x f hf
        have := tick_expires s k a e hh hk' x f hf
        omega
  · right
    refine ⟨Nat.le_trans hle (step_now s act), ?_⟩
    intro x f hf
    cases act with
    | agent y m =>
      by_cases hh : holder s = some y
      · have eq : (step s (.agent y m)).1 = (move s y m).1 := by simp only [step, if_pos hh]
        rw [eq] at hf
        rcases move_fresh s y m x f hf with h1 | h1
        · exact hall x f h1
        · omega
      · have eq : (step s (.agent y m)).1 = s := by simp only [step, if_neg hh]
        rw [eq] at hf
        exact hall x f hf
    | tick k =>
      rcases tick_fresh s k x f hf with h1 | h1
      · exact hall x f h1
      · omega

theorem released_run (a : Agent) (e : Nat) :
    ∀ (acts : List Action) (s : State), Released a e s → (∀ act ∈ acts, Quiet a act) →
      Released a e (run s acts) := by
  intro acts
  induction acts with
  | nil => intro s hr _; exact hr
  | cons act rest ih =>
    intro s hr hq
    exact ih (step s act).1 (released_step a e s act hr (hq act (List.mem_cons_self _ _)))
      (fun x hx => hq x (List.mem_cons_of_mem _ hx))

/-- A lease always expires. Whoever holds a thread (offered or owned) holds it for at most
`LEASE` more ticks unless it acts, and if it crashes, so that nothing it does reaches the
server again, then once the clock passes the end of its hold it no longer holds the thread,
whatever anyone else does. -/
theorem crashed_holder_released (q : List Agent) (s : State) (h : Reachable q s) (a : Agent)
    (e : Nat) (hh : holds s = some (a, e)) (acts : List Action)
    (hquiet : ∀ act ∈ acts, Quiet a act) (htime : e ≤ (run s acts).now) :
    e ≤ s.now + LEASE ∧ holds (run s acts) ≠ some (a, e) := by
  have hl := (reachable_inv q s h).2.1
  have hlive : s.now < e ∧ e ≤ s.now + LEASE := by
    cases hst : s.status with
    | offered b n f =>
      simp [holds, hst] at hh
      have := live_of_offered s b n f hl hst
      rw [← hh.2]
      exact ⟨this.2.1, Nat.le_trans this.2.2 (Nat.add_le_add_left offer_le_lease _)⟩
    | owned b f =>
      simp [holds, hst] at hh
      have := live_of_owned s b f hl hst
      rw [← hh.2]
      exact this
    | escalated => simp [holds, hst] at hh
    | done => simp [holds, hst] at hh
  refine ⟨hlive.2, ?_⟩
  rcases released_run a e acts s (Or.inl ⟨hh, hlive.1⟩) hquiet with ⟨_, hlt⟩ | ⟨_, hall⟩
  · omega
  · intro hx
    have := hall a e hx
    omega

/-! ## Teeth -/

/-- Without the hop limit, nominations go round forever: v1's rule alone (not straight
back) lets 1 hand to 2, 2 to 3 and 3 back to 1. With the limit, the third hop is refused. -/
example :
    let s0 := State.init [1]
    let s1 := (step s0 (.agent 1 (.accept 0))).1
    let s2 := (step s1 (.agent 1 (.nominate 2))).1
    let s3 := (step s2 (.agent 2 (.accept 1))).1
    let s4 := (step s3 (.agent 2 (.nominate 3))).1
    let s5 := (step s4 (.agent 3 (.accept 2))).1
    s5.handedBy = some 2 ∧ (step s5 (.agent 3 (.nominate 1))).2 = .refused := by
  decide

/-- Without expiry, a crashed holder blocks the thread for good: here time passes and the
offer to agent 1 never moves on. -/
def tickNoExpire (s : State) (k : Nat) : State := { s with now := s.now + k }

example : holds (tickNoExpire (State.init [1, 2]) 1000) = some (1, OFFER) := by
  decide

end RoundTable.V2
