(()=>{
const CX=860, r1=v=>Math.round(v*10)/10, P=(x,y)=>r1(x)+' '+r1(y), smooth=v=>(v=clamp(v),v*v*(3-2*v));
const B=.16; // growth of the crosier's logarithmic spiral: radius of curvature = B * the arc still rolled up

// Writes a path in short, relative steps: the fronds' many poses are most of the recording.
const pen=()=>{let d='',x=0,y=0;const go=(c,...v)=>{const n=v.map((k,i)=>r1(k-(i%2?y:x)));d+=c+n.map((k,i)=>(i&&k>=0?' ':'')+k).join('');[x,y]=v.slice(-2).map(r1)};
  return{M:(a,b)=>{x=r1(a);y=r1(b);d+='M'+x+' '+y},l:(...v)=>go('l',...v),q:(...v)=>go('q',...v),z:()=>{d+='Z'},get d(){return d}}};
// One fern frond, unfurled by g (0..1). o: x,y foot; a lean in radians (+ right); L length; W longest pinna; n pairs; R rolled arc; A arch.
function frond(o,g){
  const dir=o.a<0?-1:1, L=o.L, su=L*(.13+.87*g), R=o.R*Math.min(1,(1-g)/.55)**.75*(.72+.4*g), all=su+R;
  const M=18, X=[],Y=[],H=[]; let x=o.x,y=o.y,h=o.a*(.3+.7*g),ds=su/M;
  const crook=1.15*Math.min(1,(1-g)*2.6);
  for(let i=0;i<=M;i++){X.push(x);Y.push(y);H.push(h);
    const f=(i+.5)/M; h+=dir*o.A*g*g*2*f/M-dir*crook*Math.max(0,(f-.55)/.45)*2/(.45*M);
    x+=Math.sin(h)*ds;y-=Math.cos(h)*ds}
  const at=s=>{const q=clamp(s/su)*M,i=Math.min(M-1,q|0),k=q-i;return[X[i]+(X[i+1]-X[i])*k,Y[i]+(Y[i+1]-Y[i])*k,H[i]+(H[i+1]-H[i])*k]};
  const wide=[],coil=B*R*.4,ticks=pen(),ribs=pen();
  for(let i=0;i<=M;i++){const f=i/M;wide.push(Math.max((.7+2.1*(1-f*su/L))*o.k,0)+Math.max(0,coil-1)*smooth((f-.62)/.38))}
  if(R>4){ // the rolled part, in equal turns of .3 rad
    let rem=R;x=X[M];y=Y[M];h=H[M];
    for(let i=0;i<40&&rem*B>1;i++){const nx=rem*Math.exp(-B*.3),d=rem-nx;h-=dir*.15;x+=Math.sin(h)*d;y-=Math.cos(h)*d;h-=dir*.15;rem=nx;
      X.push(x);Y.push(y);H.push(h);const w=B*rem*.4;wide.push(w);
      if(i<20){const c=Math.cos(h),s=Math.sin(h),q=-dir;ticks.M(x+c*w*.95*q,y+s*w*.95*q);ticks.l(x-c*w*.25*q+s*w*.4,y-s*w*.25*q-c*w*.4)}}
  }
  const stem=pen(),n=X.length;
  for(let j=0;j<2*n;j++){const i=j<n?j:2*n-1-j,k=j<n?-1:1;stem[j?'l':'M'](X[i]+k*Math.cos(H[i])*wide[i],Y[i]+k*Math.sin(H[i])*wide[i])}
  stem.z();
  const side=[pen(),pen()];
  for(let i=0;i<o.n;i++){
    const f=i/o.n,s=(.2+.8*f**.88)*all; if(s>=su-1&&g<1)break;
    const open=smooth((su-s)/(.36*L)+part(g,.7,1)), e=(.5+.5*smooth((f+.06)/.3))*(1-f)**.72+.035;
    const env=o.W*e, len=env*(.1+.9*open), wd=Math.min(env*.17,5.6*o.k)*(.45+.55*open)+.5, n=len<9?1:len<22?2:3;
    const [px,py,ph]=at(s);
    for(const q of[-1,1]){
      const k=q==dir?1:.86, ln=len*k, an=ph+q*(.35+.82*open*(1-f*.35)), c=Math.cos(an),sn=Math.sin(an),p=side[q<0?0:1];
      // u along the pinna, v across it; the blade bends a little towards the tip of the frond
      const pt=(u,v)=>{v-=q*u*u*.0021*(60/env)*.6;return[px+sn*u+c*v,py-c*u+sn*v]};
      p.M(...pt(0,0));
      for(let j=1;j<=n;j++){const u=ln*j/n,w=wd*(1-(j-.5)/n)**.6;p.q(...pt(u-ln*.45/n,w*1.75),...pt(u,j==n?0:w*.6))}
      for(let j=n-1;j>=0;j--){const u=ln*j/n,w=wd*(1-(j+.5)/n)**.6;p.q(...pt(u+ln*.55/n,-w*1.75),...pt(u,j?-w*.6:0))}
      if(ln>7){ribs.M(...pt(0,0));ribs.l(...pt(ln*.8,0))}
    }
  }
  return{l:side[dir<0?0:1].d,r:side[dir<0?1:0].d,ribs:ribs.d,stem:stem.d,ticks:ticks.d,at,su};
}
const leafy=(g,o,col)=>{const f=frond(o,1);return el('path',{d:f.l+f.r+f.stem,fill:col},g)};

// The jar's outline, d px inside the glass's outer face.
const jar=d=>{const X=v=>r1(CX+v),a=104-d,b=236-d,c=212-d,y=112,e=582-d;
  return`M${X(-a)} ${y}V136C${X(-a)} ${168+d*.4} ${X(-b)} ${196+d} ${X(-b)} 330C${X(-b)} 430 ${X(-b+9)} 500 ${X(-c)} 538C${X(-c+9)} ${e-14} ${X(-182+d)} ${e} ${X(-150)} ${e}H${X(150)}C${X(182-d)} ${e} ${X(c-9)} ${e-14} ${X(c)} 538C${X(b-9)} 500 ${X(b)} 430 ${X(b)} 330C${X(b)} ${196+d} ${X(a)} ${168+d*.4} ${X(a)} 136V${y}Z`};

THEMES.push({
  id:'terrarium',

  scene(g){
    const R=rng(41), rr=(a,b)=>a+(b-a)*R(), path=(d,fill,p,o={})=>el('path',{d,fill,...o},p), line=(d,stroke,w,p,o={})=>el('path',{d,fill:'none',stroke,'stroke-width':w,'stroke-linecap':'round','stroke-linejoin':'round',...o},p);
    const defs=el('defs',{},g), clip=el('clipPath',{id:'terrarium-in'},defs); el('path',{d:jar(8)},clip);
    const grad=(id,stops,o)=>{const l=el('linearGradient',{id:'terrarium-'+id,gradientUnits:'userSpaceOnUse',...o},defs);stops.forEach(([a,c,p=1])=>el('stop',{offset:a,'stop-color':c,'stop-opacity':p},l));return`url(#terrarium-${id})`};
    const down=(y1,y2)=>({x1:0,y1,x2:0,y2}), across=(x1,x2)=>({x1,y1:0,x2,y2:0});
    // closed smooth blob through n points
    const blob=(x,y,rx,ry,n=8,j=.14,rot=0)=>{const p=[];for(let i=0;i<n;i++){const a=i/n*6.283,k=1+rr(-j,j),u=Math.cos(a)*rx*k,v=Math.sin(a)*ry*k;p.push([x+u*Math.cos(rot)-v*Math.sin(rot),y+u*Math.sin(rot)+v*Math.cos(rot)])}
      const m=i=>[(p[i%n][0]+p[(i+1)%n][0])/2,(p[i%n][1]+p[(i+1)%n][1])/2];let d='M'+P(...m(0));for(let i=1;i<=n;i++)d+='Q'+P(...p[i%n])+' '+P(...m(i));return d+'Z'};
    const ell=(x,y,rx,ry)=>`M${P(x-rx,y)}a${r1(rx)} ${r1(ry)} 0 1 0 ${r1(rx*2)} 0a${r1(rx)} ${r1(ry)} 0 1 0 ${r1(-rx*2)} 0Z`;

    // --- the wall. Left of x 530 it is bare: words lie there.
    el('rect',{x:-600,y:-900,width:1800,height:2400,fill:'#e8eee2'},g);
    leafy(g,{x:1216,y:-150,a:-.5,L:430,W:120,n:24,R:1,A:.8,k:2},'#dde7d6');
    leafy(g,{x:1216,y:-560,a:-.8,L:400,W:110,n:22,R:1,A:.6,k:2},'#dde7d6');
    // ferns in hanging bowls, over the alcove; whatever a window cuts off, their cords come from above
    const hang=(x,y,s,seed)=>{const q=(u,v)=>P(x+u*s,y+v*s);
      line(`M${x} -900V${r1(y-150*s)}M${q(-42,2)}L${q(0,-150)}L${q(42,2)}M${q(0,-150)}L${q(6,0)}`,'#b59a68',1.6,g);
      el('circle',{cx:x,cy:r1(y-153*s),r:4,fill:'none',stroke:'#b0873c','stroke-width':2},g);
      [[-.5,128,1.5],[.45,132,1.5],[-.12,120,.8],[.1,112,.9]].forEach(([a,L,A])=>leafy(g,{x,y:y+2,a,L:L*s,W:25*s,n:17,R:1,A,k:.7},'#9db58b'));
      [[-1.05,120,1.75],[1.1,124,1.7],[-.8,140,1.9],[.82,136,1.95]].forEach(([a,L,A],i)=>leafy(g,{x:x+(i%2?16:-16)*s,y:y+2,a,L:L*s,W:26*s,n:18,R:1,A,k:.8},i<2?'#8aa776':'#7a9a66'));
      path(`M${q(-44,0)}H${r1(x+44*s)}C${q(44,34)} ${q(24,52)} ${q(0,52)}C${q(-24,52)} ${q(-44,34)} ${q(-44,0)}Z`,seed?'#d9cdb2':'#c9805f',g);
      path(`M${q(14,0)}H${r1(x+44*s)}C${q(44,34)} ${q(24,52)} ${q(0,52)}C${q(16,46)} ${q(22,24)} ${q(14,0)}Z`,seed?'#c7b999':'#b06a4b',g);
      line(`M${q(-46,1)}H${r1(x+46*s)}`,seed?'#eae1cb':'#dd9c7c',5,g);line(`M${q(-34,12)}Q${q(-32,28)} ${q(-22,38)}`,seed?'#f2ebda':'#e3aa8c',3,g)};
    hang(700,-300,1,0);hang(1030,-430,.95,1);hang(790,-690,.85,1);

    // --- the arched alcove, of which the left side is the picture's edge
    const arch=(d,y=552)=>`M${534+d} ${y}V276A${326-d} ${306-d} 0 0 1 ${1186-d} 276V${y}Z`;
    path(arch(0,606),'#f7f9f2',g);
    path(arch(7,606),grad('reveal',[[0,'#bccab1'],[.5,'#cdd9c4'],[1,'#e6eddf']],across(541,1179)),g);
    path(arch(20),'#dde7d6',g);
    el('path',{d:arch(20)},el('clipPath',{id:'terrarium-arch'},defs));
    const back=el('g',{'clip-path':'url(#terrarium-arch)'},g);
    leafy(back,{x:1236,y:560,a:-.32,L:560,W:150,n:24,R:1,A:.7,k:2},'#d0dcc8');
    leafy(back,{x:1190,y:-40,a:-2.2,L:330,W:96,n:20,R:1,A:-.5,k:1.6},'#d3dfcb');
    leafy(back,{x:520,y:600,a:.12,L:500,W:120,n:22,R:1,A:.75,k:2},'#d3dfcb');
    el('circle',{cx:CX,cy:306,r:262,fill:'#f1f5e8'},back);
    el('circle',{cx:CX,cy:306,r:274,fill:'none',stroke:'#f1f5e8','stroke-width':2},back);

    // --- the board it all stands on, and the cupboard below
    path('M552 550H1168L1186 606H534Z','#ddd0b3',g);line('M553 551H1167','#c5b592',2,g);
    line('M556 562H700M566 574H640M1010 563H1160M700 599H1010M548 598H610M1080 600H1172M1100 574H1164','#cdbd99',1.4,g);
    const leaf=(x,y,w,h,r=10)=>{el('rect',{x,y,width:w,height:h,rx:r,fill:'#aebf9f'},g);el('rect',{x:x+1.5,y:y+2,width:w-3,height:h-4,rx:r-1,fill:'#cbd8bf'},g);
      el('rect',{x:x+14,y:y+14,width:w-28,height:h-28,rx:r-3,fill:'#c3d1b6',stroke:'#b3c3a4','stroke-width':1.5},g);line(`M${x+r} ${y+3}H${x+w-r}`,'#e0e9d6',1.5,g)};
    const knob=(x,y)=>{path(ell(x+2,y+5,9,8),'#a4b594',g);el('circle',{cx:x,cy:y,r:8.5,fill:'#b0873c'},g);el('circle',{cx:x-1,cy:y-1,r:6.5,fill:'#d3ae62'},g);path(ell(x-3,y-3.5,2.6,1.8),'#f3dfa6',g)};
    path('M540 616H1180V1500H540Z','#bccbaf',g);path('M540 616H1180V636H540Z','#a5b696',g);line('M541.5 636V1500','#d3dec8',2,g);
    leaf(556,648,298,104);leaf(866,648,298,104);knob(705,700);knob(1015,700);
    // an open shelf with a watering can, books and pots
    el('rect',{x:556,y:768,width:608,height:220,rx:10,fill:'#8fa181'},g);path('M572 784H1148V962H572Z','#9dae8f',g);path('M556 988V978L572 962H1148L1164 978V988Z','#d3c4a2',g);line('M573 962H1147','#bba981',1.5,g);
    [[596,24,140,'#7c5140'],[621,18,122,'#d8c79f'],[640,28,150,'#4f7059'],[669,16,128,'#b8694a'],[686,22,136,'#e3dcc6']].forEach(([x,w,h,c])=>{el('rect',{x,y:974-h,width:w,height:h,rx:2.5,fill:c},g);line(`M${x+4} ${990-h}H${x+w-4}M${x+4} ${995-h}H${x+w-4}M${x+4} 958H${x+w-4}`,'#efe3c2',1.4,g,{opacity:.7})});
    path(ell(872,975,72,6),'#b3a27c',g);
    line('M905 880C960 868 966 936 912 944','#6d8f86',8,g);line('M828 900Q850 836 886 878','#6d8f86',7,g);
    path('M826 934L770 878L778 870L826 902Z','#7b9d94',g);path('M756 884L784 858L789 864L762 890Z','#92b1a8',g);
    path('M822 884H914L922 968Q922 975 914 975H822Q814 975 814 968Z','#86a89e',g);path('M886 884H914L922 968Q922 975 914 975H884Q894 930 886 884Z','#6d8f86',g);line('M823 885H913','#b5cdc4',3,g);line('M832 898L828 956','#b5cdc4',5,g);
    path(ell(1062,975,46,5),'#b3a27c',g);
    [[-.7,1.1],[.7,1.1],[-.25,.5],[.3,.5]].forEach(([a,A],i)=>leafy(g,{x:1062,y:918,a,L:104,W:24,n:16,R:1,A,k:.7},i<2?'#5f8650':'#7ba063'));
    path('M1026 914H1098L1090 968Q1089 975 1082 975H1042Q1035 975 1034 968Z','#c97450',g);path('M1078 914H1098L1090 968Q1089 975 1082 975H1064Q1078 950 1078 914Z','#a9583a',g);el('rect',{x:1021,y:904,width:82,height:16,rx:4,fill:'#d98a65'},g);
    leaf(556,1004,298,480,14);leaf(866,1004,298,480,14);knob(834,1200);knob(886,1200);
    path('M534 604H1186V612Q1186 619 1179 619H541Q534 619 534 612Z','#c4b28a',g);path('M534 604H1186V608H534Z','#eee3c8',g);

    // --- a terracotta pot with a cutting, and a brass mister
    const pot=el('g',{transform:'translate(62.5 58.5) scale(.9)'},g);
    path(ell(593,587,48,6),'#c2b28d',pot);
    line('M584 506C582 484 590 462 586 436','#6d8a56',3,pot);
    [[584,492,-1.2,30],[586,482,1.15,32],[588,466,-1,28],[588,456,.95,27],[587,442,-.55,24],[586,438,.35,26]].forEach(([x,y,a,l],i)=>{
      const c=Math.cos(a),s=Math.sin(a),q=(u,v)=>P(x+s*u+c*v,y-c*u+s*v);
      path(`M${q(0,0)}C${q(l*.25,l*.42)} ${q(l*.85,l*.4)} ${q(l,0)}C${q(l*.85,-l*.4)} ${q(l*.25,-l*.42)} ${q(0,0)}`,i%2?'#86a56b':'#789a62',pot);
      path(`M${q(0,0)}C${q(l*.25,l*.42)} ${q(l*.85,l*.4)} ${q(l,0)}Z`,'#9ab87e',pot);line(`M${q(0,0)}L${q(l*.9,0)}`,'#c4d6a8',1,pot)});
    path('M553 520L561 580Q562 588 570 588H606Q614 588 615 580L623 520Z',grad('pot',[[0,'#a85436'],[.3,'#cd7a56'],[.6,'#c06a47'],[1,'#96452b']],across(553,623)),pot);
    path('M554.500 531H621.500L621 536H555Z','#8a3f28',pot,{opacity:.5});
    el('rect',{x:547,y:504,width:82,height:27,rx:5,fill:grad('rim',[[0,'#b45d3d'],[.3,'#da8b66'],[.6,'#c97450'],[1,'#a04c30']],across(547,629))},pot);
    line('M553 508.500H623','#eaa584',2,pot,{opacity:.8});line('M569 545L573 574','#e09a78',4,pot,{opacity:.7});
    path(blob(597,560,9,4)+blob(606,546,5,2.500)+blob(585,575,7,2.500),'#e3b79c',pot,{opacity:.45});

    const mist=el('g',{},g);
    path(ell(1143,587,38,6),'#c2b28d',mist);
    path('M1116 520C1116 506 1131 505 1132 494H1154C1155 505 1170 506 1170 520V578Q1170 588 1160 588H1126Q1116 588 1116 578Z','#c6d6c8',mist);
    path('M1119 538H1167V577Q1167 585 1159 585H1127Q1119 585 1119 577Z','#a9c3b6',mist);path(ell(1143,538,24,3),'#bdd3c6',mist);
    line('M1143 498V578','#94ae9f',2,mist);line('M1123 524V572','#f2f7ee',4,mist,{opacity:.8});
    const brass=grad('brass',[[0,'#8d6a2c'],[.28,'#e2c27a'],[.5,'#c49a4a'],[1,'#85612a']],across(1119,1160));
    el('rect',{x:1130,y:482,width:26,height:13,rx:2.500,fill:brass},mist);el('rect',{x:1137,y:468,width:12,height:15,fill:brass},mist);
    path('M1122 458H1150Q1156 458 1156 464V470H1122Q1119 470 1119 464T1122 458Z',brass,mist);
    line('M1154 466C1166 470 1168 480 1166 492','#b0873c',4,mist);el('rect',{x:1114,y:460.500,width:6,height:7,rx:1.500,fill:'#85612a'},mist);line('M1125 461H1149','#f0d99c',1.500,mist);

    // --- the jar stands here
    path(ell(CX+14,585,236,12),'#c6b792',g);path(ell(CX+4,584,196,8),'#a5956c',g);
    path(ell(CX+150,592,70,3.500),'#eef0dc',g,{opacity:.7});
    path(jar(0),'#dfeadd',g,{opacity:.75});
    path(jar(8),grad('air',[[0,'#f7faf0'],[.55,'#eaf2e2'],[1,'#cfdec6']],down(120,574)),g);
    const inn=el('g',{'clip-path':'url(#terrarium-in)'},g);

    // --- strata
    const level=(y,a,seed)=>{let d=`M620 600V${y}`;for(let x=620;x<=1100;x+=20){const u=(x-CX)/230;d+='L'+P(x,y+10*(1-u*u)+Math.sin(x*.031+seed)*a+Math.sin(x*.083+seed*2)*a*.45)}return d+'V600Z'};
    path(ell(CX,456,232,22),'#4c3a2a',inn);
    path(level(452,3,1),grad('soil',[[0,'#5c4430'],[1,'#3f2e21']],down(440,520)),inn);
    {const sp=['','',''];for(let i=0;i<330;i++){const x=rr(630,1090),y=rr(466,518);sp[i%3]+=ell(x,y,rr(.8,2.8),rr(.7,1.900))}
      ['#7a5c40','#33241a','#94744f'].forEach((c,i)=>path(sp[i],c,inn,{opacity:.75}))}
    const roots=[];
    [[846,-1,52],[852,-.4,66],[861,.3,70],[869,.9,56],[838,-1.700,60],[878,1.600,66],[856,-.1,48]].forEach(([x,s,l])=>{let d=`M${x} 452`,px=x,py=452;for(let i=0;i<6;i++){const nx=px+s*l*.2+rr(-3,3),ny=py+l*.155;d+='Q'+P(px+rr(-3,4),(py+ny)/2)+' '+P(nx,ny);px=nx;py=ny}
      roots.push(line(d,'#cdb48c',1.300,inn,{pathLength:1,'stroke-dasharray':'1 1.1',opacity:.8}))});
    path(level(508,2.500,4),'#211f1f',inn);
    {let a='',b='';for(let i=0;i<150;i++){const x=rr(636,1086),y=rr(512,535),s=rr(3,6),k=rr(0,1.500);a+=`M${P(x-s,y+k)}L${P(x-s*.3,y-s*.7)}L${P(x+s,y-k)}L${P(x+s*.4,y+s*.6)}Z`;if(i%2)b+=`M${P(x-s,y+k)}L${P(x-s*.3,y-s*.7)}L${P(x+s*.2,y)}Z`}
      path(a,'#383536',inn);path(b,'#5d5958',inn)}
    path(level(530,2,7),'#6f6757',inn);
    {// pebbles, thrown until they touch
      const st=[],lots=['','','','','',''];let hi='',lo='';
      for(let i=0;i<5000&&st.length<190;i++){const s=i<900?rr(8,11.500):i<2200?rr(5,8):rr(2.500,4.500),x=rr(640,1080),u=(x-CX)/230,y=rr(533+9*(1-u*u)+s*.7,580);
        if(st.every(p=>Math.hypot((p[0]-x)*.84,p[1]-y)>(p[2]+s)*.83)){st.push([x,y,s]);const t=rr(-.25,.25);lots[R()*6|0]+=blob(x,y,s*1.150,s*.86,8,.09,t);
          lo+=`M${P(x-s*.7,y+s*.38)}Q${P(x,y+s*.95)} ${P(x+s*.8,y+s*.2)}Q${P(x+s*.1,y+s*.6)} ${P(x-s*.7,y+s*.38)}Z`;if(s>4.500)hi+=ell(x-s*.3,y-s*.36,s*.42,s*.16)}}
      ['#e8e0cd','#cfc6b2','#b9b7a8','#d5b79b','#a4a89c','#f1ebdc'].forEach((c,i)=>path(lots[i],c,inn));path(lo,'#544b3c',inn,{opacity:.25});path(hi,'#fff',inn,{opacity:.55})}

    // --- moss: a dome of small tufts, lit from the upper left
    const moss=(p,x,y,rx,ry,cols,n)=>{const base=cols[0];let d=`M${P(x-rx,y+6)}`;const m=Math.round(rx*1.100);
      for(let i=0;i<=m;i++){const a=Math.PI*(1-i/m),k=1+(i%2?.02:-.02)+rr(-.02,.03),ex=x+Math.cos(a)*rx*k,ey=y-Math.sin(a)*ry*k;d+='L'+P(ex+(i%2?rr(-1.500,1.500):0),ey-(i%2?rr(1.500,4):0))}
      path(d+`L${P(x+rx,y+6)}Q${P(x,y+15)} ${P(x-rx,y+6)}Z`,base,p);
      const t=['','',''];for(let i=0;i<n;i++){const a=rr(0,6.283),q=Math.sqrt(R()),u=Math.cos(a)*q,v=Math.sin(a)*q,ex=x+u*rx*.95,ey=y-ry*.42+v*ry*.55*Math.sqrt(1-u*u*.5)+(u*u)*ry*.38,s=rr(2.400,4.600);
        const lit=-u*.45-v*.8+rr(-.55,.55),j=lit>.45?2:lit>-.15?1:0;t[j]+=`M${P(ex-s*.7,ey-s*.6)}L${P(ex,ey)}L${P(ex+s*.7,ey-s*.6)}M${P(ex,ey)}V${r1(ey-s)}`}
      t.forEach((d,i)=>line(d,cols[i+1],1.150,p))};
    const far=['#86a06a','#77925d','#99b17a','#afc48e'],near=['#4f6f3a','#3f5d30','#6f9149','#98b562'],warm=['#66803a','#526c2e','#869f48','#b3c268'];
    moss(inn,716,452,82,30,far,150);moss(inn,1010,452,78,34,far,150);moss(inn,900,446,90,20,far,120);moss(inn,800,448,70,22,far,100);

    // --- the fern: back fronds are paler, as air lies before them
    const tone=[{b:'#7d9e6b',f:'#91b07b',r:'#b9cda0',s:'#7f8f55',c:'#93a964',t:'#647b44'},{b:'#53803f',f:'#6c9a4c',r:'#a9c77c',s:'#7b7a40',c:'#88a24a',t:'#55702f'},{b:'#3d6b36',f:'#578a43',r:'#9cc06e',s:'#6f6a35',c:'#7d9b41',t:'#48642a'}];
    const plan=[ // foot x, y, lean, length, pinna, pairs, rolled arc, arch, tone, g at t=0, from, to
      [874,446,.07,296,58,25,128,.72,0,.34,0,.38],[842,446,-.20,284,56,25,122,.86,0,.2,.03,.5],
      [890,448,.46,248,50,24,116,1.02,1,.13,.15,.63],[828,448,-.52,240,50,24,116,1.04,1,.07,.27,.74],
      [908,452,.86,192,42,20,100,.95,1,.05,.4,.85],[812,452,-.90,186,42,20,96,.98,1,.02,.5,.92],
      [864,456,.03,226,44,21,104,.55,2,.0,.58,.96],[850,457,-.26,186,40,19,90,1.05,2,-.03,.66,1]];
    const ferns=plan.map(([x,y,a,L,W,n,R,A,c,g0,from,to])=>{const o={x,y,a,L,W,n,R,A,k:L/280},q=el('g',{},inn),k=tone[c];
      return{o,g0,from,to:Math.min(to,.98),last:-9,p:{r:path('',k.b,q),l:path('',k.f,q),ribs:line('',k.r,.8,q),stem:path('',k.c,q,{stroke:k.s,'stroke-width':.7}),ticks:line('',k.t,1,q)}}});

    // --- the floor in front of it
    const floor=el('g',{},inn), up=(y,p=floor)=>{const id='terrarium-up'+y;if(!defs.querySelector('#'+id))el('rect',{x:600,y:300,width:520,height:y-300},el('clipPath',{id},defs));return el('g',{'clip-path':`url(#${id})`},p)};
    moss(floor,862,466,62,22,near,210);
    path(blob(756,462,34,19,9,.07),'#a7a898',floor);path(blob(750,456,24,11,8,.08),'#bfc0af',floor);path(blob(744,452,12,4.500,7,.1),'#d6d6c6',floor);
    line('M770 450Q778 458 774 474M738 470Q748 474 760 473','#8a8c7d',1.200,floor);path(blob(766,454,6,3.500)+blob(775,461,3,2),'#c3cf96',floor);
    // mushrooms; the small one comes up during the song
    const shroom=(p,x,y,s)=>{const q=(a,b)=>P(x+a*s,y+b*s);
      path(`M${q(-3.500,0)}C${q(-2.500,-12)} ${q(-3.500,-20)} ${q(-3,-28)}H${r1(x+3*s)}C${q(3.500,-20)} ${q(3,-12)} ${q(4.500,0)}Z`,'#f1e6cf',p);path(`M${q(.8,0)}C${q(1.200,-12)} ${q(1,-20)} ${q(1,-28)}H${r1(x+3*s)}C${q(3.500,-20)} ${q(3,-12)} ${q(4.500,0)}Z`,'#d9c7a5',p);
      path(`M${q(-17,-27)}C${q(-10,-21.500)} ${q(10,-21.500)} ${q(17,-27)}C${q(10,-30)} ${q(-10,-30)} ${q(-17,-27)}Z`,'#e3cda6',p);
      let d='';for(let i=-6;i<=6;i++)d+=`M${q(i*2.300,-23.800-Math.abs(i)*.35)}L${q(i*.9,-28)}`;line(d,'#b99a6c',.8*s,p);
      path(`M${q(-17.500,-26.500)}C${q(-17,-42)} ${q(-7,-47)} ${q(0,-47)}C${q(7,-47)} ${q(17,-42)} ${q(17.500,-26.500)}C${q(10,-29.500)} ${q(-10,-29.500)} ${q(-17.500,-26.500)}Z`,'#b9552f',p);
      path(`M${q(-15,-31)}C${q(-14,-41)} ${q(-6,-45)} ${q(0,-45)}C${q(3,-45)} ${q(6,-44)} ${q(7,-43)}C${q(-2,-42)} ${q(-9,-38)} ${q(-11,-31)}Z`,'#d97b4e',p);path(ell(x-5*s,y-41*s,2.200*s,1.100*s)+ell(x+3*s,y-38*s,1.600*s,.9*s)+ell(x+9*s,y-34*s,1.500*s,1*s)+ell(x-10*s,y-34*s,1.400*s,1*s),'#f5dcc0',p)};
    const baby=el('g',{},up(474));shroom(baby,992,474,.62);
    shroom(floor,968,474,1.050);
    // small round-leaved creeper at the right
    {let a='',b='',s='';for(let i=0;i<64;i++){const u=i/63,x=1010+u*72+rr(-4,4),y=468-Math.sin(u*3.100)*18+rr(-11,13),k=rr(3.200,5.600);a+=ell(x,y,k,k*.8);b+=ell(x-k*.18,y-k*.2,k*.62,k*.42);if(i%2)s+=`M${P(x-k*.6,y)}L${P(x+k*.6,y)}`}
      moss(floor,1046,474,52,20,near,90);path(a,'#5f8a4e',floor,{stroke:'#47703c','stroke-width':.8});path(b,'#86ad68',floor);line(s,'#bcd295',.7,floor)}
    // wood sorrel: three folded hearts on a thread
    const sorrel=(p,x,y,tx,ty,s,tn=0)=>{line(`M${x} ${y}Q${P(x+(tx-x)*.2,ty+(y-ty)*.4)} ${tx} ${ty}`,'#8f9a55',1.500,p);
      [-2.050,0.05,2.150].forEach(a0=>{const a=a0+tn,c=Math.cos(a),n=Math.sin(a),q=(u,v)=>{const X=n*u+c*v,Y=-c*u+n*v;return P(tx+X*s,ty+Y*s*.72)};
        path(`M${q(0,0)}C${q(4,7)} ${q(11,10)} ${q(14,6)}C${q(15.500,3)} ${q(13,1)} ${q(11.500,0)}C${q(13,-1)} ${q(15.500,-3)} ${q(14,-6)}C${q(11,-10)} ${q(4,-7)} ${q(0,0)}Z`,'#5e9350',p,{stroke:'#e9f1da','stroke-width':.7,'stroke-opacity':.5});
        path(`M${q(0,0)}C${q(4,7)} ${q(11,10)} ${q(14,6)}C${q(15.500,3)} ${q(13,1)} ${q(11.500,0)}Z`,'#80b066',p)})};
    [[698,470,684,440,1,.2],[706,472,712,426,1.100,-.2],[700,474,664,456,.85,.5],[712,474,736,446,.9,.1]].forEach(a=>sorrel(floor,...a));
    // moss stalks with their capsules
    const tufts=up(474);
    const stalks=[[822,470],[830,472],[838,470],[916,470],[925,468],[933,469],[941,471],[664,468],[655,470]].map(([x,y],i)=>{const h=16+i*7%11,e=el('g',{},tufts);line(`M${x} ${y}Q${x+1} ${y-h*.6} ${x+3} ${y-h}`,'#a8653c',1.100,e);path(blob(x+4,y-h-1.500,1.900,3.200,6,.05,.5),'#c98348',e);return[e,h,.06+i*.095]});

    // --- the sorrel's flower
    const flower=el('g',{},up(478)),fx=780,fy=426;line(`M790 478Q782 452 ${fx} ${fy+4}`,'#97a05c',1.700,flower);
    const petals=path('','#fffdf7',flower,{stroke:'#dcc5cd','stroke-width':.8,'stroke-linejoin':'round'}),veins=line('','#c48ba0',.8,flower),eye=path(ell(fx,fy,2.800,2.300),'#e0b04a',flower);
    const bloom=v=>{let d='',w='';for(let i=0;i<5;i++){const a=(i-2)*(.12+1.137*v),c=Math.cos(a),s=Math.sin(a),l=13+5*v,b=2.400+5*v,q=(u,k)=>P(fx+s*u+c*k,fy+(-c*u+s*k)*(1-.16*v));
      d+=`M${q(0,0)}C${q(l*.3,b)} ${q(l*.8,b*1.150)} ${q(l,b*.25)}Q${q(l*.95,0)} ${q(l,-b*.25)}C${q(l*.8,-b*1.150)} ${q(l*.3,-b)} ${q(0,0)}Z`;w+=`M${q(3,0)}L${q(l*.78,0)}M${q(3,.6)}L${q(l*.62,b*.42)}M${q(3,-.6)}L${q(l*.62,-b*.42)}`}
      petals.setAttribute('d',d);veins.setAttribute('d',w)};

    // the nearest mounds hide every foot
    moss(floor,700,480,68,24,warm,230);moss(floor,806,484,60,17,near,180);moss(floor,934,484,74,19,warm,230);moss(floor,1056,486,44,14,near,90);
    sorrel(floor,726,482,728,464,.75,.3);sorrel(floor,672,484,690,466,.7,-.3);

    // --- dew: on the finished fronds, and a mist of drops inside the shoulder
    const drop=(x,y,s)=>[ell(x,y,s,s*1.120),ell(x-s*.32,y-s*.4,s*.32,s*.26),`M${P(x-s*.5,y+s*.55)}Q${P(x,y+s*.95)} ${P(x+s*.6,y+s*.4)}`];
    const drops=(list,p)=>{const d=['','',''];list.forEach(a=>drop(...a).forEach((s,i)=>d[i]+=s));return[path(d[0],'#e4f3ec',p,{'fill-opacity':.82,stroke:'#5f8f7c','stroke-width':.6}),path(d[1],'#fff',p),line(d[2],'#fff',.9,p)]};
    const dew=[0,1,2,3].map(k=>{const list=[];ferns.forEach((f,i)=>{if(i%4!=k)return;const F=frond(f.o,1);[.34,.5,.63,.76,.88].forEach((s,j)=>{const[x,y,h]=F.at(s*F.su),u=(j%2?-1:1)*f.o.W*(1-s)*.95;list.push([x+Math.cos(h)*u,y+Math.sin(h)*u+2,rr(1.700,3)])})});return drops(list,inn)});
    const haze=[0,1,2].map(()=>{const l=[];for(let i=0;i<34;i++){const s=i%2?-1:1,y=rr(176,330),w=236*Math.sqrt(clamp((y-118)/200))*.94;l.push([CX+s*(w-rr(4,46)*rr(.3,1)),y,rr(.8,2.200)])}return drops(l,inn)});

    // --- the glass in front
    path(jar(8),grad('side',[[0,'#7fa08a',.42],[.07,'#a9c4b0',.12],[.2,'#fff',0],[.82,'#fff',0],[.94,'#a9c4b0',.14],[1,'#6f927c',.45]],across(632,1088)),g);
    path('M652 330C652 262 684 214 728 190C738 185 744 192 736 198C700 224 676 266 674 330C673 380 676 420 682 452C684 462 676 464 673 455C660 418 652 376 652 330Z','#fff',g,{opacity:.62});
    path('M684 476C686 486 689 496 692 503C695 510 688 512 685 505C681 497 678 488 676 478C675 470 682 469 684 476Z','#fff',g,{opacity:.55});
    line('M1080 300C1084 350 1080 420 1070 474','#fff',4,g,{opacity:.6});line('M1069 262C1073 274 1076 284 1077 291','#fff',4,g,{opacity:.6});
    // a window, seen in the shoulder
    path('M966 196Q988 206 1004 222L996 240Q980 224 960 214ZM1008 226Q1024 242 1034 262L1022 274Q1014 258 1000 244ZM958 218Q976 228 991 243L983 262Q968 247 952 238ZM995 248Q1008 262 1016 278L1004 290Q997 277 987 266Z','#fff',g,{opacity:.5});
    path(jar(0),'none',g,{stroke:'#7d9f8b','stroke-width':2.200});path(jar(8),'none',g,{stroke:'#fff','stroke-width':1.300,opacity:.75});
    line(`M${CX-150} 578H${CX+150}`,'#fff',2,g,{opacity:.6});line(`M${CX-176} 572Q${CX-168} 577 ${CX-158} 577.500`,'#fff',3,g,{opacity:.8});
    // --- neck, cork
    path(`M${CX-88} 70Q${CX} 82 ${CX+88} 70L${CX+82} 128Q${CX} 142 ${CX-82} 128Z`,grad('cork',[[0,'#a9804f'],[.25,'#d9b483'],[.6,'#cba372'],[1,'#93693d']],across(772,948)),g);
    path(ell(CX,68,88,14),'#e3c598',g);path(ell(CX,68,80,11),'#dab884',g);
    {let a='',b='';for(let i=0;i<120;i++){const top=i<50,x=CX+rr(-76,76),u=(x-CX)/88,y=top?68+rr(-9,9)*Math.sqrt(1-u*u):rr(88,126)+8*(1-u*u);const s=ell(x,y,rr(1,3.600),rr(.6,1.400));i%3?a+=s:b+=s}path(a,'#9c7142',g,{opacity:.65});path(b,'#f2dcb4',g,{opacity:.7})}
    path(`M${CX-104} 112H${CX+104}V140H${CX-104}Z`,'#dcebdd',g,{opacity:.42});
    path(`M${CX-112} 108Q${CX-112} 101 ${CX-104} 102Q${CX} 118 ${CX+104} 102Q${CX+112} 101 ${CX+112} 108Q${CX+112} 116 ${CX+104} 118Q${CX} 134 ${CX-104} 118Q${CX-112} 116 ${CX-112} 108Z`,'#e6f0e3',g,{stroke:'#7d9f8b','stroke-width':1.600,'fill-opacity':.85});
    line(`M${CX-101} 107Q${CX-60} 114 ${CX-20} 115.500M${CX+2} 116H${CX+12}`,'#fff',3.500,g);
    // brass wire round the neck
    path(`M${CX-105} 134Q${CX} 152 ${CX+105} 134V141Q${CX} 159 ${CX-105} 141Z`,grad('wire',[[0,'#8d6a2c'],[.28,'#e2c27a'],[.5,'#c49a4a'],[1,'#85612a']],across(755,965)),g);line(`M${CX-100} 136.500Q${CX} 154 ${CX+60} 146`,'#f3dfa6',1.200,g);

    const set=(e,k,v)=>{if(e[k]!==v){e[k]=v;e.setAttribute(k=='tf'?'transform':k=='of'?'stroke-dashoffset':'opacity',v)}};
    const few=(v,n)=>Math.round(v*n)/n; let fb=-1;
    return t=>{
      const now=Math.round(t*STEPS);
      // The fronds take turns: each has every fourth step.
      ferns.forEach((f,i)=>{const u=part((now-(now-i%4+4)%4)/STEPS,f.from,f.to),v=f.g0+(1-f.g0)*(.6*u+.4*smooth(u));if(v===f.last)return;f.last=v;
        const d=frond(f.o,v);for(const k in f.p)f.p[k].setAttribute('d',d[k])});
      roots.forEach((e,i)=>set(e,'of',few(1-part(t,i*.06,.5+i*.07),14)));
      stalks.forEach(([e,h,a])=>set(e,'tf',`translate(0 ${r1((1-few(smooth(part(t,a,a+.16)),10))*(h+6))})`));
      set(baby,'tf',`translate(0 ${32-32*few(smooth(part(t,.3,.55)),16)})`);
      set(flower,'tf',`translate(0 ${r1(62-62*few(smooth(part(t,.56,.8)),20))})`);
      const b=few(smooth(part(t,.82,.97)),12);if(b!==fb){fb=b;bloom(b);eye.setAttribute('opacity',b)}
      dew.forEach((l,i)=>l.forEach(e=>set(e,'op',few(part(t,.8+i*.045,.86+i*.045),4))));
      haze.forEach((l,i)=>l.forEach(e=>set(e,'op',few(part(t,.3+i*.2,.46+i*.2),4)*.8)));
    };
  },

  panel(g){
    el('rect',{x:4,y:4,width:2592,height:80,rx:20,fill:'none',stroke:'#dfe7d5','stroke-width':1.5},g);
    for(const m of[1,-1])[[300,.75,120,26],[330,.2,84,20],[262,-.6,84,20]].forEach(([x,a,L,W])=>leafy(g,{x:m>0?x:2600-x,y:84,a:a*m,L,W,n:16,R:1,A:.5,k:.7},'#edf2e4'));
  },

  // A stem from which leaves open as the song passes; its tip is a small crosier.
  bar(g,w){
    const y=x=>Math.sin(x*.052)*2.200+1, stem=(a,b)=>{let d='';for(let x=a;x<=b;x+=6)d+=(d?'L':'M')+P(x,y(x));return d};
    const defs=el('defs',{},g),clip=el('clipPath',{id:'terrarium-bar'},defs),cut=el('rect',{x:-4,y:-20,width:0,height:32},clip);
    el('path',{d:stem(0,w),fill:'none',stroke:'#bccbb0','stroke-width':3,'stroke-linecap':'round'},g);
    const n=22,leaves=[];let buds='';
    for(let i=0;i<n;i++){const x=10+i*(w-20)/(n-1),up=i%2==0,yy=y(x);buds+=`M${P(x,yy)}l4 ${up?-4:4}`;leaves.push({x,yy,up,l:up?1:.72})}
    el('path',{d:buds,stroke:'#bccbb0','stroke-width':3,'stroke-linecap':'round'},g);
    leaves.forEach(o=>{const s=o.up?-1:1;o.e=el('g',{},g);el('path',{d:`M0 0C1 ${s*8} 7 ${s*13} 14 ${s*13}C15 ${s*6} 9 0 0 0Z`,fill:'#5d8a46'},o.e);el('path',{d:`M0 0C1 ${s*8} 7 ${s*13} 14 ${s*13}Z`,fill:'#7ea75c'},o.e);o.v=-1});
    el('path',{d:stem(0,w),fill:'none',stroke:'#4b7539','stroke-width':3.200,'stroke-linecap':'round','clip-path':'url(#terrarium-bar)'},g);
    let c='M0 0',px=0,py=0,h=Math.PI/2,rem=40;for(let i=0;i<34;i++){const k=rem*Math.exp(-B*.36);h-=.36;px+=Math.sin(h)*(rem-k);py-=Math.cos(h)*(rem-k);rem=k;c+='L'+P(px,py)}
    const tip=el('g',{},g);el('path',{d:c,fill:'none',stroke:'#f8f9f1','stroke-width':6,'stroke-linecap':'round','stroke-linejoin':'round'},tip);el('path',{d:c,fill:'none',stroke:'#9a4526','stroke-width':2.600,'stroke-linecap':'round','stroke-linejoin':'round'},tip);
    return t=>{const x=r1(w*t);cut.setAttribute('width',x+4);tip.setAttribute('transform',`translate(${x} ${r1(y(x))})`);
      for(const o of leaves){const v=Math.round(smooth((x-o.x)/26)*o.l*8)/8;if(v!==o.v){o.v=v;o.e.setAttribute('transform',`translate(${r1(o.x)} ${r1(o.yy)}) scale(${v})`)}}};
  }
})})();
