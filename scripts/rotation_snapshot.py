"""Create an isolated rotation database and matching coverage report."""
import json,sqlite3,sys,shutil
from pathlib import Path
from scripts.report_rule_coverage import _build_coverage_report,write_json_report

def select_sets(db, packs):
    allowed={10000+v for v in packs}
    available={r[0] for r in db.execute("select id from card_sets where id!=90000")}
    if not allowed or not allowed<=available:
        raise ValueError("Unknown or empty pack selection")
    with db:
        db.executemany("update card_sets set is_collectible=? where id=?",[(int(x in allowed),x) for x in available|{90000}])

if __name__=='__main__':
    packs=json.loads(Path(sys.argv[1]).read_text(encoding='utf-8-sig'))
    out=Path(sys.argv[2])
    out.mkdir(parents=True,exist_ok=False)
    db=out/'cards.sqlite3'
    shutil.copyfile('data/cards.sqlite3',db)
    conn=sqlite3.connect(db)
    try:
        select_sets(conn,packs)
    finally:
        conn.close()
    report = _build_coverage_report(str(db), 'data/rules')
    print(sum(card['is_collectible'] for card in report['classifications'].values()))
    write_json_report(report, str(out / 'rule_coverage.json'))
