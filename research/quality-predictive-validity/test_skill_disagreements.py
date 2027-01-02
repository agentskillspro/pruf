"""Synthetic controls for the unique-skill reviewer audit."""
import unittest

import pandas as pd

from skill_disagreements import WARNINGS, summarize


class SkillDisagreementTests(unittest.TestCase):
    def test_mixed_coverage_and_boundary(self):
        rows=[]
        for skill, quality, activations, model, warning in [
            ("single",80,[0],["a"],1),
            ("repeat",99,[0,0],["a","b"],0),
            ("sometimes",90,[0,100],["a","b"],1),
            ("low",79,[0],["a"],1),
            ("active",80,[100],["a"],None),
        ]:
            for a,m in zip(activations,model):
                rows.append({"skill_id":skill,"pruf_quality":quality,"activated":a,"model":m,
                             **{r:(warning if r=="W002" else 0) for r in WARNINGS}})
        df=pd.DataFrame(rows)
        s=summarize(df,{"duplicate_rows_beyond_first":0,"eligible_runs_before_collapse":len(df)})
        self.assertEqual(s["high_quality"],{"skills":4,"runs":6})
        self.assertEqual(s["high_quality_never_activated"],{"skills":2,"runs":3})
        self.assertEqual(s["high_quality_ever_activated"],{"skills":2,"runs":3})
        self.assertEqual(s["high_quality_nonactivation_runs"],4)
        self.assertEqual(s["never_activated_multiple_runs"],{"skills":1,"runs":2})
        self.assertEqual(s["never_activated_multiple_models"],{"skills":1,"runs":2})
        self.assertEqual(s["never_warning_patterns"],{"W002":1,"(none)":1})
        w=next(r for r in s["warnings_by_skill"] if r["warning"]=="W002")
        self.assertEqual((w["never_present"],w["never_known"],w["ever_present"],w["ever_known"],w["ever_missing"]),(1,2,1,1,1))
        self.assertEqual(sum(r["never_activated_skills"] for r in s["by_exact_run_count"]),2)
        self.assertEqual(sum(r["skills"] for r in s["by_run_count_bin"]),4)

    def test_collapsed_duplicates_rejected(self):
        with self.assertRaisesRegex(ValueError,"unique model"):
            summarize(pd.DataFrame(),{"duplicate_rows_beyond_first":1,"eligible_runs_before_collapse":2})

    def test_inconsistent_metadata_rejected(self):
        df=pd.DataFrame({"skill_id":["a","a"],"activated":[0,100],"pruf_quality":[80,90],
                         "model":["a","b"],**{r:[0,0] for r in WARNINGS}})
        with self.assertRaisesRegex(ValueError,"Inconsistent metadata"):
            summarize(df,{"duplicate_rows_beyond_first":0,"eligible_runs_before_collapse":2})


if __name__=="__main__":
    unittest.main()
