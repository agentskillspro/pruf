"""Reviewer-requested descriptive unique-skill audit, using the pinned analysis inputs."""
import argparse
import json
from pathlib import Path

import pandas as pd

from analyze import HERE, RULES, load

WARNINGS = [rule for rule in RULES if rule.startswith("W")]


def summarize(df, funnel):
    # For this exact release, one eligible run maps to one model/phase/skill cell.
    # Do not label collapsed cells as runs if a future dataset has duplicates.
    if funnel["duplicate_rows_beyond_first"] or len(df) != funnel["eligible_runs_before_collapse"]:
        raise ValueError("Run-level counts require unique model/phase/skill cells")
    if not df.activated.isin([0, 100]).all():
        raise ValueError("Expected binary activation in percentage units")
    g = df.groupby("skill_id", sort=True)
    fields = ["pruf_quality", *WARNINGS]
    if g[fields].nunique(dropna=False).gt(1).any().any():
        raise ValueError("Inconsistent metadata within skill")
    s = g.agg(runs=("activated", "size"), ever_activated=("activated", "max"),
              models=("model", "nunique"), **{field: (field, "first") for field in fields})
    high = s[s.pruf_quality.ge(80)]
    never = high[high.ever_activated.eq(0)]
    ever = high[high.ever_activated.gt(0)]
    def count(x):
        return {"skills": len(x), "runs": int(x.runs.sum())}
    # Exact coverage counts, plus mutually exclusive bins for convenient reporting.
    by_runs = []
    for n, x in high.groupby("runs", sort=True):
        y = x[x.ever_activated.eq(0)]
        by_runs.append({"runs_per_skill": int(n), "high_quality_skills": len(x),
                        "never_activated_skills": len(y), "never_activated_runs": int(y.runs.sum())})
    bins = []
    for lo, hi in [(1,1),(2,4),(5,9),(10,19),(20,None)]:
        group = high[(high.runs.ge(lo)) & (high.runs.le(hi) if hi is not None else True)]
        bins.append({"min_runs":lo,"max_runs":hi, **count(group),
                     "never_activated_skills":int(group.ever_activated.eq(0).sum())})
    warnings = []
    for rule in WARNINGS:
        row = {"warning":rule}
        for label, group in [("never", never), ("ever", ever)]:
            row[label+"_present"] = int(group[rule].eq(1).sum())
            row[label+"_known"] = int(group[rule].notna().sum())
            row[label+"_missing"] = int(group[rule].isna().sum())
        warnings.append(row)
    # Report missing warnings separately; don't treat unknown metadata as zero warnings.
    complete = never.dropna(subset=WARNINGS)
    patterns = {}
    for _, row in complete.iterrows():
        key = ",".join(rule for rule in WARNINGS if row[rule] == 1) or "(none)"
        patterns[key] = patterns.get(key, 0) + 1
    return {"all_evaluated":count(s), "high_quality":count(high),
            "high_quality_never_activated":count(never), "high_quality_ever_activated":count(ever),
            "high_quality_nonactivation_runs":int(df.pruf_quality.ge(80).mul(df.activated.eq(0)).sum()),
            "never_activated_multiple_runs":count(never[never.runs.ge(2)]),
            "never_activated_multiple_models":count(never[never.models.ge(2)]),
            "by_exact_run_count":by_runs, "by_run_count_bin":bins,
            "warnings_by_skill":warnings, "never_warning_patterns":patterns,
            "never_incomplete_warning_metadata":len(never)-len(complete)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs",type=Path,required=True)
    parser.add_argument("--download",action="store_true")
    parser.add_argument("--output",type=Path,default=HERE/"skill-disagreements.json")
    args=parser.parse_args()
    df,funnel=load(args.inputs,args.download)
    result=summarize(df,funnel)
    args.output.write_text(json.dumps(result,indent=2,sort_keys=True,allow_nan=False)+"\n")
