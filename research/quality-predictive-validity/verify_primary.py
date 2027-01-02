"""Independent QR cross-check of the full-data primary point estimates."""
import argparse
import json
from pathlib import Path

import numpy as np
from scipy.linalg import lstsq

from analyze import HERE, MODELS, load, design

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--inputs", required=True, type=Path)
    args = p.parse_args()
    df, _ = load(args.inputs)
    x, names = design(df, ("quality10",))
    beta = lstsq(x, df[MODELS].to_numpy(float), lapack_driver="gelsy")[0]
    rows = json.loads((HERE / "results.json").read_text())["effects"]
    expected = [r["point"] for r in rows if r["specification"] == "primary"]
    actual = beta[names.index("quality10")]
    np.testing.assert_allclose(actual, expected, rtol=1e-8, atol=1e-8)
    print("Independent QR point estimates:", actual)
    print("Maximum absolute difference:", np.max(np.abs(actual - expected)))
