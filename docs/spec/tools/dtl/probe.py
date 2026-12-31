import json,subprocess,sys
def go(cases,exe='./run160'):
    p=subprocess.run([exe],input='\n'.join(json.dumps(c) for c in cases)+'\n',capture_output=True,text=True,cwd='/private/tmp/claude-501/s/611062688535/scratchpad/spec-dtl')
    if p.returncode: print(p.stderr[:3000]); raise SystemExit(1)
    return [json.loads(l) for l in p.stdout.splitlines()]
def show(v):
    if 'bad' in v: return 'BAD '+v['bad']
    if 'error' in v: e=v['error']; return 'ERR '+e['stage']+'/'+e['kind']+' '+e['message'][:170]
    r=json.dumps(v['value'],ensure_ascii=False)
    if 'free' in v: r+='   free='+str(v['free'])
    if 'output' in v: r+='   out='+json.dumps(v['output'])
    return r
if __name__=='__main__':
    # lines: source  or  source @@ json-input
    inp=json.loads(sys.argv[1]) if len(sys.argv)>1 else {}
    cs=[]
    for l in sys.stdin.read().split('\n'):
        if not l.strip(): continue
        cs.append({'source':l.replace('\\n','\n').replace('~n','\\n'),'input':inp})
    a=go(cs); b=go(cs,'./runfix')
    for c,x,y in zip(cs,a,b):
        sx,sy=show(x),show(y)
        print(repr(c['source'])[1:-1],' => ',sx, '' if sx==sy else '\n        FIX: '+sy)
