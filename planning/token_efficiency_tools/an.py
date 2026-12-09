import json,sys,collections,os,glob,statistics as st,re
P='/home/ricky/.claude-personal/projects/-home-ricky-personal-repos-rs-cam/'
def pct(a,p):
    a=sorted(a); return a[min(len(a)-1,int(len(a)*p))] if a else 0
def load(f):
    reqs={}; order=[]; tu={}; res=collections.defaultdict(list); agents=[]; compact=0; other=collections.Counter()
    for l in open(f):
        try:o=json.loads(l)
        except: continue
        t=o.get('type')
        if t=='system' and 'compact' in str(o.get('subtype','')): compact+=1
        if t=='assistant':
            m=o['message']; u=m.get('usage') or {}
            if m.get('model')=='<synthetic>': continue
            k=m.get('id') or o.get('requestId')
            ctx=(u.get('input_tokens') or 0)+(u.get('cache_read_input_tokens') or 0)+(u.get('cache_creation_input_tokens') or 0)
            if k not in reqs: order.append(k)
            reqs[k]=dict(ctx=ctx,cr=u.get('cache_read_input_tokens') or 0,cc=u.get('cache_creation_input_tokens') or 0,inp=u.get('input_tokens') or 0,out=u.get('output_tokens') or 0,model=m.get('model'))
            for c in m.get('content') or []:
                if c.get('type')=='tool_use':
                    tu[c['id']]=(c['name'],c.get('input') or {})
                    if c['name'] in('Agent','Task'): agents.append(c['input'])
        elif t=='user':
            m=o.get('message') or {}
            c=m.get('content')
            if isinstance(c,list):
                for x in c:
                    if x.get('type')=='tool_result':
                        cc=x.get('content'); n=0
                        if isinstance(cc,str): n=len(cc)
                        elif isinstance(cc,list): n=sum(len(y.get('text','')) if y.get('type')=='text' else 6000 for y in cc)
                        res[x['tool_use_id']].append(n)
    return reqs,order,tu,res,agents,compact
def bashcat(cmd):
    c=cmd.strip()
    if 'cargo_lane' in c or re.search(r'\bcargo\b',c): return 'cargo'
    if re.search(r'git status',c): return 'git status'
    if re.search(r'git (diff|log|show)',c): return 'git diff/log/show'
    if re.search(r'\b(rg|grep)\b',c): return 'rg/grep'
    if re.search(r'\b(cat|head|tail|sed|awk)\b',c): return 'cat/head/tail/sed'
    if re.search(r'python',c): return 'python'
    return 'other'
def report(sid):
    f=P+sid+'.jsonl'
    reqs,order,tu,res,agents,compact=load(f)
    R=[reqs[k] for k in order]
    print('=====',sid,'main requests',len(R),'compactions',compact)
    if not R: return
    ctx=[r['ctx'] for r in R]
    print(' first ctx',ctx[:3],'median',st.median(ctx),'p90',pct(ctx,.9),'max',max(ctx))
    print(' sum cache_read',sum(r['cr'] for r in R),'cache_create',sum(r['cc'] for r in R),'input',sum(r['inp'] for r in R),'output',sum(r['out'] for r in R))
    print(' models',collections.Counter(r['model'] for r in R))
    # tool results
    by=collections.Counter(); cnt=collections.Counter(); big=[]
    for tid,(name,inp) in tu.items():
        n=sum(res.get(tid,[]))
        key=name
        if name=='Bash': key='Bash:'+bashcat(inp.get('command',''))
        if name.startswith('mcp__'): key='mcp:'+name.split('__')[1]
        by[key]+=n; cnt[key]+=1; big.append((n,key,str(inp.get('command',inp.get('file_path',inp.get('description',''))))[:110]))
    tot=sum(by.values())
    print(' tool result chars total',tot,'~tok',tot//4)
    for k,v in by.most_common(16): print('   %-28s n=%5d chars=%9d avg=%6d'%(k,cnt[k],v,v//max(1,cnt[k])))
    big.sort(reverse=True)
    for b in big[:8]: print('   BIG',b)
    # agents
    pl=[len(a.get('prompt','')) for a in agents]
    print(' Agent launches',len(agents),'prompt chars: total',sum(pl),'median',st.median(pl) if pl else 0,'p90',pct(pl,.9),'max',max(pl) if pl else 0)
    print(' subagent_type',collections.Counter(a.get('subagent_type') for a in agents),'model',collections.Counter(a.get('model') for a in agents))
    # repeated lines
    lc=collections.Counter()
    for a in agents:
        for s in set(x.strip() for x in re.split(r'(?<=[.!?])\s+|\n',a.get('prompt','')) if len(x.strip())>40): lc[s]+=1
    rep=[(c,s) for s,c in lc.items() if c>=max(3,len(agents)*0.2)]
    rep.sort(reverse=True)
    print(' sentences in >=20% of briefs:',len(rep),'chars per brief if all present',sum(len(s) for c,s in rep),'total chars spent',sum(len(s)*c for c,s in rep))
    for c,s in rep[:40]: print('   x%d %s'%(c,s[:230]))
    # subagents
    S=[]
    for af in glob.glob(P+sid+'/subagents/*.jsonl'):
        r2,o2,tu2,res2,_,cp=load(af)
        RR=[r2[k] for k in o2]
        if not RR: continue
        try: meta=json.load(open(af.replace('.jsonl','.meta.json')))
        except: meta={}
        trc=sum(sum(v) for v in res2.values())
        cargo=sum(sum(res2.get(t,[])) for t,(n,i) in tu2.items() if n=='Bash' and bashcat(i.get('command',''))=='cargo')
        reads=sum(sum(res2.get(t,[])) for t,(n,i) in tu2.items() if n=='Read')
        cm=sum(sum(res2.get(t,[])) for t,(n,i) in tu2.items() if n=='Read' and 'CLAUDE.md' in str(i.get('file_path')))
        S.append(dict(t=meta.get('agentType'),first=RR[0]['ctx'],n=len(RR),mx=max(r['ctx'] for r in RR),cr=sum(r['cr'] for r in RR),cc=sum(r['cc'] for r in RR),out=sum(r['out'] for r in RR),model=RR[0]['model'],trc=trc,cargo=cargo,reads=reads,cm=cm,cp=cp,desc=meta.get('description','')))
    print(' subagents',len(S))
    if S:
        for k in ['first','n','mx','cr','cc','out','trc','cargo','reads','cm']:
            a=[s[k] for s in S]; print('   %-6s sum=%12d median=%9d p90=%9d max=%9d'%(k,sum(a),st.median(a),pct(a,.9),max(a)))
        print('   types',collections.Counter((s['t'],s['model']) for s in S),'compactions',sum(s['cp'] for s in S))
        for s in sorted(S,key=lambda s:-s['cr'])[:6]: print('   TOP',s['t'],s['n'],'req first',s['first'],'max',s['mx'],'cr',s['cr'],s['desc'][:60])
for s in sys.argv[1:]: report(s)
