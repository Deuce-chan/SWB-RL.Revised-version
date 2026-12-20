"""Audit historical batches without enabling rotated packs in the live DB."""
import io
import sqlite3
import subprocess
import zipfile
from pathlib import Path
from tempfile import TemporaryDirectory
from contextlib import closing, contextmanager

from scripts.report_rule_coverage import _build_coverage_report
from scripts.rotation_snapshot import select_sets


def archive_coverage():
    with TemporaryDirectory() as folder:
        snapshot = Path(folder) / "cards.sqlite3"
        with closing(sqlite3.connect("data/cards.sqlite3")) as source:
            with closing(sqlite3.connect(snapshot)) as db:
                source.backup(db)
                select_sets(db, range(10))
        return _build_coverage_report(str(snapshot), "data/rules")


@contextmanager
def historical_replay_assets(*, include_engine=False):
    """Read the original replay inputs without replacing live training files."""
    commit = "193e704ad46d81c9f7e0a017cf58f722e2fd3f7a"
    inputs = ["data/cards.sqlite3", "data/rules", "data/reports/rule_coverage.json",
              "data/audits/training_catalog_exclusions.json"]
    if include_engine:
        inputs.extend(["swb", "scripts"])
    archive = subprocess.check_output(["git", "archive", "--format=zip", commit, *inputs])
    with TemporaryDirectory() as temp, zipfile.ZipFile(io.BytesIO(archive)) as bundle:
        root = Path(temp)
        for entry in bundle.namelist():
            if entry.endswith((".sqlite3", ".json", ".py")):
                target = root / entry
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(bundle.read(entry))
        yield root / "data"
