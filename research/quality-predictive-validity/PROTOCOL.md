# Analysis plan: does the Pruf quality score predict observed usefulness? (issue #19)

Scope: published AgentSkillsPro metadata and extended evaluation scores only;
no skill text, judge rationale, model outputs or newly generated scores.

Inputs are pinned to `skills-corpus@1ac0b7067fd4196dcf651cea85e9c2dcd281e48f`
and `skill-eval-runs@9d78aa82fdcd48b51a4835911427ac988a0cec9a`.
Use the 34 extended shards, not v1; do not pool possibly overlapping releases.
Use the canonical `skill_id` key, validate the metadata as one row per skill,
and account for unmatched rows, missing quality and length, duplicates, and
outcomes outside their domain. Keep only completed `ok` records. If a
model/phase/skill triple repeats, average all valid outcomes within the
triple rather than cherry-pick a run, retaining counts and response availability.

Primary outcomes: judge-rated activation (percentage points), task score
(0–100), and secondary lift (0–100 scaled). Primary estimand: conditional
association per 10 quality points, not a causal effect. Fit a linear
probability model for activation and linear models for score/lift using
model-by-batch fixed effects (before/after 25 July), corpus theme fixed
effects and log(1 + lint token count); cluster standard errors by source
repository to respect shared skills and repeated model runs. Full
completed-run outcomes are primary, including zero scores for empty
responses. Descriptive raw effects and partial coefficients are separate.
Report per-batch associations and sensitivity excluding empty task
responses, excluding the judge model as candidate, and inversely weighting
skills by their run count. No rankings across incomparable model batches.

Check the gate at `quality >= 80`, alongside 70 and 90 as fixed sensitivity
points; compare coverage and observed judged outcomes, not causal benefits.
For disagreeing skill/model/phase strata, quantify high-score nonactivation
and low-score successful activation (report counts and denominators). Use
only aggregate tables. Rule indicators use the documented E001–E004 and
W001–W006 warnings/errors. Fit them jointly with the same controls, without
also including the composite quality score, and disclose sparse/aliased
features rather than treating them as precise. Report uncertainty and
do not choose weights from the same sample.

For predictive utility, use deterministic 5-fold grouped cross-validation
by source repository, comparing model-phase/topic/log-length covariates
to those covariates plus quality. Use squared-error loss for observed
task score and clipped probability Brier score for activation. No split
allows a repository on both sides. This is internal retrospective
validation, not independent external validation. A single LLM judge,
nonrandom coverage, batch changes, possible stale metadata, and missing
answers limit interpretation. Preprocessing and outcome definitions
must be disclosed; changes made during analysis are labeled exploratory.
Use no data redistribution beyond aggregate results.

Post-review exploratory extension (2 January 2027, requested in PR #63):
group the same eligible observations by canonical skill_id. Among skills
with quality >=80, distinguish zero observed activations from at least one,
report exact run-count coverage and distinct-model repetition, and tabulate
each historical warning once per skill with missingness explicit. Aggregate
only; no changes to original estimands or preregistration claim. The
pinned release has no duplicate cells; the supplementary script rejects
duplicates rather than conflating collapsed cells with actual run counts.
