(()=>{
const INK='#f0e6cd',GOLD='#e6c06c',SKY='#0a1129',PAPER='#0e1735',FIG='#142049';
const CX=860,CY=315,R=226,TAU=Math.PI*2,f=v=>v.toFixed(1);
const at=(a,r,x=CX,y=CY)=>[x+r*Math.sin(a),y-r*Math.cos(a)]; // a: clockwise from the top
const pt=p=>f(p[0])+' '+f(p[1]),seg=(a,b)=>'M'+pt(a)+'L'+pt(b),poly=ps=>'M'+ps.map(pt).join('L');
const lerp=(a,b,u)=>a+(b-a)*u;
// A smooth line through points [x,y,width], sampled.
function curve(ps,n=10){const o=[];for(let i=0;i<ps.length-1;i++){const a=ps[i-1]||ps[i],b=ps[i],c=ps[i+1],d=ps[i+2]||c;
  for(let k=0;k<n;k++){const u=k/n,q=j=>.5*(2*b[j]+(c[j]-a[j])*u+(2*a[j]-5*b[j]+4*c[j]-d[j])*u*u+(3*b[j]-a[j]-3*c[j]+d[j])*u*u*u);o.push([q(0),q(1),lerp(b[2]||0,c[2]||0,u)])}}
  o.push(ps[ps.length-1]);return o}
// Left and right edge of such a line, and its point across at s = -1..1.
const across=(c,i,s)=>{const a=c[Math.max(0,i-1)],b=c[Math.min(c.length-1,i+1)],l=Math.hypot(b[0]-a[0],b[1]-a[1])||1,w=(c[i][2]||0)/2*s;return[c[i][0]-(b[1]-a[1])/l*w,c[i][1]+(b[0]-a[0])/l*w]};
const outline=c=>poly([...c.map((_,i)=>across(c,i,1)),...c.map((_,i)=>across(c,c.length-1-i,-1))])+'Z';
function star(x,y,r,n=4,inner=.2,turn=0){let o=[];for(let i=0;i<n*2;i++)o.push(at(turn+i*Math.PI/n,i%2?r*inner:r,x,y));return poly(o)+'Z'}
// One feather or leaf with its quill and barbs.
function feather(x,y,a,len,w){const c=Math.cos(a),s=Math.sin(a),P=(u,v)=>f(x+u*c-v*s)+' '+f(y+u*s+v*c);
  let d=`M${P(0,0)}C${P(len*.25,-w*.7)} ${P(len*.8,-w*.75)} ${P(len,0)}C${P(len*.85,w*.6)} ${P(len*.3,w*.6)} ${P(0,0)}M${P(0,0)}L${P(len*.93,0)}`;
  for(let u=len*.35;u<len*.85;u+=2.6)d+=`M${P(u,0)}L${P(u+w*.45,w*.36)}`;return d}

// Engraved capitals, 10 high, as strokes: 'x,y x,y'; ~ is a smooth line, _ a serif across the end of a stem.
const STEM='1.5,0 1.5,10;_1.5,0;_1.5,10;',FOOT='1.5,0 1.5,10;_1.5,0;.3,10 1.5,10;',HEAD='1.5,0 1.5,10;.3,0 1.5,0;_1.5,10;',BOTH='1.5,0 1.5,10;.3,0 1.5,0;.3,10 1.5,10;';
const LETTERS={
  A:[9.4,'1,0 4.7,10 8.4,0;2.3,3.5 7.1,3.5;_1,0;_8.4,0'],
  B:[7.2,BOTH+'~1.5,10 4.2,9.9 5.8,7.7 4.4,5.5 1.5,5.3;~1.5,5.3 4.8,5.1 6.6,2.7 4.8,.1 1.5,0'],
  C:[8.8,'~8.1,8 6.9,9.5 4.9,10.1 2.1,8.8 .8,5 2.1,1.2 4.9,-.1 7,.4 8.3,1.9;8.1,7.6 8.1,10'],
  D:[9.2,BOTH+'~1.5,10 5,9.7 7.8,7.6 8.4,5 7.8,2.4 5,.3 1.5,0'],
  E:[6.8,BOTH+'1.5,10 5.9,10 5.9,8.3;1.5,5.2 4.7,5.2;4.7,4.3 4.7,6.1;1.5,0 6.2,0 6.2,1.8'],
  F:[6.4,FOOT+'1.5,10 5.9,10 5.9,8.3;1.5,5.2 4.7,5.2;4.7,4.3 4.7,6.1'],
  G:[9.4,'~8.2,8 6.9,9.5 4.9,10.1 2.1,8.8 .8,5 2.1,1.2 4.9,-.1 7,.3 8.2,1.1;8.2,7.6 8.2,10;8.2,.6 8.2,4.2;_8.2,4.2'],
  H:[9.4,STEM+'7.9,0 7.9,10;_7.9,0;_7.9,10;1.5,5.2 7.9,5.2'],
  I:[3,STEM],
  L:[6.6,HEAD+'1.5,0 6,0 6,2'],
  M:[11.2,'1.4,0 2.2,10 5.6,1 9,10 9.8,0;_1.4,0;_9.8,0;1,10 2.2,10;9,10 10.2,10'],
  N:[9.4,'1.6,0 1.6,10 7.9,0 7.9,10;_1.6,0;_7.9,10;.4,10 1.6,10'],
  O:[9.8,'~4.9,10.1 2,8.8 .8,5 2,1.2 4.9,-.1 7.8,1.2 9,5 7.8,8.8 4.9,10.1'],
  P:[6.8,FOOT+'~1.5,10 4.4,9.9 6.2,7.4 4.4,4.9 1.5,4.7'],
  Q:[9.8,'~4.9,10.1 2,8.8 .8,5 2,1.2 4.9,-.1 7.8,1.2 9,5 7.8,8.8 4.9,10.1;~5.2,0 7,-1.7 9.8,-2.2'],
  R:[8,FOOT+'~1.5,10 4.4,9.9 6.1,7.6 4.4,5.2 1.5,5;3.8,5 7,0 8.1,0'],
  S:[6.4,'~5.4,8 4.6,9.6 3.1,10.1 1.3,9.2 1,7.4 2.4,5.7 4.4,4.5 5.6,2.6 4.9,.7 3,-.1 1.4,.5 .7,2;5.4,7.8 5.4,10;.7,0 .7,2.2'],
  T:[8,'4,0 4,10;_4,0;.4,8.2 .4,10 7.6,10 7.6,8.2'],
  V:[9,'.9,10 4.5,0 8.1,10;_.9,10;_8.1,10'],
  X:[9,'1.1,10 7.9,0;7.6,10 1.1,0;_1.1,10;_7.6,10;_1.1,0;_7.9,0'],
  Y:[8.6,'.9,10 4.3,4.9 7.7,10;4.3,4.9 4.3,0;_.9,10;_7.7,10;_4.3,0'],
  ' ':[3.5,''],
  0:[6.4,'~3.2,10 1.4,8.6 .8,5 1.4,1.4 3.2,0 5,1.4 5.6,5 5,8.6 3.2,10'],1:[4.2,'.8,8.4 2.4,10 2.4,0;_2.4,0'],
  2:[6.2,'~.8,7.8 1.8,9.7 3.4,10 5,8.8 4.8,6.6 .7,0;.7,0 5.6,0 5.6,1.2'],3:[6,'.8,10 5,10 2.6,6;~2.6,6 4.6,5.4 5.3,3 4,.5 2,0 .6,1'],
  4:[6.4,'4.4,0 4.4,10 .6,3 6,3;_4.4,0'],5:[6,'5,10 1.4,10 1.1,5.6;~1.1,5.6 3.4,6 5.2,4.4 5,1.6 3,0 .7,.8'],
  6:[6.2,'~5,9.8 2.4,7.8 1,4.4 1.4,1.2 3.2,0 5,1.2 5.2,3.8 3.4,5.4 1.2,4'],7:[6,'.7,8.6 .7,10 5.6,10 2.4,0'],
  8:[6.2,'~3.1,10 1.3,8.8 1.6,6.6 4.6,4.4 5.2,1.8 3.1,0 1,1.8 1.6,4.4 4.6,6.6 4.9,8.8 3.1,10'],9:[6.2,'~1.2,.2 3.8,2.2 5.2,5.6 4.8,8.8 3,10 1.2,8.8 1,6.2 2.8,4.6 5,6']};
// Words, `size` high, in the middle of a place: a function from (along, up) to a point.
function write(text,size,place,space=2,slant=0){
  const k=size/10,ls=[...text].map(c=>LETTERS[c]);let u=-(ls.reduce((n,l)=>n+l[0]*k,0)+space*(ls.length-1))/2,d='';
  for(const[w,strokes]of ls){for(const s of strokes.split(';').filter(Boolean)){
      let ps=s.replace(/[~_]/,'').split(' ').map(p=>p.split(',').map(Number));
      if(s[0]=='_')ps=[[ps[0][0]-1.2,ps[0][1]],[ps[0][0]+1.2,ps[0][1]]];if(s[0]=='~')ps=curve(ps,3);
      d+=poly(ps.map(([x,y])=>place(u+(x+slant*y)*k,y*k)))}
    u+=w*k+space}
  return d}
const flat=(x,y)=>(u,v)=>[x+u,y-v];
// Along a circle, read from inside its foot (low) or from outside its head.
const rim=(q,a,low,x=CX,y=CY)=>(u,v)=>low?at(a-u/q,q-v,x,y):at(a+u/q,q+v,x,y);
// a over b, as one opaque colour
const mix=(a,b,o)=>'#'+[1,3,5].map(i=>Math.round(lerp(parseInt(b.slice(i,i+2),16),parseInt(a.slice(i,i+2),16),o)).toString(16).padStart(2,'0')).join('');
const gold=(o,on=PAPER)=>mix(GOLD,on,o),ink=(o,on=PAPER)=>mix(INK,on,o);
// The parts of a line inside: ends are found by halving.
function trace(ps,ok){let o='',was=null;
  const edge=(a,b)=>{for(let i=0;i<12;i++){const m=[(a[0]+b[0])/2,(a[1]+b[1])/2];if(ok(m))a=m;else b=m}return a};
  for(const p of ps){const now=p&&ok(p);if(was&&p){if(was[1]&&now)o+='L'+pt(p);else if(was[1])o+='L'+pt(edge(was[0],p));else if(now)o+='M'+pt(edge(p,was[0]))+'L'+pt(p)}else if(now)o+='M'+pt(p);was=p&&[p,now]}
  return o}

THEMES.push({
  id:'atlas',
  scene(g){
    const r=rng(18),sheet=g,P=(d,a={},p=g)=>el('path',{d,fill:'none',stroke:INK,...a},p),ring=(rad,a={},p=g,x=CX,y=CY)=>el('circle',{cx:x,cy:y,r:rad,fill:'none',stroke:INK,'stroke-width':.7,...a},p);
    // Points and small shapes go into one path per square, so that a small change does not draw all of them again.
    const squares=(ps,z,shape,a,p=g)=>{const m={};for(const q of ps){const k=Math.floor(q[0]/z)+' '+Math.floor(q[1]/z);m[k]=(m[k]||'')+shape(q)}for(const k in m)P(m[k],a,p)};
    const dots=(ps,w,c,p=g)=>squares(ps,113,q=>'M'+pt(q)+'h.1',{'stroke-width':w,'stroke-linecap':'round',stroke:c},p);
    const gauss=()=>(r()+r()+r()+r()-2)*1.1,range=(a,b,s)=>{const o=[];for(let v=a;v<=b;v+=s)o.push(v);return o};
    let d;const M=868,N=302,DARK='#0b1330',BLUE='#1a2550';

    // ---- The sheet: one long chart, of which a window shows a part ----
    el('rect',{x:-600,y:-900,width:1800,height:2400,fill:PAPER},g);
    const right=p=>p[0]>546&&p[0]<1200&&p[1]>-900&&p[1]<1500;
    range(330,1230,100).forEach(q=>{ring(q,{stroke:ink(.045)},g,M,N);P(trace(range(0,360,2).map(a=>at(a/360*TAU,q,M,N)),right),{'stroke-width':.8,stroke:ink(.13)})});
    d='';for(let i=0;i<72;i++)d+=trace(range(i%2?630:330,1330,20).map(q=>at((i+.5)/72*TAU,q,M,N)),right);P(d,{'stroke-width':.6,stroke:ink(.09)});
    // The graduated edge, all the way down.
    P('M534 -900V1500M541 -900V1500',{'stroke-width':.8,stroke:gold(.5)});
    for(let y=-900;y<1500;y+=240){let a='',b='';for(let i=0;i<8;i++)a+=`M537.5 ${y+i*30}v15`;for(let i=0;i<40;i++)b+=`M541 ${y+i*6}h${i%5?2.5:5}`;P(a,{'stroke-width':4,stroke:gold(.4)});P(b,{'stroke-width':.6,stroke:gold(.5)})}
    // Ruled ornament between the pictures.
    const bands=[-880,-682,-332,-7,611,786,1106,1424];
    for(const y of bands){
      P(`M556 ${y-5}H1180M556 ${y+5}H1180`,{'stroke-width':.7,stroke:gold(.55)});
      d='';for(let i=0;i<=48;i++){const x=M+(i-24)*13;if(Math.abs(i-24)>1)d+=i%2?`M${x-1.2} ${y}a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0Z`:`M${x-6} ${y}L${x} ${y-2.6}L${x+6} ${y}L${x} ${y+2.6}Z`}P(d,{fill:gold(.55),stroke:'none'});
      P(star(M,y,15,8,.38),{fill:PAPER,'stroke-width':3,stroke:PAPER});P(star(M,y,13,8,.38),{fill:gold(.8),stroke:'none'})}
    // Stars wherever nothing else is.
    const taken=[[M,N,300],...[73,531].flatMap(y=>[[596,y,46],[1140,y,46]]),[M,-507,158],[M,945,160],[M,1265,160],...[-600,-412].flatMap(y=>[[606,y,36],[1130,y,36]])];
    const free=n=>{const o=[];while(o.length<n){const p=[554+r()*634,-868+r()*2352],q=Math.hypot(p[0]-M,p[1]-N);
      if(!taken.some(c=>Math.hypot(p[0]-c[0],p[1]-c[1])<c[2])&&!bands.some(y=>Math.abs(p[1]-y)<19)&&!(p[1]<-140&&q>530&&q<612)&&!(p[1]>622&&p[1]<775))o.push(p)}return o};
    dots(free(420),1.2,ink(.4));dots(free(130),1.9,ink(.5));
    squares(free(80),240,p=>star(...p,4,4,.28),{fill:ink(.6),stroke:'none'});
    squares(free(22),240,p=>star(...p,6,6,.34),{fill:gold(.75),stroke:'none'});
    squares(free(12),240,p=>star(...p,7,8,.36),{fill:PAPER,'stroke-width':.7,stroke:gold(.75)});
    const cutG=(p,d,w=.7,fill='none',o=.85)=>P(d,{stroke:gold(o),'stroke-width':w,fill},p),label=(d,w=.9)=>P(d,{stroke:ink(.72),'stroke-width':w,'stroke-linecap':'round','stroke-linejoin':'round'});
    const inner=(x,y,k=1)=>el('g',{transform:`translate(${x} ${y})`+(k==1?'':` scale(${k})`)},g);
    // Lit part of a moon of radius m, k = 0 new .. 1 full (waxing).
    const phase=(m,k)=>`M0 ${-m}A${m} ${m} 0 0 1 0 ${m}A${f(Math.max(.1,Math.abs(1-2*k)*m))} ${m} 0 0 ${k<.5?0:1} 0 ${-m}Z`;

    // A comet over the disc.
    const hx=1066,hy=-66;d='';
    for(let i=-9;i<=9;i++){const e=i/9,l=lerp(470,330,e*e)-(i%2?46:0);d+=`M${f(hx-7)} ${f(hy+e*8)}C${f(hx-l*.3)} ${f(hy+e*17-3)} ${f(hx-l*.65)} ${f(hy+e*26-8)} ${f(hx-l)} ${f(hy+e*47-34)}`}
    cutG(g,d,.8,'none',.6);d='';for(let i=0;i<30;i++){const u=r(),e=r()*2-1;d+=star(hx-60-u*380,hy+e*(12+u*30)-6-u*26,1.5+r()*1.7)}P(d,{fill:gold(.8),stroke:'none'});
    ring(17,{fill:DARK,stroke:gold(.8)},g,hx,hy);ring(13.5,{stroke:gold(.6)},g,hx,hy);P(star(hx,hy,22,8,.3),{fill:gold(.95),stroke:DARK,'stroke-width':.8});ring(4,{fill:'#fff3cf',stroke:'none'},g,hx,hy);
    label(write('COMETA',9,flat(1130,-34),4,.2));

    // The moon's phases, on an arc about the disc.
    const PH=562;cutG(g,`M${pt(at(-.54,PH,M,N))}A${PH} ${PH} 0 0 1 ${pt(at(.54,PH,M,N))}`,.7,'none',.6);
    for(let i=0;i<9;i++){const a=(i-4)*.128,[x,y]=at(a,PH,M,N),m=18-Math.abs(i-4)*1.6,q=el('g',{transform:`translate(${pt([x,y])}) rotate(${f(a/TAU*360)})`},g);
      el('circle',{r:m+3,fill:PAPER,stroke:gold(.6),'stroke-width':.6},q);el('circle',{r:m,fill:DARK,stroke:gold(.85),'stroke-width':.9},q);
      if(i%8){const k=1-Math.abs(i-4)/4,h=el('g',i>4?{transform:'scale(-1 1)'}:{},q);cutG(h,phase(m-1.5,k),.3,gold(.85));if(k==1)P('M-5 -6a3 3 0 1 0 .1 0M4 3a4 4 0 1 0 .1 0M5 -8a1.8 1.8 0 1 0 .1 0M-6 6a2 2 0 1 0 .1 0',{stroke:PAPER,'stroke-width':.7,opacity:.6},h)}}
    label(write('PHASES LVNAE',10,rim(592,0,0,M,N),6));

    // The armillary sphere.
    let q=inner(M,-507),e=(rx,ry,y,a={})=>el('ellipse',{cx:0,cy:y,rx,ry,fill:'none',stroke:gold(.75),'stroke-width':.8,...a},q);
    el('circle',{r:132,fill:DARK,stroke:gold(.9),'stroke-width':1.4},q);el('circle',{r:122,fill:'#101a3c',stroke:gold(.8),'stroke-width':.8},q);
    d='';for(let i=0;i<180;i++)d+=seg(at(i/180*TAU,122,0,0),at(i/180*TAU,i%5?125.5:132,0,0));cutG(q,d,.6);
    const tilt=el('g',{transform:'rotate(23.4)'},q);q=tilt;
    for(const w of[30,62,92])e(w,118,0,{stroke:gold(.4)});
    for(const b of[66.6,23.4,0,-23.4,-66.6]){const c=Math.cos(b*Math.PI/180)*118,y=-Math.sin(b*Math.PI/180)*113;for(const k of[-2.5,2.5])e(c,c*.28,y+k,{stroke:gold(b?.6:.9)});
      d='';for(let i=0;i<=36;i++){const a=i/36*Math.PI,x=c*Math.cos(a),z=y+c*.28*Math.sin(a);d+=`M${f(x)} ${f(z-2.5)}v5`}cutG(q,d,.6,'none',b?.6:.9)}
    cutG(q,'M0 -146V146M-4 -138L0 -150L4 -138ZM-4 138L0 150L4 138Z',1.1,GOLD);
    const zod=el('g',{transform:'rotate(-23.4)'},q);q=zod;
    for(const y of[-5,5])e(118,38,y,{stroke:gold(.95),'stroke-width':1});d='';for(let i=0;i<=60;i++){const a=i/60*Math.PI,x=118*Math.cos(a),z=38*Math.sin(a);d+=i%5?`M${f(x)} ${f(z+2)}v3`:`M${f(x)} ${f(z-5)}v10`}cutG(q,d,.7,'none',.95);
    el('circle',{r:17,fill:BLUE,stroke:gold(.95)},q);cutG(q,'M-17 0Q0 7 17 0M-14.500 -9Q0 -3 14.500 -9M-14.500 9Q0 15 14.500 9M0 -17Q-10 0 0 17M0 -17Q10 0 0 17M0 -17V17',.5);
    label(write('SPHAERA',10,rim(143,-.5,0,M,-507),4)+write('ARMILLARIS',10,rim(153,Math.PI-.5,1,M,-507),3));

    // Four planets beside it.
    const small=(x,y)=>{const q=inner(x,y);el('circle',{r:28,fill:DARK,stroke:gold(.85)},q);el('circle',{r:25.5,fill:'none',stroke:gold(.6),'stroke-width':.6},q);return q};
    q=small(606,-600);cutG(q,'M-22 7A23 6 -18 0 1 22 -7A23 6 -18 0 1 -22 7ZM-17 5.500A18 4 -18 0 1 17 -5.500A18 4 -18 0 1 -17 5.500Z',.8);cutG(q,'M-11 3.500A11.500 11.500 0 0 1 11 -3.500Q2 3 -11 3.500Z',.8,BLUE);cutG(q,'M-9.500 6.500A11.500 11.500 0 0 0 11 2Q3 6 -9.500 6.500Z',.8,BLUE);
    q=small(1130,-600);el('circle',{r:13,fill:BLUE,stroke:gold(.9)},q);cutG(q,'M-12 -5H12M-13 -2.500H13M-13 2H13M-12.500 4.500H12.500M-10 8H10M-10 -8.500H10M3 3.200a3 1 0 1 0 6 0a3 1 0 1 0 -6 0',.7);P(star(-20,0,2.6)+star(19,-7,2.6)+star(17,11,2.6)+star(-14,15,2.6),{fill:GOLD,stroke:'none'},q);
    q=small(606,-412);el('circle',{r:12,fill:BLUE,stroke:gold(.9)},q);cutG(q,phase(10.8,.27),.3,gold(.9));P([1,3,5,7].map(i=>star(...at(i/8*TAU,20,0,0),2.6)).join(''),{fill:GOLD,stroke:'none'},q);
    q=small(1130,-412);d='';for(let i=0;i<24;i++)d+=seg(at(i/24*TAU,14,0,0),at(i/24*TAU,i%2?18:22,0,0));cutG(q,d,.8);el('circle',{r:11,fill:BLUE,stroke:gold(.9)},q);cutG(q,'M-9 -6Q-2 -9 3 -5T10 -4M-10.500 0Q-4 -3 2 1T11 1M-8 6Q0 3 8 6',.7);
    // The Great Bear at the very top.
    const bear=[[668,-812],[748,-832],[806,-810],[872,-788],[888,-734],[1010,-732],[1026,-806]];
    cutG(g,poly([...bear,bear[3]]),1,'none',.7);P(bear.map(p=>star(...p,9,6,.32)).join(''),{fill:gold(.95),stroke:PAPER,'stroke-width':1.2});label(write('VRSA MAIOR',10,flat(720,-760),4,.2));

    // An eclipse under the disc.
    const ey=698;d='';for(let i=0;i<48;i++)d+=seg(at(i/48*TAU,i%2?40:37,636,ey),at(i/48*TAU,i%4?i%2?48:54:62,636,ey));
    cutG(g,`M636 ${ey-34}L1040 ${ey}L636 ${ey+34}M636 ${ey-34}L1120 ${ey+42}M636 ${ey+34}L1120 ${ey-42}`,.6,'none',.5);cutG(g,d,.8,'none',.85);
    ring(34,{fill:BLUE,stroke:gold(.95),'stroke-width':1.2},g,636,ey);d='';for(let i=1;i<14;i++){const y=-34+i*4.86,h=Math.sqrt(1156-y*y);d+=`M${f(636+h)} ${f(ey+y)}Q${f(636+h*.4)} ${f(ey+y+3)} ${f(636-h+i*2.6)} ${f(ey+y)}`}cutG(g,d,.6,'none',.7);
    P(`M896 ${ey-12}L1040 ${ey}L896 ${ey+12}Z`,{fill:'#070c1f',stroke:'none'});
    P(trace(range(-24,24,2).map(a=>at(-TAU/4+a/360*TAU,166,1062,ey)),()=>1),{stroke:gold(.6),'stroke-dasharray':'2 3','stroke-width':.8});
    q=inner(896,ey);el('circle',{r:14,fill:DARK,stroke:gold(.95)},q);el('path',{d:phase(12.5,.5),transform:'scale(-1 1)',fill:gold(.85)},q);
    q=inner(1062,ey);el('circle',{r:25,fill:BLUE,stroke:gold(.95),'stroke-width':1.2},q);cutG(q,'M-25 0Q0 9 25 0M-21.500 -13Q0 -4 21.500 -13M-21.500 13Q0 22 21.500 13M0 -25Q-15 0 0 25M0 -25Q15 0 0 25M0 -25V25',.6);
    label(write('SOL',9,flat(728,ey-38),4,.2)+write('LVNA',9,flat(896,ey-26),3,.2)+write('TERRA',9,flat(1132,ey-8),3,.2)+write('ECLIPSIS SOLIS',10,flat(806,ey+58),4,.2));

    // The great wind rose.
    const rose=(p,turn,len,w,n)=>{let l='',m='';for(let i=0;i<n;i++){const a=turn+i/n*TAU,tip=at(a,len,0,0);l+=`M0 0L${pt(tip)}L${pt(at(a+Math.PI/n,w,0,0))}Z`;m+=`M0 0L${pt(tip)}L${pt(at(a-Math.PI/n,w,0,0))}Z`}cutG(p,m,.5,DARK);cutG(p,l,.5,gold(.9))};
    d='';for(let i=0;i<32;i++)d+=trace(range(140,560,10).map(z=>at(i/32*TAU,z,M,945)),p=>p[0]>552&&p[0]<1200&&p[1]>800&&p[1]<1092);cutG(g,d,.6,'none',.28);
    q=inner(M,945);el('circle',{r:140,fill:DARK,stroke:gold(.9),'stroke-width':1.4},q);for(const z of[136,116,112,70,66])el('circle',{r:z,fill:'none',stroke:gold(.7),'stroke-width':.7},q);
    d='';for(let i=0;i<128;i++)d+=seg(at(i/128*TAU,112,0,0),at(i/128*TAU,i%4?109:105,0,0));cutG(q,d,.6);
    rose(q,TAU/32,72,9,16);rose(q,TAU/16,86,13,8);rose(q,TAU/8,98,17,4);rose(q,0,111,21,4);el('circle',{r:8,fill:DARK,stroke:gold(.95)},q);P(star(0,0,7,8,.4),{fill:GOLD,stroke:'none'},q);
    label(write('SEPTENTRIO',11,rim(120.5,0,0,M,945),3)+write('ORIENS',11,rim(120.5,TAU/4,0,M,945),3)+write('MERIDIES',11,rim(131.5,TAU/2,1,M,945),3)+write('OCCIDENS',11,rim(120.5,-TAU/4,0,M,945),3));

    // The planets' ways.
    q=inner(M,1265);el('circle',{r:140,fill:DARK,stroke:gold(.9),'stroke-width':1.4},q);el('circle',{r:119,fill:'#101a3c',stroke:gold(.7),'stroke-width':.7},q);
    d='';for(let i=0;i<24;i++)d+=seg(at(i/24*TAU,16,0,0),at(i/24*TAU,i%2?21:26,0,0));cutG(q,d,.8);el('circle',{r:12,fill:gold(.9)},q);
    [[34,1.1,3],[47,3.6,4],[61,5.4,4.5],[75,2.3,3.5],[92,.3,7.5],[109,4.3,6]].forEach(([z,a,m],i)=>{el('circle',{r:z,fill:'none',stroke:gold(.6),'stroke-width':.7},q);const[x,y]=at(a,z,0,0);el('circle',{cx:x,cy:y,r:m+1.8,fill:'#101a3c'},q);el('circle',{cx:x,cy:y,r:m,fill:i%2?BLUE:gold(.85),stroke:gold(.95)},q);if(i==5)cutG(q,`M${f(x-11)} ${f(y+3)}A11.500 3 -16 0 1 ${f(x+11)} ${f(y-3)}A11.500 3 -16 0 1 ${f(x-11)} ${f(y+3)}Z`,.8)});
    label(write('SYSTEMA MVNDI',11,rim(124.5,0,0,M,1265),4)+write('AB SOLE ORDO',11,rim(135,TAU/2,1,M,1265),4));

    // ---- The disc. Its drawing has its middle at CX, CY. ----
    g=el('g',{transform:`translate(${M-CX} ${N-CY})`},sheet);
    const defs=el('defs',{},g),on='#121c40';
    ring(281.5,{fill:DARK,stroke:gold(.8),'stroke-width':.6});ring(276,{fill:on,stroke:GOLD,'stroke-width':1.6});ring(R,{fill:SKY,stroke:GOLD,'stroke-width':1.4});
    [272.5,266.5,246,234].forEach(q=>ring(q,{stroke:gold(.75,on)}));
    for(let k=0;k<12;k++){d='';for(let i=k*6;i<k*6+6;i+=2)d+=`M${pt(at(i/72*TAU,269.5))}A269.5 269.5 0 0 1 ${pt(at((i+1)/72*TAU,269.5))}`;P(d,{stroke:gold(.38,on),'stroke-width':6});
      d='';for(let i=k*30;i<k*30+30;i++)d+=seg(at(i/360*TAU,234),at(i/360*TAU,i%10?i%5?231:229:226.5));P(d,{stroke:gold(.8,SKY),'stroke-width':.6})}
    d='';for(let i=0;i<12;i++)d+=seg(at(i/12*TAU,266.5),at(i/12*TAU,246));P(d,{stroke:GOLD,'stroke-width':.8});
    d='';for(let i=0;i<12;i++)for(const k of[-1,1])d+=star(...at((i+.5+k*.43)/12*TAU,256.3),2.6);P(d,{fill:gold(.6,on),stroke:'none'});
    d='';for(let i=0;i<36;i++)d+=write(String(i*10),5.6,rim(237.2,i/36*TAU),1);P(d,{stroke:ink(.8,on),'stroke-width':.65});
    const type={'stroke-width':1,'stroke-linecap':'round','stroke-linejoin':'round'};
    const words=['IANVARIVS','FEBRVARIVS','MARTIVS','APRILIS','MAIVS','IVNIVS','IVLIVS','AVGVSTVS','SEPTEMBER','OCTOBER','NOVEMBER','DECEMBER'].map((m,i)=>{const low=i>2&&i<9;return write(m,8.4,rim(low?260.5:252.2,(i+.5)/12*TAU,low),3)});
    P(words.join(''),{...type,stroke:ink(.55,on)});
    const months=words.map(d=>P(d,{...type,stroke:'#ffdf93','stroke-width':1.2,opacity:0}));

    const sky=el('g',{},g),within=p=>Math.hypot(p[0]-CX,p[1]-CY)<R-.7;
    // The graticule: a true stereographic net, seen from above the 38th parallel.
    const K=R/Math.tan(35*Math.PI/180),rad=Math.PI/180,s0=Math.sin(38*rad),c0=Math.cos(38*rad);
    const proj=(h,b)=>{h*=rad;b*=rad;const cs=s0*Math.sin(b)+c0*Math.cos(b)*Math.cos(h);if(cs<-.1)return;const k=K/(1+cs);return[CX-k*Math.cos(b)*Math.sin(h),CY-k*(c0*Math.sin(b)-s0*Math.cos(b)*Math.cos(h))]};
    d='';for(let h=0;h<360;h+=15)d+=trace(range(-50,h%90?80:90,3).map(b=>proj(h,b)),within);
    for(let b=-40;b<=80;b+=20)if(b)d+=trace(range(0,360,4).map(h=>proj(h,b)),within);
    P(d,{'stroke-width':.6,stroke:mix('#b9c4ea',SKY,.2)},sky);
    P(trace(range(0,360,3).map(h=>proj(h,0)),within),{'stroke-width':1.1,stroke:mix('#b9c4ea',SKY,.42)},sky);
    const ecl=(l,b)=>{l*=rad;b*=rad;const e=23.44*rad,dec=Math.asin(Math.sin(b)*Math.cos(e)+Math.cos(b)*Math.sin(e)*Math.sin(l)),ra=Math.atan2(Math.sin(l)*Math.cos(e)-Math.tan(b)*Math.sin(e),Math.cos(l));return proj(ra/rad-279,dec/rad)};
    d=trace(range(0,360,3).map(l=>ecl(l,1.4)),within)+trace(range(0,360,3).map(l=>ecl(l,-1.4)),within);
    for(let l=0;l<360;l+=5){const a=ecl(l,1.4),b=ecl(l,l%30?-1.4:-4);if(a&&b&&within(a)&&within(b))d+=seg(a,b)}P(d,{'stroke-width':.7,stroke:gold(.7,SKY)},sky);

    // The Milky Way, stippled, with its dark rift.
    const way=curve([[668,70],[715,150],[742,235],[775,340],[822,430],[885,505],[960,570]],40),A=[],B=[],C=[];
    for(let i=0;i<4200;i++){const k=Math.floor(r()*way.length),n=across([...way.slice(Math.max(0,k-1),k+2)].map(q=>[q[0],q[1],2]),1,gauss()*34);
      const off=Math.hypot(n[0]-way[k][0]-6,n[1]-way[k][1]);if(k>120&&off<7&&r()<.8)continue;if(Math.hypot(n[0]-CX,n[1]-CY)<R-2)(i%7==0?C:i%3==0?B:A).push(n)}
    dots(A,.8,ink(.34,SKY),sky);dots(B,1,ink(.44,SKY),sky);dots(C,1.3,ink(.52,SKY),sky);
    // Field stars in five magnitudes.
    const names=[['LYRA',885,428,9.5,0,.25],['CYGNVS',697,316,7.6,.4,.46],['AQVILA',842,533,7.6,.5,.56],['DELPHINVS',727,460,6.6,.57,.61],['DRACO',955,184,7.6,.64,.7],['CORONA',1030,394,6.6,.69,.73],['SCVTVM',968,489,6.6,.72,.75]];
    const field=n=>Array.from({length:n},()=>at(r()*TAU,Math.sqrt(r())*(R-5))).filter(p=>!names.some(q=>Math.abs(p[0]-q[1])<36&&Math.abs(p[1]-q[2]+4)<10));
    dots(field(260),1,ink(.5,SKY),sky);dots(field(130),1.5,ink(.6,SKY),sky);dots(field(55),2.1,ink(.65,SKY),sky);
    P(field(34).map(p=>star(...p,3.4,4,.3)).join('')+field(12).map(p=>star(...p,4.4,6,.35)).join(''),{fill:ink(.6,SKY),stroke:'none'},sky);

    // ---- The engraved figures, one group each ----
    const fig=(stroke='#d9d3c2')=>el('g',{opacity:.1,stroke,'stroke-linejoin':'round','stroke-linecap':'round'},sky);
    const cut=(p,d,w=.8,fill=FIG,o=1)=>el('path',{d,'stroke-width':w,fill,opacity:o},p);
    // Shading across a ribbon: strokes from its edge inward.
    const shade=(c,s0,s1,every=2,from=0,to=1)=>{let o='';for(let i=Math.floor(from*c.length);i<to*c.length;i+=every)o+=seg(across(c,Math.min(i,c.length-1),s0),across(c,Math.min(i+1,c.length-1),s1));return o};
    function wing(p,arm,tail,tip,L){ // feathers fan from the tail's direction to the wing tip's
      const c=curve(arm,12),rows=[[15,1,6.5],[12,.62,6],[10,.36,5]];
      rows.forEach(([n,len,w])=>{for(let i=n-1;i>=0;i--){const u=i/(n-1),k=Math.round(u*(c.length-1)),e=u*u;cut(p,feather(c[k][0],c[k][1],lerp(tail,tip,e),L*len*lerp(.72,1.1,u),w),.55)}});
      cut(p,outline(c),.8);cut(p,shade(c,1,.1,2),.45,'none')}
    function plumage(c,a,b){let o='';for(let i=Math.floor(a*c.length);i<b*c.length;i+=2)for(let s=i%4<2?-.6:-.9;s<=.91;s+=.6){const q=across(c,i,s),n=across(c,Math.max(0,i-1),s);if((c[i][2]||0)>9)o+=`M${pt(across(c,i,Math.max(-1,s-.3)))}Q${pt([2*n[0]-q[0],2*n[1]-q[1]])} ${pt(across(c,i,Math.min(1,s+.3)))}`}return o}

    // Cygnus
    const cyg=fig();
    for(const i of[-3,3,-2,2,-1,1,0])cut(cyg,feather(729,190,-1.8+i*.085,50-Math.abs(i)*8,5.5),.6);
    wing(cyg,[[739,212,9],[768,190,8],[800,174,6],[832,152,2]],1.05,-.35,44);
    wing(cyg,[[731,214,9],[702,226,8],[678,250,6],[657,290,2]],.95,2.0,44);
    let c=curve([[724,166,5],[728,184,20],[735,210,27],[743,240,20],[752,266,10],[754,292,7],[757,318,6.5],[768,338,9],[777,350,6],[785,361,1]],10);
    cut(cyg,outline(c),.9);cut(cyg,plumage(c,.08,.46),.5,'none');cut(cyg,shade(c,1,.35,1,.1,.92),.45,'none');
    cut(cyg,'M771 346L778 342M774 349L784 360',.6,'none');cut(cyg,'M768.5 338.5h.01',1.8,'none');
    // Aquila
    const aql=fig();
    for(let i=-3;i<=3;i++)cut(aql,feather(826,492,.86+i*.17,32-Math.abs(i)*1.5,8),.6);
    wing(aql,[[801,456,9],[828,440,8],[862,430,6],[898,436,2]],1.15,.35,36);
    wing(aql,[[792,468,9],[774,477,8],[760,489,6],[757,503,2]],.7,1.0,28);
    c=curve([[830,498,8],[816,482,22],[801,464,25],[789,450,17],[780,441,12],[772,435,10],[765,435,5],[760,441,1]],10);
    cut(aql,outline(c),.9);cut(aql,plumage(c,.08,.55),.5,'none');cut(aql,shade(c,-1,-.3,1,.1,.8),.45,'none');cut(aql,'M773 434h.01',1.9,'none');
    // Delphinus
    const del=fig();
    cut(del,'M738 432C728 436 722 446 725 454C732 450 737 446 739 440C744 446 752 448 758 446C756 437 748 432 738 432Z',.8);
    cut(del,'M706 386C710 376 718 372 727 373C722 379 722 384 724 391Z',.8);cut(del,'M700 407C700 416 705 422 713 424C711 416 712 411 715 405Z',.8);
    c=curve([[670,428,1.5],[676,420,5],[684,407,16],[702,396,20],[722,398,16],[735,412,9],[739,434,4]],10);
    cut(del,outline(c),.9);cut(del,shade(c,1,.2,1,.12,.95),.45,'none');cut(del,shade(c,-1,-.7,2,.3,.95),.45,'none');cut(del,'M682 405h.01',2,'none');cut(del,'M691 393Q697 401 695 411',.7,'none');
    // Draco
    const dra=fig();
    c=curve([[838,130,.5],[872,109,5],[908,121,8],[930,149,10],[960,158,11],[986,142,11],[1014,154,11],[1029,185,11],[1012,212,10],[988,224,9],[990,248,8],[1014,260,8],[1031,257,13],[1041,256,9],[1049,257,3]],12);
    cut(dra,'M1049 257q6 -3 9 1M1054 256q4 3 8 1',.8,'none');cut(dra,outline(c),.9);
    cut(dra,shade(c,1,-.3,2,.04,.86)+shade(c,-1,.0,4,.04,.86),.45,'none');cut(dra,poly(c.slice(8,-28).map((_,i)=>across(c,i+8,-.45))),.5,'none');
    cut(dra,'M1034 253.5h.01',2,'none');cut(dra,'M1024 251l-7 -6M1022 262l-7 6M1038 258l11 0',.8,'none');
    // Corona Borealis, a wreath
    const crb=fig(),W=[1030,335];
    for(let i=0;i<24;i++){const s=i%2?1:-1,a=Math.PI+s*(.1+Math.floor(i/2)*.21),q=at(a,29,...W),dir=a+(s<0?Math.PI:0);for(const k of[-.6,.6])cut(crb,feather(q[0],q[1],dir+k,13,6),.55)}
    cut(crb,`M${pt(at(Math.PI-2.5,29,...W))}A29 29 0 1 1 ${pt(at(Math.PI+2.5,29,...W))}`,1.1,'none');
    cut(crb,'M1030 364C1020 372 1018 378 1012 380M1030 364C1040 372 1042 378 1048 380M1026 364a4 4 0 1 0 8 0a4 4 0 1 0 -8 0',.9);
    // Scutum
    const sct=fig(),sh='M968 408C976 414 986 415 995 412C999 438 990 462 968 474C946 462 937 438 941 412C950 415 960 414 968 408Z';
    cut(sct,sh,1);cut(sct,sh,.6,'none').setAttribute('transform','translate(968 440) scale(.86) translate(-968 -440)');
    cut(sct,'M964.5 414V469M971.5 414V469M943 433H993M943 440H993',.7,'none');d='';for(let i=0;i<9;i++)d+=`M${973} ${416+i*1.9}H${991-i*.05}`;for(let i=0;i<11;i++)d+=`M${945+i*.9} ${442.5+i*2.1}H963`;cut(sct,d,.45,'none');
    // Lyra, the main figure: its own drawing runs from y 0 to 225, middle x 0.
    const X=885,Y=188,lyr=fig('#f6d995'),L=el('g',{transform:`translate(${X} ${Y})`},lyr);
    const box='M-45 147C-22 157 22 157 45 147C64 170 50 214 0 223C-50 214 -64 170 -45 147Z';
    el('path',{d:box},el('clipPath',{id:'atlas-box'},defs));
    for(const s of[-1,1]){
      const a=curve([[36,158,15],[58,128,13],[70,92,11],[63,60,9],[51,34,8],[50,14,7],[62,1,6],[76,4,5],[78,16,4],[69,19,2.5],[67,13,1]].map(p=>[p[0]*s,p[1],p[2]]),12);
      cut(L,outline(a),1);cut(L,shade(a,s,s*.05,1,.02,.95),.4,'none');cut(L,shade(a,-s,-s*.62,2,.02,.7),.4,'none');
      cut(L,[.2,.215,.44,.455].map(u=>seg(across(a,Math.round(u*a.length),1),across(a,Math.round(u*a.length),-1))).join(''),.9,'none');
      cut(L,feather(60*s,128,s>0?-.2:Math.PI+.2,20,9),.6);cut(L,feather(60*s,130,s>0?.5:Math.PI-.5,17,8),.6)}
    cut(L,box,1.2);
    const inside=el('g',{'clip-path':'url(#atlas-box)'},L);
    d='';for(let i=0;i<20;i++)d+=`M${-70+i*1.4} ${150+i*3.9}Q0 ${190+i*3.4} ${70-i*1.4} ${150+i*3.9}`;cut(inside,d,.4,'none',.75);
    d='';for(let i=0;i<20;i++)d+=`M${20+i*2.4} 145Q${36+i*2.2} 185 ${6+i*2.6} 226`;cut(inside,d,.45,'none',.85);
    cut(L,'M-37 155C-18 162 18 162 37 155C50 174 40 206 0 214C-40 206 -50 174 -37 155Z',.8,'none');
    // rose of the sounding board
    el('circle',{cx:0,cy:193,r:13,fill:FIG,'stroke-width':.9},L);cut(L,star(0,193,12,8,.45),.6);cut(L,star(0,193,6,8,.4,.39),.5,'#f6d995');
    // strings, yoke, pegs, bridge
    d='';for(let i=-3;i<=3;i++)d+=`M${i*8} 37L${i*5.4} 173`;cut(L,d,.8,'none');
    c=curve([[-70,33,6],[-45,38,8],[0,35,9],[45,38,8],[70,33,6]],14);cut(L,outline(c),1);cut(L,shade(c,1,.1,1),.4,'none');
    d='';for(let i=-3;i<=3;i++)d+=`M${i*8-1.6} 41V28.5a1.6 2.4 0 0 1 3.2 0V41Z`;cut(L,d,.7);
    for(const s of[-1,1])cut(L,`M${70*s} 29.5a4.5 4.5 0 1 ${s>0?1:0} 0 7Z`,.9);
    cut(L,'M-23 170C-10 166 10 166 23 170L21 176C10 173 -10 173 -21 176Z',.9);

    // Its radiance at the end: thin rings and rays, no blur.
    const glory=[],shine=(d,o)=>{const e=P(d,{stroke:gold(o,SKY),'stroke-width':.8,opacity:0},sky);sky.insertBefore(e,cyg);glory.push(e)};
    d='';for(let i=0;i<120;i++)d+=seg(at((i+.5)/120*TAU,i%2?126:122,X,300),at((i+.5)/120*TAU,i%10==0?178:i%5==0?162:i%2?138:148,X,300));shine(d,.55);
    shine([116,119].map(q=>`M${X-q} 300a${q} ${q} 0 1 0 ${2*q} 0a${q} ${q} 0 1 0 ${-2*q} 0Z`).join(''),.75);

    // ---- The constellations: [x, y, magnitude], lines by index, begin and end in the song ----
    // What changes, in n steps from one value to another.
    const items=[],steps=(e,name,a,b,n=5,from=0,to=1)=>{let was;items.push(t=>{const v=+lerp(from,to,Math.round(part(t,a,b)*n)/n).toFixed(2);if(v!==was)e.setAttribute(name,was=v)})};
    const lit=el('g',{},sky);
    function group(stars,lines,a,b,w=1){
      const born=stars.map((_,i)=>a+(b-a)*i/stars.length),step=(b-a)/stars.length;
      P(stars.map(([x,y,m])=>star(x,y,m*.75,m>6?6:4,.32)).join(''),{fill:ink(.75,SKY),stroke:'none'},sky).after(lit);
      lines.forEach(([i,j,thin])=>{const p=stars[i],q=stars[j],l=Math.hypot(q[0]-p[0],q[1]-p[1]),ga=(p[2]+.5)/l,gb=(q[2]+.5)/l,s=Math.max(born[i],born[j]);
        steps(P(seg([lerp(p[0],q[0],ga),lerp(p[1],q[1],ga)],[lerp(p[0],q[0],1-gb),lerp(p[1],q[1],1-gb)]),{stroke:thin?gold(.75,SKY):GOLD,'stroke-width':thin?.9*w:1.4*w,pathLength:1,'stroke-dasharray':'1 2'},lit),'stroke-dashoffset',s,s+step*1.3,8,1,0)});
      stars.forEach(([x,y,m],i)=>{
        const e=el('g',{},lit);
        el('circle',{cx:x,cy:y,r:m*.62,fill:SKY,stroke:'none'},e);
        P(star(x,y,m*1.25,m>6?8:4,.26),{fill:GOLD,stroke:'none'},e);P(star(x,y,m*.72,m>6?8:4,.4,Math.PI/(m>6?8:4)),{fill:'#fff3cf',stroke:'none'},e);
        if(m>5)el('circle',{cx:x,cy:y,r:m*1.5,fill:'none',stroke:gold(.8,SKY),'stroke-width':.6},e);
        steps(e,'opacity',born[i],born[i]+step*.9)})}
    const at0=p=>[p[0]+X,p[1]+Y,p[2]];
    group([[58,45,11],[25,25,6],[23,71,6],[-20,86,6],[-40,179,8],[0,164,8],[70,96,5],[43,150,5],[0,223,6],[-43,150,5],[-70,96,5],[-55,40,6],[-73,4,5],[73,4,5]].map(at0),
      [[0,1],[1,2],[0,2],[2,3],[3,4],[4,5],[5,2],[0,6,1],[6,7,1],[7,8,1],[8,9,1],[9,10,1],[10,11,1],[11,12,1],[11,1,1],[0,13,1]],.01,.3);
    group([[722,160,10],[735,209,8],[798,177,6.5],[841,150,5],[679,249,6.5],[656,296,5],[749,262,5],[756,312,5],[775,350,7.5]],[[0,1],[1,2],[2,3],[1,4],[4,5],[1,6],[6,7],[7,8]],.3,.46);
    group([[793,453,10],[781,440,5.5],[806,468,5.5],[836,440,6],[894,436,6],[763,487,6],[834,500,6]],[[0,1],[0,2],[2,3],[3,4],[2,5],[2,6]],.45,.56);
    group([[683,410,5.5],[698,391,5.5],[718,392,5],[711,408,5],[739,434,5.5]],[[0,1],[1,2],[2,3],[3,0],[2,4]],.55,.61);
    group([[842,127,4.5],[874,109,5],[908,121,5],[930,149,5.5],[960,158,5],[986,142,6],[1014,154,5],[1029,185,6],[1012,212,5],[988,224,5],[990,248,5],[1014,260,5],[1036,256,7]],Array.from({length:12},(_,i)=>[i,i+1]),.6,.7);
    group([-2.3,-1.5,-.75,0,.75,1.5,2.3].map((a,i)=>[...at(Math.PI+a,29,...W),i==2?7:4.8]),Array.from({length:6},(_,i)=>[i,i+1]),.68,.73);
    group([[968,410,6],[993,434,5],[968,472,6],[943,434,5]],[[0,1],[1,2],[2,3],[3,0]],.71,.75);

    // Names, set along with their figures' stars, with some clear sky about them.
    names.forEach(([n,x,y,s,a,b])=>{
      const d=write(n,s,flat(x,y),s*.34,.2),o={'stroke-linecap':'round','stroke-linejoin':'round'};P(d,{...o,stroke:SKY,'stroke-width':4.5},lit);
      steps(P(d,{...o,'stroke-width':s/8.5},lit),'opacity',a,b,5,.5,1)});
    // The figures come one after another, and the Lyre last.
    [sct,crb,del,aql,dra,cyg,lyr].forEach((e,i)=>steps(e,'opacity',.752+i*.0335,.752+(i+1)*.0335,8,.1,1));
    glory.forEach(e=>steps(e,'opacity',.975,1));
    months.forEach((e,i)=>steps(e,'opacity',i/12,(i+1)/12));

    // ---- The way of the song on the rim, in pieces so that each step is small, and the moon that travels it ----
    for(let i=0;i<24;i++)steps(P(`M${pt(at(i/24*TAU-.002,269.5))}A269.5 269.5 0 0 1 ${pt(at((i+1)/24*TAU,269.5))}`,{stroke:GOLD,'stroke-width':5,pathLength:1,'stroke-dasharray':'1 2'}),'stroke-dashoffset',i/24,(i+1)/24,10,1,0);
    const moon=el('g',{},g);el('circle',{r:12,fill:PAPER,stroke:GOLD,'stroke-width':1},moon);el('circle',{r:9,fill:'#26336a',stroke:'#fff3cf','stroke-width':.8},moon);const face=el('path',{fill:'#fff3cf'},moon);

    // ---- Corner roundels: sun, moon, phases, wind rose ----
    g=sheet;
    const round=(x,y)=>{const q=inner(x,y,.9);el('circle',{r:44,fill:DARK,stroke:GOLD,'stroke-width':1.2},q);el('circle',{r:40.5,fill:'none',stroke:gold(.8),'stroke-width':.6},q);
      let s='';for(let i=0;i<72;i++)s+=seg(at(i/72*TAU,40.5,0,0),at(i/72*TAU,i%6?42:44,0,0));cutG(q,s,.6);return q};
    q=round(596,73);d='';for(let i=0;i<16;i++){const a=i/16*TAU,w=.12;if(i%2)d+=`M${pt(at(a-w,16,0,0))}Q${pt(at(a-w-.1,24,0,0))} ${pt(at(a,29,0,0))}T${pt(at(a+.05,36,0,0))}Q${pt(at(a+.14,28,0,0))} ${pt(at(a+w+.02,16,0,0))}`;else d+=`M${pt(at(a-w,16,0,0))}L${pt(at(a,37,0,0))}L${pt(at(a+w,16,0,0))}`}
    cutG(q,d,.7,BLUE,1);d='';for(let i=0;i<16;i+=2)d+=`M${pt(at(i/16*TAU,16,0,0))}L${pt(at(i/16*TAU,37,0,0))}L${pt(at(i/16*TAU+.12,16,0,0))}Z`;cutG(q,d,.3,GOLD,1);
    el('circle',{r:14.5,fill:DARK,stroke:GOLD,'stroke-width':1},q);d='';for(let i=1;i<9;i++){const y=-12.5+i*2.9,h=Math.sqrt(156-y*y);d+=`M${f(h)} ${f(y)}Q${f(h*.5)} ${f(y+2)} ${f(-h+i*1.4)} ${f(y)}`}cutG(q,d,.55,'none',1);
    q=round(1140,73);cutG(q,'M9 -27A28 28 0 1 0 9 27A22.5 22.5 0 1 1 9 -27Z',1,BLUE,1);
    d='';for(let i=0;i<27;i++){const y=-25+i*1.93,o=-Math.sqrt(784-y*y)+.4,n=9-Math.sqrt(729-y*y)*.78;const e=Math.max(o,Math.min(n,o+lerp(3,11,1-Math.abs(y)/26)));d+=`M${f(o)} ${f(y)}Q${f((o+e)/2)} ${f(y+1.2)} ${f(e)} ${f(y)}`}cutG(q,d,.55,'none',1);
    cutG(q,star(14,0,8,8,.35)+star(24,-15,3.4)+star(24,16,3.4)+star(5,-10,2.2)+star(5,12,2.2),.2,GOLD,1);
    q=round(596,531);el('circle',{r:27,fill:'none',stroke:gold(.7),'stroke-width':.6},q);
    for(let i=0;i<8;i++){const[x,y]=at(i/8*TAU,27,0,0),m=el('g',{transform:`translate(${pt([x,y])})`+(i>4?' scale(-1 1)':'')},q);el('circle',{r:6.4,fill:DARK,stroke:GOLD,'stroke-width':.8},m);if(i)cutG(m,phase(6.4,(i>4?8-i:i)/4),.2,GOLD,1)}
    cutG(q,star(0,0,13,8,.4),.6,BLUE,1);el('circle',{r:4.2,fill:GOLD},q);
    q=round(1140,531);for(const z of[23,20.5])el('circle',{r:z,fill:'none',stroke:gold(.8),'stroke-width':.6},q);
    rose(q,TAU/16,24,6,8);rose(q,TAU/8,29,8,4);rose(q,0,37,8.5,4);el('circle',{r:3,fill:DARK,stroke:GOLD},q);

    let was,lune;
    return t=>{
      for(const go of items)go(t);
      const n=Math.round(t*240)/240,k=Math.round(t*16)/16;
      if(n!==was)moon.setAttribute('transform',`translate(${pt(at((was=n)*TAU,269.5))})`);
      if(k!==lune)face.setAttribute('d',phase(9,lune=k))}
  },
  panel(g){
    const on='#141e42';el('rect',{x:5.5,y:5.5,width:2589,height:77,rx:4,fill:'none',stroke:gold(.32,on),'stroke-width':.7},g);
    let d='';for(let x=14;x<=2586;x+=6)d+=`M${x} 5.5v${(x-14)%60?(x-14)%30?2.5:3.5:5}`;el('path',{d,stroke:gold(.4,on),'stroke-width':.7,fill:'none'},g);
  },
  bar(g,w){
    let d='';for(let i=0;i<=60;i++)d+=`M${f(i*w/60)} 0v${i%10?i%5?3.5:5:7.5}`;
    el('path',{d:d+`M0 0H${w}`,stroke:'#847f7b','stroke-width':.9,fill:'none'},g);
    const c=el('rect',{x:-1,y:-4,height:14},el('clipPath',{id:'atlas-bar'},el('defs',{},g)));
    el('path',{d:d+`M0 0H${w}M0 -1.5H${w}`,stroke:GOLD,'stroke-width':1.6,fill:'none','clip-path':'url(#atlas-bar)'},g);
    const s=el('path',{d:star(0,0,10,8,.38),fill:'#ffe7ab',stroke:'#141e42','stroke-width':1.2},g);
    return t=>{c.setAttribute('width',f(1+w*t));s.setAttribute('transform',`translate(${f(w*t)} -.7)`)}
  }
})})()
