import sys,glob,re
d=sys.argv[1]; rs=[tuple(int(x,16) for x in r.split('-')) for r in sys.argv[2:]]
T={}
for f in glob.glob(d+'/*.ciclos'):
    for l in open(f):
        p=l.rstrip('\n').split(None,6)
        try: a=int(p[0].strip('$'),16)
        except: continue
        if len(p)<7 or not any(x<=a<=y for x,y in rs): continue
        t=T.setdefault(a,[0,0,0,None,p[6]])
        for i in range(3): t[i]+=int(p[i+1])
        if int(p[3]) and not t[3]: t[3]=(p[4],p[5],f.split('/')[-1])
for a,t in sorted(T.items()):
    if t[2] or not t[1]: print('%06X calls %6d counted %6d bad %6d %s %s'%(a,t[0],t[1],t[2],t[3],t[4][:50]))
