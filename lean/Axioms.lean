-- CI runs this file and fails if any theorem depends on `sorryAx`.
import RoundTable

open RoundTable

#print axioms Leads.reachable_inv
#print axioms Leads.budget_never_exceeded
#print axioms Leads.one_first_leader_per_run
#print axioms Leads.only_leader_or_asked
#print axioms Leads.nominate_not_straight_back
#print axioms Leads.lead_passes_after_term
#print axioms Leads.absent_leader_replaced
#print axioms Resume.reachable_inv
#print axioms Resume.resume_exact
#print axioms Resume.catchUp_complete
#print axioms Grants.reachable_inv
#print axioms Grants.grant_used_at_most_once
#print axioms Grants.runs_only_when_approved
#print axioms Grants.denied_never_runs
#print axioms Grants.expired_never_runs
#print axioms Grants.decision_final
#print axioms Grants.one_grant_per_command
#print axioms V2.reachable_inv
#print axioms V2.holder_not_queued
#print axioms V2.exactly_one_owner
#print axioms V2.owner_unique
#print axioms V2.owners_le_one
#print axioms V2.accept_races_expiry
#print axioms V2.send_gate
#print axioms V2.send_accepts
#print axioms V2.send_after_expiry_refused
#print axioms V2.offers_bounded
#print axioms V2.measure_decreases
#print axioms V2.escalates_when_all_pass
#print axioms V2.first_offer_to_v1_leader
#print axioms V2.crashed_holder_released
