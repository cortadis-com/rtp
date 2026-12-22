/-
RTP v2 turns, the progress half: offers cannot cycle forever, a thread nobody takes goes
to a person, and a crashed holder cannot block a thread. The model is in
`RoundTable/V2/Turns.lean`. Every theorem holds for any `Timing`.
-/
import RoundTable.V2.Turns

namespace RoundTable.V2

open RoundTable.Leads (Agent firstLeader)

/-! ## Offers cannot cycle forever -/

/-- What is left to offer: places in line plus nomination hops. -/
def measure (s : State) : Nat := s.queue.length + (MAX_HOPS - s.hops)

theorem advance_total (t : Timing) (s : State) : (advance t s).total = s.total := by
  unfold advance
  split <;> rfl

theorem advance_offers (t : Timing) (s : State) : s.offers ≤ (advance t s).offers := by
  unfold advance
  split
  · exact Nat.le_refl _
  · exact Nat.le_succ _

theorem advance_now (t : Timing) (s : State) : (advance t s).now = s.now := by
  unfold advance
  split <;> rfl

theorem move_total (t : Timing) (s : State) (a : Agent) (m : Move) :
    (move t s a m).1.total = s.total := by
  cases m <;> simp only [move] <;> split <;> (try split) <;> simp [advance_total]

theorem move_offers (t : Timing) (s : State) (a : Agent) (m : Move) :
    s.offers ≤ (move t s a m).1.offers := by
  cases m <;> simp only [move] <;> split <;> (try split) <;>
    simp [advance_offers, Nat.le_succ]

theorem move_now (t : Timing) (s : State) (a : Agent) (m : Move) :
    (move t s a m).1.now = s.now := by
  cases m <;> simp only [move] <;> split <;> (try split) <;> simp [advance_now]

theorem send_total (t : Timing) (s : State) (a : Agent) (asked : Bool) :
    (send t s a asked).1.total = s.total := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : b = a ∧ s.now < e
    · simp [send, hst, hc, move_total]
    · simp [send, hst, hc]
      split <;> rfl
  | owned b e =>
    by_cases hc : b = a ∧ s.now < e
    · simp [send, hst, hc, move_total]
    · simp [send, hst, hc]
      split <;> rfl
  | escalated =>
    simp [send, hst]
    split <;> rfl
  | done =>
    simp [send, hst]
    split <;> rfl

theorem send_offers (t : Timing) (s : State) (a : Agent) (asked : Bool) :
    s.offers ≤ (send t s a asked).1.offers := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : b = a ∧ s.now < e
    · simp [send, hst, hc, move_offers]
    · simp [send, hst, hc]
      split <;> exact Nat.le_refl _
  | owned b e =>
    by_cases hc : b = a ∧ s.now < e
    · simp [send, hst, hc, move_offers]
    · simp [send, hst, hc]
      split <;> exact Nat.le_refl _
  | escalated =>
    simp [send, hst]
    split <;> exact Nat.le_refl _
  | done =>
    simp [send, hst]
    split <;> exact Nat.le_refl _

theorem send_now (t : Timing) (s : State) (a : Agent) (asked : Bool) :
    (send t s a asked).1.now = s.now := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : b = a ∧ s.now < e
    · simp [send, hst, hc, move_now]
    · simp [send, hst, hc]
      split <;> rfl
  | owned b e =>
    by_cases hc : b = a ∧ s.now < e
    · simp [send, hst, hc, move_now]
    · simp [send, hst, hc]
      split <;> rfl
  | escalated =>
    simp [send, hst]
    split <;> rfl
  | done =>
    simp [send, hst]
    split <;> rfl

theorem expire_total (t : Timing) (s : State) : (expire t s).total = s.total := by
  unfold expire
  split <;> (try split) <;> simp [advance_total]

theorem expire_offers (t : Timing) (s : State) : s.offers ≤ (expire t s).offers := by
  unfold expire
  split <;> (try split) <;> simp [advance_offers]

theorem expire_now (t : Timing) (s : State) : (expire t s).now = s.now := by
  unfold expire
  split <;> (try split) <;> simp [advance_now]

theorem step_total (t : Timing) (s : State) (act : Action) : (step t s act).1.total = s.total := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · simp only [step, if_pos hh]; exact move_total t s a m
    · simp only [step, if_neg hh]
  | send a asked =>
    simp only [step]; exact send_total t s a asked
  | tick k =>
    show (expire t { s with now := s.now + k }).total = s.total
    rw [expire_total]

theorem step_offers (t : Timing) (s : State) (act : Action) :
    s.offers ≤ (step t s act).1.offers := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · simp only [step, if_pos hh]; exact move_offers t s a m
    · simp only [step, if_neg hh]; exact Nat.le_refl _
  | send a asked =>
    simp only [step]; exact send_offers t s a asked
  | tick k =>
    show s.offers ≤ (expire t { s with now := s.now + k }).offers
    exact expire_offers t { s with now := s.now + k }

theorem step_now (t : Timing) (s : State) (act : Action) : s.now ≤ (step t s act).1.now := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · simp only [step, if_pos hh]; rw [move_now]; exact Nat.le_refl _
    · simp only [step, if_neg hh]; exact Nat.le_refl _
  | send a asked =>
    simp only [step]; rw [send_now]; exact Nat.le_refl _
  | tick k =>
    show s.now ≤ (expire t { s with now := s.now + k }).now
    rw [expire_now]
    exact Nat.le_add_right _ _

theorem reachable_total (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s) :
    s.total = q.eraseDups.length + MAX_HOPS := by
  induction h with
  | init =>
    show (advance t (State.start q)).total = q.eraseDups.length + MAX_HOPS
    rw [advance_total]
    rfl
  | step s act _ ih => rw [step_total, ih]

/-- A bound on offers: a thread with a line of `q` agents makes at most
`q.length + MAX_HOPS` offers, whatever happens. The stored line is the deduped one, whose
length is at most `q.length`. -/
theorem offers_bounded (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s) :
    s.offers ≤ q.length + MAX_HOPS := by
  have hb := (reachable_inv t q s h).2.2.1
  have ht := reachable_total t q s h
  have hle := eraseDups_length_le q
  obtain ⟨hsum, _⟩ := hb
  omega

theorem advance_measure_le (t : Timing) (s : State) :
    measure (advance t s) ≤ measure s := by
  cases hq : s.queue with
  | nil =>
    simp [advance, measure, hq]
  | cons a rest =>
    simp [advance, measure, hq]

theorem advance_measure_lt (t : Timing) (s : State) (hne : s.queue ≠ []) :
    measure (advance t s) < measure s := by
  cases hq : s.queue with
  | nil => exact (hne hq).elim
  | cons a rest =>
    simp [advance, measure, hq]

theorem advance_offers_queue (t : Timing) (s : State)
    (h : s.offers < (advance t s).offers) : s.queue ≠ [] := by
  cases hq : s.queue with
  | nil => simp [advance, hq] at h
  | cons a rest => exact List.cons_ne_nil _ _

theorem move_measure (t : Timing) (s : State) (a : Agent) (m : Move) :
    measure (move t s a m).1 ≤ measure s ∧
      (s.offers < (move t s a m).1.offers → measure (move t s a m).1 < measure s) := by
  cases m with
  | accept n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n ∧ s.now < e
      · simp [move, hst, hc, measure]
      · simp [move, hst, hc]
    | owned b e => simp [move, hst]
    | escalated => simp [move, hst]
    | done => simp [move, hst]
  | decline n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n
      · have eq : (move t s a (.decline n)).1 = advance t s := by simp [move, hst, hc]
        rw [eq]
        refine ⟨advance_measure_le t s, ?_⟩
        intro hlt
        exact advance_measure_lt t s (advance_offers_queue t s hlt)
      · simp [move, hst, hc]
    | owned b e => simp [move, hst]
    | escalated => simp [move, hst]
    | done => simp [move, hst]
  | renew =>
    cases hst : s.status with
    | owned b e =>
      by_cases hc : s.now < e
      · simp [move, hst, hc, measure]
      · simp [move, hst, hc]
    | offered b k e => simp [move, hst]
    | escalated => simp [move, hst]
    | done => simp [move, hst]
  | release =>
    cases hst : s.status with
    | owned b e =>
      have eq : (move t s a .release).1 = advance t s := by simp [move, hst]
      rw [eq]
      refine ⟨advance_measure_le t s, ?_⟩
      intro hlt
      exact advance_measure_lt t s (advance_offers_queue t s hlt)
    | offered b k e => simp [move, hst]
    | escalated => simp [move, hst]
    | done => simp [move, hst]
  | finish =>
    cases hst : s.status with
    | owned b e => simp [move, hst, measure]
    | offered b k e => simp [move, hst]
    | escalated => simp [move, hst]
    | done => simp [move, hst]
  | nominate to =>
    cases hst : s.status with
    | owned b e =>
      by_cases hc : to ≠ a ∧ s.hops < MAX_HOPS ∧ s.handedBy ≠ some to
      · have eq : (move t s a (.nominate to)).1 =
            { s with status := .offered to s.offers (s.now + t.offer), offers := s.offers + 1,
                     hops := s.hops + 1, handedBy := some a, owners := [],
                     queue := s.queue.erase to } := by
          simp [move, hst, hc]
        rw [eq]
        have hlen : (s.queue.erase to).length ≤ s.queue.length := List.length_erase_le to s.queue
        have hlt := hc.2.1
        unfold measure
        constructor
        · show (s.queue.erase to).length + (MAX_HOPS - (s.hops + 1)) ≤
              s.queue.length + (MAX_HOPS - s.hops)
          omega
        · intro _
          show (s.queue.erase to).length + (MAX_HOPS - (s.hops + 1)) <
              s.queue.length + (MAX_HOPS - s.hops)
          omega
      · simp [move, hst, hc]
    | offered b k e => simp [move, hst]
    | escalated => simp [move, hst]
    | done => simp [move, hst]

theorem send_measure (t : Timing) (s : State) (a : Agent) (asked : Bool) :
    measure (send t s a asked).1 ≤ measure s ∧
      (s.offers < (send t s a asked).1.offers → measure (send t s a asked).1 < measure s) := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : b = a ∧ s.now < e
    · have eq : (send t s a asked).1 = (move t s a (.accept n)).1 := by simp [send, hst, hc]
      rw [eq]
      exact move_measure t s a (.accept n)
    · have eq : (send t s a asked).1 = s := by
        simp [send, hst, hc]
        split <;> rfl
      rw [eq]
      exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩
  | owned b e =>
    by_cases hc : b = a ∧ s.now < e
    · have eq : (send t s a asked).1 = (move t s a .renew).1 := by simp [send, hst, hc]
      rw [eq]
      exact move_measure t s a .renew
    · have eq : (send t s a asked).1 = s := by
        simp [send, hst, hc]
        split <;> rfl
      rw [eq]
      exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩
  | escalated =>
    have eq : (send t s a asked).1 = s := by
      simp [send, hst]
      split <;> rfl
    rw [eq]
    exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩
  | done =>
    have eq : (send t s a asked).1 = s := by
      simp [send, hst]
      split <;> rfl
    rw [eq]
    exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩

theorem tick_measure (t : Timing) (s : State) (k : Nat) :
    measure (step t s (.tick k)).1 ≤ measure s ∧
      (s.offers < (step t s (.tick k)).1.offers →
        measure (step t s (.tick k)).1 < measure s) := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : e ≤ s.now + k
    · have eq : (step t s (.tick k)).1 = advance t { s with now := s.now + k } := by
        simp [step, expire, hst, hc]
      rw [eq]
      have hm : measure { s with now := s.now + k } = measure s := rfl
      refine ⟨?_, ?_⟩
      · exact Nat.le_trans (advance_measure_le t _) (Nat.le_of_eq hm)
      · intro hlt
        have hq : ({ s with now := s.now + k } : State).queue ≠ [] :=
          advance_offers_queue t _ hlt
        have := advance_measure_lt t { s with now := s.now + k } hq
        omega
    · have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
        simp [step, expire, hst, hc]
      rw [eq]
      exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩
  | owned b e =>
    by_cases hc : e ≤ s.now + k
    · have eq : (step t s (.tick k)).1 = advance t { s with now := s.now + k } := by
        simp [step, expire, hst, hc]
      rw [eq]
      have hm : measure { s with now := s.now + k } = measure s := rfl
      refine ⟨?_, ?_⟩
      · exact Nat.le_trans (advance_measure_le t _) (Nat.le_of_eq hm)
      · intro hlt
        have hq : ({ s with now := s.now + k } : State).queue ≠ [] :=
          advance_offers_queue t _ hlt
        have := advance_measure_lt t { s with now := s.now + k } hq
        omega
    · have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
        simp [step, expire, hst, hc]
      rw [eq]
      exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩
  | escalated =>
    have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
      simp [step, expire, hst]
    rw [eq]
    exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩
  | done =>
    have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
      simp [step, expire, hst]
    rw [eq]
    exact ⟨Nat.le_refl _, fun h => (Nat.lt_irrefl _ h).elim⟩

/-- No step raises the measure, and every step that makes an offer lowers it: offers
cannot cycle forever. -/
theorem measure_decreases (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s)
    (act : Action) :
    measure (step t s act).1 ≤ measure s ∧
      (s.offers < (step t s act).1.offers → measure (step t s act).1 < measure s) := by
  have _ := reachable_inv t q s h
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · have eq : (step t s (.agent a m)).1 = (move t s a m).1 := by simp only [step, if_pos hh]
      rw [eq]
      exact move_measure t s a m
    · have eq : (step t s (.agent a m)).1 = s := by simp only [step, if_neg hh]
      rw [eq]
      exact ⟨Nat.le_refl _, fun hlt => (Nat.lt_irrefl _ hlt).elim⟩
  | send a asked =>
    exact send_measure t s a asked
  | tick k =>
    exact tick_measure t s k

/-! ## Escalation to a person -/

/-- The holder of a standing offer passes: it declines (`true`), or says nothing until the
offer runs out (`false`). -/
def pass (t : Timing) (declines : Bool) (s : State) : State :=
  match s.status with
  | .offered a n e =>
    if declines then (step t s (.agent a (.decline n))).1
    else (step t s (.tick (e - s.now))).1
  | _ => s

theorem pass_advances (t : Timing) (declines : Bool) (s : State) (a : Agent) (n e : Nat)
    (hst : s.status = .offered a n e) :
    ∃ u : State, u.queue = s.queue ∧ pass t declines s = advance t u := by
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
theorem escalates_when_all_pass (t : Timing) :
    ∀ (passes : List Bool) (s : State), (∃ a n e, s.status = .offered a n e) →
      passes.length = s.queue.length + 1 →
      (passes.foldl (fun u d => pass t d u) s).status = .escalated := by
  intro passes
  induction passes with
  | nil =>
    intro s _ hl
    simp at hl
  | cons d rest ih =>
    intro s ⟨a, n, e, hst⟩ hl
    obtain ⟨u, htq, hp⟩ := pass_advances t d s a n e hst
    show (rest.foldl (fun u d => pass t d u) (pass t d s)).status = .escalated
    rw [hp]
    cases hq : u.queue with
    | nil =>
      have hr : rest = [] := by
        rw [htq] at hq
        rw [hq] at hl
        simpa using hl
      rw [hr]
      simp [advance, hq]
    | cons x q =>
      apply ih
      · exact ⟨x, u.offers, u.now + t.offer, by simp [advance, hq]⟩
      · have haq : (advance t u).queue = q := by simp [advance, hq]
        rw [haq]
        rw [← htq, hq] at hl
        simp at hl
        omega

/-- The first offer goes to the agent v1 would make the run's first leader. -/
theorem first_offer_to_v1_leader (t : Timing) (mentions : List Agent) (sender : Agent)
    (rest : List Agent) :
    (State.init t (line mentions sender rest)).status =
      .offered (firstLeader mentions sender) 0 (0 + t.offer) := by
  obtain ⟨tail, ht⟩ := eraseDups_cons (firstLeader mentions sender) rest
  simp [State.init, State.start, line, advance, ht]

/-! ## A crashed holder cannot block a thread -/

/-- An action that is not a move or a send by `a`. -/
def Quiet (a : Agent) (act : Action) : Prop :=
  match act with
  | .agent b _ => b ≠ a
  | .send b _ => b ≠ a
  | .tick _ => True

def run (t : Timing) : State → List Action → State
  | s, [] => s
  | s, act :: rest => run t (step t s act).1 rest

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

theorem advance_holds (t : Timing) (s : State) (x : Agent) (f : Nat)
    (h : holds (advance t s) = some (x, f)) : s.now < f := by
  cases hq : s.queue with
  | nil => simp [advance, hq, holds] at h
  | cons y q =>
    simp [advance, hq, holds] at h
    rw [← h.2]
    exact Nat.lt_add_of_pos_right (offer_pos t)

/-- A move makes no new hold that ends by now: any hold after it was there before, or ends
in the future. -/
theorem move_fresh (t : Timing) (s : State) (a : Agent) (m : Move) (x : Agent) (f : Nat)
    (h : holds (move t s a m).1 = some (x, f)) : holds s = some (x, f) ∨ s.now < f := by
  cases m with
  | accept n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n ∧ s.now < e
      · simp only [move, hst, if_pos hc] at h
        simp [holds] at h
        rw [← h.2]
        exact Or.inr (Nat.lt_add_of_pos_right (lease_pos t))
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
        exact Or.inr (advance_holds t s x f h)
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
        exact Or.inr (Nat.lt_add_of_pos_right (lease_pos t))
      · simp only [move, hst, if_neg hc] at h
        exact Or.inl h
    | offered b k e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h
  | release =>
    cases hst : s.status with
    | owned b e =>
      simp only [move, hst] at h
      exact Or.inr (advance_holds t s x f h)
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
        exact Or.inr (Nat.lt_add_of_pos_right (offer_pos t))
      · simp only [move, hst, if_neg hc] at h
        exact Or.inl h
    | offered b k e => simp only [move, hst] at h; exact Or.inl h
    | escalated => simp only [move, hst] at h; exact Or.inl h
    | done => simp only [move, hst] at h; exact Or.inl h

theorem send_fresh (t : Timing) (s : State) (a : Agent) (asked : Bool) (x : Agent) (f : Nat)
    (h : holds (send t s a asked).1 = some (x, f)) : holds s = some (x, f) ∨ s.now < f := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : b = a ∧ s.now < e
    · have eq : (send t s a asked).1 = (move t s a (.accept n)).1 := by
        simp [send, hst, hc]
      rw [eq] at h
      exact move_fresh t s a (.accept n) x f h
    · have eq : (send t s a asked).1 = s := by
        simp [send, hst, hc]
        split <;> rfl
      rw [eq] at h
      exact Or.inl h
  | owned b e =>
    by_cases hc : b = a ∧ s.now < e
    · have eq : (send t s a asked).1 = (move t s a .renew).1 := by
        simp [send, hst, hc]
      rw [eq] at h
      exact move_fresh t s a .renew x f h
    · have eq : (send t s a asked).1 = s := by
        simp [send, hst, hc]
        split <;> rfl
      rw [eq] at h
      exact Or.inl h
  | escalated =>
    have eq : (send t s a asked).1 = s := by
      simp [send, hst]
      split <;> rfl
    rw [eq] at h
    exact Or.inl h
  | done =>
    have eq : (send t s a asked).1 = s := by
      simp [send, hst]
      split <;> rfl
    rw [eq] at h
    exact Or.inl h

theorem tick_fresh (t : Timing) (s : State) (k : Nat) (x : Agent) (f : Nat)
    (h : holds (step t s (.tick k)).1 = some (x, f)) :
    holds s = some (x, f) ∨ s.now + k < f := by
  have ht : (step t s (.tick k)).1 = expire t { s with now := s.now + k } := rfl
  rw [ht] at h
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : e ≤ s.now + k
    · simp only [expire, hst, if_pos hc] at h
      exact Or.inr (advance_holds t _ x f h)
    · simp only [expire, hst, if_neg hc] at h
      left
      simp only [holds, hst] at h ⊢
      exact h
  | owned b e =>
    by_cases hc : e ≤ s.now + k
    · simp only [expire, hst, if_pos hc] at h
      exact Or.inr (advance_holds t _ x f h)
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

theorem tick_keeps (t : Timing) (s : State) (k : Nat) (a : Agent) (e : Nat)
    (hh : holds s = some (a, e)) (hk : s.now + k < e) :
    holds (step t s (.tick k)).1 = some (a, e) := by
  have ht : (step t s (.tick k)).1 = expire t { s with now := s.now + k } := rfl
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

theorem tick_expires (t : Timing) (s : State) (k : Nat) (a : Agent) (e : Nat)
    (hh : holds s = some (a, e)) (hk : e ≤ s.now + k) (x : Agent) (f : Nat)
    (h : holds (step t s (.tick k)).1 = some (x, f)) : s.now + k < f := by
  have ht : (step t s (.tick k)).1 = expire t { s with now := s.now + k } := rfl
  rw [ht] at h
  cases hst : s.status with
  | offered b n g =>
    simp [holds, hst] at hh
    rw [← hh.2] at hk
    simp only [expire, hst, if_pos hk] at h
    exact advance_holds t _ x f h
  | owned b g =>
    simp [holds, hst] at hh
    rw [← hh.2] at hk
    simp only [expire, hst, if_pos hk] at h
    exact advance_holds t _ x f h
  | escalated => simp [holds, hst] at hh
  | done => simp [holds, hst] at hh

/-- A send by anyone other than the holder leaves the thread unchanged. -/
theorem send_other (t : Timing) (s : State) (a x : Agent) (asked : Bool)
    (hh : holder s = some a) (hne : x ≠ a) : (send t s x asked).1 = s := by
  cases hst : s.status with
  | offered b n e =>
    have hba : b = a := holder_offered s a b n e hst hh
    have hbx : ¬ (b = x ∧ s.now < e) := by
      intro hc
      exact hne (hc.1.symm.trans hba)
    simp [send, hst, hbx]
    split <;> rfl
  | owned b e =>
    have hba : b = a := holder_owned s a b e hst hh
    have hbx : ¬ (b = x ∧ s.now < e) := by
      intro hc
      exact hne (hc.1.symm.trans hba)
    simp [send, hst, hbx]
    split <;> rfl
  | escalated =>
    simp [holder, hst] at hh
  | done =>
    simp [holder, hst] at hh

theorem released_step (t : Timing) (a : Agent) (e : Nat) (s : State) (act : Action)
    (hr : Released a e s) (hq : Quiet a act) : Released a e (step t s act).1 := by
  rcases hr with ⟨hh, hlt⟩ | ⟨hle, hall⟩
  · cases act with
    | agent x m =>
      have hxa : x ≠ a := hq
      have hho := holds_holder s a e hh
      have hn : ¬ holder s = some x := by
        rw [hho]
        intro hx
        exact hxa (Option.some.inj hx).symm
      have eq : (step t s (.agent x m)).1 = s := by simp only [step, if_neg hn]
      rw [eq]
      exact Or.inl ⟨hh, hlt⟩
    | send x asked =>
      have hxa : x ≠ a := hq
      have hho := holds_holder s a e hh
      have eq : (step t s (.send x asked)).1 = s := by
        simp only [step]
        exact send_other t s a x asked hho hxa
      rw [eq]
      exact Or.inl ⟨hh, hlt⟩
    | tick k =>
      by_cases hk : s.now + k < e
      · left
        refine ⟨tick_keeps t s k a e hh hk, ?_⟩
        show (expire t { s with now := s.now + k }).now < e
        rw [expire_now]
        exact hk
      · right
        have hk' : e ≤ s.now + k := Nat.le_of_not_lt hk
        have hn : (step t s (.tick k)).1.now = s.now + k := by
          show (expire t { s with now := s.now + k }).now = s.now + k
          rw [expire_now]
        refine ⟨by rw [hn]; exact hk', ?_⟩
        intro x f hf
        have := tick_expires t s k a e hh hk' x f hf
        omega
  · right
    refine ⟨Nat.le_trans hle (step_now t s act), ?_⟩
    intro x f hf
    cases act with
    | agent y m =>
      by_cases hh : holder s = some y
      · have eq : (step t s (.agent y m)).1 = (move t s y m).1 := by simp only [step, if_pos hh]
        rw [eq] at hf
        rcases move_fresh t s y m x f hf with h1 | h1
        · exact hall x f h1
        · omega
      · have eq : (step t s (.agent y m)).1 = s := by simp only [step, if_neg hh]
        rw [eq] at hf
        exact hall x f hf
    | send y asked =>
      have eq : (step t s (.send y asked)).1 = (send t s y asked).1 := rfl
      rw [eq] at hf
      rcases send_fresh t s y asked x f hf with h1 | h1
      · exact hall x f h1
      · omega
    | tick k =>
      rcases tick_fresh t s k x f hf with h1 | h1
      · exact hall x f h1
      · omega

theorem released_run (t : Timing) (a : Agent) (e : Nat) :
    ∀ (acts : List Action) (s : State), Released a e s → (∀ act ∈ acts, Quiet a act) →
      Released a e (run t s acts) := by
  intro acts
  induction acts with
  | nil => intro s hr _; exact hr
  | cons act rest ih =>
    intro s hr hq
    exact ih (step t s act).1 (released_step t a e s act hr (hq act (List.mem_cons_self _ _)))
      (fun x hx => hq x (List.mem_cons_of_mem _ hx))

/-- A lease always expires. Whoever holds a thread (offered or owned) holds it for at most
`t.lease` more ticks unless it acts, and if it crashes, so that nothing it does reaches the
server again, then once the clock passes the end of its hold it no longer holds the thread,
whatever anyone else does. -/
theorem crashed_holder_released (t : Timing) (q : List Agent) (s : State)
    (h : Reachable t q s) (a : Agent) (e : Nat) (hh : holds s = some (a, e))
    (acts : List Action) (hquiet : ∀ act ∈ acts, Quiet a act)
    (htime : e ≤ (run t s acts).now) :
    e ≤ s.now + t.lease ∧ holds (run t s acts) ≠ some (a, e) := by
  have hl := (reachable_inv t q s h).2.1
  have hlive : s.now < e ∧ e ≤ s.now + t.lease := by
    cases hst : s.status with
    | offered b n f =>
      simp [holds, hst] at hh
      have := live_of_offered t s b n f hl hst
      rw [← hh.2]
      exact ⟨this.2.1, Nat.le_trans this.2.2 (Nat.add_le_add_left (offer_le_lease t) _)⟩
    | owned b f =>
      simp [holds, hst] at hh
      have := live_of_owned t s b f hl hst
      rw [← hh.2]
      exact this
    | escalated => simp [holds, hst] at hh
    | done => simp [holds, hst] at hh
  refine ⟨hlive.2, ?_⟩
  rcases released_run t a e acts s (Or.inl ⟨hh, hlive.1⟩) hquiet with ⟨_, hlt⟩ | ⟨_, hall⟩
  · omega
  · intro hx
    have := hall a e hx
    omega

/-! ## Teeth -/

/-- Without the hop limit, nominations go round forever: v1's rule alone (not straight
back) lets 1 hand to 2, 2 to 3 and 3 back to 1. With the limit, the third hop is refused. -/
example :
    let t := Timing.default
    let s0 := State.init t [1]
    let s1 := (step t s0 (.agent 1 (.accept 0))).1
    let s2 := (step t s1 (.agent 1 (.nominate 2))).1
    let s3 := (step t s2 (.agent 2 (.accept 1))).1
    let s4 := (step t s3 (.agent 2 (.nominate 3))).1
    let s5 := (step t s4 (.agent 3 (.accept 2))).1
    s5.handedBy = some 2 ∧ (step t s5 (.agent 3 (.nominate 1))).2 = .refused := by
  decide

/-- Without expiry, a crashed holder blocks the thread for good: here time passes and the
offer to agent 1 never moves on. -/
def tickNoExpire (s : State) (k : Nat) : State := { s with now := s.now + k }

example :
    let t := Timing.default
    holds (tickNoExpire (State.init t [1, 2]) 1000) = some (1, t.offer) := by
  decide

end RoundTable.V2
