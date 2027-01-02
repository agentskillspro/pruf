"""Issue #19: retrospective quality-validity analysis using pinned score columns."""
import argparse
import concurrent.futures
import hashlib
import json
from pathlib import Path
import urllib.request

import numpy as np
import pandas as pd
import pyarrow.parquet as pq
from scipy.stats import spearmanr, t
from sklearn.model_selection import GroupKFold

HERE = Path(__file__).resolve().parent
MODELS = ["activated", "eval_score", "lift100"]
RULES = ["E001", "E002", "E003", "E004", "W001", "W002", "W003", "W004", "W005", "W006"]
CUTOFF = pd.Timestamp("2026-07-25", tz="UTC")
META = ["skill_id", "repo", "theme_label", "pruf_quality", "pruf_token_count",
        "pruf_error_codes", "pruf_warning_codes"]
RUNS = ["model", "judge", "skill_id", "status", "activated", "lift", "eval_score",
        "len_baseline", "len_withskill", "len_taskout", "ts"]


def verify_inputs(root, download=False):
    entries = json.loads((HERE / "inputs-manifest.json").read_text())
    def one(row):
        path = root / row["repo"] / row["path"]
        if not path.exists() and download:
            path.parent.mkdir(parents=True, exist_ok=True)
            url = f'https://huggingface.co/datasets/agentskillspro/{row["repo"]}/resolve/{row["revision"]}/{row["path"]}'
            temporary = path.with_suffix(".partial")
            with urllib.request.urlopen(url, timeout=120) as resp, temporary.open("wb") as out:
                while block := resp.read(1 << 20):
                    out.write(block)
            temporary.replace(path)
        with path.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        if path.stat().st_size != row["bytes"] or digest != row["sha256"]:
            raise ValueError(f"Input mismatch: {row['repo']}/{row['path']}")
        return row["repo"], path
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        return list(pool.map(one, entries))


def load(root, download=False):
    entries = verify_inputs(root, download)
    meta_path = next(p for repo, p in entries if repo == "skills-corpus")
    meta = pq.read_table(meta_path, columns=META).to_pandas()
    if not meta.skill_id.is_unique or meta.skill_id.isna().any():
        raise ValueError("Metadata must have unique nonmissing skill_id")
    for rule in RULES:
        col = "pruf_error_codes" if rule.startswith("E") else "pruf_warning_codes"
        meta[rule] = meta[col].map(lambda x: float(rule in x) if x is not None else np.nan)
    meta = meta.drop(columns=["pruf_error_codes", "pruf_warning_codes"])
    frames = [pq.read_table(path, columns=RUNS).to_pandas() for repo, path in entries
              if repo == "skill-eval-runs"]
    runs = pd.concat(frames, ignore_index=True)
    funnel = {"metadata_skills": len(meta), "raw_extended_rows": len(runs),
              "raw_models": runs.model.nunique(), "raw_skills": runs.skill_id.nunique()}
    runs["ts"] = pd.to_datetime(runs.ts, utc=True)
    runs["phase"] = np.where(runs.ts < CUTOFF, "early", "late")
    valid = (runs.status.eq("ok") & runs.ts.notna() & runs.model.notna()
             & runs.skill_id.notna() & runs.activated.isin([True, False])
             & runs.eval_score.between(0, 100) & runs.lift.between(0, 1)
             & runs.len_taskout.ge(0) & runs.len_baseline.ge(0) & runs.len_withskill.ge(0))
    funnel["invalid_or_incomplete_run_rows"] = int((~valid).sum())
    runs = runs.loc[valid].copy()
    runs["activated"] = runs.activated.astype(float) * 100
    runs["lift100"] = runs.lift * 100
    runs["task_nonempty"] = runs.len_taskout.gt(0)
    runs["all_nonempty"] = runs[["len_taskout", "len_baseline", "len_withskill"]].gt(0).all(axis=1)
    runs["judge_self"] = runs.model.eq(runs.judge)
    runs["judge_missing"] = runs.judge.isna()
    funnel["judge_missing_rows"] = int(runs.judge_missing.sum())
    joined = runs.merge(meta, on="skill_id", how="left", validate="many_to_one", indicator=True)
    funnel["unmatched_metadata_rows"] = int(joined._merge.ne("both").sum())
    joined = joined[joined._merge.eq("both")].drop(columns="_merge")
    good = (joined.pruf_quality.between(0,100) & joined.pruf_token_count.ge(0)
            & joined.repo.notna() & joined.theme_label.notna())
    funnel["missing_or_invalid_covariate_rows"] = int((~good).sum())
    joined = joined.loc[good].copy()
    keys = ["model", "phase", "skill_id"]
    funnel["eligible_runs_before_collapse"] = len(joined)
    funnel["duplicate_rows_beyond_first"] = int(joined.duplicated(keys).sum())
    # All metadata is constant within skill by construction. Do not select on outcomes.
    agg = {k:"mean" for k in MODELS}
    agg.update({"task_nonempty":"all","all_nonempty":"all","judge_self":"any",
                "judge_missing":"any", **{k:"first" for k in
                ["repo","theme_label","pruf_quality","pruf_token_count",*RULES]}})
    df = joined.groupby(keys, sort=True, as_index=False).agg(agg)
    df["model_phase"] = df.model + "|" + df.phase
    df["log_tokens"] = np.log1p(df.pruf_token_count)
    df["quality10"] = df.pruf_quality / 10.
    funnel.update({"analysis_model_phase_skill_cells":len(df), "analysis_skills":df.skill_id.nunique(),
                   "analysis_repos":df.repo.nunique(), "analysis_models":df.model.nunique(),
                   "analysis_model_phases":df.model_phase.nunique(),
                   "empty_task_cells":int((~df.task_nonempty).sum()),
                   "any_empty_response_cells":int((~df.all_nonempty).sum()),
                   "early_cells":int(df.phase.eq("early").sum()),
                   "late_cells":int(df.phase.eq("late").sum())})
    return df, funnel


def design(df, features=()):
    categorical = pd.get_dummies(df[["model_phase","theme_label"]], drop_first=True,
                                 dtype=float)
    names = ["intercept", "log_tokens", *features, *categorical.columns.tolist()]
    x = np.column_stack([np.ones(len(df)), df.log_tokens, *[df[k] for k in features],
                         categorical.to_numpy()])
    return x, names


def fit(df, features=("quality10",), weight=None):
    """OLS/WLS plus CR1 repository-clustered sandwich, using common design."""
    x, names = design(df, features)
    y = df[MODELS].to_numpy(float)
    w = np.ones(len(df)) if weight is None else np.asarray(weight,float)
    xw = x * np.sqrt(w)[:,None]
    gram = xw.T @ xw
    inv = np.linalg.pinv(gram, hermitian=True, rcond=1e-11)
    rank = np.linalg.matrix_rank(gram, tol=np.linalg.norm(gram,2)*1e-11)
    beta = inv @ (x.T @ (w[:,None]*y))
    residual = y - x @ beta
    cluster, levels = pd.factorize(df.repo, sort=True)
    g, n = len(levels), len(x)
    if g <= 1 or n <= rank: raise ValueError("insufficient independent clusters")
    factor = (g/(g-1))*((n-1)/(n-rank))
    critical = t.ppf(.975,g-1)
    rows = []
    # Identify exact/near aliases rather than claiming a unique coefficient.
    projector = inv @ gram
    for j,outcome in enumerate(MODELS):
        scores = np.zeros((g,x.shape[1]))
        np.add.at(scores,cluster,x*(w*residual[:,j])[:,None])
        sandwich = inv @ (scores.T @ scores) @ inv * factor
        se = np.sqrt(np.maximum(0,np.diag(sandwich)))
        for feature in features:
            k = names.index(feature)
            identified = np.linalg.norm(projector[k]-np.eye(len(names))[k]) < 1e-5
            rows.append({"outcome":outcome,"feature":feature,"n":n,"repos":g,
                         "point":float(beta[k,j]) if identified else None,
                         "lo":float(beta[k,j]-critical*se[k]) if identified else None,
                         "hi":float(beta[k,j]+critical*se[k]) if identified else None,
                         "identified":bool(identified)})
    return rows


def threshold_table(df):
    rows=[]
    for phase in ["all","early","late"]:
        d=df if phase=="all" else df[df.phase.eq(phase)]
        for q in [70,80,90]:
            for group,mask in [("pass",d.pruf_quality.ge(q)),("below",d.pruf_quality.lt(q))]:
                x=d[mask]
                rows.append(dict(phase=phase,threshold=q,group=group,cells=len(x),
                                 skills=x.skill_id.nunique(),repo_count=x.repo.nunique(),
                                 coverage=len(x)/len(d),activation=x.activated.mean(),
                                 score=x.eval_score.mean(),lift=x.lift100.mean(),
                                 nonactivation=(100-x.activated).mean(),
                                 high_score=int((x.eval_score>=80).sum())))
    return rows


def cv(df):
    x,names=design(df,("quality10",))
    base=np.delete(x,names.index("quality10"),axis=1)
    y=df[["activated","eval_score"]].to_numpy(float)
    groups=df.repo.to_numpy()
    results=[]
    for fold,(train,test) in enumerate(GroupKFold(n_splits=5).split(x,y,groups),1):
        if set(groups[train])&set(groups[test]):raise AssertionError("group leakage")
        out={"fold":fold,"test_cells":len(test),"test_repos":len(set(groups[test]))}
        for name,mat in [("base",base),("quality",x)]:
            a=mat[train];b=y[train]; coef=np.linalg.pinv(a.T@a,hermitian=True,rcond=1e-11)@(a.T@b)
            pred=mat[test]@coef
            out[name+"_brier"]=float(np.mean((np.clip(pred[:,0],0,100)/100-y[test,0]/100)**2))
            out[name+"_mse"]=float(np.mean((pred[:,1]-y[test,1])**2))
        results.append(out)
    return results


def analyze(df,funnel):
    effect=[]
    subsets=[("primary",df,None),("early",df[df.phase.eq("early")],None),
             ("late",df[df.phase.eq("late")],None),
             ("nonempty_task",df[df.task_nonempty],None),
             ("all_responses_nonempty",df[df.all_nonempty],None),
             ("exclude_judge_candidate",df[~df.judge_self],None),
             ("equal_skill_weight",df,1/df.groupby("skill_id").skill_id.transform("size"))]
    for name,d,w in subsets:
        effect += [dict(specification=name,**r) for r in fit(d,weight=w)]
    per_model=[]
    for (m,phase),d in df.groupby(["model","phase"],sort=True):
        if d.repo.nunique()>=10 and d.quality10.nunique()>1:
            per_model += [dict(model=m,phase=phase,**r) for r in fit(d)]
    rule_d=df.dropna(subset=RULES)
    rule_effect=fit(rule_d,tuple(RULES))
    rule_support=[dict(rule=k,cells=int(rule_d[k].sum()),skills=rule_d.loc[rule_d[k].eq(1),"skill_id"].nunique()) for k in RULES]
    raw={outcome:float(spearmanr(df.pruf_quality,df[outcome]).statistic) for outcome in MODELS}
    gate=threshold_table(df)
    cross=cv(df)
    disagg=[]
    for (m,phase),d in df.groupby(["model","phase"],sort=True):
        high=d[d.pruf_quality.ge(80)]; low=d[d.pruf_quality.lt(80)]
        disagg.append({"model":m,"phase":phase,"high_cells":len(high),
                       "high_not_activated":int(high.activated.eq(0).sum()),
                       "low_cells":len(low),"low_activated":int(low.activated.eq(100).sum()),
                       "low_score_ge80":int(low.eval_score.ge(80).sum())})
    return {"funnel":funnel,"raw_spearman_cell_weighted":raw,"effects":effect,
            "per_model_phase":per_model,"thresholds":gate,"rule_support":rule_support,
            "rule_adjusted_effects":rule_effect,"cv_by_repo":cross,
            "disagreements":disagg}


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs",type=Path,required=True)
    parser.add_argument("--download",action="store_true")
    parser.add_argument("--output",type=Path,default=HERE/"results.json")
    args=parser.parse_args()
    df,funnel=load(args.inputs,args.download)
    result=analyze(df,funnel)
    args.output.write_text(json.dumps(result,indent=2,sort_keys=True,allow_nan=False)+"\n")
    print(json.dumps(funnel,indent=2))
