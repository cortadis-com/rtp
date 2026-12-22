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

A server picks offer and lease lengths. The spec only fixes floors: `60 <= offer` and
`offer <= lease`. Every theorem holds for any such `Timing`. `Timing.default` is 60 and
300.

Time moves only by `tick`, which also expires a lapsed offer or lease in the same step, as
a conditional write would (`UPDATE ... WHERE ends > now()`). An accept names the offer it
answers (`n`), so an accept that loses the race with an expiry is refused.

A `send` is an agent posting text or a block. If that agent is offered the thread and the
offer stands, the send is an implicit accept of the standing offer. If that agent owns the
thread and the lease stands, the send is an implicit renew. Otherwise an asked send is
allowed and leaves the thread unchanged; an unasked send is refused. `asked` is an input:
it stands for the run's mentions or the owner's latest message mentioning the agent.

The ranked line is stored without duplicates: `State.start` keeps the first occurrence of
each agent. `nominate` takes the target out of the line, so the holder is never still
waiting in the queue.

This file has the model and the safety half: the invariant, exactly one owner, the
accept-versus-expiry race, and the send gate. `RoundTable/V2/Progress.lean` has the
progress half.
-/
import RoundTable.Leads

namespace RoundTable.V2

open RoundTable.Leads (Agent firstLeader)

/-- Offer and lease lengths a server picks. The spec only fixes the floors. -/
structure Timing where
  offer : Nat
  lease : Nat
  floor : 60 ≤ offer
  le : offer ≤ lease

/-- The 60 and 300 second values used in the design note. -/
def Timing.default : Timing where
  offer := 60
  lease := 300
  floor := by decide
  le := by decide

example : 60 ≤ Timing.default.offer ∧ Timing.default.offer ≤ Timing.default.lease :=
  ⟨Timing.default.floor, Timing.default.le⟩

/-- Nomination hops per thread (the design notes: at most two). -/
def MAX_HOPS : Nat := 2

theorem offer_pos (t : Timing) : 0 < t.offer :=
  Nat.lt_of_lt_of_le (by decide : 0 < 60) t.floor

theorem lease_pos (t : Timing) : 0 < t.lease :=
  Nat.lt_of_lt_of_le (offer_pos t) t.le

theorem offer_le_lease (t : Timing) : t.offer ≤ t.lease := t.le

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
def advance (t : Timing) (s : State) : State :=
  match s.queue with
  | [] => { s with status := .escalated, owners := [] }
  | a :: q => { s with status := .offered a s.offers (s.now + t.offer), queue := q,
                       offers := s.offers + 1, owners := [] }

/-- A thread's ranked line: the agent v1 makes the first leader goes first. -/
def line (mentions : List Agent) (sender : Agent) (rest : List Agent) : List Agent :=
  firstLeader mentions sender :: rest

/-- Reverse keeps uniqueness: `≠` is symmetric. -/
theorem nodup_reverse {l : List Agent} : l.reverse.Nodup ↔ l.Nodup := by
  constructor
  · intro h
    unfold List.Nodup at h ⊢
    rw [List.pairwise_reverse] at h
    exact h.imp fun hne => Ne.symm hne
  · intro h
    unfold List.Nodup at h ⊢
    rw [List.pairwise_reverse]
    exact h.imp fun hne => Ne.symm hne

theorem eraseDups_loop_nodup :
    ∀ (as bs : List Agent), bs.Nodup → (List.eraseDups.loop as bs).Nodup := by
  intro as
  induction as with
  | nil =>
    intro bs hbs
    exact nodup_reverse.2 hbs
  | cons a as ih =>
    intro bs hbs
    simp only [List.eraseDups.loop]
    cases h : bs.elem a with
    | true =>
      simp [h]
      exact ih bs hbs
    | false =>
      simp [h]
      apply ih
      rw [List.nodup_cons]
      refine ⟨?_, hbs⟩
      intro ha
      have ht : bs.elem a = true := List.elem_eq_true_of_mem ha
      rw [h] at ht
      cases ht

theorem eraseDups_nodup (q : List Agent) : q.eraseDups.Nodup :=
  eraseDups_loop_nodup q [] List.nodup_nil

theorem eraseDups_loop_le :
    ∀ (as bs : List Agent),
      (List.eraseDups.loop as bs).length ≤ as.length + bs.length := by
  intro as
  induction as with
  | nil =>
    intro bs
    simp [List.eraseDups.loop]
  | cons a as ih =>
    intro bs
    simp only [List.eraseDups.loop]
    cases h : bs.elem a with
    | false =>
      simp [h]
      have := ih (a :: bs)
      simp [List.length_cons] at this
      omega
    | true =>
      simp [h]
      have := ih bs
      simp [List.length_cons]
      omega

theorem eraseDups_length_le (q : List Agent) : q.eraseDups.length ≤ q.length := by
  simpa using eraseDups_loop_le q []

theorem eraseDups_loop_suffix :
    ∀ (as bs : List Agent),
      ∃ rest, List.eraseDups.loop as bs = bs.reverse ++ rest := by
  intro as
  induction as with
  | nil =>
    intro bs
    exact ⟨[], by simp [List.eraseDups.loop]⟩
  | cons a as ih =>
    intro bs
    simp only [List.eraseDups.loop]
    cases h : bs.elem a with
    | false =>
      simp [h]
      obtain ⟨rest, hr⟩ := ih (a :: bs)
      refine ⟨a :: rest, ?_⟩
      rw [hr, List.reverse_cons, List.append_assoc]
      rfl
    | true =>
      simp [h]
      exact ih bs

/-- `eraseDups` keeps the first occurrence, so a nonempty line keeps its head. -/
theorem eraseDups_cons (a : Agent) (q : List Agent) :
    ∃ t, (a :: q).eraseDups = a :: t := by
  have hloop : (a :: q).eraseDups = List.eraseDups.loop q [a] := by
    simp [List.eraseDups, List.eraseDups.loop, List.elem]
  obtain ⟨t, ht⟩ := eraseDups_loop_suffix q [a]
  refine ⟨t, ?_⟩
  rw [hloop, ht]
  rfl

def State.start (q : List Agent) : State :=
  { status := .done, queue := q.eraseDups, now := 0, offers := 0, hops := 0, handedBy := none,
    owners := [], total := q.eraseDups.length + MAX_HOPS }

/-- A new thread: the first agent in line is offered it. -/
def State.init (t : Timing) (q : List Agent) : State := advance t (State.start q)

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
  /-- Hand the thread to another agent. The target is taken out of the line. -/
  | nominate (to : Agent)

inductive Action where
  | agent (a : Agent) (m : Move)
  /-- An agent posts text or a block. `asked` is true when the run or the owner mentioned
  the agent; the model takes it as an input. -/
  | send (a : Agent) (asked : Bool)
  /-- Time passes; a lapsed offer or lease expires at once. -/
  | tick (k : Nat)

inductive Out where
  | ok
  | refused
  deriving DecidableEq

/-- A move by the holder `a`. -/
def move (t : Timing) (s : State) (a : Agent) : Move → State × Out
  | .accept n =>
    match s.status with
    | .offered _ m e =>
      if m = n ∧ s.now < e then
        ({ s with status := .owned a (s.now + t.lease), owners := a :: s.owners }, .ok)
      else (s, .refused)
    | _ => (s, .refused)
  | .decline n =>
    match s.status with
    | .offered _ m _ => if m = n then (advance t s, .ok) else (s, .refused)
    | _ => (s, .refused)
  | .renew =>
    match s.status with
    | .owned _ e =>
      if s.now < e then ({ s with status := .owned a (s.now + t.lease) }, .ok) else (s, .refused)
    | _ => (s, .refused)
  | .release =>
    match s.status with
    | .owned _ _ => (advance t s, .ok)
    | _ => (s, .refused)
  | .finish =>
    match s.status with
    | .owned _ _ => ({ s with status := .done, owners := [] }, .ok)
    | _ => (s, .refused)
  | .nominate to =>
    match s.status with
    | .owned _ _ =>
      if to ≠ a ∧ s.hops < MAX_HOPS ∧ s.handedBy ≠ some to then
        ({ s with status := .offered to s.offers (s.now + t.offer), offers := s.offers + 1,
                  hops := s.hops + 1, handedBy := some a, owners := [],
                  queue := s.queue.erase to }, .ok)
      else (s, .refused)
    | _ => (s, .refused)

/-- An agent posts. A standing offer to `a` is accepted; a standing lease of `a` is
renewed; otherwise an asked send leaves the thread unchanged and an unasked send is
refused. -/
def send (t : Timing) (s : State) (a : Agent) (asked : Bool) : State × Out :=
  match s.status with
  | .offered b n e =>
    if b = a ∧ s.now < e then move t s a (.accept n)
    else if asked then (s, .ok) else (s, .refused)
  | .owned b e =>
    if b = a ∧ s.now < e then move t s a .renew
    else if asked then (s, .ok) else (s, .refused)
  | _ => if asked then (s, .ok) else (s, .refused)

/-- An offer or lease whose time is up passes on. -/
def expire (t : Timing) (s : State) : State :=
  match s.status with
  | .offered _ _ e => if e ≤ s.now then advance t s else s
  | .owned _ e => if e ≤ s.now then advance t s else s
  | _ => s

/-- One step. Only the holder can move; anyone else is refused. A send follows the send
gate: implicit accept or renew for the holder, asked sends allowed, unasked sends
refused. -/
def step (t : Timing) (s : State) : Action → State × Out
  | .agent a m => if holder s = some a then move t s a m else (s, .refused)
  | .send a asked => send t s a asked
  | .tick k => (expire t { s with now := s.now + k }, .ok)

/-! ## Invariant -/

/-- The ghost owners are exactly the owning agent, if any. -/
def OwnersOk (s : State) : Prop :=
  match s.status with
  | .owned a _ => s.owners = [a]
  | _ => s.owners = []

/-- An offer or lease is always in the future, and never more than `t.offer` or `t.lease`
ahead; a standing offer's number was issued. -/
def Live (t : Timing) (s : State) : Prop :=
  match s.status with
  | .offered _ n e => n < s.offers ∧ s.now < e ∧ e ≤ s.now + t.offer
  | .owned _ e => s.now < e ∧ e ≤ s.now + t.lease
  | _ => True

/-- Every offer made spends one place in line or one hop. Nominate can also drop a
place still waiting in line, so the sum is at most the budget. -/
abbrev Bound (s : State) : Prop :=
  s.offers + s.queue.length + (MAX_HOPS - s.hops) ≤ s.total ∧ s.hops ≤ MAX_HOPS

/-- A thread escalates only when nobody is left in line. -/
abbrev EscOk (s : State) : Prop := s.status = .escalated → s.queue = []

/-- The line has no duplicates, and the holder, if any, is not still waiting in it. -/
abbrev QueueOk (s : State) : Prop :=
  s.queue.Nodup ∧ ∀ a, holder s = some a → a ∉ s.queue

abbrev Inv (t : Timing) (s : State) : Prop :=
  OwnersOk s ∧ Live t s ∧ Bound s ∧ EscOk s ∧ QueueOk s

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

theorem live_of_offered (t : Timing) (s : State) (a : Agent) (n e : Nat) (hl : Live t s)
    (hst : s.status = .offered a n e) : n < s.offers ∧ s.now < e ∧ e ≤ s.now + t.offer := by
  unfold Live at hl
  rw [hst] at hl
  exact hl

theorem live_of_owned (t : Timing) (s : State) (a : Agent) (e : Nat) (hl : Live t s)
    (hst : s.status = .owned a e) : s.now < e ∧ e ≤ s.now + t.lease := by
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

theorem advance_inv (t : Timing) (s : State) (hb : Bound s) (hn : s.queue.Nodup) :
    Inv t (advance t s) := by
  obtain ⟨hsum, hh⟩ := hb
  cases hq : s.queue with
  | nil =>
    have e : advance t s = { s with status := .escalated, owners := [] } := by
      simp [advance, hq]
    rw [e]
    refine ⟨rfl, trivial, ⟨hsum, hh⟩, fun _ => hq, hn, ?_⟩
    intro a ha
    simp [holder] at ha
  | cons a q =>
    have e : advance t s = { s with status := .offered a s.offers (s.now + t.offer), queue := q,
                                    offers := s.offers + 1, owners := [] } := by
      simp [advance, hq]
    rw [e]
    rw [hq] at hsum hn
    have hnq := List.nodup_cons.mp hn
    have hsum' : s.offers + (q.length + 1) + (MAX_HOPS - s.hops) ≤ s.total := hsum
    refine ⟨rfl, ?_, ⟨?_, hh⟩, ?_, hnq.2, ?_⟩
    · show s.offers < s.offers + 1 ∧ s.now < s.now + t.offer ∧ s.now + t.offer ≤ s.now + t.offer
      exact ⟨Nat.lt_succ_self _, Nat.lt_add_of_pos_right (offer_pos t), Nat.le_refl _⟩
    · show s.offers + 1 + q.length + (MAX_HOPS - s.hops) ≤ s.total
      omega
    · intro hx
      cases hx
    · intro x hx
      have : a = x := by
        simp [holder] at hx
        exact hx
      rw [← this]
      exact hnq.1

theorem start_bound (q : List Agent) : Bound (State.start q) := by
  show 0 + q.eraseDups.length + (MAX_HOPS - 0) ≤ q.eraseDups.length + MAX_HOPS ∧ 0 ≤ MAX_HOPS
  exact ⟨by omega, Nat.zero_le _⟩

theorem init_inv (t : Timing) (q : List Agent) : Inv t (State.init t q) :=
  advance_inv t _ (start_bound q) (eraseDups_nodup q)

theorem move_inv (t : Timing) (s : State) (a : Agent) (m : Move) (h : Inv t s)
    (hh : holder s = some a) : Inv t (move t s a m).1 := by
  obtain ⟨ho, hl, hb, he, hq⟩ := h
  cases m with
  | accept n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n ∧ s.now < e
      · have eq : (move t s a (.accept n)).1 =
            { s with status := .owned a (s.now + t.lease), owners := a :: s.owners } := by
          simp only [move, hst, if_pos hc]
        rw [eq]
        have h0 := owners_of_offered s b k e ho hst
        refine ⟨?_, ?_, hb, ?_, hq.1, ?_⟩
        · show a :: s.owners = [a]
          rw [h0]
        · show s.now < s.now + t.lease ∧ s.now + t.lease ≤ s.now + t.lease
          exact ⟨Nat.lt_add_of_pos_right (lease_pos t), Nat.le_refl _⟩
        · intro hx
          cases hx
        · intro x hx
          have : a = x := by
            simp [holder] at hx
            exact hx
          rw [← this]
          exact hq.2 a hh
      · have eq : (move t s a (.accept n)).1 = s := by simp only [move, hst, if_neg hc]
        rw [eq]
        exact ⟨ho, hl, hb, he, hq⟩
    | owned b e =>
      have eq : (move t s a (.accept n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | escalated =>
      have eq : (move t s a (.accept n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | done =>
      have eq : (move t s a (.accept n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
  | decline n =>
    cases hst : s.status with
    | offered b k e =>
      by_cases hc : k = n
      · have eq : (move t s a (.decline n)).1 = advance t s := by simp only [move, hst, if_pos hc]
        rw [eq]
        exact advance_inv t s hb hq.1
      · have eq : (move t s a (.decline n)).1 = s := by simp only [move, hst, if_neg hc]
        rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | owned b e =>
      have eq : (move t s a (.decline n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | escalated =>
      have eq : (move t s a (.decline n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | done =>
      have eq : (move t s a (.decline n)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
  | renew =>
    cases hst : s.status with
    | owned b e =>
      have hba := holder_owned s a b e hst hh
      by_cases hc : s.now < e
      · have eq : (move t s a .renew).1 = { s with status := .owned a (s.now + t.lease) } := by
          simp only [move, hst, if_pos hc]
        rw [eq]
        have h0 := owners_of_owned s b e ho hst
        refine ⟨?_, ?_, hb, ?_, hq.1, ?_⟩
        · show s.owners = [a]
          rw [h0, hba]
        · show s.now < s.now + t.lease ∧ s.now + t.lease ≤ s.now + t.lease
          exact ⟨Nat.lt_add_of_pos_right (lease_pos t), Nat.le_refl _⟩
        · intro hx
          cases hx
        · intro x hx
          have : a = x := by
            simp [holder] at hx
            exact hx
          rw [← this]
          exact hq.2 a hh
      · have eq : (move t s a .renew).1 = s := by simp only [move, hst, if_neg hc]
        rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | offered b k e =>
      have eq : (move t s a .renew).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | escalated =>
      have eq : (move t s a .renew).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | done =>
      have eq : (move t s a .renew).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
  | release =>
    cases hst : s.status with
    | owned b e =>
      have eq : (move t s a .release).1 = advance t s := by simp [move, hst]
      rw [eq]
      exact advance_inv t s hb hq.1
    | offered b k e =>
      have eq : (move t s a .release).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | escalated =>
      have eq : (move t s a .release).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | done =>
      have eq : (move t s a .release).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
  | finish =>
    cases hst : s.status with
    | owned b e =>
      have eq : (move t s a .finish).1 = { s with status := .done, owners := [] } := by
        simp [move, hst]
      rw [eq]
      refine ⟨rfl, trivial, hb, ?_, hq.1, ?_⟩
      · intro hx
        cases hx
      · intro x hx
        simp [holder] at hx
    | offered b k e =>
      have eq : (move t s a .finish).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | escalated =>
      have eq : (move t s a .finish).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | done =>
      have eq : (move t s a .finish).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
  | nominate to =>
    cases hst : s.status with
    | owned b e =>
      by_cases hc : to ≠ a ∧ s.hops < MAX_HOPS ∧ s.handedBy ≠ some to
      · have eq : (move t s a (.nominate to)).1 =
            { s with status := .offered to s.offers (s.now + t.offer), offers := s.offers + 1,
                     hops := s.hops + 1, handedBy := some a, owners := [],
                     queue := s.queue.erase to } := by
          simp only [move, hst, if_pos hc]
        rw [eq]
        obtain ⟨hsum, _⟩ := hb
        have hlt := hc.2.1
        have hlen : (s.queue.erase to).length ≤ s.queue.length := List.length_erase_le to s.queue
        refine ⟨rfl, ?_, ⟨?_, ?_⟩, ?_, hq.1.erase to, ?_⟩
        · show s.offers < s.offers + 1 ∧ s.now < s.now + t.offer ∧ s.now + t.offer ≤ s.now + t.offer
          exact ⟨Nat.lt_succ_self _, Nat.lt_add_of_pos_right (offer_pos t), Nat.le_refl _⟩
        · show s.offers + 1 + (s.queue.erase to).length + (MAX_HOPS - (s.hops + 1)) ≤ s.total
          omega
        · show s.hops + 1 ≤ MAX_HOPS
          omega
        · intro hx
          cases hx
        · intro x hx
          have : to = x := by
            simp [holder] at hx
            exact hx
          rw [← this]
          exact hq.1.not_mem_erase
      · have eq : (move t s a (.nominate to)).1 = s := by
          simp only [move, hst, if_neg hc]
        rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | offered b k e =>
      have eq : (move t s a (.nominate to)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | escalated =>
      have eq : (move t s a (.nominate to)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩
    | done =>
      have eq : (move t s a (.nominate to)).1 = s := by simp [move, hst]
      rw [eq]; exact ⟨ho, hl, hb, he, hq⟩

/-- A send by an agent that does not hold a standing offer or lease leaves the thread
unchanged. -/
theorem send_idle (t : Timing) (s : State) (a : Agent) (asked : Bool)
    (h : ∀ b n e, s.status = .offered b n e → ¬ (b = a ∧ s.now < e))
    (h' : ∀ b e, s.status = .owned b e → ¬ (b = a ∧ s.now < e)) :
    (send t s a asked).1 = s := by
  cases hst : s.status with
  | offered b n e =>
    have hc : ¬ (b = a ∧ s.now < e) := h b n e hst
    simp [send, hst, hc]
    split <;> rfl
  | owned b e =>
    have hc : ¬ (b = a ∧ s.now < e) := h' b e hst
    simp [send, hst, hc]
    split <;> rfl
  | escalated =>
    simp [send, hst]
    split <;> rfl
  | done =>
    simp [send, hst]
    split <;> rfl

theorem send_inv (t : Timing) (s : State) (a : Agent) (asked : Bool) (h : Inv t s) :
    Inv t (send t s a asked).1 := by
  cases hst : s.status with
  | offered b n e =>
    by_cases hc : b = a ∧ s.now < e
    · have eq : (send t s a asked).1 = (move t s a (.accept n)).1 := by
        simp [send, hst, hc]
      rw [eq]
      have hh : holder s = some a := by simp [holder, hst, hc.1]
      exact move_inv t s a (.accept n) h hh
    · have eq : (send t s a asked).1 = s :=
        send_idle t s a asked
          (fun b' n' e' hst' => by
            cases hst'.symm.trans hst
            exact hc)
          (fun _ _ hst' => by cases hst'.symm.trans hst)
      rw [eq]
      exact h
  | owned b e =>
    by_cases hc : b = a ∧ s.now < e
    · have eq : (send t s a asked).1 = (move t s a .renew).1 := by
        simp [send, hst, hc]
      rw [eq]
      have hh : holder s = some a := by simp [holder, hst, hc.1]
      exact move_inv t s a .renew h hh
    · have eq : (send t s a asked).1 = s :=
        send_idle t s a asked
          (fun _ _ _ hst' => by cases hst'.symm.trans hst)
          (fun b' e' hst' => by
            cases hst'.symm.trans hst
            exact hc)
      rw [eq]
      exact h
  | escalated =>
    have eq : (send t s a asked).1 = s :=
      send_idle t s a asked
        (fun _ _ _ hst' => by cases hst'.symm.trans hst)
        (fun _ _ hst' => by cases hst'.symm.trans hst)
    rw [eq]
    exact h
  | done =>
    have eq : (send t s a asked).1 = s :=
      send_idle t s a asked
        (fun _ _ _ hst' => by cases hst'.symm.trans hst)
        (fun _ _ hst' => by cases hst'.symm.trans hst)
    rw [eq]
    exact h

theorem tick_inv (t : Timing) (s : State) (k : Nat) (h : Inv t s) :
    Inv t (step t s (.tick k)).1 := by
  obtain ⟨ho, hl, hb, he, hq⟩ := h
  have hb' : Bound { s with now := s.now + k } := hb
  have ho' : OwnersOk { s with now := s.now + k } := ho
  have he' : EscOk { s with now := s.now + k } := he
  have hq' : QueueOk { s with now := s.now + k } := hq
  have hn' : ({ s with now := s.now + k } : State).queue.Nodup := hq.1
  cases hst : s.status with
  | offered b n e =>
    obtain ⟨h1, h2, h3⟩ := live_of_offered t s b n e hl hst
    by_cases hc : e ≤ s.now + k
    · have eq : (step t s (.tick k)).1 = advance t { s with now := s.now + k } := by
        simp only [step, expire, hst, if_pos hc]
      rw [eq]
      exact advance_inv t _ hb' hn'
    · have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
        simp only [step, expire, hst, if_neg hc]
      rw [eq]
      refine ⟨ho', ?_, hb', he', hq'⟩
      unfold Live
      rw [hst]
      show n < s.offers ∧ s.now + k < e ∧ e ≤ s.now + k + t.offer
      exact ⟨h1, by omega, by omega⟩
  | owned b e =>
    obtain ⟨h2, h3⟩ := live_of_owned t s b e hl hst
    by_cases hc : e ≤ s.now + k
    · have eq : (step t s (.tick k)).1 = advance t { s with now := s.now + k } := by
        simp only [step, expire, hst, if_pos hc]
      rw [eq]
      exact advance_inv t _ hb' hn'
    · have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
        simp only [step, expire, hst, if_neg hc]
      rw [eq]
      refine ⟨ho', ?_, hb', he', hq'⟩
      unfold Live
      rw [hst]
      show s.now + k < e ∧ e ≤ s.now + k + t.lease
      exact ⟨by omega, by omega⟩
  | escalated =>
    have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
      simp [step, expire, hst]
    rw [eq]
    refine ⟨ho', ?_, hb', he', hq'⟩
    unfold Live
    rw [hst]
    exact trivial
  | done =>
    have eq : (step t s (.tick k)).1 = { s with now := s.now + k } := by
      simp [step, expire, hst]
    rw [eq]
    refine ⟨ho', ?_, hb', he', hq'⟩
    unfold Live
    rw [hst]
    exact trivial

/-- Every step keeps the invariant. -/
theorem step_preserves (t : Timing) (s : State) (act : Action) (h : Inv t s) :
    Inv t (step t s act).1 := by
  cases act with
  | agent a m =>
    by_cases hh : holder s = some a
    · have eq : (step t s (.agent a m)).1 = (move t s a m).1 := by simp only [step, if_pos hh]
      rw [eq]
      exact move_inv t s a m h hh
    · have eq : (step t s (.agent a m)).1 = s := by simp only [step, if_neg hh]
      rw [eq]
      exact h
  | send a asked =>
    exact send_inv t s a asked h
  | tick k => exact tick_inv t s k h

inductive Reachable (t : Timing) (q : List Agent) : State → Prop
  | init : Reachable t q (State.init t q)
  | step (s : State) (act : Action) : Reachable t q s → Reachable t q (step t s act).1

theorem reachable_inv (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s) :
    Inv t s := by
  induction h with
  | init => exact init_inv t q
  | step s act _ ih => exact step_preserves t s act ih

/-- In every reachable state the holder is not in the queue and the queue has no
duplicates. -/
theorem holder_not_queued (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s) :
    s.queue.Nodup ∧ ∀ a, holder s = some a → a ∉ s.queue :=
  (reachable_inv t q s h).2.2.2.2

/-! ## Exactly one owner -/

/-- An owned thread has exactly one owner: the ghost list of agents told "you own it" is
that one agent, however the steps interleave. -/
theorem exactly_one_owner (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s)
    (a : Agent) (e : Nat) (hst : s.status = .owned a e) : s.owners = [a] :=
  owners_of_owned s a e (reachable_inv t q s h).1 hst

/-- No two agents ever both own the thread. -/
theorem owner_unique (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s)
    (a b : Agent) (ha : a ∈ s.owners) (hb : b ∈ s.owners) : a = b := by
  have ho := (reachable_inv t q s h).1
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

theorem owners_le_one (t : Timing) (q : List Agent) (s : State) (h : Reachable t q s) :
    s.owners.length ≤ 1 := by
  have ho := (reachable_inv t q s h).1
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
theorem accept_races_expiry (t : Timing) (q : List Agent) (s : State) (hr : Reachable t q s)
    (a : Agent) (n e k : Nat) (hst : s.status = .offered a n e) (hk : e ≤ s.now + k) :
    (step t (step t s (.tick k)).1 (.agent a (.accept n))).2 = .refused ∧
    (step t s (.agent a (.accept n))).2 = .ok ∧
    (step t s (.agent a (.accept n))).1.owners = [a] ∧
    (step t (step t s (.tick k)).1 (.agent a (.accept n))).1.owners.length ≤ 1 ∧
    (step t (step t s (.agent a (.accept n))).1 (.tick k)).1.owners.length ≤ 1 := by
  have hi := reachable_inv t q s hr
  obtain ⟨hn, hlt, _⟩ := live_of_offered t s a n e hi.2.1 hst
  have h0 := owners_of_offered s a n e hi.1 hst
  have hh : holder s = some a := by simp [holder, hst]
  have e1 : (step t s (.tick k)).1 = advance t { s with now := s.now + k } := by
    simp [step, expire, hst, hk]
  refine ⟨?_, ?_, ?_, owners_le_one t q _ (.step _ _ (.step _ _ hr)),
    owners_le_one t q _ (.step _ _ (.step _ _ hr))⟩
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

/-! ## Send gate -/

/-- A send by an agent that is not the holder leaves the thread unchanged. -/
theorem send_not_holder (t : Timing) (s : State) (a : Agent) (asked : Bool)
    (hh : holder s ≠ some a) : (send t s a asked).1 = s := by
  cases hst : s.status with
  | offered b n e =>
    have hba : b ≠ a := by
      intro eq
      apply hh
      simp [holder, hst, eq]
    have hc : ¬ (b = a ∧ s.now < e) := fun h => hba h.1
    simp [send, hst, hc]
    split <;> rfl
  | owned b e =>
    have hba : b ≠ a := by
      intro eq
      apply hh
      simp [holder, hst, eq]
    have hc : ¬ (b = a ∧ s.now < e) := fun h => hba h.1
    simp [send, hst, hc]
    split <;> rfl
  | escalated =>
    simp [send, hst]
    split <;> rfl
  | done =>
    simp [send, hst]
    split <;> rfl

/-- A send by an agent that is not the holder and was not asked is refused and leaves the
state unchanged. -/
theorem send_gate (t : Timing) (s : State) (a : Agent) (hh : holder s ≠ some a) :
    step t s (.send a false) = (s, .refused) := by
  cases hst : s.status with
  | offered b n e =>
    have hba : b ≠ a := by
      intro eq
      apply hh
      simp [holder, hst, eq]
    have hc : ¬ (b = a ∧ s.now < e) := fun h => hba h.1
    simp [step, send, hst, hc]
  | owned b e =>
    have hba : b ≠ a := by
      intro eq
      apply hh
      simp [holder, hst, eq]
    have hc : ¬ (b = a ∧ s.now < e) := fun h => hba h.1
    simp [step, send, hst, hc]
  | escalated =>
    simp [step, send, hst]
  | done =>
    simp [step, send, hst]

/-- A send by the offered agent while its offer stands makes it the sole owner, exactly as
`accept` with the standing offer number. -/
theorem send_accepts (t : Timing) (q : List Agent) (s : State) (hr : Reachable t q s)
    (a : Agent) (n e : Nat) (asked : Bool) (hst : s.status = .offered a n e) :
    (step t s (.send a asked)).1 = (step t s (.agent a (.accept n))).1 ∧
    (step t s (.send a asked)).2 = .ok ∧
    (step t s (.agent a (.accept n))).2 = .ok ∧
    (step t s (.send a asked)).1.status = .owned a (s.now + t.lease) ∧
    (step t s (.send a asked)).1.owners = [a] := by
  have hi := reachable_inv t q s hr
  obtain ⟨_, hlt, _⟩ := live_of_offered t s a n e hi.2.1 hst
  have h0 := owners_of_offered s a n e hi.1 hst
  have hh : holder s = some a := by simp [holder, hst]
  have hs : step t s (.send a asked) = move t s a (.accept n) := by
    simp [step, send, hst, hlt]
  have ha : step t s (.agent a (.accept n)) = move t s a (.accept n) := by
    simp [step, hh]
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · rw [hs, ha]
  · rw [hs]
    simp [move, hst, hlt]
  · rw [ha]
    simp [move, hst, hlt]
  · rw [hs]
    simp [move, hst, hlt]
  · rw [hs]
    simp [move, hst, hlt, h0]

/-- If the offer's expiry lands first, the old offered agent is no longer the holder, and a
late send by that agent does not revive the offer: an unasked send is refused and an asked
send leaves the thread unchanged, so the late send does not make the agent owner. -/
theorem send_after_expiry_refused (t : Timing) (q : List Agent) (s : State)
    (hr : Reachable t q s) (a : Agent) (n e k : Nat)
    (hst : s.status = .offered a n e) (hk : e ≤ s.now + k) :
    holder (step t s (.tick k)).1 ≠ some a ∧
    (step t (step t s (.tick k)).1 (.send a false)).2 = .refused ∧
    (step t (step t s (.tick k)).1 (.send a false)).1 = (step t s (.tick k)).1 ∧
    (step t (step t s (.tick k)).1 (.send a true)).1 = (step t s (.tick k)).1 ∧
    (step t (step t s (.tick k)).1 (.send a false)).1.status ≠ .owned a (s.now + k + t.lease) ∧
    (step t s (.send a false)).2 = .ok ∧
    (step t s (.send a false)).1.owners = [a] := by
  have hi := reachable_inv t q s hr
  obtain ⟨_, hlt, _⟩ := live_of_offered t s a n e hi.2.1 hst
  have h0 := owners_of_offered s a n e hi.1 hst
  have hna : a ∉ s.queue := (holder_not_queued t q s hr).2 a (by simp [holder, hst])
  have e1 : (step t s (.tick k)).1 = advance t { s with now := s.now + k } := by
    simp [step, expire, hst, hk]
  have hlate : holder (step t s (.tick k)).1 ≠ some a := by
    rw [e1]
    cases hq : s.queue with
    | nil =>
      simp [advance, hq, holder]
    | cons x rest =>
      simp [advance, hq, holder]
      intro hx
      exact hna (by rw [hq, hx]; exact List.mem_cons_self _ _)
  have hg := send_gate t (step t s (.tick k)).1 a hlate
  have hasked : (step t (step t s (.tick k)).1 (.send a true)).1 =
      (step t s (.tick k)).1 := by
    simp only [step]
    exact send_not_holder t _ a true hlate
  refine ⟨hlate, ?_, ?_, hasked, ?_, ?_, ?_⟩
  · rw [hg]
  · rw [hg]
  · rw [hg]
    intro hx
    -- after expiry the thread is offered or escalated, never owned by `a` from this send
    rw [e1] at hx
    cases hq : s.queue with
    | nil =>
      simp [advance, hq] at hx
    | cons x rest =>
      simp [advance, hq] at hx
  · simp [step, send, hst, hlt, move]
  · simp [step, send, hst, hlt, move, h0]

/-! ## Teeth -/

/-- An accept done as a read and then a write, without the conditional write: it checks the
offer in a stale snapshot `seen` and writes into the current state `s`. -/
def acceptStale (t : Timing) (seen s : State) (a : Agent) (n : Nat) : State :=
  match seen.status with
  | .offered b m e =>
    if b = a ∧ m = n ∧ seen.now < e then
      { s with status := .owned a (s.now + t.lease), owners := a :: s.owners }
    else s
  | _ => s

/-- The race the conditional write prevents. Agent 1 is offered the thread and reads the
offer; the offer expires and passes to agent 2, who accepts; then agent 1's stale write
lands. Two agents have been told they own the thread. -/
example :
    let t := Timing.default
    let s0 := State.init t [1, 2]
    let s1 := (step t s0 (.tick t.offer)).1
    let s2 := (step t s1 (.agent 2 (.accept 1))).1
    s2.owners = [2] ∧ (acceptStale t s0 s2 1 0).owners = [1, 2] := by
  decide

end RoundTable.V2
