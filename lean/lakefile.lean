import Lake
open Lake DSL

-- No Mathlib: core Lean only, so CI stays fast.
package roundTable where

@[default_target]
lean_lib RoundTable where
