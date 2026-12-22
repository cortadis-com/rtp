/-
Resume: a socket client's view of one room's log across reconnects.

Read from `crates/socket/src/session.rs` (`subscribe`, `send_events`, `on_push`, the
1013 "fell behind" close) and the projector, which gives each room a dense `seq`
(`INSERT INTO room_seq ... last_seq + 1 RETURNING`, store lib.rs:303, under the room's row
lock, so seqs commit in order and the log is exactly 1..n). The outbox and Camus deliver at
least once; the projector keeps the first copy of a message ID, so the log has no
duplicates. Any number of messages, reconnects and page sizes.
-/
namespace RoundTable.Resume

/-- `xs` is `s, s+1, s+2, ...`: in order, no gaps, no duplicates. -/
def Consec : Nat → List Nat → Prop
  | _, [] => True
  | s, x :: xs => x = s ∧ Consec (s + 1) xs

theorem consec_append (xs ys : List Nat) :
    ∀ s, Consec s (xs ++ ys) ↔ Consec s xs ∧ Consec (s + xs.length) ys := by
  induction xs with
  | nil => intro s; simp [Consec]
  | cons x xs ih =>
    intro s
    have e : s + (xs.length + 1) = s + 1 + xs.length := by omega
    show (x = s ∧ Consec (s + 1) (xs ++ ys)) ↔
      (x = s ∧ Consec (s + 1) xs) ∧ Consec (s + (xs.length + 1)) ys
    rw [ih (s + 1), e, and_assoc]

theorem consec_range (k : Nat) : ∀ s, Consec s (List.range' s k) := by
  induction k with
  | zero => intro s; simp [Consec, List.range']
  | succ k ih =>
    intro s
    show s = s ∧ Consec (s + 1) (List.range' (s + 1) k)
    exact And.intro rfl (ih (s + 1))

/-- `Consec` is exactly "the stretch of the log starting at `s`". -/
theorem consec_iff (xs : List Nat) : ∀ s, Consec s xs ↔ xs = List.range' s xs.length := by
  induction xs with
  | nil => intro s; simp [Consec, List.range']
  | cons x xs ih =>
    intro s
    simp only [Consec, ih (s + 1), List.length_cons, List.range', List.cons.injEq, iff_self]

/-- `read_messages(after, PAGE)` over the dense log 1..n: up to a page of seqs after `after`. -/
def readPage (n after page : Nat) : List Nat := List.range' (after + 1) (min page (n - after))

/-- `send_events` (session.rs:444): send each message newer than `last`, advancing it. -/
def sendEvents : Nat → List Nat → Nat × List Nat
  | last, [] => (last, [])
  | last, seq :: rest =>
    if seq ≤ last then sendEvents last rest
    else ((sendEvents seq rest).1, seq :: (sendEvents seq rest).2)

/-- `on_push`'s backfill loop (session.rs:475): read pages after `last` until past `seq`
or a page comes back empty. `fuel` only bounds the loop for Lean. -/
def backfill (n page : Nat) : Nat → Nat → Nat → Nat × List Nat
  | 0, last, _ => (last, [])
  | fuel + 1, last, seq =>
    if last < seq then
      if readPage n last page = [] then (last, [])
      else
        ((backfill n page fuel (sendEvents last (readPage n last page)).1 seq).1,
         (sendEvents last (readPage n last page)).2 ++
           (backfill n page fuel (sendEvents last (readPage n last page)).1 seq).2)
    else (last, [])

/-- `on_push` for a message push (session.rs:462): the next seq goes straight out; a later
one is backfilled through the API; an old one is skipped. -/
def onPush (n page last seq : Nat) : Nat × List Nat :=
  if seq = last + 1 then sendEvents last [seq]
  else if last < seq then backfill n page seq last seq
  else (last, [])

/-- `subscribe`'s catch-up loop (session.rs:413): pages after `last` until one is short. -/
def catchUp (n page : Nat) : Nat → Nat → Nat × List Nat
  | 0, last => (last, [])
  | fuel + 1, last =>
    if (readPage n last page).length = page then
      ((catchUp n page fuel (sendEvents last (readPage n last page)).1).1,
       (sendEvents last (readPage n last page)).2 ++
         (catchUp n page fuel (sendEvents last (readPage n last page)).1).2)
    else sendEvents last (readPage n last page)

/-- What a send leaves: the frames are the log right after `last`, and the new `last` is
where they end, within the log. -/
abbrev Emits (last n : Nat) (r : Nat × List Nat) : Prop :=
  Consec (last + 1) r.2 ∧ r.1 = last + r.2.length ∧ r.1 ≤ n

theorem sendEvents_consec :
    ∀ (p : List Nat) (last : Nat), Consec (last + 1) p → sendEvents last p = (last + p.length, p) := by
  intro p
  induction p with
  | nil => intro last _; rfl
  | cons x xs ih =>
    intro last h
    simp only [Consec] at h
    obtain ⟨hx, hxs⟩ := h
    subst hx
    have hnot : ¬ (last + 1 ≤ last) := by omega
    simp only [sendEvents, if_neg hnot, ih (last + 1) hxs, List.length_cons]
    congr 1
    omega

theorem readPage_length (n last page : Nat) :
    (readPage n last page).length = min page (n - last) := by
  simp [readPage]

theorem page_emits (n last page : Nat) (hl : last ≤ n) :
    Emits last n (sendEvents last (readPage n last page)) := by
  have hc : Consec (last + 1) (readPage n last page) := consec_range _ _
  rw [sendEvents_consec _ _ hc]
  refine ⟨hc, rfl, ?_⟩
  show last + (readPage n last page).length ≤ n
  rw [readPage_length]
  have := Nat.min_le_right page (n - last)
  omega

theorem chain_emits (last n : Nat) (r : Nat × List Nat) (k : Nat → Nat × List Nat)
    (h1 : Emits last n r) (h2 : Emits r.1 n (k r.1)) :
    Emits last n ((k r.1).1, r.2 ++ (k r.1).2) := by
  obtain ⟨c1, e1, _⟩ := h1
  obtain ⟨c2, e2, l2⟩ := h2
  refine ⟨?_, ?_, l2⟩
  · refine (consec_append _ _ _).2 ⟨c1, ?_⟩
    have : last + 1 + r.2.length = r.1 + 1 := by omega
    rw [this]; exact c2
  · show (k r.1).1 = last + (r.2 ++ (k r.1).2).length
    rw [List.length_append]; omega

theorem nil_emits (last n : Nat) (hl : last ≤ n) : Emits last n (last, []) :=
  ⟨trivial, rfl, hl⟩

theorem backfill_emits (n page seq : Nat) :
    ∀ fuel last, last ≤ n → Emits last n (backfill n page fuel last seq) := by
  intro fuel
  induction fuel with
  | zero => intro last hl; exact nil_emits last n hl
  | succ fuel ih =>
    intro last hl
    simp only [backfill]
    split
    · split
      · exact nil_emits last n hl
      · have h1 := page_emits n last page hl
        exact chain_emits last n _ (fun l => backfill n page fuel l seq) h1 (ih _ h1.2.2)
    · exact nil_emits last n hl

theorem onPush_emits (n page last seq : Nat) (hl : last ≤ n) (hs : seq ≤ n) :
    Emits last n (onPush n page last seq) := by
  unfold onPush
  split
  · next he =>
    subst he
    have hc : Consec (last + 1) [last + 1] := And.intro rfl trivial
    rw [sendEvents_consec _ _ hc]
    exact ⟨hc, rfl, by simp only [List.length_singleton]; omega⟩
  · split
    · exact backfill_emits n page seq seq last hl
    · exact nil_emits last n hl

theorem catchUp_emits (n page : Nat) :
    ∀ fuel last, last ≤ n → Emits last n (catchUp n page fuel last) := by
  intro fuel
  induction fuel with
  | zero => intro last hl; exact nil_emits last n hl
  | succ fuel ih =>
    intro last hl
    simp only [catchUp]
    split
    · have h1 := page_emits n last page hl
      exact chain_emits last n _ (fun l => catchUp n page fuel l) h1 (ih _ h1.2.2)
    · exact page_emits n last page hl

/-- `subscribe` catches up to the whole log before it says `subscribed`: with a page of at
least one message, the loop ends at the room's last seq. -/
theorem catchUp_complete (n page : Nat) (hp : 0 < page) :
    ∀ fuel last, last ≤ n → n - last < fuel → (catchUp n page fuel last).1 = n := by
  intro fuel
  induction fuel with
  | zero => intro last _ h; omega
  | succ fuel ih =>
    intro last hl hf
    have hlen := readPage_length n last page
    have hcons := consec_range (min page (n - last)) (last + 1)
    have hs : sendEvents last (readPage n last page) =
        (last + (readPage n last page).length, readPage n last page) :=
      sendEvents_consec _ _ hcons
    simp only [catchUp]
    split
    · next hfull =>
      rw [hs]
      show (catchUp n page fuel (last + (readPage n last page).length)).1 = n
      rw [hfull]
      have h1 := Nat.min_le_right page (n - last)
      rw [hfull] at hlen
      exact ih (last + page) (by omega) (by omega)
    · next hshort =>
      rw [hs]
      show last + (readPage n last page).length = n
      rw [hlen] at hshort ⊢
      rw [Nat.min_def] at hshort ⊢
      split
      · next hle => rw [if_pos hle] at hshort; exact absurd rfl hshort
      · omega

/-! ## The client across reconnects -/

structure State where
  /-- `room_seq.last_seq`: the room's log is seqs 1..n. -/
  n : Nat
  /-- The client first subscribed after this seq. -/
  start : Nat
  /-- Event seqs the client has read, in order. -/
  seen : List Nat
  /-- Frames the server wrote that the client has not read yet. -/
  wire : List Nat
  /-- The last seq the client saw: what it resumes from. -/
  clientLast : Nat
  /-- A session is serving the client. -/
  up : Bool
  /-- `Session.rooms[room]`: the last seq this session sent. -/
  last : Nat

def State.init (n start : Nat) : State :=
  { n := n, start := start, seen := [], wire := [], clientLast := start, up := false,
    last := start }

inductive Action
  /-- The projector commits the next message. -/
  | project
  /-- `subscribe {room, after: clientLast}` on a new socket. -/
  | subscribe
  /-- One page read and sent: `subscribe`'s first read or a catch-up page. -/
  | read
  /-- A live push of `seq` reaches the session (any seq the log has: late, early, twice). -/
  | push (seq : Nat)
  /-- The client reads the next frame. -/
  | recv
  /-- The socket closes: 1013 "fell behind", 4401, or the network. The client gets the
  first `keep` frames still in flight and loses the rest. -/
  | close (keep : Nat)

def step (page : Nat) (s : State) : Action → State
  | .project => { s with n := s.n + 1 }
  | .subscribe =>
    if s.up = false ∧ s.wire = [] then { s with up := true, last := s.clientLast } else s
  | .read =>
    if s.up = true then
      { s with wire := s.wire ++ (sendEvents s.last (readPage s.n s.last page)).2,
               last := (sendEvents s.last (readPage s.n s.last page)).1 }
    else s
  | .push seq =>
    if s.up = true ∧ seq ≤ s.n then
      { s with wire := s.wire ++ (onPush s.n page s.last seq).2,
               last := (onPush s.n page s.last seq).1 }
    else s
  | .recv =>
    match s.wire with
    | [] => s
    | x :: rest => { s with seen := s.seen ++ [x], wire := rest, clientLast := x }
  | .close keep =>
    { s with up := false, wire := s.wire.take keep,
             last := s.start + (s.seen ++ s.wire.take keep).length }

/-- Everything the client has read or will read on this socket is the log right after
`start`, in order; the session's `last` is where that ends, within the log; and the
client's own last seq is where its reading ends. -/
abbrev Inv (s : State) : Prop :=
  Consec (s.start + 1) (s.seen ++ s.wire) ∧
  s.last = s.start + (s.seen ++ s.wire).length ∧
  s.last ≤ s.n ∧
  s.clientLast = s.start + s.seen.length

theorem init_inv (n start : Nat) (h : start ≤ n) : Inv (State.init n start) :=
  ⟨trivial, rfl, h, rfl⟩

theorem extend_inv (s : State) (r : Nat × List Nat) (h : Inv s) (he : Emits s.last s.n r) :
    Inv { s with wire := s.wire ++ r.2, last := r.1 } := by
  obtain ⟨c, e, _, hc⟩ := h
  obtain ⟨c2, e2, l2⟩ := he
  refine ⟨?_, ?_, l2, hc⟩
  · show Consec (s.start + 1) (s.seen ++ (s.wire ++ r.2))
    rw [← List.append_assoc]
    refine (consec_append _ _ _).2 ⟨c, ?_⟩
    have : s.start + 1 + (s.seen ++ s.wire).length = s.last + 1 := by omega
    rw [this]; exact c2
  · show r.1 = s.start + (s.seen ++ (s.wire ++ r.2)).length
    simp only [List.length_append] at e ⊢
    omega

theorem step_preserves (page : Nat) (s : State) (act : Action) (h : Inv s) :
    Inv (step page s act) := by
  cases act with
  | project =>
    obtain ⟨c, e, l, hc⟩ := h
    exact ⟨c, e, Nat.le_succ_of_le l, hc⟩
  | subscribe =>
    simp only [step]
    split
    · next hc =>
      obtain ⟨c, e, l, hcl⟩ := h
      obtain ⟨_, hw⟩ := hc
      rw [hw, List.append_nil] at e
      refine ⟨c, ?_, ?_, hcl⟩
      · show s.clientLast = s.start + (s.seen ++ s.wire).length
        rw [hw, List.append_nil, hcl]
      · show s.clientLast ≤ s.n
        omega
    · exact h
  | read =>
    simp only [step]
    split
    · exact extend_inv s _ h (page_emits _ _ _ h.2.2.1)
    · exact h
  | push seq =>
    simp only [step]
    split
    · next hc => exact extend_inv s _ h (onPush_emits _ _ _ _ h.2.2.1 hc.2)
    · exact h
  | recv =>
    simp only [step]
    split
    · exact h
    · next x rest hw =>
      obtain ⟨c, e, l, hcl⟩ := h
      rw [hw] at c e
      have hx : x = s.start + 1 + s.seen.length := by
        have := ((consec_append _ _ _).1 c).2
        simp only [Consec] at this
        exact this.1
      refine ⟨?_, ?_, l, ?_⟩
      · show Consec (s.start + 1) (s.seen ++ [x] ++ rest)
        rw [List.append_assoc]; exact c
      · show s.last = s.start + (s.seen ++ [x] ++ rest).length
        rw [e]
        simp only [List.length_append, List.length_cons, List.length_nil]
        omega
      · show x = s.start + (s.seen ++ [x]).length
        simp only [List.length_append, List.length_cons, List.length_nil]; omega
  | close keep =>
    obtain ⟨c, e, l, hcl⟩ := h
    have hsplit : s.seen ++ s.wire = (s.seen ++ s.wire.take keep) ++ s.wire.drop keep := by
      rw [List.append_assoc, List.take_append_drop]
    have hle : (s.seen ++ s.wire.take keep).length ≤ (s.seen ++ s.wire).length := by
      simp only [List.length_append]
      have : (s.wire.take keep).length ≤ s.wire.length := by
        rw [List.length_take]; exact Nat.min_le_right _ _
      omega
    refine ⟨?_, rfl, ?_, hcl⟩
    · show Consec (s.start + 1) (s.seen ++ s.wire.take keep)
      rw [hsplit] at c
      exact ((consec_append _ _ _).1 c).1
    · show s.start + (s.seen ++ s.wire.take keep).length ≤ s.n
      omega

inductive Reachable (page n0 start : Nat) : State → Prop
  | init : Reachable page n0 start (State.init n0 start)
  | step (s : State) (act : Action) :
      Reachable page n0 start s → Reachable page n0 start (step page s act)

theorem reachable_inv (page n0 start : Nat) (h0 : start ≤ n0) (s : State)
    (h : Reachable page n0 start s) : Inv s := by
  induction h with
  | init => exact init_inv n0 start h0
  | step s act _ ih => exact step_preserves page s act ih

/-- The resume guarantee. A client that subscribed after seq `start`, however its sockets
closed (fell behind, revoked, dropped) and however often it resubscribed from its own last
seq, has read exactly the log right after `start`: seqs `start+1, start+2, ...` in order,
none missing and none twice, all within the log. -/
theorem resume_exact (page n0 start : Nat) (h0 : start ≤ n0) (s : State)
    (h : Reachable page n0 start s) :
    s.seen = List.range' (s.start + 1) s.seen.length ∧ s.start + s.seen.length ≤ s.n ∧
      s.clientLast = s.start + s.seen.length := by
  obtain ⟨c, e, l, hcl⟩ := reachable_inv page n0 start h0 s h
  refine ⟨(consec_iff _ _).1 ((consec_append _ _ _).1 c).1, ?_, hcl⟩
  simp only [List.length_append] at e
  omega

/-! ## Teeth -/

/-- Without the backfill, a push that skips ahead is sent as is, and the client sees a gap:
the session had sent up to seq 0, the push for seq 2 arrives before the one for seq 1. -/
def onPushNoBackfill (last seq : Nat) : Nat × List Nat :=
  if last < seq then (seq, [seq]) else (last, [])

example : ¬ Emits 0 2 (onPushNoBackfill 0 2) := by
  simp [Emits, onPushNoBackfill, Consec]

end RoundTable.Resume
