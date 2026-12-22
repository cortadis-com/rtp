/-
RTP v2 turns: offers, leases and escalation. A design model written before any code
(cortadis-com/cortadis#238), so that a proof that will not close shows the edge case
before an implementation has it. Nothing here is a v1 rule; see "Future work (v2)" in
`spec.md`.

It builds on the v1 lead structures in `RoundTable/Leads.lean` (decision #226):
- agents are the same `Leads.Agent`;
- a thread's ranked line starts with the agent v1 would choose as the run's first leader
  (`Leads.firstLeader`: the first mentioned agent, else the sender), see `line`;
- `nominate` keeps v1's rule that the lead never goes straight back (`handedBy`, as in
  `Leads.step`'s `nominate`), and adds a hop limit.

One thread, and any number of agents. The thread is in one of four states:
- `offered a n e`: offer number `n` stands for agent `a` until time `e`;
- `owned a e`: `a` accepted, and holds a lease on the thread until `e`;
- `escalated`: every agent passed, so the thread waits for a person;
- `done`: the owner finished it.

Time moves only by `tick`, which also expires a lapsed offer or lease in the same step, as
a conditional write would (`UPDATE ... WHERE ends > now()`). An accept names the offer it
answers (`n`), so an accept that loses the race with an expiry is refused.

This file has the model and the safety half: the invariant, exactly one owner, and the
accept-versus-expiry race. `RoundTable/V2/Progress.lean` has the progress half.
-/
import RoundTable.Leads

namespace RoundTable.V2

open RoundTable.Leads (Agent firstLeader)

/-- How long an offer stands. -/
def OFFER : Nat := 60
/-- How long a lease lasts unless its owner renews it. -/
def LEASE : Nat := 300
/-- Nomination hops per thread (the design notes: at most two). -/
def MAX_HOPS : Nat := 2

theorem offer_pos : 0 < OFFER := by decide
theorem lease_pos : 0 < LEASE := by decide
theorem offer_le_lease : OFFER ≤ LEASE := by decide

inductive Status where
  | offered (a : Agent) (n : Nat) (ends : Nat)
  | owned (a : Agent) (ends : Nat)
  | escalated
  | done
  deriving DecidableEq

structure State where
  status : Status
  /-- The agents still to be offered the thread, best first. -/
  queue : List Agent
  now : Nat
  /-- Offers made so far; the next offer gets this number. -/
  offers : Nat
  /-- Nominations made on this thread. -/
  hops : Nat
  /-- Who handed the thread to its current holder by nomination (v1's `handed_by`). -/
  handedBy : Option Agent
  /-- Ghost: the agents told "you own this thread" whose lease has not ended. -/
  owners : List Agent
  /-- Ghost: the thread's offer budget, its line's length plus `MAX_HOPS`. -/
  total : Nat
  deriving DecidableEq

/-- Offer the thread to the next agent in line, or escalate to a person when nobody is
left. Whoever held it no longer does. -/
def advance (s : State) : State :=
  match s.queue with
  | [] => { s with status := .escalated, owners := [] }
  | a :: q => { s with status := .offered a s.offers (s.now + OFFER), queue := q,
                       offers := s.offers + 1, owners := [] }

/-- A thread's ranked line: the agent v1 makes the first leader goes first. -/
def line (mentions : List Agent) (sender : Agent) (rest : List Agent) : List Agent :=
  firstLeader mentions sender :: rest

def State.start (q : List Agent) : State :=
  { status := .done, queue := q, now := 0, offers := 0, hops := 0, handedBy := none,
    owners := [], total := q.length + MAX_HOPS }

/-- A new thread: the first agent in line is offered it. -/
def State.init (q : List Agent) : State := advance (State.start q)

/-- Who holds the thread (it is offered to them, or they own it), and until when. -/
def holds (s : State) : Option (Agent × Nat) :=
  match s.status with
  | .offered a _ e => some (a, e)
  | .owned a e => some (a, e)
  | _ => none

def holder (s : State) : Option Agent :=
  match s.status with
  | .offered a _ _ => some a
  | .owned a _ => some a
  | _ => none

/-- What the holder can do. -/
inductive Move where
  /-- Accept offer number `n`. -/
  | accept (n : Nat)
  /-- Pass on offer number `n`. -/
  | decline (n : Nat)
  /-- Extend the lease. -/
  | renew
  /-- Give the thread up: it goes to the next agent in line. -/
  | release
  /-- The work is done. -/
  | finish
  /-- Hand the thread to another agent. -/
  | nominate (to : Agent)

inductive Action where
  | agent (a : Agent) (m : Move)
  /-- Time passes; a lapsed offer or lease expires at once. -/
  | tick (k : Nat)

inductive Out where
  | ok
  | refused
  deriving DecidableEq

/-- A move by the holder `a`. -/
def move (s : State) (a : Agent) : Move → State × Out
  | .accept n =>
    match s.status with
    | .offered _ m e =>
      if m = n ∧ s.now < e then
        ({ s with status := .owned a (s.now + LEASE), owners := a :: s.owners }, .ok)
      else (s, .refused)
    | _ => (s, .refused)
  | .decline n =>
    match s.status with
    | .offered _ m _ => if m = n then (advance s, .ok) else (s, .refused)
    | _ => (s, .refused)
  | .renew =>
    match s.status with
    | .owned _ e =>
      if s.now < e then ({ s with status := .owned a (s.now + LEASE) }, .ok) else (s, .refused)
    | _ => (s, .refused)
  | .release =>
    match s.status with
    | .owned _ _ => (advance s, .ok)
    | _ => (s, .refused)
  | .finish =>
    match s.status with
    | .owned _ _ => ({ s with status := .done, owners := [] }, .ok)
    | _ => (s, .refused)
  | .nominate to =>
    match s.status with
    | .owned _ _ =>
      if to ≠ a ∧ s.hops < MAX_HOPS ∧ s.handedBy ≠ some to then
        ({ s with status := .offered to s.offers (s.now + OFFER), offers := s.offers + 1,
                  hops := s.hops + 1, handedBy := some a, owners := [] }, .ok)
      else (s, .refused)
    | _ => (s, .refused)

/-- An offer or lease whose time is up passes on. -/
def expire (s : State) : State :=
  match s.status with
  | .offered _ _ e => if e ≤ s.now then advance s else s
  | .owned _ e => if e ≤ s.now then advance s else s
  | _ => s

/-- One step. Only the holder can move; anyone else is refused. -/
def step (s : State) : Action → State × Out
  | .agent a m => if holder s = some a then move s a m else (s, .refused)
  | .tick k => (expire { s with now := s.now + k }, .ok)

/-! ## Invariant -/

/-- The ghost owners are exactly the owning agent, if any. -/
def OwnersOk (s : State) : Prop :=
  match s.status with
  | .owned a _ => s.owners = [a]
  | _ => s.owners = []

/-- An offer or lease is always in the future, and never more than `OFFER` or `LEASE`
ahead; a standing offer's number was issued. -/
def Live (s : State) : Prop :=
  match s.status with
  | .offered _ n e => n < s.offers ∧ s.now < e ∧ e ≤ s.now + OFFER
  | .owned _ e => s.now < e ∧ e ≤ s.now + LEASE
  | _ => True

/-- Every offer made spends one place in line or one hop. -/
abbrev Bound (s : State) : Prop :=
  s.offers + s.queue.length + (MAX_HOPS - s.hops) = s.total ∧ s.hops ≤ MAX_HOPS

/-- A thread escalates only when nobody is left in line. -/
abbrev EscOk (s : State) : Prop := s.status = .escalated → s.queue = []

abbrev Inv (s : State) : Prop := OwnersOk s ∧ Live s ∧ Bound s ∧ EscOk s

theorem owners_of_owned (s : State) (a : Agent) (e : Nat) (ho : OwnersOk s)
    (hst : s.status = .owned a e) : s.owners = [a] := by
  unfold OwnersOk at ho
  rw [hst] at ho
  exact ho

theorem owners_of_offered (s : State) (a : Agent) (n e : Nat) (ho : OwnersOk s)
    (hst : s.status = .offered a n e) : s.owners = [] := by
  unfold OwnersOk at ho
  rw [hst] at ho
  exact ho

theorem live_of_offered (s : State) (a : Agent) (n e : Nat) (hl : Live s)
    (hst : s.status = .offered a n e) : n < s.offers ∧ s.now < e ∧ e ≤ s.now + OFFER := by
  unfold Live at hl
  rw [hst] at hl
  exact hl

theorem live_of_owned (s : State) (a : Agent) (e : Nat) (hl : Live s)
    (hst : s.status = .owned a e) : s.now < e ∧ e ≤ s.now + LEASE := by
  unfold Live at hl
  rw [hst] at hl
  exact hl

theorem holder_offered (s : State) (a b : Agent) (n e : Nat)
    (hst : s.status = .offered b n e) (hh : holder s = some a) : b = a := by
  unfold holder at hh
  rw [hst] at hh
  exact Option.some.inj hh

theorem holder_owned (s : State) (a b : Agent) (e : Nat)
    (hst : s.status = .owned b e) (hh : holder s = some a) : b = a := by
  unfold holder at hh
  rw [hst] at hh
  exact Option.some.inj hh

theorem advance_inv (s : State) (hb : Bound s) : Inv (advance s) := by
  obtain ⟨hsum, hh⟩ := hb
  cases hq : s.queue with
  | nil =>
    have e : advance s = { s with status := .escalated, owners := [] } := by
      simp [advance, hq]
    rw [e]
    refine ⟨rfl, trivial, ⟨hsum, hh⟩, fun _ => hq⟩
  | cons a q =>
    have e : advance s = { s with status := .offered a s.offers (s.now + OFFER), queue := q,
                                  offers := s.offers + 1, owners := [] } := by
      simp [advance, hq]
    rw [e]
    rw [hq] at hsum
    have hsum' : s.offers + (q.length + 1) + (MAX_HOPS - s.hops) = s.total := hsum
    refine ⟨rfl, ?_, ⟨?_, hh⟩, ?_⟩
    · show s.offers < s.offers + 1 ∧ s.now < s.now + OFFER ∧ s.now + OFFER ≤ s.now + OFFER
      exact ⟨Nat.lt_succ_self _, Nat.lt_add_of_pos_right offer_pos, Nat.le_refl _⟩
    · show s.offers + 1 + q.length + (MAX_HOPS - s.hops) = s.total
      omega
    · intro hx
      cases hx

theorem start_bound (q : List Agent) : Bound (State.start q) := by
  show 0 + q.length + (MAX_HOPS - 0) = q.length + MAX_HOPS ∧ 0 ≤ MAX_HOPS
  exact ⟨by omega, Nat.zero_le _⟩

theorem init_inv (q : List Agent) : Inv (State.init q) := advance_inv _ (start_bound q)

theorem move_inv (s : State) (a : Agent) (m : Move) (h : Inv s) (hh : holder s = some a) :
    Inv (move s a m).1 := by
  obtain ⟨ho, hl, hb, he⟩ := h
  cases m with
  | accept n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n ∧ s.now < e
      · have eq : (move s a (.accept n)).1 =
            { s with status := .owned a (s.now + LEASE), owners := a :: s.owners } := by
          simp only [move, hst, if_pos hc]
        rw [eq]
        have h0 := owners_of_offered s b k e ho hst
        refine ⟨?_, ?_, hb, ?_⟩
        · show a :: s.owners = [a]
          rw [h0]
        · show s.now < s.now + LEASE ∧ s.now + LEASE ≤ s.now + LEASE
          exact ⟨Nat.lt_add_of_pos_right lease_pos, Nat.le_refl _⟩
        · intro hx
          cases hx
      · have eq : (move s a (.accept n)).1 = s := by simp only [move, hst, if_neg hc]
        rw [eq]
        exact ⟨ho, hl, hb, he⟩
    | owned b e =>
      have eq : (move s a (.accept n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | escalated =>
      have eq : (move s a (.accept n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | done =>
      have eq : (move s a (.accept n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
  | decline n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n
      · have eq : (move s a (.decline n)).1 = advance s := by simp only [move, hst, if_pos hc]
        rw [eq]
        exact advance_inv s hb
      · have eq : (move s a (.decline n)).1 = s := by simp only [move, hst, if_neg hc]
        rw [eq]; exact ⟨ho, hl, hb, he⟩
    | owned b e =>
      have eq : (move s a (.decline n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | escalated =>
      have eq : (move s a (.decline n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | done =>
      have eq : (move s a (.decline n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
  | renew =>
    cases hst : s.status with
    | owned b e =>
      have hba := holder_owned s a b e hst hh
      by_cases hc : s.now < e
      · have eq : (move s a .renew).1 = { s with status := .owned a (s.now + LEASE) } := by
          simp only [move, hst, if_pos hc]
        rw [eq]
        have h0 := owners_of_owned s b e ho hst
        refine ⟨?_, ?_, hb, ?_⟩
        · show s.owners = [a]
          rw [h0, hba]
        · show s.now < s.now + LEASE ∧ s.now + LEASE ≤ s.now + LEASE
          exact ⟨Nat.lt_add_of_pos_right lease_pos, Nat.le_refl _⟩
        · intro hx
          cases hx
      · have eq : (move s a .renew).1 = s := by simp only [move, hst, if_neg hc]
        rw [eq]; exact ⟨ho, hl, hb, he⟩
    | offered b k e =>
      have eq : (move s a .renew).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | escalated =>
      have eq : (move s a .renew).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | done =>
      have eq : (move s a .renew).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
  | release =>
    cases hst : s.status with
    | owned b e =>
      have eq : (move s a .release).1 = advance s := by simp [move, hst]
      rw [eq]
      exact advance_inv s hb
    | offered b k e =>
      have eq : (move s a .release).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | escalated =>
      have eq : (move s a .release).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | done =>
      have eq : (move s a .release).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
  | finish =>
    cases hst : s.status with
    | owned b e =>
      have eq : (move s a .finish).1 = { s with status := .done, owners := [] } := by
        simp [move, hst]
      rw [eq]
      refine ⟨rfl, trivial, hb, ?_⟩
      intro hx
      cases hx
    | offered b k e =>
      have eq : (move s a .finish).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | escalated =>
      have eq : (move s a .finish).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | done =>
      have eq : (move s a .finish).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
  | nominate to =>
    cases hst : s.status with
    | owned b e =>
      by_cases hc : to ≠ a ∧ s.hops < MAX_HOPS ∧ s.handedBy ≠ some to
      · have eq : (move s a (.nominate to)).1 =
            { s with status := .offered to s.offers (s.now + OFFER), offers := s.offers + 1,
                     hops := s.hops + 1, handedBy := some a, owners := [] } := by
          simp only [move, hst, if_pos hc]
        rw [eq]
        obtain ⟨hsum, _⟩ := hb
        have hlt := hc.2.1
        refine ⟨rfl, ?_, ⟨?_, ?_⟩, ?_⟩
        · show s.offers < s.offers + 1 ∧ s.now < s.now + OFFER ∧ s.now + OFFER ≤ s.now + OFFER
          exact ⟨Nat.lt_succ_self _, Nat.lt_add_of_pos_right offer_pos, Nat.le_refl _⟩
        · show s.offers + 1 + s.queue.length + (MAX_HOPS - (s.hops + 1)) = s.total
          omega
        · show s.hops + 1 ≤ MAX_HOPS
          omega
        · intro hx
          cases hx
      · have eq : (move s a (.nominate to)).1 = s := by
          simp only [move, hst, if_neg hc]
        rw [eq]; exact ⟨ho, hl, hb, he⟩
    | offered b k e =>
      have eq : (move s a (.nominate to)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | escalated =>
      have eq : (move s a (.nominate to)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩
    | done =>
      have eq : (move s a (.nominate to)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he⟩

theorem tick_inv (s : State) (k : Nat) (h : Inv s) : Inv (step s (.tick k)).1 := by
  obtain ⟨ho, hl, hb, he⟩ := h
  have hb' : Bound { s with now := s.now + k } := hb
  have ho' : OwnersOk { s with now := s.now + k } := ho
  have he' : EscOk { s with now := s.now + k } := he
  cases hst : s.status with
  | offered b n e =>
    obtain ⟨h1, h2, h3⟩ := live_of_offered s b n e hl hst
    by_cases hc : e ≤ s.now + k
    · have eq : (step s (.tick k)).1 = advance { s with now := s.now + k } := by
        simp only [step, expire, hst, if_pos hc]
      rw [eq]
      exact advance_inv _ hb'
    · have eq : (step s (.tick k)).1 = { s with now := s.now + k } := by
        simp only [step, expire, hst, if_neg hc]
      rw [eq]
      refine ⟨ho', ?_, hb', he'⟩
      unfold Live
      rw [hst]
      show n < s.offers ∧ s.now + k < e ∧ e ≤ s.now + k + OFFER
      exact ⟨h1, by omega, by omega⟩
  | owned b e =>
    obtain ⟨h2, h3⟩ := live_of_owned s b e hl hst
    by_cases hc : e ≤ s.now + k
    · have eq : (step s (.tick k)).1 = advance { s with now := s.now + k } := by
        simp only [step, expire, hst, if_pos hc]
      rw [eq]
      exact advance_inv _ hb'
    · have eq : (step s (.tick k)).1 = { s with now := s.now + k } := by
        simp only [step, expire, hst, if_neg hc]
      rw [eq]
      refine ⟨ho', ?_, hb', he'⟩
      unfold Live
      rw [hst]
      show s.now + k < e ∧ e ≤ s.now + k + LEASE
      exact ⟨by omega, by omega⟩
  | escalated =>
    have eq : (step s (.tick k)).1 = { s with now := s.now + k } := by
      simp [step, expire, hst]
    rw [eq]
    refine ⟨ho', ?_, hb', he'⟩
    unfold Live
    rw [hst]
    exact trivial
  | done =>
    have eq : (step s (.tick k)).1 = { s with now := s.now + k } := by
      simp [step, expire, hst]
    rw [eq]
    refine ⟨ho', ?_, hb', he'⟩
    unfold Live
    rw [hst]
    exact trivial

/-- Every step keeps the invariant. -/
theorem step_preserves (s : State) (act : Action) (h : Inv s) : Inv (step s act).1 := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · have eq : (step s (.agent a m)).1 = (move s a m).1 := by simp only [step, if_pos hh]
      rw [eq]
      exact move_inv s a m h hh
    · have eq : (step s (.agent a m)).1 = s := by simp only [step, if_neg hh]
      rw [eq]
      exact h
  | tick k => exact tick_inv s k h

inductive Reachable (q : List Agent) : State → Prop
  | init : Reachable q (State.init q)
  | step (s : State) (act : Action) : Reachable q s → Reachable q (step s act).1

theorem reachable_inv (q : List Agent) (s : State) (h : Reachable q s) : Inv s := by
  induction h with
  | init => exact init_inv q
  | step s act _ ih => exact step_preserves s act ih

/-! ## Exactly one owner -/

/-- An owned thread has exactly one owner: the ghost list of agents told "you own it" is
that one agent, however the steps interleave. -/
theorem exactly_one_owner (q : List Agent) (s : State) (h : Reachable q s) (a : Agent)
    (e : Nat) (hst : s.status = .owned a e) : s.owners = [a] :=
  owners_of_owned s a e (reachable_inv q s h).1 hst

/-- No two agents ever both own the thread. -/
theorem owner_unique (q : List Agent) (s : State) (h : Reachable q s) (a b : Agent)
    (ha : a ∈ s.owners) (hb : b ∈ s.owners) : a = b := by
  have ho := (reachable_inv q s h).1
  cases hst : s.status with
  | owned x e =>
    rw [owners_of_owned s x e ho hst] at ha hb
    rw [List.mem_singleton] at ha hb
    rw [ha, hb]
  | offered x n e =>
    rw [owners_of_offered s x n e ho hst] at ha
    cases ha
  | escalated =>
    have h0 : s.owners = [] := by unfold OwnersOk at ho; rw [hst] at ho; exact ho
    rw [h0] at ha
    cases ha
  | done =>
    have h0 : s.owners = [] := by unfold OwnersOk at ho; rw [hst] at ho; exact ho
    rw [h0] at ha
    cases ha

theorem owners_le_one (q : List Agent) (s : State) (h : Reachable q s) :
    s.owners.length ≤ 1 := by
  have ho := (reachable_inv q s h).1
  cases hst : s.status with
  | owned x e =>
    rw [owners_of_owned s x e ho hst]
    exact Nat.le_refl _
  | offered x n e =>
    rw [owners_of_offered s x n e ho hst]
    exact Nat.zero_le _
  | escalated =>
    have h0 : s.owners = [] := by unfold OwnersOk at ho; rw [hst] at ho; exact ho
    rw [h0]
    exact Nat.zero_le _
  | done =>
    have h0 : s.owners = [] := by unfold OwnersOk at ho; rw [hst] at ho; exact ho
    rw [h0]
    exact Nat.zero_le _

/-- An accept races the offer's expiry. If the expiry lands first, the late accept is
refused: the thread has moved on to a new offer (with a new number) or to a person. If the
accept lands first, its agent owns the thread alone. Either way there is at most one owner
afterwards. -/
theorem accept_races_expiry (q : List Agent) (s : State) (hr : Reachable q s) (a : Agent)
    (n e k : Nat) (hst : s.status = .offered a n e) (hk : e ≤ s.now + k) :
    (step (step s (.tick k)).1 (.agent a (.accept n))).2 = .refused ∧
    (step s (.agent a (.accept n))).2 = .ok ∧
    (step s (.agent a (.accept n))).1.owners = [a] ∧
    (step (step s (.tick k)).1 (.agent a (.accept n))).1.owners.length ≤ 1 ∧
    (step (step s (.agent a (.accept n))).1 (.tick k)).1.owners.length ≤ 1 := by
  have hi := reachable_inv q s hr
  obtain ⟨hn, hlt, _⟩ := live_of_offered s a n e hi.2.1 hst
  have h0 := owners_of_offered s a n e hi.1 hst
  have hh : holder s = some a := by simp [holder, hst]
  have e1 : (step s (.tick k)).1 = advance { s with now := s.now + k } := by
    simp [step, expire, hst, hk]
  refine ⟨?_, ?_, ?_, owners_le_one q _ (.step _ _ (.step _ _ hr)),
    owners_le_one q _ (.step _ _ (.step _ _ hr))⟩
  · rw [e1]
    cases hq : s.queue with
    | nil =>
      simp [step, advance, hq, holder]
    | cons x rest =>
      have hne : s.offers ≠ n := by omega
      by_cases hxa : x = a
      · simp [step, advance, hq, holder, hxa, move, hne]
      · simp [step, advance, hq, holder, hxa]
  · simp [step, hh, move, hst, hlt]
  · simp [step, hh, move, hst, hlt, h0]

/-! ## Teeth -/

/-- An accept done as a read and then a write, without the conditional write: it checks the
offer in a stale snapshot `seen` and writes into the current state `s`. -/
def acceptStale (seen s : State) (a : Agent) (n : Nat) : State :=
  match seen.status with
  | .offered b m e =>
    if b = a ∧ m = n ∧ seen.now < e then
      { s with status := .owned a (s.now + LEASE), owners := a :: s.owners }
    else s
  | _ => s

/-- The race the conditional write prevents. Agent 1 is offered the thread and reads the
offer; the offer expires and passes to agent 2, who accepts; then agent 1's stale write
lands. Two agents have been told they own the thread. -/
example :
    let s0 := State.init [1, 2]
    let s1 := (step s0 (.tick OFFER)).1
    let s2 := (step s1 (.agent 2 (.accept 1))).1
    s2.owners = [2] ∧ (acceptStale s0 s2 1 0).owners = [1, 2] := by
  decide

end RoundTable.V2
