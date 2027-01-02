"""Controls against regressions, including independent least squares verification."""
import json
import unittest
import numpy as np
import pandas as pd
from scipy.linalg import lstsq
from analyze import design, fit, cv, threshold_table, load, MODELS, HERE


class RegressionTests(unittest.TestCase):
    def setUp(self):
        rng=np.random.default_rng(20261214)
        n=600
        self.df=pd.DataFrame({"repo":np.repeat([f"r{i}" for i in range(30)],20),
                              "model_phase":rng.choice(["a|early","b|late"],n),
                              "theme_label":rng.choice(["x","y","z"],n),
                              "quality10":rng.uniform(5,10,n),
                              "log_tokens":rng.uniform(4,9,n)})
        self.df["skill_id"]=[f"s{i}" for i in range(n)]
        self.df["phase"]=self.df.model_phase.str.split("|").str[-1]
        self.df["pruf_quality"]=self.df.quality10*10
        for i,k in enumerate(MODELS):
            self.df[k]=20+(i+1)*self.df.quality10+0.3*self.df.log_tokens+2*(self.df.theme_label=="x")
        self.df["zero"]=0.

    def test_known_effect(self):
        rows=fit(self.df)
        for i,row in enumerate(rows):
            self.assertAlmostEqual(row["point"],i+1,places=8)
            self.assertTrue(row["identified"])

    def test_aliased_coefficient_not_reported_as_zero(self):
        rows=fit(self.df,("quality10","zero"))
        self.assertTrue(all(r["point"] is None for r in rows if r["feature"]=="zero"))

    def test_independent_weighted_lstsq(self):
        weight=np.linspace(.1,2.,len(self.df))
        x,names=design(self.df,("quality10",))
        z=x*np.sqrt(weight[:,None])
        beta=lstsq(z,self.df[MODELS].to_numpy()*np.sqrt(weight[:,None]))[0]
        for i,row in enumerate(fit(self.df,weight=weight)):
            self.assertAlmostEqual(row["point"],beta[names.index("quality10"),i],places=8)

    def test_group_cv_complete_denominator(self):
        rows=cv(self.df)
        self.assertEqual(sum(r["test_cells"] for r in rows),len(self.df))
        self.assertEqual(sum(r["test_repos"] for r in rows),30)
        self.assertEqual(len(rows),5)

    def test_threshold_partition(self):
        for q in (70,80,90):
            rows=[r for r in threshold_table(self.df) if r["phase"]=="all" and r["threshold"]==q]
            self.assertEqual(sum(r["cells"] for r in rows),len(self.df))
            self.assertAlmostEqual(sum(r["coverage"] for r in rows),1.)

    def test_published_funnel_and_gate(self):
        d=json.loads((HERE/"results.json").read_text())
        self.assertEqual(d["funnel"]["raw_extended_rows"],260039)
        self.assertEqual(d["funnel"]["analysis_skills"],15745)
        self.assertEqual(d["funnel"]["unmatched_metadata_rows"],0)
        self.assertEqual(d["funnel"]["duplicate_rows_beyond_first"],0)
        n=sum(r["cells"] for r in d["thresholds"] if r["phase"]=="all" and r["threshold"]==80)
        self.assertEqual(n,260039)
        self.assertEqual(sum(r["test_cells"] for r in d["cv_by_repo"]),n)


if __name__=="__main__":
    unittest.main()
