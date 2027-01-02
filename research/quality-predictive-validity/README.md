# Does Pruf quality predict skill usefulness? Retrospective validation (issue #19)

## Summary

This study addresses [research issue #19](https://github.com/agentskillspro/pruf/issues/19).
A high Pruf lint-quality score could be useful as a packaging-quality signal
without predicting whether a model uses the skill successfully. On the released
extended evaluation, the score has a small positive unadjusted correlation
with outcomes, but adds effectively no predictive value after controlling for
model, evaluation batch, skill topic and length. The recommendation is to
retain lint checks for their stated structural purpose while reporting observed
behavior separately; these data do not establish an optimal new score weighting.

## Data and methods

The metadata dataset includes 37,290 skills. All 260,039 extended evaluation
rows from the 34 model shards joined uniquely using `skill_id`, with no
unmatched IDs, missing primary covariates, invalid outcome rows or duplicated
model/batch/skill cells. The analysis covers 15,745 skills (42.22% of the
metadata universe) from 964 source repositories, 34 models and 52 observed
model-by-batch combinations. The 74,063 early runs precede July 25, 2026; the
185,976 late runs follow the batch split. The v1 release was not pooled.
The analysis plan, including thresholds and primary estimand, is documented
in [PROTOCOL.md](PROTOCOL.md); it is a local analysis plan, not a registered
or independently timestamped study.

The primary linear probability/score/lift models estimate a conditional
association per ten quality points using model-by-batch and corpus-theme
fixed effects plus log(1 + Pruf token count). Confidence intervals use
repository-clustered CR1 sandwich standard errors and a t reference with
number-of-repositories minus one degrees of freedom. This accounts for
within-repository dependence, but does not establish independence between
repositories or random selection. The primary weighting is one row per
observed model-batch-skill cell; equal-skill weighting is a sensitivity.
The 56,845 cells with an empty task response and 94,620 cells with any empty
response are retained in primary scores. Separate sensitivity analyses
condition on nonempty responses rather than silently treating them as missing.
Activation is the released judge-rated use of a supplied skill, not the
probability an actual deployment selects an installed skill from a library.
Lift is the released judge score scaled to 0–100.

All source files and SHA-256 hashes are in
[inputs-manifest.json](inputs-manifest.json). Only numeric outcomes and
metadata fields were read; no response strings, judge rationales or skill
text were included in the analysis or committed output.
The sources are attributed below; scores/metadata are CC BY 4.0.

## Results

### 1. After adjustment, the composite has little detectable association

Unadjusted cell-weighted Spearman correlations are +0.067 (activation),
+0.070 (task score) and +0.057 (lift). The primary adjusted estimates are:

| Outcome | Change per +10 quality points | 95% repository-clustered CI |
|---|---:|---:|
| Activation (percentage points) | −0.423 | −1.529 to +0.684 |
| Task score (out of 100) | −0.276 | −1.128 to +0.575 |
| Lift (out of 100) | −0.188 | −0.970 to +0.595 |

All three point estimates change direction after adjustment, but the
intervals include zero. These estimates do not establish that higher quality
causes worse performance, nor do they exclude small associations.

| Specification | Activation effect | Task-score effect | Lift effect |
|---|---:|---:|---:|
| Early batch | +1.135 | +1.061 | +1.128 |
| Late batch | −0.887 | −0.643 | −0.546 |
| Nonempty task output | −0.681 | −0.457 | −0.364 |
| All responses nonempty | −0.719 | −0.606 | −0.405 |
| Exclude judge as candidate | −0.423 | −0.278 | −0.193 |
| Equal-skill weights | −0.463 | −0.296 | −0.212 |

Every displayed sensitivity interval includes zero (full intervals in
[results.json](results.json)). In the 52 separate model/batch strata,
activation estimates are positive in 28 and negative in 24, and task-score
estimates positive in 23 and negative in 29. These strata share skills and
repositories; the direction counts are descriptive, not 52 independent tests.

### 2. The threshold of 80 is nearly saturated in this evaluation

| Group | Evaluated cells | Unique skills | Mean activation (%) | Mean task score |
|---|---:|---:|---:|---:|
| Quality ≥80 | 251,897 | 15,242 | 43.93 | 36.86 |
| Quality <80 | 8,142 | 503 | 43.31 | 34.54 |

The threshold accepts 96.87% of evaluated cells and 96.81% of evaluated
skills. Among passing cells, **141,241 did not activate** (56.07%).
Among below-threshold cells, **3,526 activated** (43.31%) and 1,173
had task scores ≥80. These are cells, not distinct skills, and are not
the error rates of Pruf's structural linter. Aggregate results differ by
batch: early activation is 76.97% versus 76.33%, whereas late activation
is 30.70% versus 32.20%. Batch and evaluation selection complicate a
pooled interpretation. Thresholds 70 and 90 are provided as sensitivities,
not optimized cutoffs.

### 2a. Reviewer-requested unique-skill disagreement audit (2 January 2027)

The 141,241 nonactivation count in Section 2 refers to individual observed
runs, not unique skills. Grouping by canonical `skill_id` across **all**
eligible model/batch observations yields **3,027 of 15,242 high-quality
skills (19.86%) that never activated in any observed run**. These skills
account for 48,613 runs, and every one was observed on at least two distinct
models. The other 12,215 passing skills activated at least once; their
203,284 observations include the remaining 92,628 nonactivation runs.
There were no duplicated model/batch/skill cells in the pinned data, so
the run counts equal the cell counts here.

| Observed runs per skill | Quality ≥80 skills | Never activated |
|---|---:|---:|
| 1 | 0 | 0 |
| 2–4 | 1 | 1 |
| 5–9 | 11 | 1 |
| 10–19 | 14,927 | 3,023 |
| ≥20 | 303 | 2 |
| **Total** | **15,242** | **3,027** |

There were no singly observed high-quality skills; 3,025 of the 3,027
never-activated skills had at least ten runs. Exact run-count denominators,
the number of distinct models, and warning combinations are in
[skill-disagreements.json](skill-disagreements.json).

| Historical warning | Never activated (n=3,027) | Activated at least once (n=12,215) |
|---|---:|---:|
| W001 | 240 (7.93%) | 1,040 (8.51%) |
| W002 (missing author field) | 2,908 (96.07%) | 10,918 (89.38%) |
| W003 | 0 (0.00%) | 0 (0.00%) |
| W004 | 26 (0.86%) | 123 (1.01%) |
| W005 | 1,303 (43.05%) | 5,525 (45.23%) |
| W006 (empty section) | 110 (3.63%) | 456 (3.73%) |

Warnings are counted once per skill, are nonexclusive, and all high-quality
skills had known warning metadata. Thirty-seven never-activated skills
had no recorded historical warning. The most common warning combinations
were W002 alone (1,555) and W002 with W005 (1,024). W002 is common in
both groups; the contrast is descriptive, not causal or corrected for
coverage, model mix, batch, length, or repository. “Never” means only
within the released observations, not a permanent property of a skill.
Unequal observation coverage can influence the chance of observing any
activation. This post-review analysis uses aggregates only and does not
change the original regression estimates or propose a threshold change.

### 3. Independent repository-held-out prediction

Five deterministic group folds hold out whole source repositories, with
no repository appearing in training and test for a fold. Both designs use
the same model-by-batch, theme and log-length covariates. Only the augmented
model adds the quality score. For activation, continuous predictions are
clipped to the probability range before computing Brier loss; for task
score, root mean squared error is computed over all held-out cells.

| Out-of-repository loss (lower is better) | Covariates only | + quality |
|---|---:|---:|
| Activation Brier | 0.191157 | 0.191222 |
| Task-score RMSE | 30.0765 | 30.0831 |

Adding quality does not improve aggregate held-out loss. The absolute
differences are tiny. This is an internal cross-validation result,
not a statistical test of equal performance, and the test corpus is not
an external deployment sample. The five-fold losses are retained separately.

Reproduction note (2 January 2027): the unchanged analysis was rerun on
all 35 checksum-verified files with the pinned dependency versions.
All non-CV results agreed (maximum numerical difference 1.31e-10; all
non-floating values identical). The five fold sizes and repository counts
matched exactly, but fold losses did not reproduce byte-for-byte in this
environment. The recheck gave Brier 0.191115 → 0.191172 and RMSE
30.0601 → 30.0654, preserving the qualitative conclusion. Equal-size
repository assignment ties are one possible source, not confirmed.
Original losses are retained in results.json and recheck folds are
available in [cv-recheck.json](cv-recheck.json); no claim of identical
cross-environment folds is made.

### 4. Rule-level exploratory results

We model the documented ten historical rule indicators jointly with the
same controls, **without** the composite score. E001–E004 and W003 are
absent in the eligible evaluation; their coefficients are not identified,
rather than zero. The 5 remaining warning indicators had the following
adjusted task-score associations:

| Warning | Cells with rule | Score coefficient | 95% CI |
|---|---:|---:|---:|
| W001 | 24,618 | +0.59 | −2.47 to +3.64 |
| W002 | 236,733 | −7.56 | −13.86 to −1.26 |
| W004 | 3,014 | −1.08 | −4.66 to +2.50 |
| W005 | 118,432 | −0.09 | −2.71 to +2.53 |
| W006 | 15,526 | +2.71 | +0.84 to +4.57 |

W002 (missing author field) and W006 (empty section) are candidates for
further investigation: their task-score associations have opposite signs.
These are observational, jointly adjusted exploratory estimates, with
unadjusted intervals across multiple checks and outcomes. W002 is extremely
common and likely associated with repository patterns; W006's positive
association should not be interpreted as a benefit of empty sections.
No rule weights or release gates are modified.

## Proposed recommendation

1. Keep the quality number explicitly labeled **structural/lint quality**,
   not an empirically calibrated probability of activation or task success.
2. For a registry or automated gate, present model- and batch-specific
   observed behavior separately, with sample sizes and missing/empty-response
   counts. Do not market the threshold of 80 as a behavior guarantee.
3. Validate any reweighting of W002/W006 prospectively on repository-disjoint
   skills with multiple judges or independent human reviewers. Test on
   naturally selected, held-out libraries and keep the packaging objective
   distinct from a behavioral objective.

### Limitations

This is a retrospective observational release (July/August runs), not
evaluation of today's models or latest Pruf lint implementation. Coverage
is nonrandom, quality is static while model scores vary, and the metadata
may not exactly match the skill version observed by each model. The
dataset card documents substantial batch shifts, truncated context/output,
one LLM judge, and a high frequency of empty responses. The fixed
effects absorb mean differences, not every underlying distributional or
task-selection difference. The model assumes a linear association per
quality increment; scores are concentrated at the high end. Clustered
inference helps with correlation but may not capture shared provenance
between different repositories. The rule analysis is exploratory and no
causal score weighting is supported. A future independent experimental
study could distinguish structural quality, skill-selection behavior and
execution success.

## Reproduce

Python 3.12 with [pinned dependencies](requirements.txt) and approximately
370 MB of public input files. No model calls, API keys or GPU are required.

```sh
python -m venv .venv
.venv/bin/pip install -r requirements.txt
OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 .venv/bin/python analyze.py \
  --inputs /tmp/pruf-research-inputs --download --output /tmp/pruf-results.json
.venv/bin/python -m unittest -v test_analysis.py
OPENBLAS_NUM_THREADS=1 .venv/bin/python verify_primary.py --inputs /tmp/pruf-research-inputs
cmp /tmp/pruf-results.json results.json  # compare numeric results if BLAS/fold differences occur
.venv/bin/python skill_disagreements.py --inputs /tmp/pruf-research-inputs --output /tmp/skill-disagreements.json
.venv/bin/python verify_skill_disagreements.py --inputs /tmp/pruf-research-inputs --output /tmp/skill-disagreements.json
.venv/bin/python -m unittest -v test_skill_disagreements.py
cmp /tmp/skill-disagreements.json skill-disagreements.json
```

The downloader fetches only the 34 pinned extended Parquet shards and the
metadata Parquet, verifies size and SHA-256, and reads selected columns.
No third-party text is redistributed. Input manifests, complete numerical
results, and source code accompany this report. Run in the directory
containing this README. Small numerical differences across BLAS builds can
occur. Six offline tests cover synthetic coefficients, aliased rules,
independent weighted least squares, repository-fold denominators, threshold
partitions and the published funnel. A full-data independent QR-based
least-squares solve reproduced all three primary estimates within 3e-11.

Sources:
- Dipankar Sarkar / AgentSkillsPro, [Skills Corpus](https://doi.org/10.57967/hf/12342)
  ([pinned metadata](https://huggingface.co/datasets/agentskillspro/skills-corpus/tree/1ac0b7067fd4196dcf651cea85e9c2dcd281e48f)).
- Dipankar Sarkar / AgentSkillsPro, [Skill × Model Eval Runs](https://doi.org/10.57967/hf/12344)
  ([pinned runs](https://huggingface.co/datasets/agentskillspro/skill-eval-runs/tree/9d78aa82fdcd48b51a4835911427ac988a0cec9a)).

AI assistance: OpenAI Codex assisted with analysis design, implementation,
testing and report drafting. This is a contribution for maintainer review;
no independent expert validation or separate human grading is claimed.
