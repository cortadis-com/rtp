/-
Leads: who speaks for a room's agents during a run.

Read from `crates/app/src/leads.rs` and the gate around it in
`crates/app/src/messaging.rs` (`lead_gate`, `lead_term`, `nominate`, `charge`) and the
store queries in `crates/store/src/lib.rs` (`set_room_lead`, `bump_room_lead`,
`lead_mentions`, `charge_agent_say`). One room. Agents are numbers; any number of them.
-/
namespace RoundTable.Leads

/-- `LEAD_TERM` (leads.rs:18): agent messages in one leader's term. -/
def LEAD_TERM : Nat := 6

theorem lead_term_pos : 0 < LEAD_TERM := by decide

abbrev Agent := Nat

/-- Point update of a function. -/
def upd {β : Type} (f : Agent → β) (a : Agent) (v : β) : Agent → β :=
  fun x => if x = a then v else f x

structure State where
  /-- seq of the person's message that started the run (`run_start`). -/
  run : Nat
  /-- The agent members that message @mentioned, in order. -/
  startMentions : List Agent
  /-- `room_leads` row: agent, since_seq, messages, handed_by. -/
  leader : Option Agent
  leadSince : Nat
  leadMsgs : Nat
  handedBy : Option Agent
  /-- `room_lead_history`: when each agent last led. -/
  lastLed : Agent → Option Nat
  /-- Mentions in each agent's latest message of this run (`lead_mentions`). -/
  mentionsBy : Agent → List Agent
  /-- Agents that spoke in this run (`run_speakers`). -/
  speakers : List Agent
  /-- `rooms.agent_says` and `rooms.agent_budget` (0: no limit). -/
  says : Nat
  budget : Nat
  /-- `agent_present`: a live runner, a live duty, or a chat seen within `LEAD_AWAY`. -/
  present : Agent → Bool
  now : Nat
  /-- Ghost: the agents chosen as this run's first leader. -/
  chosen : List Agent

def State.init (budget : Nat) (present : Agent → Bool) : State :=
  { run := 0, startMentions := [], leader := none, leadSince := 0, leadMsgs := 0,
    handedBy := none, lastLed := fun _ => none, mentionsBy := fun _ => [], speakers := [],
    says := 0, budget := budget, present := present, now := 0, chosen := [] }

/-- `first_leader` (leads.rs:62): the first mentioned agent member, else the sender. -/
def firstLeader (mentions : List Agent) (sender : Agent) : Agent :=
  match mentions with
  | a :: _ => a
  | [] => sender

/-- The lead row belongs to this run (`l.since_seq == start.seq`). -/
abbrev leadValid (s : State) : Prop := s.leader.isSome = true ∧ s.leadSince = s.run

/-- No lead for this run yet: choose one (`set_room_lead` with `messages = 0`). -/
def choose (s : State) (me : Agent) : State :=
  { s with leader := some (firstLeader s.startMentions me), leadSince := s.run, leadMsgs := 0,
           handedBy := none,
           lastLed := upd s.lastLed (firstLeader s.startMentions me) (some s.now),
           chosen := firstLeader s.startMentions me :: s.chosen }

def ensureLead (s : State) (me : Agent) : State :=
  if leadValid s then s else choose s me

/-- The agent may speak by the rules: it leads, the person's message mentioned it, or the
leader's latest message in the run did. -/
def asked (g : State) (a : Agent) : Bool :=
  match g.leader with
  | some l => l == a || g.startMentions.contains a || (g.mentionsBy l).contains a
  | none => g.startMentions.contains a

def leaderAway (g : State) : Bool :=
  match g.leader with
  | some l => !g.present l
  | none => false

/-- "takes the lead from {}, who is offline" (messaging.rs:500). -/
def takeOver (g : State) (a : Agent) : State :=
  { g with leader := some a, leadMsgs := 0, handedBy := none,
           lastLed := upd g.lastLed a (some g.now) }

def gateFrom (g : State) (a : Agent) : Option State :=
  if asked g a = true then some g
  else if leaderAway g = true ∧ g.present a = true then some (takeOver g a)
  else none

/-- `lead_gate` (messaging.rs:460), done as one atomic step. -/
def gate (s : State) (a : Agent) : Option State := gateFrom (ensureLead s a) a

/-- `charge_agent_say` (store lib.rs:5432): refuse once `says >= budget`. -/
def canCharge (s : State) : Bool := s.budget == 0 || decide (s.says < s.budget)

/-- `next_leader` (leads.rs:79): of the candidates other than `cur`, one that never led,
else the one that led least recently; the first listed on a tie. -/
def better (ll : Agent → Option Nat) (a b : Agent) : Bool :=
  match ll a, ll b with
  | none, some _ => true
  | some x, some y => decide (x < y)
  | _, _ => false

def pick (ll : Agent → Option Nat) (best : Option Agent) (a : Agent) : Option Agent :=
  match best with
  | none => some a
  | some b => if better ll a b then some a else some b

def nextLeader (cur : Agent) (cands : List Agent) (ll : Agent → Option Nat) : Option Agent :=
  (cands.filter (fun a => a != cur)).foldl (pick ll) none

/-- The message lands: one charge, the speaker and its mentions recorded, the term bumped
(`bump_room_lead`). -/
def post (g : State) (a : Agent) (ms : List Agent) : State :=
  { g with says := g.says + 1, speakers := a :: g.speakers, mentionsBy := upd g.mentionsBy a ms,
           leadMsgs := g.leadMsgs + 1, now := g.now + 1 }

/-- `lead_term` (messaging.rs:547): at `LEAD_TERM` the lead passes to `next_leader` of the
run's speakers and mentioned members, or the same leader starts a fresh term. -/
def termEnd (t : State) : State :=
  if t.leadMsgs < LEAD_TERM then t else
  match t.leader with
  | none => { t with leadMsgs := 0 }   -- unreachable: the gate always leaves a lead
  | some l =>
    match nextLeader l (t.speakers ++ t.startMentions) t.lastLed with
    | some n => { t with leader := some n, leadMsgs := 0, handedBy := none,
                         lastLed := upd t.lastLed n (some t.now) }
    | none => { t with leadMsgs := 0, lastLed := upd t.lastLed l (some t.now) }

inductive Action
  /-- A person's text or block (or action): a new run, `reset_agent_says`. -/
  | personSpeaks (mentions : List Agent)
  | agentSpeaks (a : Agent) (mentions : List Agent)
  | nominate (a to : Agent)
  /-- Past `LEAD_AWAY` with no sign of it, or its runner or duty gone. -/
  | leave (a : Agent)
  | back (a : Agent)

inductive Out
  | posted (a : Agent)
  | refused
  | nominated (a to : Agent)
  | noted
  deriving DecidableEq

def step (s : State) : Action → State × Out
  | .personSpeaks ms =>
    ({ s with run := s.run + 1, startMentions := ms, mentionsBy := fun _ => [], speakers := [],
              says := 0, chosen := [], now := s.now + 1 }, .noted)
  | .agentSpeaks a ms =>
    match gate s a with
    -- Refused, but a lead chosen on the way stays chosen, as in the code.
    | none => (ensureLead s a, .refused)
    | some g => if canCharge g = true then (termEnd (post g a ms), .posted a) else (g, .refused)
  | .nominate a to =>
    if s.leader = some a ∧ s.leadSince = s.run ∧ to ≠ a ∧ s.handedBy ≠ some to then
      ({ s with leader := some to, leadMsgs := 0, handedBy := some a,
                lastLed := upd s.lastLed to (some s.now) }, .nominated a to)
    else (s, .refused)
  | .leave a => ({ s with present := upd s.present a false }, .noted)
  | .back a => ({ s with present := upd s.present a true }, .noted)

/-! ## Invariant -/

abbrev BudgetOk (s : State) : Prop := s.budget = 0 ∨ s.says ≤ s.budget

/-- At most one leader per run: the lead is one value, and at most one agent is ever chosen
as the run's first leader; once chosen, the run has a lead. -/
abbrev ChosenOk (s : State) : Prop :=
  s.chosen = [] ∨ (s.chosen.length = 1 ∧ s.leader.isSome = true ∧ s.leadSince = s.run)

abbrev Inv (s : State) : Prop := BudgetOk s ∧ s.leadMsgs < LEAD_TERM ∧ ChosenOk s

theorem init_inv (b : Nat) (p : Agent → Bool) : Inv (State.init b p) := by
  refine ⟨Or.inr (Nat.zero_le _), lead_term_pos, Or.inl rfl⟩

theorem ensureLead_inv (s : State) (a : Agent) (h : Inv s) :
    Inv (ensureLead s a) ∧ (ensureLead s a).leader.isSome = true ∧
      (ensureLead s a).leadSince = (ensureLead s a).run := by
  obtain ⟨hb, hm, hc⟩ := h
  unfold ensureLead
  split
  · next hv => exact ⟨⟨hb, hm, hc⟩, hv.1, hv.2⟩
  · next hv =>
    have hc0 : s.chosen = [] := by
      rcases hc with hc | ⟨_, hs, hr⟩
      · exact hc
      · exact absurd ⟨hs, hr⟩ hv
    refine ⟨⟨hb, lead_term_pos, Or.inr ⟨?_, rfl, rfl⟩⟩, rfl, rfl⟩
    show (firstLeader s.startMentions a :: s.chosen).length = 1
    rw [hc0]; rfl

theorem gateFrom_inv (g g' : State) (a : Agent) (h : Inv g)
    (hr : g.leadSince = g.run) (hg : gateFrom g a = some g') :
    Inv g' := by
  unfold gateFrom at hg
  split at hg
  · injection hg with hg; subst hg; exact h
  · split at hg
    · injection hg with hg; subst hg
      obtain ⟨hb, _, hc⟩ := h
      refine ⟨hb, lead_term_pos, ?_⟩
      rcases hc with hc | ⟨x, _, _⟩
      · exact Or.inl hc
      · exact Or.inr ⟨x, rfl, hr⟩
    · cases hg

theorem gate_inv (s g : State) (a : Agent) (h : Inv s) (hg : gate s a = some g) : Inv g := by
  obtain ⟨hi, _, hr⟩ := ensureLead_inv s a h
  exact gateFrom_inv _ _ a hi hr hg

theorem post_ok (g : State) (a : Agent) (ms : List Agent) (h : Inv g)
    (hc : canCharge g = true) :
    BudgetOk (post g a ms) ∧ (post g a ms).leadMsgs ≤ LEAD_TERM ∧ ChosenOk (post g a ms) := by
  obtain ⟨_, hm, hch⟩ := h
  refine ⟨?_, ?_, hch⟩
  · simp only [canCharge, Bool.or_eq_true, beq_iff_eq, decide_eq_true_eq] at hc
    show g.budget = 0 ∨ g.says + 1 ≤ g.budget
    omega
  · show g.leadMsgs + 1 ≤ LEAD_TERM
    omega

theorem termEnd_inv (t : State) (hb : BudgetOk t) (hc : ChosenOk t) : Inv (termEnd t) := by
  unfold termEnd
  split
  · next hlt => exact ⟨hb, hlt, hc⟩
  · split
    · exact ⟨hb, lead_term_pos, hc⟩
    · split
      · refine ⟨hb, lead_term_pos, ?_⟩
        rcases hc with hc | ⟨x, _, z⟩
        · exact Or.inl hc
        · exact Or.inr ⟨x, rfl, z⟩
      · exact ⟨hb, lead_term_pos, hc⟩

/-- Every step keeps the invariant: the budget holds, a term never runs past `LEAD_TERM`,
and a run gets at most one first leader. -/
theorem step_preserves (s : State) (act : Action) (h : Inv s) : Inv (step s act).1 := by
  cases act with
  | personSpeaks ms =>
    obtain ⟨_, hm, _⟩ := h
    exact ⟨Or.inr (Nat.zero_le _), hm, Or.inl rfl⟩
  | agentSpeaks a ms =>
    simp only [step]
    split
    · exact (ensureLead_inv s a h).1
    · next g hg =>
      have hgi := gate_inv s g a h hg
      split
      · next hc =>
        obtain ⟨hb, _, hch⟩ := post_ok g a ms hgi hc
        exact termEnd_inv _ hb hch
      · exact hgi
  | nominate a to =>
    simp only [step]
    split
    · next hcond =>
      obtain ⟨hb, _, hc⟩ := h
      refine ⟨hb, lead_term_pos, ?_⟩
      rcases hc with hc | ⟨x, _, z⟩
      · exact Or.inl hc
      · exact Or.inr ⟨x, rfl, z⟩
    · exact h
  | leave a => exact h
  | back a => exact h

inductive Reachable (b : Nat) (p : Agent → Bool) : State → Prop
  | init : Reachable b p (State.init b p)
  | step (s : State) (act : Action) : Reachable b p s → Reachable b p (step s act).1

theorem reachable_inv (b : Nat) (p : Agent → Bool) (s : State) (h : Reachable b p s) :
    Inv s := by
  induction h with
  | init => exact init_inv b p
  | step s act _ ih => exact step_preserves s act ih

/-! ## The rules, one theorem each -/

/-- The budget: agent messages since a person last spoke never exceed the room's budget. -/
theorem budget_never_exceeded (b : Nat) (p : Agent → Bool) (s : State)
    (h : Reachable b p s) (hb : s.budget ≠ 0) : s.says ≤ s.budget := by
  rcases (reachable_inv b p s h).1 with h0 | h1
  · exact absurd h0 hb
  · exact h1

/-- At most one leader per run: at most one agent is chosen as the run's first leader. -/
theorem one_first_leader_per_run (b : Nat) (p : Agent → Bool) (s : State)
    (h : Reachable b p s) : s.chosen.length ≤ 1 := by
  rcases (reachable_inv b p s h).2.2 with h0 | ⟨h1, _, _⟩
  · rw [h0]; exact Nat.zero_le _
  · rw [h1]; exact Nat.le_refl _

/-- Only the leader or a mentioned agent speaks: a posted agent message came from the
leader, an agent the person's message mentioned, or one the leader's latest message
mentioned; or it took the lead from a leader that is away. -/
theorem only_leader_or_asked (s : State) (a : Agent) (ms : List Agent)
    (h : (step s (.agentSpeaks a ms)).2 = .posted a) :
    asked (ensureLead s a) a = true ∨
      (leaderAway (ensureLead s a) = true ∧ (ensureLead s a).present a = true) := by
  simp only [step] at h
  split at h
  · simp at h
  · next g hg =>
    unfold gate gateFrom at hg
    split at hg
    · next ha => exact Or.inl ha
    · split at hg
      · next ht => exact Or.inr ht
      · cases hg

theorem nominate_spec (s : State) (a to : Agent)
    (h : (step s (.nominate a to)).2 = .nominated a to) :
    s.leader = some a ∧ s.handedBy ≠ some to ∧
      (step s (.nominate a to)).1.handedBy = some a ∧
      (step s (.nominate a to)).1.leader = some to := by
  simp only [step] at h ⊢
  split at h
  · next hc =>
    rw [if_pos hc]
    exact ⟨hc.1, hc.2.2.2, rfl, rfl⟩
  · simp at h

/-- Nominate never hands the lead straight back: right after `a` hands the lead to `b`,
`b` cannot hand it to `a`. -/
theorem nominate_not_straight_back (s : State) (a b : Agent)
    (h : (step s (.nominate a b)).2 = .nominated a b) :
    (step (step s (.nominate a b)).1 (.nominate b a)).2 = .refused := by
  obtain ⟨_, _, hh, _⟩ := nominate_spec s a b h
  generalize (step s (.nominate a b)).1 = s1 at hh ⊢
  have hn : ¬ (s1.leader = some b ∧ s1.leadSince = s1.run ∧ a ≠ b ∧ s1.handedBy ≠ some a) :=
    fun hc => hc.2.2.2 hh
  simp only [step, if_neg hn]

/-! ### The lead passes after `LEAD_TERM` -/

theorem pick_isSome (ll : Agent → Option Nat) (acc : Option Agent) (x : Agent) :
    (pick ll acc x).isSome = true := by
  cases acc with
  | none => rfl
  | some b =>
    show (if better ll x b = true then some x else some b).isSome = true
    split <;> rfl

theorem foldl_pick_isSome (ll : Agent → Option Nat) :
    ∀ (l : List Agent) (acc : Option Agent), (acc.isSome = true ∨ l ≠ []) →
      (l.foldl (pick ll) acc).isSome = true := by
  intro l
  induction l with
  | nil =>
    intro acc h
    rcases h with h | h
    · exact h
    · exact absurd rfl h
  | cons x xs ih =>
    intro acc _
    exact ih (pick ll acc x) (Or.inl (pick_isSome ll acc x))

theorem foldl_pick_mem (ll : Agent → Option Nat) :
    ∀ (l : List Agent) (acc : Option Agent) (n : Agent),
      l.foldl (pick ll) acc = some n → acc = some n ∨ n ∈ l := by
  intro l
  induction l with
  | nil => intro acc n h; exact Or.inl h
  | cons x xs ih =>
    intro acc n h
    rcases ih (pick ll acc x) n h with h1 | h1
    · cases acc with
      | none =>
        have h1' : some x = some n := h1
        have : x = n := Option.some.inj h1'
        subst this
        exact Or.inr (by simp)
      | some b =>
        have h2 : (if better ll x b = true then some x else some b) = some n := h1
        split at h2
        · have : x = n := Option.some.inj h2
          subst this
          exact Or.inr (by simp)
        · exact Or.inl h2
    · exact Or.inr (List.mem_cons_of_mem _ h1)

theorem nextLeader_spec (cur : Agent) (cands : List Agent) (ll : Agent → Option Nat)
    (n : Agent) (h : nextLeader cur cands ll = some n) : n ≠ cur ∧ n ∈ cands := by
  unfold nextLeader at h
  rcases foldl_pick_mem ll _ _ _ h with h1 | h1
  · cases h1
  · rw [List.mem_filter] at h1
    refine ⟨?_, h1.1⟩
    intro heq
    have h2 := h1.2
    rw [heq] at h2
    simp at h2

theorem nextLeader_isSome (cur : Agent) (cands : List Agent) (ll : Agent → Option Nat)
    (h : ∃ a, a ∈ cands ∧ a ≠ cur) : (nextLeader cur cands ll).isSome = true := by
  unfold nextLeader
  apply foldl_pick_isSome
  right
  obtain ⟨a, ha, hne⟩ := h
  intro hnil
  have hm : a ∈ cands.filter (fun x => x != cur) := by
    rw [List.mem_filter]
    exact ⟨ha, by simp [hne]⟩
  rw [hnil] at hm
  cases hm

theorem termEnd_passes (t : State) (l : Agent) (hl : t.leader = some l)
    (hterm : LEAD_TERM ≤ t.leadMsgs)
    (hother : ∃ c, c ∈ t.speakers ++ t.startMentions ∧ c ≠ l) :
    ∃ n, (termEnd t).leader = some n ∧ n ≠ l ∧ (termEnd t).leadMsgs = 0 := by
  have hs := nextLeader_isSome l _ t.lastLed hother
  cases hn : nextLeader l (t.speakers ++ t.startMentions) t.lastLed with
  | none => rw [hn] at hs; cases hs
  | some n =>
    have hne := (nextLeader_spec _ _ _ _ hn).1
    have hlt : ¬ t.leadMsgs < LEAD_TERM := Nat.not_lt.mpr hterm
    refine ⟨n, ?_, hne, ?_⟩ <;> simp only [termEnd, if_neg hlt, hl, hn]

theorem step_posts (s g : State) (a : Agent) (ms : List Agent) (hg : gate s a = some g)
    (hc : canCharge g = true) :
    step s (.agentSpeaks a ms) = (termEnd (post g a ms), .posted a) := by
  simp [step, hg, hc]

/-- The lead passes after `LEAD_TERM` agent messages: the message that completes a term
hands the lead to another agent of the run whenever there is one, and starts a fresh
term (`messages = 0`). -/
theorem lead_passes_after_term (s g : State) (a l : Agent) (ms : List Agent)
    (hg : gate s a = some g) (hc : canCharge g = true) (hl : g.leader = some l)
    (hterm : g.leadMsgs + 1 = LEAD_TERM)
    (hother : ∃ c, c ∈ a :: g.speakers ++ g.startMentions ∧ c ≠ l) :
    ∃ n, (step s (.agentSpeaks a ms)).1.leader = some n ∧ n ≠ l ∧
      (step s (.agentSpeaks a ms)).1.leadMsgs = 0 := by
  rw [step_posts s g a ms hg hc]
  exact termEnd_passes (post g a ms) l hl (by show LEAD_TERM ≤ g.leadMsgs + 1; omega) hother

/-- An absent leader is replaced: if the run's leader is away and another agent that is
here speaks without being asked, its message lands and it leads. (An agent that was asked
speaks too, without taking the lead.) So a room never stays shut while an agent is here. -/
theorem absent_leader_replaced (s : State) (a l : Agent) (ms : List Agent)
    (hl : (ensureLead s a).leader = some l) (haway : (ensureLead s a).present l = false)
    (ha : (ensureLead s a).present a = true) (hnot : asked (ensureLead s a) a = false)
    (hbud : canCharge (ensureLead s a) = true) :
    (step s (.agentSpeaks a ms)).2 = .posted a ∧
      (step s (.agentSpeaks a ms)).1.leader = some a := by
  have hg : gate s a = some (takeOver (ensureLead s a) a) := by
    have hw : leaderAway (ensureLead s a) = true := by
      simp [leaderAway, hl, haway]
    simp [gate, gateFrom, hnot, hw, ha]
  have hc : canCharge (takeOver (ensureLead s a) a) = true := hbud
  rw [step_posts s _ a ms hg hc]
  have hlt : (post (takeOver (ensureLead s a) a) a ms).leadMsgs < LEAD_TERM := by
    show 0 + 1 < LEAD_TERM; decide
  refine ⟨rfl, ?_⟩
  simp only [termEnd, if_pos hlt] <;> rfl

/-! ## Teeth -/

/-- Without the budget check a step overspends: from a fresh room with budget 1, agent 1
speaks, then speaks again past the budget. -/
def speakNoBudget (s : State) (a : Agent) (ms : List Agent) : State :=
  match gate s a with
  | none => ensureLead s a
  | some g => termEnd (post g a ms)

example :
    let s1 := (step (State.init 1 (fun _ => true)) (.agentSpeaks 1 [])).1
    ¬ BudgetOk (speakNoBudget s1 1 []) := by
  decide

/-- Finding: `lead_gate` reads `room_leads` and then writes it with `set_room_lead`, with no
lock between (messaging.rs:460-487). Two agents that answer the same run at once both see
no lead, both choose themselves (`first_leader` with no mention is the sender), and both
pass. Here agent 1 and agent 2 read "no lead", then write in turn: two first leaders in one
run, and agent 1's message lands while the lead row names agent 2, which did not ask it. -/
example :
    let s0 := State.init 0 (fun _ => true)
    let s2 := choose (choose s0 1) 2   -- both writes, each from its own stale read
    s2.chosen.length = 2 ∧ ¬ ChosenOk s2 ∧ asked s2 1 = false := by
  decide

end RoundTable.Leads
