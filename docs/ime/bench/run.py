import subprocess,csv,statistics,math,random
cases=[x.strip().split('|') for x in open('cases.txt')]
ak=[x.rstrip().split('\t') for x in open('ak.tsv')]
assert len(ak)==len(cases)*5
tasks=[]
for i,(y,l,r,g) in enumerate(cases):
 a=ak[i*5]; assert y==a[0]
 for mode in (['none','left','both'] if l else ['none']):
  p=('\uee02'+l if mode!='none' else '')+('\uee07'+r if mode=='both' else '')+'\uee00'+''.join(chr(ord(x)+96) for x in y)+'\uee01'
  tasks.append((i,mode,'\t'.join([p]+a[4:])))
random.Random(42).shuffle(tasks)
jobs=tasks[:2]+tasks*3
proc=subprocess.run(['./score'],input=''.join(t[2]+'\n' for t in jobs),text=True,capture_output=True,timeout=180)
print(proc.stderr[-160:]);proc.check_returncode()
rows=[]
for (i,mode,_),s in zip(jobs[2:],proc.stdout.splitlines()[2:],strict=True):
 y,l,r,g=cases[i];a=ak[i*5];pool=a[4:];dt,greedy,*scores,rt=s.split('\t')
 assert len(scores)==len(pool)
 try: greedy=bytes.fromhex(greedy).decode()
 except ValueError: greedy="[invalid]"
 best=pool[max(range(len(pool)),key=lambda k:float(scores[k]))]
 rows.append([i,mode,y,g,a[4],int(g in a[3].split('|')),int(g in pool),greedy,best,greedy if greedy in pool else a[4],dt,rt])
with open('results.csv','w') as f:
 w=csv.writer(f);w.writerow('id mode yomi gold akaza path_hit pool_hit greedy rerank gate greedy_us rerank_us'.split());w.writerows(rows)
def dist(xs):
 x=sorted(map(int,xs));return [round(v/1000,3) for v in (statistics.median(x),x[math.ceil(.95*len(x))-1])]
for mode in ['none','left','both','sentence']:
 z=[a for a in rows if (a[1] if cases[a[0]][1] else 'sentence')==mode]
 print(mode,len(z)//3,[sum(a[k] if k in (5,6) else a[k]==a[3] for a in z)/3 for k in range(4,10)],dist(a[10] for a in z),dist(a[11] for a in z))
 print('unstable',sum(len({tuple(b[7:10]) for b in z if b[0]==i})>1 for i in range(len(cases))))
print('ak',dist(a[1] for a in ak[:160]),dist(a[1] for a in ak[160:]))
