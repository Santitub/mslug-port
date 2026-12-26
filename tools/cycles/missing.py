# non-exact routines grouped by Rust module: missing.py FOLDER... [--mod
# name[,name]]
import sys,glob,re,collections
args=sys.argv[1:]; mods=None
if '--mod' in args: i=args.index('--mod'); mods=args[i+1].split(','); args=args[:i]
src=open('crates/bridge/src/system.rs').read()
R={int(a.replace('_',''),16):r for a,r in re.findall(r'entry: 0x([0-9A-F_]+), original: "[^"]*", rust: "([^"]*)"',src)}
T={}
for d in args:
  for f in glob.glob(d+'/*.ciclos'):
    for l in open(f):
        p=l.split(None,6)
        try:a=int(p[0],16)
        except:continue
        t=T.setdefault(a,[0,0,0,'']); 
        for i in range(3):t[i]+=int(p[i+1])
        if int(p[3]) and not t[3]: t[3]=p[4]+'/'+p[5]
ex=set()
for l in open('tools/cycles/exact.txt'):
    m=re.match(r'\$?([0-9A-Fa-f]{6})',l)
    if m: ex.add(int(m[1],16))
G=collections.defaultdict(list)
for a,r in R.items():
    if a in ex: continue
    m=r.replace('system::','').split('::')[0]
    G[m].append((a,r.split('::')[-1],T.get(a)))
if mods:
    for m in mods:
        print('==',m)
        for a,r,t in sorted(G[m]): print('%06X %-26s %s'%(a,r[:26],'not seen' if not t else '%d calls, counts %d, wrong %d %s'%tuple(t)))
else:
    for m,v in sorted(G.items(),key=lambda x:-sum((t[2]+0)[0] if 0 else (t[2] or t[0]) if t else 0 for _,_,t in x[1])):
        print('%-18s %4d not exact, %4d seen, %7d calls'%(m,len(v),sum(1 for x in v if x[2]),sum(x[2][0] for x in v if x[2])))
