import json,glob,collections,re,statistics as st,sys
P='/home/ricky/.claude-personal/projects/-home-ricky-personal-repos-rs-cam/'
def cat(name,inp):
    if name=='Bash':
        c=inp.get('command','')
        if 'cargo_lane' in c or re.search(r'\bcargo\b',c): return 'Bash cargo'
        if re.search(r'git status',c): return 'Bash git status'
        if re.search(r'git (diff|log|show)',c): return 'Bash git diff/log/show'
        if re.search(r'\b(rg|grep)\b',c): return 'Bash rg/grep'
        if re.search(r'\b(cat|head|tail|sed|awk)\b',c): return 'Bash cat/head/tail/sed/awk'
        if 'python' in c: return 'Bash python'
        return 'Bash other'
    if name=='Read':
        p=str(inp.get('file_path',''))
        return 'Read planning/' if '/planning/' in p else ('Read CLAUDE.md' if 'CLAUDE.md' in p else ('Read crates' if '/crates/' in p else 'Read other'))
    if name.startswith('mcp__'): return 'mcp '+name.split('__')[1]
    return name
def parse(f):
    msgs={};order=[];tu={};res={};nested=0
    for l in open(f):
        try:o=json.loads(l)
        except:continue
        t=o.get('type')
        if t=='assistant':
            m=o['message'];u=m.get('usage') or {}
            if m.get('model')=='<synthetic>':continue
            k=m.get('id')
            if k not in msgs:order.append(k)
            msgs[k]=(u,m.get('model'))
            for c in m.get('content') or []:
                if c.get('type')=='tool_use':tu[c['id']]=(c['name'],c.get('input') or {})
        elif t=='user':
            c=o['message'].get('content')
            if isinstance(c,list):
                for x in c:
                    if x.get('type')=='tool_result':
                        cc=x.get('content');res[x['tool_use_id']]=len(cc) if isinstance(cc,str) else sum(len(y.get('text','')) for y in (cc or []) if isinstance(y,dict))
        elif t=='attachment' and o['attachment'].get('type')=='nested_memory':
            nested+=len(json.dumps(o['attachment']))
    its=[];adv=[]
    for k in order:
        u,model=msgs[k]
        il=u.get('iterations') or [dict(u,type='message')]
        for i in il:
            if i.get('type')=='advisor_message': adv.append((i.get('input_tokens') or 0,i.get('output_tokens') or 0))
            else: its.append(dict(inp=i.get('input_tokens') or 0,cr=i.get('cache_read_input_tokens') or 0,cc=i.get('cache_creation_input_tokens') or 0,out=i.get('output_tokens') or 0,model=model))
    return its,adv,tu,res,nested
def agg(files,label):
    T=collections.Counter();bym=collections.defaultdict(collections.Counter);by=collections.Counter();bn=collections.Counter()
    base=0;peaks=[];nit=[];advn=0;advin=0;advout=0;nolane=[];nested=[];firsts=[]
    for f in files:
        its,adv,tu,res,ne=parse(f)
        if not its:continue
        nested.append(ne)
        for i in its:
            for k in('inp','cr','cc','out'):T[k]+=i[k];bym[i['model']][k]+=i[k]
        ctx=[i['inp']+i['cr']+i['cc'] for i in its]
        firsts.append(ctx[0]);base+=ctx[0]*len(its);peaks.append(max(ctx));nit.append(len(its))
        advn+=len(adv);advin+=sum(a[0] for a in adv);advout+=sum(a[1] for a in adv)
        for tid,(n,i) in tu.items():
            c=cat(n,i);by[c]+=res.get(tid,0);bn[c]+=1
            if c=='Bash cargo' and 'cargo_lane' not in i.get('command',''): nolane.append(i['command'][:150].replace('\n',' '))
    tot_in=T['inp']+T['cr']+T['cc']
    print('=====',label,'files',len(nit),'requests(iterations)',sum(nit),'median',st.median(nit),'p90',sorted(nit)[int(len(nit)*.9)],'max',max(nit))
    print(' tokens: uncached_in',T['inp'],'cache_read',T['cr'],'cache_write',T['cc'],'out',T['out'],' prompt total',tot_in)
    for m,c in bym.items(): print('   ',m,dict(c))
    print(' first ctx median',st.median(firsts),' baseline share sum(first*n)/prompt total = %.3f'%(base/tot_in),' mean ctx per request',tot_in//sum(nit))
    print(' peak ctx median',st.median(peaks),'p90',sorted(peaks)[int(len(peaks)*.9)],'max',max(peaks),'>200k',sum(p>200000 for p in peaks),'>500k',sum(p>500000 for p in peaks))
    print(' advisor calls',advn,'uncached input',advin,'out',advout)
    tot=sum(by.values());print(' tool result chars',tot)
    for k,v in by.most_common(18):print('   %-28s n=%6d chars=%10d %5.1f%% avg=%6d'%(k,bn[k],v,100*v/tot,v//max(1,bn[k])))
    print(' nested_memory chars: sum',sum(nested),'median',st.median(nested))
    print(' cargo without cargo_lane',len(nolane))
    c=collections.Counter(re.sub(r'\s+',' ',x)[:60] for x in nolane)
    for k,v in c.most_common(12):print('    ',v,k)
for sid in ['ce846d39-41d4-4e44-be56-d5dd5295a423','44204820-000c-41b7-a22d-0aa5ace7f4ae']:
    agg([P+sid+'.jsonl'],sid[:8]+' LEAD')
    agg(glob.glob(P+sid+'/subagents/*.jsonl'),sid[:8]+' SUBAGENTS')
# rs-cam tool count
for l in open(P+'ce846d39-41d4-4e44-be56-d5dd5295a423.jsonl'):
    if '"deferred_tools_delta"' in l:
        a=json.loads(l)['attachment'];g=collections.Counter(n.split('__')[1] for n in a.get('addedNames',[]) if n.startswith('mcp__'))
        if g.get('rs-cam',0)>5 or g.get('rs-cam-capped',0)>5: print('rs-cam tool names',dict(g));break
