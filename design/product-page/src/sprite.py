import re,subprocess
L='/Users/xraph/Work/xraph/node_modules/.pnpm/lucide-react@0.577.0_react@19.2.4/node_modules/lucide-react/dist/esm/icons/'
FQ=open('/Users/xraph/Work/TwinOS/fabriq/docs/superpowers/product-page/src/sprite.svg').read()
ic='table-2 history search chart-scatter waypoints radio git-merge undo-2 rotate-ccw check pause play zap-off ticket receipt users plus server file-text chart-line map-pin file-pen folder hard-drive repeat git-branch eye flask-conical fingerprint-pattern pencil-line list-checks shield-check brain bot key-round archive clock send menu x chevron-right lock book-open wrench layers copy message-square triangle-alert user zap database list calendar'.split()
out=[]
for i in ic:
    s=open(L+i+'.js').read();m=re.search(r'__iconNode = (\[.*?\n?\]);',s,re.S).group(1)
    els=re.findall(r'\[\s*"(\w+)",\s*\{(.*?)\}\s*\]',m,re.S)
    b=''.join('<%s %s/>'%(t,' '.join('%s="%s"'%(k.strip('"'),v) for k,v in re.findall(r'("?[\w-]+"?):\s*"([^"]*)"',a) if k.strip('"')!='key')) for t,a in els)
    out.append(f'<symbol id="i-{i}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{b}</symbol>')
for l in 'typescript react modelcontextprotocol github'.split():
    out.append(re.search(rf'<symbol id="l-{l}".*?</symbol>',FQ,re.S).group(0))
for l in ['rust','ollama']:
    s=subprocess.run(['curl','-sm','15',f'https://cdn.jsdelivr.net/npm/simple-icons@15.0.0/icons/{l}.svg'],capture_output=True,text=True).stdout
    out.append(f'<symbol id="l-{l}" viewBox="0 0 24 24" fill="currentColor"><path d="{re.search(chr(60)+"path d=\"([^\"]+)\"",s)[1]}"/></symbol>')
open('sprite.svg','w').write('<svg width="0" height="0" style="position:absolute" aria-hidden="true">'+'\n'.join(out)+'</svg>');print(len(out))
