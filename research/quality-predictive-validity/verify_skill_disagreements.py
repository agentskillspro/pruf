"""Independent set/count-based cross-check on raw pinned Parquet columns."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path

import pyarrow.parquet as pq

from analyze import HERE, verify_inputs


def verify(root, output):
    files=verify_inputs(root)
    meta_path=next(p for repo,p in files if repo=="skills-corpus")
    meta={row["skill_id"]:row for row in pq.read_table(meta_path,columns=[
        "skill_id","pruf_quality","pruf_warning_codes"]).to_pylist()}
    observed=Counter()
    activated=set()
    models=defaultdict(set)
    nonactivation=0
    for repo,path in files:
        if repo!="skill-eval-runs":
            continue
        for batch in pq.ParquetFile(path).iter_batches(columns=["skill_id","status","activated","model"]):
            for row in batch.to_pylist():
                assert row["status"]=="ok" and isinstance(row["activated"],bool)
                key=row["skill_id"]
                assert key in meta and meta[key]["pruf_quality"] is not None
                observed[key]+=1
                models[key].add(row["model"])
                if row["activated"]:
                    activated.add(key)
                elif meta[key]["pruf_quality"]>=80:
                    nonactivation+=1
    high={k for k in observed if meta[k]["pruf_quality"]>=80}
    never=high-activated
    actual=json.loads(output.read_text())
    assert actual["all_evaluated"]=={"skills":len(observed),"runs":sum(observed.values())}
    assert actual["high_quality"]=={"skills":len(high),"runs":sum(observed[k] for k in high)}
    assert actual["high_quality_never_activated"]=={"skills":len(never),"runs":sum(observed[k] for k in never)}
    assert actual["high_quality_nonactivation_runs"]==nonactivation
    assert actual["never_activated_multiple_models"]["skills"]==sum(len(models[k])>=2 for k in never)
    counts=Counter(observed[k] for k in never)
    assert {row["runs_per_skill"]:row["never_activated_skills"] for row in actual["by_exact_run_count"] if row["never_activated_skills"]}==dict(counts)
    for row in actual["warnings_by_skill"]:
        for label, group in [("never",never),("ever",high & activated)]:
            known=[meta[k]["pruf_warning_codes"] for k in group if meta[k]["pruf_warning_codes"] is not None]
            assert row[label+"_known"]==len(known)
            assert row[label+"_present"]==sum(row["warning"] in v for v in known)
    codes={c for k in high for c in (meta[k]["pruf_warning_codes"] or [])}
    assert codes <= {row["warning"] for row in actual["warnings_by_skill"]}
    print(f"Independent raw-row audit: {len(never):,}/{len(high):,}; {sum(observed[k] for k in never):,} runs; warning counts and exact run distribution agree.")


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--inputs",type=Path,required=True)
    p.add_argument("--output",type=Path,default=HERE/"skill-disagreements.json")
    a=p.parse_args()
    verify(a.inputs,a.output)
