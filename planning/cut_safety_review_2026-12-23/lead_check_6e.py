"""Row 6e: a machining boundary drops drill holes and nothing says so (needs the job h3b.toml of repair 4 and a CLI).

Result on f1fd820aa: offset 0 off -> 2 holes; -10 and -20 -> 1 hole; -24 -> 0 holes.
In each run the summary says "2 of 2 holes" and no warning names the lost hole.
"""
import subprocess,re,os
B='/tmp/claude-1001/s/053100356723/scratchpad/lead/cut/'
s=open(B+'board/fx/h3b.toml').read()
s=re.sub(r'path = "([^/"][^"]*)"',lambda m:'path = "'+B+'board/fx/'+m[1]+'"',s)
i=s.index('name = "drill2"'); a,b=s[:i],s[i:]
# the drill on fresh stock, alone
a=re.sub(r'(name = "pocket1"\nenabled = )true',r'\1false',a)
b=re.sub(r'stock_source = "\w+"','stock_source = "fresh"',b)
for name,en,off in (('none','false','0.0'),('m10','true','-10.0'),('m20','true','-20.0'),('m24','true','-24.0')):
    t=re.sub(r'(\[setups\.toolpaths\.boundary\]\nenabled = )\w+(\nsource = "stock"\ncontainment = "\w+"\noffset = )[-\d.]+',lambda m:m[1]+en+m[2]+off,b,count=1)
    open(B+f'lead/e6/{name}.toml','w').write(a+t)
    g=B+f'lead/e6/{name}.nc'
    if os.path.exists(g): os.remove(g)
    p=subprocess.run([B+'speed/cli_6af','project','--summary','--output-dir',B+'lead/e6/d_'+name,'--emit-gcode',g,B+f'lead/e6/{name}.toml'],capture_output=True,text=True)
    print('==',name,'rc',p.returncode, '' if os.path.exists(g) else p.stderr[-400:])
    if not os.path.exists(g): continue
    x=y=0;h={}
    for l in open(g):
        if l.startswith('('):
            if 'WARN' in l: print('  ',l.strip()[:200])
            continue
        m=re.search(r'X(-?[\d.]+)',l); x=float(m[1]) if m else x
        m=re.search(r'Y(-?[\d.]+)',l); y=float(m[1]) if m else y
        m=re.search(r'Z(-?[\d.]+)',l)
        if m and re.match(r'G1|G8',l): h[(x,y)]=min(h.get((x,y),99),float(m[1]))
    print('   holes drilled',h)
    txt=open(B+f'lead/e6/d_{name}/summary.json').read()+''.join(open(os.path.join(B+f'lead/e6/d_{name}',f)).read() for f in os.listdir(B+f'lead/e6/d_{name}') if f.startswith('tp_'))
    print('   ids',sorted(set(re.findall(r'"((?:geom|drill|project)\.[a-z_.]+)"',txt))), 'of holes:',set(re.findall(r'\d+ of \d+ holes?',txt)), 'hole_count',set(re.findall(r'"hole_count":\s*\d+',txt)))
