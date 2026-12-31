/* A relief of cut paper. Every sheet is a record: solid once it's on disk, only its cut line while it isn't.
   All sheets share one hill, and each is cut where the hill passes its height, so a later sheet sits further in. The hill is drawn
   into a small texture first, then the sheets are laid over each other with their shadows. Without WebGL plain shapes are painted.
   A sheet is {t: height 0-1, c: [r,g,b], g: 0 paper, 1 cut line, x, y: how far it has slid, l: how far it's lifted, v: visible 0-1}.
   A view is {x, y: middle of the hill, rx, ry: how far it reaches, u: size of its shapes, all in pixels, k: pixels per CSS pixel, s: which hill, t: time}. */
const MAXS=20,HILL=`#version 300 es
precision highp float;uniform vec2 R,Z;uniform vec4 A;uniform float U,S,T;out vec4 o;
float hs(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float ns(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(hs(i),hs(i+vec2(1,0)),f.x),mix(hs(i+vec2(0,1)),hs(i+vec2(1,1)),f.x),f.y);}
void main(){vec2 w=gl_FragCoord.xy/Z*R-A.xy,p=w/U+S*7.3;float d=length(w/A.zw);
 vec2 q=p+vec2(ns(p*.8+T*.05),ns(p*.8+9.-T*.04))*1.1-.55;
 float n=ns(q*.95+3.)*.68+ns(q*2.0+7.+T*.03)*.26+ns(q*4.1+1.)*.06;
 float f=1.-pow(d+.0001,.92)+(n-.5)*1.05*smoothstep(1.12,.40,d)*smoothstep(-.25,.45,d);o=vec4(f,0,0,1);}`,PAPER=`#version 300 es
precision highp float;uniform vec2 R;uniform float K,U;uniform int N;uniform vec4 C[${MAXS}];uniform vec4 D[${MAXS}];uniform sampler2D H;out vec4 o;
float hs(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float ns(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hs(i),hs(i+vec2(1,0)),f.x),mix(hs(i+vec2(0,1)),hs(i+vec2(1,1)),f.x),f.y);}
float F(vec2 p){return texture(H,p/R).x;}
void main(){vec2 p=gl_FragCoord.xy,L=normalize(vec2(-.55,.83));float u=K*clamp(U/K/190.,.55,1.3);
 vec4 acc=vec4(0);float cov=0.;float gr=hs(floor(p*.7))*.5+ns(p*.45/K)*.5;
 for(int k=0;k<N;k++){vec4 c=C[k],d=D[k];float gh=fract(d.w)*2.,v=floor(d.w)/100.;if(v<.01)continue;
  vec2 q=p-d.yz*U;float l=c.w,f=F(q),e=1.5*K;vec2 g=vec2(F(q+vec2(e,0))-F(q-vec2(e,0)),F(q+vec2(0,e))-F(q-vec2(0,e)))/(2.*e);float gl=max(length(g),.10/U);
  float sd=(f-d.x)/gl,a=smoothstep(-.7,.7,sd),so=1.-gh;
  float up=1.+l*5.;float s1=smoothstep(-5.*u,5.*u,(F(q+L*5.*u*up)-d.x)/gl),s2=smoothstep(-20.*u*sqrt(up),14.*u,(F(q+L*17.*u*up)-d.x)/gl),s3=smoothstep(-52.*u,34.*u,(F(q+L*38.*u*up)-d.x)/gl);
  float sh=(1.-(1.-.34*s1)*(1.-.30*s2)*(1.-.20*s3))*(1.-a*so)*so*v;
  acc=vec4(acc.rgb*(1.-sh),acc.a+(1.-acc.a)*sh);
  vec3 b=c.rgb*(.90+.15*smoothstep(0.,1.,(f-d.x)*3.)+.07*(gr-.5)+.06*(ns(q/U*2.6+float(k)*7.)-.5));
  float face=dot(-g/gl,L),ed=smoothstep(2.5*u+1.,1.*u,sd)*a;b=mix(b,mix(b*.62,mix(b,vec3(1),.62),smoothstep(-.3,.7,face)),ed*.85);
  float ln=smoothstep(1.35*K,.35*K,abs(sd-K))*.95+a*.07,al=mix(ln,a,so)*v;b=mix(mix(c.rgb,vec3(1),.12),b,so);
  acc=vec4(acc.rgb*(1.-al)+b*al,acc.a+(1.-acc.a)*al);cov=max(cov,al);}
 /* a shadow on the bare page fades out before the canvas ends */
 vec2 m=min(p,R-p);acc*=mix(smoothstep(1.,30.*K,min(m.x,m.y)),1.,cov);
 o=acc;}`;
/* the same sheets as plain shapes */
const plain=(to,ds,v)=>{const g=to.getContext('2d');g.clearRect(0,0,to.width,to.height);ds.forEach(d=>{if(d.v<.05||d.t>.93)return;const r=Math.pow(1-d.t,.8),col=`rgb(${d.c.map(x=>Math.round(x*255))})`;g.save();g.globalAlpha=d.v;g.beginPath();for(let i=0;i<=120;i++){const a=i/120*Math.PI*2,w=r*(.84+.09*Math.sin(a*3+v.s+d.t)+.06*Math.sin(a*5+v.s*2-d.t*3));g.lineTo(v.x+d.x*v.u+Math.cos(a)*v.rx*w,v.y-d.y*v.u+Math.sin(a)*v.ry*w)}g.closePath();if(d.g>.5){g.strokeStyle=col;g.lineWidth=1.3*v.k;g.stroke()}else{g.shadowColor='#0009';g.shadowBlur=(12+40*d.l)*v.k;g.shadowOffsetY=(6+34*d.l)*v.k;g.fillStyle=col;g.fill()}g.restore()})};
const relief=(()=>{const cv=document.createElement('canvas'),gl=cv.getContext('webgl2',{alpha:true,premultipliedAlpha:true,antialias:false,preserveDrawingBuffer:true});if(!gl||!(gl.getExtension('EXT_color_buffer_float')||gl.getExtension('EXT_color_buffer_half_float')))return plain;
 const sh=(t,s)=>{const x=gl.createShader(t);gl.shaderSource(x,s);gl.compileShader(x);if(!gl.getShaderParameter(x,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(x));return x},make=(s,names)=>{const p=gl.createProgram();gl.attachShader(p,sh(gl.VERTEX_SHADER,'#version 300 es\nvoid main(){vec2 a=vec2((gl_VertexID<<1)&2,gl_VertexID&2);gl_Position=vec4(a*2.-1.,0,1);}'));gl.attachShader(p,sh(gl.FRAGMENT_SHADER,s));gl.linkProgram(p);if(!gl.getProgramParameter(p,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(p));const u={p};names.forEach(n=>u[n]=gl.getUniformLocation(p,n));return u};
 let a,b;try{a=make(HILL,['R','Z','A','U','S','T']);b=make(PAPER,['R','K','U','N','C','D','H'])}catch(e){console.warn(e);return plain}
 const M=512,tx=gl.createTexture();gl.bindTexture(gl.TEXTURE_2D,tx);gl.texStorage2D(gl.TEXTURE_2D,1,gl.getExtension('EXT_color_buffer_float')&&gl.getExtension('OES_texture_float_linear')?gl.R32F:gl.R16F,M,M);[[gl.TEXTURE_MIN_FILTER,gl.LINEAR],[gl.TEXTURE_MAG_FILTER,gl.LINEAR],[gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE],[gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE]].forEach(x=>gl.texParameteri(gl.TEXTURE_2D,...x));
 const fb=gl.createFramebuffer();gl.bindFramebuffer(gl.FRAMEBUFFER,fb);gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,tx,0);if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)return plain;
 gl.bindVertexArray(gl.createVertexArray());let lost=false;cv.addEventListener('webglcontextlost',()=>lost=true);const C=new Float32Array(MAXS*4),D=new Float32Array(MAXS*4);
 return(to,ds,v)=>{const w=to.width,h=to.height;if(!w||!h)return;if(lost)return plain(to,ds,v);if(cv.width<w)cv.width=w;if(cv.height<h)cv.height=h;
  gl.useProgram(a.p);gl.bindFramebuffer(gl.FRAMEBUFFER,fb);gl.viewport(0,0,M,M);gl.uniform2f(a.R,w,h);gl.uniform2f(a.Z,M,M);gl.uniform4f(a.A,v.x,h-v.y,v.rx,v.ry);gl.uniform1f(a.U,v.u);gl.uniform1f(a.S,v.s);gl.uniform1f(a.T,v.t);gl.drawArrays(gl.TRIANGLES,0,3);
  const n=Math.min(MAXS,ds.length);ds.slice(0,n).forEach((d,i)=>{C.set([...d.c,d.l],i*4);D.set([d.t,d.x,d.y,Math.round(d.v*100)+Math.min(.998,d.g)*.5],i*4)});
  gl.useProgram(b.p);gl.bindFramebuffer(gl.FRAMEBUFFER,null);gl.viewport(0,0,w,h);gl.uniform2f(b.R,w,h);gl.uniform1f(b.K,v.k);gl.uniform1f(b.U,v.u);gl.uniform1i(b.N,n);gl.uniform4fv(b.C,C);gl.uniform4fv(b.D,D);gl.drawArrays(gl.TRIANGLES,0,3);
  const c=to.getContext('2d');c.clearRect(0,0,w,h);c.drawImage(cv,0,cv.height-h,w,h,0,0,w,h)}})();
