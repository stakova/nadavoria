(()=>{
const CLOTH='#f4ead3',LINE='#8a5526',INDIGO='#33588c',DEEP='#1c3157',SKY='#7393b5',SOGA='#a5622a',TAN='#c8924f',DARK='#3a241a';
const n=v=>+v.toFixed(1),S=Math.sin,C=Math.cos,PI=Math.PI,lerp=(a,b,u)=>a+(b-a)*u;
// A closed line through the middles of the points: soft, like a canting's.
const loop=p=>{const m=(a,b)=>n((a[0]+b[0])/2)+' '+n((a[1]+b[1])/2);let d='M'+m(p.at(-1),p[0]);p.forEach((q,i)=>d+='Q'+n(q[0])+' '+n(q[1])+' '+m(q,p[(i+1)%p.length]));return d+'Z'};
const line=p=>{let d='M'+n(p[0][0])+' '+n(p[0][1]);for(let i=1;i<p.length-1;i++)d+='Q'+n(p[i][0])+' '+n(p[i][1])+' '+n((p[i][0]+p[i+1][0])/2)+' '+n((p[i][1]+p[i+1][1])/2);const z=p.at(-1);return d+'L'+n(z[0])+' '+n(z[1])};
const dot=(x,y,r)=>`M${n(x-r)} ${n(y)}a${r} ${r} 0 1 0 ${2*r} 0a${r} ${r} 0 1 0 ${-2*r} 0Z`;
const bez=(a,b,c,d,u)=>{const v=1-u;return[0,1].map(i=>v*v*v*a[i]+3*v*v*u*b[i]+3*v*u*u*c[i]+u*u*u*d[i])};
const curve=(k,a,b,c,d)=>Array.from({length:k+1},(_,i)=>bez(a,b,c,d,i/k));
const normal=(p,i)=>{const a=p[Math.max(0,i-1)],b=p[Math.min(p.length-1,i+1)],l=Math.hypot(b[0]-a[0],b[1]-a[1])||1;return[(a[1]-b[1])/l,(b[0]-a[0])/l]};
// The points beside a middle line, at k times its half width.
const beside=(p,w,k)=>p.map((q,i)=>{const m=normal(p,i),h=w(i/(p.length-1))*k;return[q[0]+m[0]*h,q[1]+m[1]*h]});
// The same path in steps from where it begins: a drawing that comes again and again then takes little room in the recording.
const rel=d=>{let x=0,y=0,u=0,v=0;return d.replace(/([MLQ])([^MLQZ]*)|Z/g,(all,c,a)=>{if(!c){x=u;y=v;return'z'}
  const q=a.trim().split(/ +/).map(Number),o=q.map((k,i)=>n(k-(i%2?y:x))).join(' ');[x,y]=q.slice(-2);if(c=='M'){u=x;v=y}return c.toLowerCase()+o})};
const mirror=p=>p.map(([x,y])=>[-x,y]);

// The medallion's edge about its centre: one quarter, mirrored twice.
const Q=[...curve(14,[0,-276],[16,-228],[70,-224],[116,-208]),...curve(12,[116,-208],[172,-186],[186,-140],[212,-104]).slice(1),...curve(12,[212,-104],[234,-74],[244,-22],[286,0]).slice(1)];
const EDGE=[...Q,...Q.slice(0,-1).reverse().map(([x,y])=>[x,-y]),...Q.slice(1).map(([x,y])=>[-x,-y]),...Q.slice(1,-1).reverse().map(([x,y])=>[-x,y])];
const poly=(p,k=1)=>'M'+p.map(q=>n(q[0]*k)+' '+n(q[1]*k)).join('L')+'Z';
const inside=(x,y,k=1)=>{let r=false;for(let i=0,j=EDGE.length-1;i<EDGE.length;j=i++){const[a,b]=EDGE[i],[c,d]=EDGE[j];if((b*k>y)!=(d*k>y)&&x<(c-a)*k*(y-b*k)/(d*k-b*k)+a*k)r=!r}return r};
// The medallion's place and size on the cloth.
const MX=906,MY=302,K=.9;
const mix=(a,b,v)=>'#'+[1,3,5].map(i=>Math.round(lerp(parseInt(a.slice(i,i+2),16),parseInt(b.slice(i,i+2),16),v)).toString(16).padStart(2,'0')).join('');

THEMES.push({
id:'batik',
scene(g){
  const R=rng(17),j=a=>(R()-.5)*a,dyes=[];
  // A dye that takes from a to a+len of the song: f(0..1) puts on as much of it, in a few steps.
  const dye=(a,f,len=.034,steps=4)=>{f(0);dyes.push({a,b:a+len,f,steps,was:0})};
  // When the hand gets to a place: down the cloth with the indigo, back up with the soga. What only tall windows show goes quickly.
  const down=y=>y<-60?.1*part(y,-900,-60):y<664?.1+.8*part(y,-60,664):.9+.1*part(y,664,1500);
  const across=x=>.24*part(x,535,1200);
  const blue=(x,y)=>.012+.42*clamp(down(y)*.76+across(x)+j(.13));
  const brown=(x,y)=>.5+.4*clamp((1-down(y))*.76+across(x)+j(.13));
  const path=(p,d,o)=>el('path',{d,fill:'none','stroke-linecap':'round','stroke-linejoin':'round',...o},p);
  const set=(e,o)=>{for(const k in o)e.setAttribute(k,o[k])};

  // The cloth: mori with its slubs, and the pencil's guide lines for the part not yet begun.
  el('rect',{x:-600,y:-900,width:1810,height:2400,fill:CLOTH},g);
  let d='';for(let i=0;i<1300;i++){const x=-600+R()*1100,y=-900+R()*2400,l=5+R()*20;d+=`M${x|0} ${y|0}${i%2?'h':'v'}${l|0}`}
  path(g,d,{stroke:mix(CLOTH,'#b99a68',.14),'stroke-width':.7});
  d='';for(let y=-902;y<1500;y+=88)for(let x=-626;x<500;x+=88)d+=`M${x} ${y+44}l44 -44l44 44l-44 44Z`+dot(x+44,y+44,31);
  path(g,d,{stroke:mix(CLOTH,'#8d7a62',.13),'stroke-width':.7});

  // Kawung: petals on the sides of a slanted lattice, dyed ground in its squares.
  const field=el('g',{},g),H=23,X0=611,TOP=-130,END=740;
  const petal=(x,y,sx,sy)=>{const p=[];for(let i=0;i<=8;i++)p.push([x+sx*lerp(2.2,H-2.2,i/8),y+sy*lerp(2.2,H-2.2,i/8)]);
    const w=u=>6.7*Math.pow(S(PI*clamp(u,.04,.96)),.72)+j(.5);return{d:loop([...beside(p,w,1),...beside(p,w,-1).reverse()]),seed:line(p.slice(2,4))+line(p.slice(5,7))}};
  const hid=(x,y)=>[[H,0],[-H,0],[0,H],[0,-H]].every(([a,b])=>inside((x+a-MX)/K,(y+b-MY)/K));
  const star=(x,y)=>`M${n(x-5)} ${n(y)}h10M${n(x)} ${n(y-5)}v10`,sq=(x,y,h)=>`M${n(x-h)} ${n(y)}l${h} ${-h}l${h} ${h}l${-h} ${h}Z`;
  // Eight flowers drawn by hand, for each side of the lattice: no two that meet are quite the same.
  const flowers=Array.from({length:8},()=>[-1,1].map(from=>{let d='',s='';for(const sx of[-1,1])for(const sy of[-1,1]){if(sx<from&&from>0)continue;const q=petal(j(.8),j(.8),sx,sy);d+=q.d;s+=q.seed}return[rel(d),rel(s)]}));
  // Around the picture each square and flower is dyed by itself; far above and below, whole pools of them, each with an uneven edge.
  const patches=[],far=[];
  for(const y0 of[-845,TOP-55+660+275])for(let r=0;r<7;r++)for(let c=0;c<3;c++)far.push({x:X0+(c+.5)*200+j(110),y:y0+r*110+j(60),ground:'',petals:''});
  const patch=(x,y)=>{if(y>=TOP&&y<=END){const q={x,y,ground:'',petals:''};patches.push(q);return q}
    let best,least=1e9;for(const f of far){const l=Math.hypot(f.x-x,f.y-y)+j(24);if((f.y<300)==(y<300)&&l<least){least=l;best=f}}return best};
  // What the wax covers is a still drawing over the ground, in blocks, so that little of it is painted again with each dye.
  const blocks=new Map(),block=(x,y)=>{const k=Math.floor(y/184)*9+Math.floor((x-X0)/200);if(!blocks.has(k))blocks.set(k,{wax:'',ink:'',seed:''});return blocks.get(k)};
  for(let r=-39;r<67;r++)for(let c=0;c<27;c++){const x=X0+c*H,y=r*H-10;if(hid(x,y))continue;
    if((r+c)&1){patch(x,y).ground+=sq(x,y,H+.6);const b=block(x,y);b.ink+=star(x,y);b.wax+=star(x,y)+dot(x-5,y-5,.5)+dot(x+5,y-5,.5)+dot(x-5,y+5,.5)+dot(x+5,y+5,.5)}
    else if(!(r&1)){const f=patch(x,y),b=block(x,y);[p,s]=flowers[R()*8|0][c?0:1];f.petals+=`M${x} ${y}`+p;b.seed+=`M${x} ${y}`+s}}
  patches.push(...far);
  for(const f of patches)if(f.ground){const e=path(field,f.ground),b=['#33588c','#2e5184','#3a6096'][R()*3|0],k=[DARK,'#402819','#34211b'][R()*3|0];
    dye(blue(f.x,f.y),v=>e.setAttribute('fill',mix(CLOTH,b,v)));dye(brown(f.x,f.y)+.02,v=>v&&e.setAttribute('fill',mix(b,k,v)))}
  for(const b of blocks.values()){path(field,b.wax,{stroke:CLOTH,'stroke-width':1.7});path(field,b.ink,{stroke:LINE,'stroke-width':.6})}
  // From a line on bare cloth to a dyed shape that the wax's line keeps apart from the next. In one element, with opaque colours.
  const fill=(e,color,at,w)=>dye(at,v=>set(e,{fill:mix(CLOTH,color,v),stroke:mix(LINE,CLOTH,v),'stroke-width':n(lerp(.9,w,v))}));
  for(const f of patches)if(f.petals)fill(path(field,f.petals),[TAN,'#c08845','#cd9a5a'][R()*3|0],brown(f.x,f.y),1.9);
  for(const b of blocks.values())path(field,b.seed,{stroke:'#5b3218','stroke-width':1.2});

  // One drawn shape: its outline, and the isen, the fine lines in it.
  const shape=(p,d,isen,color,at,w=1.7)=>{
    fill(path(p,d),color,at,w);if(isen){const e=path(p,isen);dye(at,v=>set(e,{stroke:mix(LINE,CLOTH,v),'stroke-width':n(lerp(.7,1.2,v))}))}};

  // Parang along the edge of the field, blades leaning one way: one by one beside the picture, four at a time beyond it.
  const band=el('g',{},g),BX=571,runs=[];
  el('rect',{x:535,y:-900,width:X0-535,height:2400,fill:CLOTH},band);
  for(let y=-900;y<1530;){const k=y>=TOP-20&&y<END?1:4;runs.push(Array.from({length:k},(_,i)=>y+i*30));y+=k*30}
  const when=runs.map(l=>{const y=l[l.length>>1];return[blue(BX,y),brown(BX,y)]});
  runs.forEach((l,i)=>{const e=el('rect',{x:542,y:l[0]-15,width:58,height:30*l.length+.6},band);
    dye(when[i][0],v=>e.setAttribute('fill',mix(CLOTH,'#2b4c7d',v)));dye(when[i][1]+.02,v=>v&&e.setAttribute('fill',mix('#2b4c7d',DARK,v)))});
  const drawn=Array.from({length:6},()=>{const p=[[12,-25],[19,-27],[24,-22],[22,-14],[14,-8],[5,-3],[-5,3],[-14,8],[-22,14],[-24,22],[-19,27],[-12,25]].map(([a,b])=>[a+j(.8),b+j(.8)]),w=u=>2.2+4.6*Math.pow(S(PI*clamp(u,.02,.98)),1.5);
    return[rel(loop([...beside(p,w,1),...beside(p,w,-1).reverse()])),rel(line(p.slice(3,9)))]});
  runs.forEach((l,i)=>{let out='',isen='',gems='';
    for(const y of l){const[o,m]=drawn[R()*6|0];out+=`M${BX} ${y}`+o;isen+=`M${BX} ${y}`+m;for(const s of[-1,1])gems+=sq(BX+s*21,y+s*3.5,4.6)}
    shape(band,out,isen,TAN,when[i][1]);shape(band,gems,'',SKY,when[i][0],1.2)});
  // The strips beside it cover the blades' ends.
  for(const x of[535,600.2])el('rect',{x,y:-900,width:x<600?7:X0-x,height:2400,fill:CLOTH},band);
  path(band,'M535.5-900V1500M541.8-900V1500M600.4-900V1500M606.8-900V1500',{stroke:LINE,'stroke-width':1});
  d='';for(let y=-896;y<1500;y+=9)d+=dot(603.6+j(.5),y,1.1)+dot(538.6+j(.5),y+4,1.1);path(band,d,{fill:LINE,stroke:'none'});

  // The medallion, edged with modang: tongues of flame.
  const m=el('g',{transform:`translate(${MX} ${MY}) scale(${K})`},g),W=(x,y)=>[x*K+MX,y*K+MY];
  path(m,poly(EDGE,1.0),{fill:CLOTH,stroke:CLOTH,'stroke-width':14});
  let run=0,next=15;const at=[];for(let i=0;i<Q.length-1;i++){const a=Q[i],b=Q[i+1],l=Math.hypot(b[0]-a[0],b[1]-a[1]);while(next<run+l){const u=(next-run)/l;at.push([lerp(a[0],b[0],u),lerp(a[1],b[1],u),(b[1]-a[1])/l,(a[0]-b[0])/l]);next+=20.7}run+=l}
  for(const sx of[-1,1])for(const sy of[-1,1])for(const[x,y,nx,ny]of at){
    const f=(a,b)=>[sx*(x+ny*a+nx*b+j(.7)),sy*(y-nx*a+ny*b+j(.7))];
    shape(m,loop([f(-10,1),f(-11,8),f(-5,14),f(3,18),f(9,25),f(8,15),f(11,8),f(10,1),f(0,0)]),line([f(-4,4),f(-2,9),f(4,14)]),SOGA,brown(...W(sx*x,sy*y))+.03)}
  // A bud on each of the four points.
  for(const[x,y,ux,uy]of[[0,-272,0,-1],[0,272,0,1],[282,0,1,0],[-282,0,-1,0]]){const f=(a,b)=>[x-uy*a+ux*b,y+ux*a+uy*b];
    shape(m,loop([f(-9,-2),f(-10,7),f(-4,14),f(0,27),f(4,14),f(10,7),f(9,-2)]),line([f(0,3),f(0,9),f(0,16)]),TAN,brown(...W(x,y))+.03)}
  path(m,poly(EDGE),{fill:CLOTH,stroke:LINE,'stroke-width':1.3});
  d='';run=0;next=0;for(let i=0;i<EDGE.length;i++){const a=EDGE[i],b=EDGE[(i+1)%EDGE.length],l=Math.hypot(b[0]-a[0],b[1]-a[1]);while(next<run+l){const u=(next-run)/l;d+=dot(lerp(a[0],b[0],u)*.975,lerp(a[1],b[1],u)*.975,1.5);next+=8}run+=l}
  path(m,d,{fill:LINE,stroke:'none'});
  const mclip=el('clipPath',{id:'batik-med'},el('defs',{},g));el('path',{d:poly(EDGE,.95)},mclip);
  const ground=el('g',{'clip-path':'url(#batik-med)'},m),pools=[];
  for(let y=-270;y<300;y+=88)for(let x=-264;x<300;x+=88){const cx=x+j(24),cy=y+j(24);if(![[0,0],[60,0],[-60,0],[0,60],[0,-60],[45,45],[-45,45],[45,-45],[-45,-45]].some(([a,b])=>inside(cx+a,cy+b)))continue;
    const p=[],a=R()*6,b=R()*6;for(let i=0;i<20;i++){const q=i/20*2*PI,r=84+6*S(3*q+a)+4*S(5*q+b)+j(5);p.push([cx+r*C(q),cy+r*S(q)])}pools.push([loop(p),cx,cy])}
  const pool=(p,fill,at)=>{const e=path(ground,p,{fill});dye(at,v=>e.setAttribute('fill-opacity',v),.05,5)};
  for(const[p,x,y]of pools)pool(p,INDIGO,blue(...W(x,y)));
  for(const[p,x,y]of pools)pool(p,DEEP,brown(...W(x,y))-.05);
  // Cecek: dots of wax, seen only once there is dye around them.
  d='';for(let r=0,y=-280;y<285;y+=11,r++)for(let x=-280+(r%2)*6.5;x<285;x+=13)if(inside(x,y,.92))d+=dot(x+j(2.4),y+j(2.4),1.1);
  path(ground,d,{fill:'#cfd3cf',stroke:'none'});
  path(m,poly(EDGE,.95),{stroke:LINE,'stroke-width':1});

  // Lung-lungan: vines with leaves, the same drawing on both sides but not dyed at once.
  const leaf=(x,y,a,l,w,bend)=>{const p=[];for(let i=0;i<=9;i++){const u=i/9,q=a+bend*u;p.push(i?[p[i-1][0]+C(q)*l/9,p[i-1][1]+S(q)*l/9]:[x,y])}
    const f=u=>w*Math.pow(S(PI*clamp(Math.pow(u,.8),.02,.985)),.8);return{p,out:[...beside(p,f,1),...beside(p,f,-1).reverse()],f}};
  const put=(l,color,when,side,sawut)=>{const M=side<0?mirror:p=>p;let s=line(M(l.p.slice(1,8)));
    if(sawut)for(let i=2;i<8;i++)for(const k of[-1,1]){const a=beside(l.p,l.f,k*.25)[i-1],b=beside(l.p,l.f,k*.74)[i];s+=`M${M([a]).map(q=>n(q[0])+' '+n(q[1]))}L${M([b]).map(q=>n(q[0])+' '+n(q[1]))}`}
    shape(m,loop(M(l.out).map(([x,y])=>[x+j(.8),y+j(.8)])),s,color,when)};
  const spiral=(cx,cy,r0,r1,a0,a1)=>Array.from({length:31},(_,i)=>{const u=i/30,a=lerp(a0,a1,u),r=lerp(r0,r1,Math.pow(u,.8));return[cx+r*C(a),cy+r*S(a)]});
  const vines=[
    [...curve(8,[3,248],[6,212],[30,198],[62,202]).slice(0,-1),...spiral(78,157,47,8,1.9,-5.6)],
    [...curve(8,[116,133],[128,146],[136,150],[148,149]).slice(0,-1),...spiral(160,121,30,5,1.95,-4.6)],
    [...curve(8,[3,-250],[8,-210],[34,-200],[64,-196]).slice(0,-1),...spiral(90,-164,38,7,-2.3,3.7)],
    [...curve(8,[30,90],[62,104],[104,96],[118,62]).slice(0,-1),...spiral(94,44,29,5,.6,-5.2)]];
  for(const side of[-1,1]){const M=side<0?mirror:p=>p;
    vines.forEach((v,k)=>{const turn=k==2?1:-1;
      for(let i=6;i<v.length-7;i+=k%2?4:3){const[x,y]=v[i],q=normal(v,i),out=-turn*1,a=Math.atan2(q[1]*out,q[0]*out)+turn*.75,s=1-i/v.length;
        const l=leaf(x,y,a,lerp(13,29,s)*(k%2?.8:1),lerp(3.4,6.6,s)*(k%2?.85:1),turn*.9),e=l.p.at(-1);if(!inside(e[0],e[1],.93))continue;
        const w=W(side*x,y);put(l,(i/3|0)%2?SKY:TAN,(i/3|0)%2?blue(...w):brown(...w),side)}
      const w=u=>lerp(3.1,1.2,u);shape(m,loop([...beside(M(v),w,1),...beside(M(v),w,-1).reverse()]),'',TAN,brown(...W(side*v[15][0],v[15][1])),1.3);
      const e=v.at(-1);for(let i=0;i<5;i++){const a=i/5*2*PI-.3;put(leaf(e[0],e[1],a,k%2?9:13,k%2?3:4.4,.2),k%2?SKY:SOGA,k%2?blue(...W(side*e[0],e[1])):brown(...W(side*e[0],e[1])),side)}
      const c=M([e])[0];shape(m,loop([[-4,-4],[4,-4],[4,4],[-4,4]].map(([a,b])=>[c[0]+a,c[1]+b])),'',DARK,brown(...W(...c)),1.3)})}

  // Sawat: the spread tail and the two wings of Garuda, feather over feather.
  const plume=(x,y,a,l,w,bend)=>{const p=[];for(let i=0;i<=11;i++){const q=a+bend*Math.pow(i/11,1.5);p.push(i?[p[i-1][0]+C(q)*l/11,p[i-1][1]+S(q)*l/11]:[x,y])}
    return{p,f:u=>w*(.45+.55*u)*Math.pow(clamp((1.01-u)/.2),.55)}};
  const feather=(l,color,when,side,rich)=>{const M=side<0?mirror:p=>p,o=[...beside(l.p,l.f,1),...beside(l.p,l.f,-1).reverse()];let s=line(M(l.p.slice(0,10)));
    if(rich)for(let i=3;i<11;i+=1)for(const k of[-1,1]){const a=beside(l.p,l.f,k*.18)[i-1],b=beside(l.p,l.f,k*.72)[i],[u,v]=M([a,b]);s+=`M${n(u[0])} ${n(u[1])}L${n(v[0])} ${n(v[1])}`}
    shape(m,loop(M(o).map(([x,y])=>[x+j(.7),y+j(.7)])),s,color,when,2)};
  for(const k of[4,-4,3,-3,2,-2,1,-1,0]){const a=-PI/2+Math.abs(k)*.145,l=lerp(236,158,Math.abs(k)/4),side=k<0?-1:1,b=k%2!=0,w=W(k*22,-60-20*(4-Math.abs(k)));
    feather(plume(Math.abs(k)*3,66,a,l,15,.12*Math.abs(k)/4),b?SOGA:INDIGO,b?brown(...w):blue(...w),side,true);
    // The eye near the feather's end.
    const q=plume(Math.abs(k)*3,66,a,l,15,.12*Math.abs(k)/4).p[9],c=side*q[0];
    shape(m,loop([[0,-13],[7,-4],[6,6],[0,10],[-6,6],[-7,-4]].map(([x,y])=>[c+x+side*Math.abs(k)*.14*-y,q[1]+y])),dot(c,q[1],2),b?SKY:TAN,b?blue(...w):brown(...w),1.6)}
  const bone=curve(24,[14,84],[92,124],[186,58],[122,-44]);
  for(const side of[-1,1]){
    [[11,1,14.5,'#46699a',true],[11,.66,12.5,SOGA,true],[12,.36,10,SKY,false]].forEach(([count,size,w,color,rich],tier)=>{
      for(let i=0;i<count;i++){const u=clamp((i+(tier==1?.5:.1))/(count-.4)),[x,y]=bone[Math.round(u*24)],a=lerp(1.0,-1.62,Math.pow(u,.9)),l=size*(56+54*S(PI*Math.pow(u,1.1)*.72));
        const p=W(side*(x+C(a)*l*.6),y+S(a)*l*.6);feather(plume(x,y,a,l,w*lerp(.8,1,u),-.42),color,tier==1?brown(...p):blue(...p),side,rich)}});
    const M=side<0?mirror:p=>p,b=[...bone,[112,-56],[99,-61],[88,-54],[87,-43],[95,-37],[102,-42]],w=u=>u<.8?8:lerp(8,2.4,(u-.8)/.2);
    let s='';for(let i=1;i<b.length-6;i++)s+=dot(...M([b[i]])[0],1.6);
    shape(m,loop([...beside(M(b),w,1),...beside(M(b),w,-1).reverse()]),s,DARK,brown(...W(side*130,30))+.04,2);}
  // Where they meet: a lotus, dyed last.
  for(const side of[-1,1])for(const[a,l,w,c]of[[.35,50,8,SKY],[.75,56,10,SOGA],[1.15,60,10,SKY]])put(leaf(4,84,a,l,w,.25),c,c==SKY?.44:.9+j(.02),side,true);
  put(leaf(0,82,PI/2,72,12,0),SOGA,.93,1,true);
  for(const side of[-1,1])for(const[a,l]of[[-.5,36],[-1.0,42]])put(leaf(3,84,a,l,8.5,-.3),TAN,.92+j(.02),side,true);
  put(leaf(0,86,-PI/2,48,10,0),SKY,.45,1,true);
  shape(m,loop([[0,66],[13,72],[17,84],[12,97],[0,103],[-12,97],[-17,84],[-13,72]]),dot(0,84,3.4)+[0,1,2,3,4,5,6,7].map(i=>dot(9*C(i*PI/4),84+9*S(i*PI/4),1.3)).join(''),DARK,.95,2.2);

  // The dyes move at every second step only: half as much to paint.
  return t=>{t=Math.floor(t*120+.01)/120;for(const o of dyes){const v=Math.round(part(t,o.a,o.b)*o.steps)/o.steps;if(v!==o.was)o.f(o.was=v)}}
},
panel(g){
  // Tumpal: a row of teeth along both long sides, pointing in, with a line before them.
  let teeth='',dots='';for(let x=0;x<2600;x+=10){teeth+=`M${x} 0h10l-5 7ZM${x} 88h10l-5-7Z`;dots+=dot(x+5,2.4,.9)+dot(x+5,85.6,.9)+dot(x+10,5.6,.7)+dot(x+10,82.4,.7)}
  el('path',{d:teeth,fill:DEEP},g);el('path',{d:dots,fill:TAN},g);
  el('path',{d:'M0 9H2600M0 79H2600',stroke:SOGA,'stroke-width':1},g);
},
bar(g,w){
  // A cotton thread that takes up the indigo.
  const y=x=>1.3*S(x/23)+.7*S(x/9.700+1),p=[];for(let x=0;x<=w;x+=6)p.push([x,y(x)]);
  const d=line(p),o={d,fill:'none','stroke-linecap':'round'};let ply='';for(let x=3;x<w-2;x+=6)ply+=`M${x-1.5} ${n(y(x)+2.200)}l3.500 -4.400`;
  el('path',{...o,stroke:'#8b6a44','stroke-width':6.5},g);el('path',{...o,stroke:'#f0e2c4','stroke-width':4.7},g);el('path',{d:ply,stroke:'#a98a60','stroke-width':.9},g);
  const r=el('rect',{x:-6,y:-20,height:32,width:6},el('clipPath',{id:'batik-thread'},el('defs',{},g))),done=el('g',{'clip-path':'url(#batik-thread)'},g);
  el('path',{...o,stroke:DEEP,'stroke-width':6.5},done);el('path',{...o,stroke:INDIGO,'stroke-width':3.6},done);el('path',{d:ply,stroke:'#a9c0d8','stroke-width':.9},done);
  const bead=el('path',{d:'M0 -10C2 -5 5.500 -3 5.500 1.200A5.500 5.500 0 0 1 -5.500 1.200C-5.500 -3 -2 -5 0 -10Z',fill:DEEP,stroke:'#faf2e0','stroke-width':1.5},g);
  return t=>{const x=n(w*t);r.setAttribute('width',6+x);bead.setAttribute('transform',`translate(${x} ${n(y(x))})`)}
}
})})()
