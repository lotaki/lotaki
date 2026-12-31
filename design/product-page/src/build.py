# python3 src/build.py  puts the pages together. Each page has its words in pages/, its behaviour in a script of the same name, and shares site.css and site.js.
# Styles and scripts go inside each page, so a reload lands where you were. Loaded from files they arrived after the first paint and the page jumped.
import re,os,glob,subprocess
D=os.path.dirname(os.path.abspath(__file__))+'/';rd=lambda f:open(D+f).read()
sp=dict((m[1],m[0]) for m in re.finditer(r'<symbol id="([\w-]+)".*?</symbol>',rd('sprite.svg'),re.S))
NAV=[('how.html','How it works'),('queries.html','Queries'),('agents.html','Agents'),('studio.html','Studio')]
def bar(me):
    ln=lambda c:''.join(f'<a class="{c}" href="{h}"{" aria-current=page" if h==me else ""}>{n}</a>' for h,n in NAV)
    return f'''<div class="bar"><nav class="in" aria-label="Main"><a class="logo" href="index.html"><svg aria-hidden="true"><use href="#mark"/></svg>Lotaki</a><span class="now">In design</span>{ln("x")}<a class="gh" href="https://github.com/xraph" aria-label="xraph on GitHub">{{l:github}}<span class="gt">GitHub</span></a><a class="btn go pl" href="plan.html"{" aria-current=page" if me=="plan.html" else ""}>See the plan</a><details class="mn"><summary aria-label="Menu">{{i:menu}}</summary><div>{ln("")}<a href="plan.html">The plan</a></div></details></nav></div>'''
FOOT='''<footer><div class="in"><div><a class="logo" href="index.html"><svg aria-hidden="true"><use href="#mark"/></svg>Lotaki</a><p class="mu">A database in design, December 2026</p></div><div><h3>Lotaki</h3><ul><li><a href="how.html">How it works</a></li><li><a href="queries.html">Queries</a></li><li><a href="agents.html">Agents</a></li><li><a href="studio.html">Studio</a></li></ul></div><div><h3>Project</h3><ul><li><a href="plan.html">The plan</a></li><li><a href="https://github.com/xraph">xraph on GitHub</a></li></ul></div></div></footer>'''
HEAD='''<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>%s</title>
<meta name="claude:search" content="%s">
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Instrument+Sans:wght@400..600&family=JetBrains+Mono:wght@400;500&display=swap" rel="stylesheet">
<style>
%s</style>
</head>
<body%s>
'''
out={};seen=set()
for f in sorted(glob.glob(D+'pages/*.html')):
    me=os.path.basename(f);fm,body=open(f).read().split('\n---\n',1);m=dict(l.split(': ',1) for l in fm.split('\n'))
    js=rd(m['script'])
    css=rd('site.css')+(rd(m['style']) if 'style' in m else '')
    full=m.get('shell')!='app'
    t=(bar(me)+'\n\n' if full else '')+body.strip()+('\n'+FOOT if full else '')
    t=re.sub(r'\{([il]):([\w-]+)\}',r'<svg class="i" aria-hidden="true"><use href="#\1-\2"/></svg>',t)
    use=set(re.findall(r"[\"'#`]([il]-[a-z][\w-]+)",t+js+rd('site.js')));seen|=use
    assert not use-set(sp),(me,'missing icons',use-set(sp))
    head=HEAD%(m['title'],m['meta'],css,'' if full else ' class="app-shell"')
    if len(m['meta'])>600:print(me,'meta too long',len(m['meta']))
    out[me]=head+'<svg width="0" height="0" style="position:absolute" aria-hidden="true">'+''.join(sp[i] for i in sorted(use))+'</svg>\n'+rd('mark.svg')+'\n'+t+f'\n\n<script>\n'+rd('paper.js')+'\n'+rd('site.js')+'\n{\n'+js+'\n}\n</script>\n</body>\n</html>\n'
words=''.join(out.values())
print('unused icons',set(sp)-seen,'em dashes',words.count('\u2014'),'banned',re.findall(r'(?i)pump|bearing|turbine|energy|lotakidb|TODO',words))
for n,s in out.items():
    open(D+'../'+n,'w').write(s)
    if n.endswith('.html'):
        # the page's script has to parse, and a name used twice stops all of it
        for x in re.findall(r'<script>(.*?)</script>',s,re.S):subprocess.run(['node','--input-type=commonjs','--check','-'],input=x,text=True,check=True)
        for h in re.findall(r'href="([\w-]+\.\w+)?#?([\w-]*)"',s):
            if h[0] and h[0] not in out:print(n,'links to',h[0],'which is not built')
print({n:len(s) for n,s in out.items()})
