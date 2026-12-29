import json,subprocess,statistics,math
items=json.load(open('bench.json'))
def hira(s):
 return ''.join(chr(ord(c)-96) if 'ァ'<=c<='ヶ' else c for c in s)
ys=[hira(x['input']) for x in items]
assert len(ys)==200 and all('\n' not in s and '|' not in s for s in ys)
ak=subprocess.run(['akaza/target/release/examples/probe'],input='\n'.join(ys)+'\n',text=True,capture_output=True,check=True,timeout=40)
print(ak.stderr[-120:],flush=True)
lines=ak.stdout.splitlines()
assert len(lines)==1000
jobs=[]
for x,y,line in zip(items,ys,lines[::5],strict=True):
 a=line.split('\t');assert a[0]==y
 l=x['context_text'] or ''
 p=('\uee02'+l[-40:] if l else '')+'\uee00'+x['input']+'\uee01'
 jobs.append('\t'.join([p]+a[4:]))
stats=[]
for offset in range(0,200,25):
 batch=jobs[offset:offset+25]
 proc=subprocess.run(['./score'],input='\n'.join(batch)+'\n',text=True,capture_output=True,timeout=120)
 if proc.returncode: raise RuntimeError(proc.stderr[-400:])
 assert len(proc.stdout.splitlines())==len(batch)
 for i,s in enumerate(proc.stdout.splitlines(),offset):
  x=items[i];g=x['expected_output'];a=lines[i*5].split('\t');pool=a[4:]
  dt,h,*scores,rt=s.split('\t');assert len(scores)==len(pool)
  try: z=bytes.fromhex(h).decode()
  except ValueError: z=None
  best=pool[max(range(len(pool)),key=lambda k:float(scores[k]))]
  gate=z if z in pool else a[4]
  stats.append([bool(x['context_text']),a[4] in g,bool(set(g)&set(a[3].split('|'))),bool(set(g)&set(pool)),z in g,best in g,gate in g,z is None,z in pool,int(dt),int(rt),int(a[1]),a[4] not in g and gate in g,a[4] in g and gate not in g])
 print(offset+len(batch),flush=True)
json.dump(stats,open('public-stats.json','w'))
for name,group in [('all',stats),('no context',[s for s in stats if not s[0]]),('left',[s for s in stats if s[0]])]:
 print(name,[sum(c) if i not in (9,10,11) else (statistics.median(c),sorted(c)[math.ceil(.95*len(c))-1]) for i,c in enumerate(zip(*group))])
