const $=id=>document.getElementById(id),still=matchMedia('(prefers-reduced-motion:reduce)').matches,ic=(n,c='')=>`<svg class="i ${c}" aria-hidden="true"><use href="#${n}"/></svg>`,num=n=>n.toLocaleString('en-US');
const pick=(el,names,on)=>{el.innerHTML=names.map((n,i)=>`<button type="button" data-i="${i}">${n}</button>`).join('');const set=i=>{[...el.children].forEach((b,j)=>b.setAttribute('aria-pressed',i===j));on(i)};el.onclick=e=>{const b=e.target.closest('button');if(b)set(+b.dataset.i)};return set};

/* the paper on the page. ST holds what each relief should look like, and every sheet eases towards that */
const RAMP=['#123a4d','#17607a','#2a93a3','#7cc9bd','#e9e4cf','#f3b65f','#ee7d52','#d9473f','#a22a43','#5b1d3f','#33306b'],TEAL=['#0f3140','#14485c','#1b6377','#267f8f','#3f9ea5','#65b8b4','#8dcfc4'],SUN=['#f7d18a','#f3b65f','#ef9a55','#ee7d52','#dc5a45'],RED=['#8f2440','#a92d44','#c23b43','#d9503f','#e8694c'],rgb=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)/255);
let play=!still,clock=0,res=1,slow=0;const ST={},CN={},cores=[];
const KS=['t','g','x','y','l','v'],settle=(c,f)=>{const to=ST[c.id];if(!to)return;const keep=new Set;
 to.forEach((d,z)=>{keep.add(d.id);let n=c.now.get(d.id);if(!n){n={...d,...(f<1&&c.now.size?{t:Math.min(1.2,d.t+.35)}:{})};c.now.set(d.id,n)}n.z=z;n.c=n.c.map((x,i)=>Math.abs(d.c[i]-x)<.004?d.c[i]:x+(d.c[i]-x)*f);for(const k of KS){const g=d[k]-n[k];n[k]=Math.abs(g)>.002?n[k]+g*f:d[k]}});
 c.now.forEach((n,id)=>{if(!keep.has(id)){n.v-=n.v*f;n.t+=(1.2-n.t)*f;if(f>=1||n.v<.02)c.now.delete(id)}})};
/* the hill keeps clear of the edges of its canvas, so it never looks cropped. V says where it sits for each relief, in parts of the canvas: s picks the hill */
const V={},view=c=>{const w=c.cv.width,h=c.cv.height,o=(typeof V[c.id]==='function'?V[c.id](c):V[c.id])||{},v={k:c.k,t:clock,x:w*(o.x??.5),y:h*(o.y??.47),rx:w*(o.rx??.47),ry:h*(o.ry??.43),s:o.s??1};v.u=Math.min(v.rx,v.ry)*(o.u??.95);return v};
const draw=c=>{if(c.w&&ST[c.id])relief(c.cv,[...c.now.values()].sort((a,b)=>a.z-b.z),view(c))},fresh=c=>{if(!play&&c.on){settle(c,1);draw(c)}};
const put=(id,ds,cn)=>{ST[id]=ds.map(d=>({g:0,x:0,y:0,l:0,v:1,...d,c:typeof d.c==='string'?rgb(d.c):d.c}));if(cn!=null){CN[id]=cn;document.querySelectorAll(`[data-cn="${id}"]`).forEach(e=>e.textContent=cn)}cores.forEach(c=>{if(c.id===id){c.cv.dataset.sheets=count(ds);if(c.side&&cn!=null)c.cv.nextElementSibling.textContent=cn;fresh(c)}})};
const fit=c=>{const r=c.cv.getBoundingClientRect();c.w=c.cv.clientWidth;c.h=c.cv.clientHeight;if(!c.w)return;c.k=Math.min(devicePixelRatio||1,2,2600/Math.max(c.w,c.h))*res;c.cv.width=Math.round(c.w*c.k);c.cv.height=Math.round(c.h*c.k);if(c.on)draw(c)};
let mount;const count=ds=>ds.filter(d=>!d.g&&d.t<1).length;
{const seen=new IntersectionObserver(es=>es.forEach(e=>{const c=cores.find(x=>x.cv===e.target);if(!c)return;c.on=e.isIntersecting;if(c.on){if(!play||!c.now.size)settle(c,1);draw(c)}}),{rootMargin:'80px'}),size=new ResizeObserver(es=>es.forEach(e=>{const c=cores.find(x=>x.cv===e.target);if(c)fit(c)}));
 /* finds the canvases that are new on the page, and lets go of the ones that have left it */
 mount=()=>{for(let i=cores.length;i--;)if(!cores[i].cv.isConnected){size.unobserve(cores[i].cv);seen.unobserve(cores[i].cv);cores.splice(i,1)}document.querySelectorAll('canvas[data-core],canvas[data-side]').forEach(cv=>{if(cores.some(c=>c.cv===cv))return;const c={cv,id:cv.dataset.core||'',side:cv.hasAttribute('data-side'),now:new Map(),on:false,w:0,h:0};cores.push(c);if(ST[c.id])cv.dataset.sheets=count(ST[c.id]);requestAnimationFrame(()=>{size.observe(cv);seen.observe(cv)})})};mount();
 let last=0;const tick=t=>{requestAnimationFrame(tick);const d=t-last;if(d<30)return;last=t;if(!play||d>400)return;const vis=cores.filter(c=>c.on&&c.w);if(!vis.length)return;clock+=Math.min(d,60)/1000;const f=1-Math.exp(-Math.min(d,60)/190);vis.forEach(c=>{settle(c,f);draw(c)});slow=d>58?slow+1:Math.max(0,slow-1);if(slow>24&&res>.45){slow=0;res*=.75;cores.forEach(fit)}};requestAnimationFrame(tick)}
/* n sheets, evenly spaced up the hill */
const pile=(n,f,top=.80,id=0)=>Array.from({length:n},(_,i)=>({id:id+i,t:.05+(top-.05)*i/Math.max(1,n-1),...f(i)}));
const mo=()=>{document.querySelectorAll('.mo').forEach(b=>{b.innerHTML=ic(play?'i-pause':'i-play')+(play?'Pause motion':'Play motion')});document.documentElement.classList.toggle('off',!play)};document.addEventListener('click',e=>{if(e.target.closest('.mo')){play=!play;mo();cores.forEach(fresh)}});if(still)document.documentElement.classList.add('still');mo();
/* the menu closes when you leave it */
{const m=document.querySelector('.mn');if(m){document.addEventListener('click',e=>{if(!m.contains(e.target))m.open=false});m.addEventListener('keydown',e=>{if(e.key==='Escape'){m.open=false;m.querySelector('summary').focus()}});m.addEventListener('focusout',e=>{if(e.relatedTarget&&!m.contains(e.relatedTarget))m.open=false})}}

/* the side items follow you, and the core under them turns into the chapter you're in */
document.querySelectorAll('.story').forEach(st=>{const as=[...st.querySelectorAll('.idx a')],c=cores.find(c=>c.cv===st.querySelector('[data-side]')),on=id=>{as.forEach(a=>a.hash==='#'+id?a.setAttribute('aria-current','true'):a.removeAttribute('aria-current'));c.id=id;if(CN[id]!=null)c.cv.nextElementSibling.textContent=CN[id];fresh(c)},chs=[...st.querySelectorAll('.ch')];let q=0;const look=()=>{q=0;const s=chs.filter(s=>s.getBoundingClientRect().top<innerHeight*.42).pop()||chs[0];if(s.id!==c.id)on(s.id)};addEventListener('scroll',()=>{q=q||requestAnimationFrame(look)},{passive:true});addEventListener('resize',look);on(as[0].hash.slice(1));look()});

V.end={y:.52,rx:.52,ry:.46,s:{'how.html':31,'queries.html':33,'agents.html':36,'plan.html':38}[location.pathname.split('/').pop()]||5,u:.8};put('end',Array.from({length:12},(_,i)=>({id:i,t:.02+i*.075,c:RAMP[i%RAMP.length]})));
/* links glide, but a reload goes straight back to where you were */
addEventListener('load',()=>setTimeout(()=>document.documentElement.classList.add('sm'),300));
