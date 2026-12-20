from pathlib import Path
import json,csv,re,sys
from swb.db.repository import CardRepository
from swb.rl.catalog import TrainableCardCatalog
def read(p): return json.loads(Path(p).read_bytes())
def clear(t): return re.sub(r'<[^>]*>|\s','',t or '')
def table(name,head,rows):
 with (out/name).open('w',encoding='utf-8-sig',newline='') as f:
  w=csv.writer(f);w.writerow(head.split());w.writerows(rows)
out=Path(sys.argv[1])
out.mkdir(exist_ok=True)
d=read('data/backups/portal_rotation_1218.json')
old={str(c['card_id']):c for c in read('data/backups/pre_rotation_20261218/shadowverse_cards.json')}
local={str(c['card_id']):c for c in read('shadowverse_cards.json')}
db=CardRepository('data/cards.sqlite3')
cat=TrainableCardCatalog.from_repository(db)
hits=read('data/backups/rotation_hits.json') if Path('data/backups/rotation_hits.json').exists() else {}
ids=set(map(str,d['sort_card_id_list']))
pool={str(c.card_id) for c in db.all_cards() if c.is_collectible}
rules=read('data/reports/rule_coverage.json')['classifications']
import ast
failures=[];bad={}
log=Path('data/backups/rotation_test.log').read_text('utf8')
for section in re.split(r'={60,}\n',log)[1:]:
 match=re.match(r'(FAIL|ERROR): (\w+) \(([\w.]+)\)',section)
 if not match:continue
 kind,fn,where=match.groups()
 path=Path('tests')/(where.split('.')[0]+'.py')
 src=path.read_text('utf-8-sig') if path.exists() else ''
 matches=re.findall(r'(?ms)^ +def '+fn+r'\(.*?(?=^ +def |^class |\Z)',src)
 found=sorted(set(re.findall(r'\b1\d{7}\b','\n'.join(matches)))&ids)
 for cid in found: bad.setdefault(cid,[]).append(where)
 error=re.search(r'(?m)^\w+Error:.*',section)
 failures.append([kind,where,' '.join(found),error.group()[:180] if error else 'ログ参照'])
table('failures.csv','結果 テスト 参考ID エラー概要',failures)
print(len(failures),len(bad))
rows=[];refs=[];issues=[];diffs=[]
def text(x):return clear(''.join(v.get('text_jpn','') for v in x['skill_texts']))
for i in sorted(ids|pool):
 x=local[i]; c=d['card_details'][i]['common']; name=c['name']
 key=[x['card_set_id']-10000,i,name]
 changes=[]
 if i in old:
  for k in ('cost','atk','life'):
   if old[i][k]!=x[k]:changes.append(f"{k} {old[i][k]}→{x[k]}")
  if text(old[i])!=text(x):changes.append('日本語能力文')
 if changes:diffs.append(key+[' / '.join(changes)])
 mismatch=[k for k in ('card_set_id','cost','atk','life','class','type') if (x[k] or 0)!=(({1:1,2:2,3:2,4:3}[c[k]] if k=='type' else c[k]) or 0)]
 if clear(x['name_jpn'])!=clear(name):mismatch.append('名前')
 if text(x)!=clear(c['skill_text']):mismatch.append('能力文の表記・内容')
 rel=d['cards'].get(i,{})
 related=[]
 for j in rel.get('related_card_ids',[]):
  target=d['card_details'][str(j)]['common']
  related.append(str(j))
  refs.append(key+['トークン' if target['is_token'] else '関連カード',j,target['name'],'登録済' if j in cat.cards_by_id else '要確認'])
 for j in rel.get('specific_effect_card_ids',[]):
  kind=d['specific_effect_card_info'][str(j)]['specific_effect_type']
  related.append(str(j))
  refs.append(key+['特殊効果 '+str(kind),j,'クレスト候補' if kind==1 else '','別管理'])
 for n in set(re.findall('クレスト：([^』」\\n]+)',clear(c['skill_text']))):
  refs.append(key+['クレスト明記','',n,'本文参照'])
 if i not in pool:issues.append(key+['収録範囲','公式の対象フラグは有効。第1弾の例外として含めるか'])
 if changes:issues.append(key+['変更点',' / '.join(changes)+' の現行動作を再検証'])
 if mismatch:issues.append(key+['データ差分',' / '.join(mismatch)+' を原文と照合。表記差を含む'])
 result=rules[i]['coverage']
 rows.append(key+[d['card_set_names'][str(c['card_set_id'])], '対象' if i in ids else '対象外','対象' if i in pool else '対象外','登録済' if int(i) in cat.cards_by_id else 'なし',' / '.join(mismatch) or '一致',result,'現行効果未認定','候補' if int(i) in cat.exact_collectible_ids else '対象外',' / '.join(related),len(bad.get(i,[])),len(hits.get(i,[])),' / '.join(hits.get(i,[]))])
table('progress.csv','弾 ID カード名 収録パック 公式 ローカル データ登録 基本値と日本語文の差 効果実装判定 効果テスト 学習候補 関連ID 失敗等テスト内ID言及数 成功テスト内ID言及数 参考テスト',rows)
table('references.csv','弾 ID カード名 関係 関連ID 参照名 登録状況',refs)
table('review.csv','弾 ID カード名 分類 確認事項',issues)
table('changes.csv','弾 ID カード名 旧版との差',diffs)
print(len(rows),len(refs),len(issues),len(diffs),sum(bool(r[-1]) for r in rows),sum(r[7]!='一致' for r in rows))
