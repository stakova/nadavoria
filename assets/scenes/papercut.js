(()=>{
// Paper colours at dawn, morning, noon, sunset and night; every sheet passes through its five.
const INK={
  up3:['#9c6587','#60a2b8','#3780ab','#372d60','#0a1026'], up2:['#b37590','#72b1c3','#4390b8','#46356b','#0d142c'], up1:['#c98799','#86bfcc','#52a0c3','#573e74','#101833'],
  sky0:['#dd9aa3','#9dccd4','#66aecb','#6b487b','#141d3b'], sky1:['#e8b0ad','#b6dad9','#84c1d6','#a45a82','#1b284e'],
  sky2:['#f2c7b6','#d2e7dc','#a6d5df','#d7757b','#253463'], sky3:['#fadfc4','#f5edd3','#cfe9e6','#f4a872','#34467b'],
  cloud:['#fff1e6','#ffffff','#ffffff','#f9cdb0','#4f5d8b'], cloud2:['#f8d5c8','#e4f0ea','#d9eef0','#e8998f','#3d4b79'],
  far:['#cd909e','#86b5b8','#649fb3','#8b507f','#2a3868'], snow:['#fbe3d6','#f8f8ee','#f4fafa','#f0ab92','#6a79ab'],
  mid:['#ab718c','#5c9a98','#418998','#673d70','#212d58'], hill:['#805679','#3f8072','#2f7867','#4b2f5e','#192347'],
  land:['#67486d','#6b9f62','#639f58','#3b2852','#141c3c'], front:['#48355b','#265d52','#1f5a4c','#291d42','#0c122c'],
  sea0:['#f3c6b1','#addbd6','#82c8d2','#e6957a','#30437b'], sea1:['#dc9fa3','#70bfc4','#4aa8bd','#b5657c','#263769'],
  sea2:['#bb7d95','#41a0af','#2c8ba6','#804a7c','#1c2a57'], sea3:['#936487','#2a829a','#1e6f8d','#583a6e','#152046'],
  rimC:['#eeb3a7','#c9e0d5','#aad7da','#c4697d','#46558c'], rimB:['#f7d2be','#e6eddd','#d8edea','#f0ab8c','#8d95bf'],
  sea4:['#76507a','#21708a','#185f7d','#48305f','#111a3b'], sea5:['#5c3f6a','#1a5e78','#134f6c','#392650','#0d1530'],
  front2:['#3a2a4c','#1d4a43','#184739','#201535','#090d23'], front3:['#2d203d','#153833','#11352b','#170e28','#06091a'],
  sun:['#ef7a62','#f4a94c','#f7c84a','#ec5b3b','#ec5b3b'], sunIn:['#f9a184','#f9c66f','#fbdd7c','#f58457','#f58457'],
  edge:['#fff6ee','#ffffff','#ffffff','#ffdcc4','#7d8cc6'],
  wall:['#fdeadb','#fffaf0','#fffdf5','#f5cdb2','#7d86b4'], wall2:['#f3cdbd','#f4e3c4','#f5e6c6','#d99a94','#5c6699'],
  roof:['#c9524f','#d8604a','#d95842','#9b2f4b','#6a3560'], roof2:['#9c4557','#a94a45','#a9453c','#6f2549','#47284f']};
const hex=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16));
for(const k in INK)INK[k]=INK[k].map(hex);

const n=v=>v.toFixed(1),pts=a=>a.map(p=>n(p[0])+' '+n(p[1])).join('L');
// A cloud's edge: round lobes from point to point, each with its own bulge.
const lobes=a=>'M'+a[0].join(' ')+a.slice(1).map(([x,y,b=.56],i)=>{const r=Math.hypot(x-a[i][0],y-a[i][1])*b;return`A${n(r)} ${n(r)} 0 0 1 ${x} ${y}`}).join('');
// A pine as outline points, standing on (x,y).
const pine=(x,y,h)=>{const w=h*.24,L=[],R=[];for(let i=0;i<4;i++){const a=y-h+h*.22*(i+1),k=w*(.42+.195*i);L.push([x-k,a],[x-k*.52,a-h*.025]);R.push([x+k,a],[x+k*.52,a-h*.025])}
  L.pop();R.pop();return[[x-h*.03,y],[x-h*.03,y-h*.12],...L.reverse(),[x,y-h],...R,[x+h*.03,y-h*.12],[x+h*.03,y]]};
// A ground line from x0 to x1 with pines [x,height] cut from the same sheet.
const wood=(f,x0,x1,trees,foot)=>{const a=[];let i=0;for(let x=x0;x<=x1;x+=6){while(i<trees.length&&trees[i][0]<x){const[tx,h]=trees[i++];a.push(...pine(tx,f(tx)+2,h))}if(!trees.some(q=>Math.abs(q[0]-x)<q[1]*.04))a.push([x,f(x)])}return`M${pts(a)}L${x1} ${foot}L${x0} ${foot}Z`};
// Leaning crests, w wide and h high, on a sheet that reaches down to `foot`.
const waves=(x,y,w,h,k,foot)=>{let d=`M${x} ${foot}V${y}`;while(k--)d+=`c${n(w*.34)} 0 ${n(w*.56)} ${n(-h*.25)} ${n(w*.7)} ${-h}c${n(-w*.04)} ${n(h*.55)} ${n(w*.08)} ${h} ${n(w*.3)} ${h}`;return d+`V${foot}Z`};
// Slits: thin cut lenses that follow the water.
const slit=(x,y,l)=>`M${x} ${y}q${l/2} -5 ${l} 0q${-l/2} -1.6 ${-l} 0Z`;
const star=(x,y,r)=>{let a='',b='';for(let i=0;i<5;i++){const p=(k,q)=>n(x+q*Math.sin(k*Math.PI/5))+' '+n(y-q*Math.cos(k*Math.PI/5));a+=`M${x} ${y}L${p(2*i,r)}L${p(2*i+1,r*.42)}Z`;b+=`M${x} ${y}L${p(2*i,r)}L${p(2*i-1,r*.42)}Z`}return[a,b]};
const boat=(g,hull,shade,sail,sail2)=>{ // folded paper, about 60 x 58, on the water at 0,0
  el('path',{d:'M-2 -8V-54L-24 -12Z',fill:sail2},g);el('path',{d:'M2 -8V-60L27 -12Z',fill:sail},g);el('path',{d:'M2 -60L10 -12H2Z',fill:'#3a2140','fill-opacity':.12},g);
  el('path',{d:'M-34 -12L0 -4L34 -12L22 10H-20Z',fill:hull},g);el('path',{d:'M0 -4L34 -12L22 10H8Z',fill:shade},g);
  el('path',{d:'M-34 -12L0 -4L34 -12',fill:'none',stroke:'#fff','stroke-opacity':.55,'stroke-width':1.3},g)};

THEMES.push({
  id:'papercut',
  scene(g){
    const inks=[],R=rng(7);
    const ink=(e,k,a='fill')=>{inks.push([e,a,INK[k]]);return e};
    // Opacity goes into the paint: on the shape itself it would cost a layer.
    const P=(p,d,k,{opacity:v,...o}={})=>{const e=el('path',{d,...o},p);if(v)for(const a of['fill-opacity','stroke-opacity'])e.setAttribute(a,v);return k?ink(e,k):e};
    // One sheet: soft shadow from widening translucent strokes, the paper, its lighter cut edge.
    const sheet=(p,d,k,lift=1,edge=.42)=>{const s=el('g',{},p);
      (lift<.6?[[7,.13],[16,.08]]:[[5,.13],[13,.09],[26,.055]]).forEach(([w,o],i)=>P(s,d,0,{fill:'none',stroke:'#1c0f33','stroke-width':n(w*lift),'stroke-linejoin':'round',opacity:o,transform:`translate(${n((1.3+1.3*i)*lift)} ${n((1.3+1.3*i)*lift)})`}));
      P(s,d,k);ink(P(s,d,0,{fill:'none','stroke-width':1.5,'stroke-linejoin':'round',opacity:edge}),'edge','stroke');return s};
    // Shapes that appear together, each up to its own opacity.
    const lights=(p,list)=>{const es=list.map(([d,fill,o])=>[el('path',{d,fill,'fill-opacity':0},p),o]);return v=>es.forEach(([e,o])=>e.setAttribute('fill-opacity',+(Math.round(v*10)/10*o).toFixed(3)))};
    const disc=(x,y,r)=>`M${x-r} ${y}a${r} ${r} 0 1 1 ${2*r} 0a${r} ${r} 0 1 1 ${-2*r} 0Z`;

    // Sky: seven sheets, each cut lower; three of them are for tall windows
    ink(el('rect',{x:500,y:-900,width:720,height:420},g),'up3');
    sheet(g,'M490 -520C590 -572 690 -540 790 -560S980 -616 1080 -576S1190 -548 1230 -580V-200H490Z','up2',.8,.22);
    sheet(g,'M490 -270C570 -240 680 -300 790 -286S960 -226 1070 -262S1190 -300 1230 -284V60H490Z','up1',.8,.22);
    sheet(g,'M490 -20C570 -62 680 -30 780 -44S960 -92 1060 -60S1180 -36 1230 -66V200H490Z','sky0',.8,.22);
    sheet(g,'M440 150C560 96 660 128 770 112S960 56 1070 92S1180 120 1240 84V320H440Z','sky1',.8,.22);
    sheet(g,'M440 226C540 190 640 214 740 206S900 150 1010 176S1160 214 1240 172V380H440Z','sky2',.8,.22);
    sheet(g,'M440 300C560 270 660 296 770 284S960 236 1060 262S1180 284 1240 258V480H440Z','sky3',.8,.25);
    // Pinprick stars, in three handfuls
    const pins=[0,1,2].map(()=>{let d='';for(let i=0;i<80;i++){const x=600+R()*590,y=i<26?14+R()*R()*290:-880+R()*890,r=1.4+R()*2.4,q=r*.3;d+=`M${n(x)} ${n(y-r)}L${n(x+q)} ${n(y-q)}L${n(x+r)} ${n(y)}L${n(x+q)} ${n(y+q)}L${n(x)} ${n(y+r)}L${n(x-q)} ${n(y+q)}L${n(x-r)} ${n(y)}L${n(x-q)} ${n(y-q)}Z`}
      return lights(g,[[d,'#ffeec4',1]])});

    // Sun: a pleated rosette under a plain disc
    const sun=el('g',{},g);
    [[62,.05],[58,.07],[55,.09]].forEach(([r,o],i)=>el('circle',{cx:3+i,cy:4+i,r,fill:'#1c0f33','fill-opacity':o},sun));
    let rim='',pleat='';const N=36;for(let i=0;i<N;i++){const p=(k,r)=>n(r*Math.cos(k*Math.PI/N))+' '+n(r*Math.sin(k*Math.PI/N));rim+=(i?'L':'M')+p(2*i,54)+'L'+p(2*i+1,50);pleat+=`M0 0L${p(2*i,54)}L${p(2*i+1,50)}Z`}
    P(sun,rim+'Z','sun');P(sun,pleat,0,{fill:'#7a1c1c',opacity:.13});P(sun,rim+'Z',0,{fill:'none',stroke:'#fff',opacity:.5});
    el('circle',{cx:2,cy:3,r:36,fill:'#5a1024','fill-opacity':.13},sun);el('circle',{cx:1,cy:1.5,r:35,fill:'#5a1024','fill-opacity':.13},sun);
    ink(el('circle',{r:33},sun),'sunIn');el('circle',{r:33,fill:'none',stroke:'#fff','stroke-width':1.4,'stroke-opacity':.6},sun);

    // Clouds: two sheets each
    const cloud=(x,y,s)=>{const o=el('g',{},g),c=el('g',{transform:`translate(${x} ${y}) scale(${s})`},o);
      sheet(c,lobes([[-84,12],[-52,-14],[-14,-34],[34,-24],[66,-6],[92,14]])+'Z','cloud2',.7,.5);
      sheet(c,lobes([[-62,22],[-34,2],[4,-10],[40,2],[70,24]])+'Z','cloud',.7,.7);return o};
    const clouds=[cloud(740,196,.82),cloud(1040,128,1),cloud(880,262,.55)];
    const high=[cloud(1070,-128,1.15),cloud(760,-205,.9),cloud(930,-395,1.25),cloud(700,-520,.8),cloud(1110,-650,1.1),cloud(800,-760,1)];
    const gulls=el('g',{},g),fly=lights(gulls,[[[[800,150,1],[832,136,.8],[856,160,.65],[960,214,.6]].map(([x,y,s])=>`M${x} ${y}q${n(-9*s)} ${n(-11*s)} ${n(-22*s)} ${n(-8*s)}q${n(13*s)} ${n(2*s)} ${n(22*s)} ${n(15*s)}q${n(7*s)} ${n(-13*s)} ${n(21*s)} ${n(-17*s)}q${n(-14*s)} ${n(-s)} ${n(-21*s)} ${n(10*s)}Z`).join(''),'#fffdf5',1]]);

    // Moon and folded stars that come down on threads
    const hung=[];
    const hang=(x,y,a,draw)=>{const h=el('g',{},g);P(h,`M${x} -2300V${y}`,0,{stroke:'#ffeec4','stroke-width':.8,opacity:.5});draw(h);hung.push([h,a,y+1000])};
    const hangStar=(x,y,r,a)=>hang(x,y-r,a,h=>{const[c,d]=star(x,y,r);el('path',{d:c+d,fill:'#1c0f33','fill-opacity':.25,transform:'translate(3 4)'},h);el('path',{d:c,fill:'#ffe7ae'},h);el('path',{d,fill:'#e9b765'},h)});
    hang(790,76,.8,h=>{const m='M806 80A46 46 0 1 0 836 146A38 38 0 1 1 806 80Z';
      [[8,.12],[3,.18]].forEach(([w,o])=>P(h,m,0,{fill:'none',stroke:'#0a0f26','stroke-width':w,opacity:o,transform:'translate(4 5)'}));
      el('path',{d:m,fill:'#fff0cd',stroke:'#fff','stroke-width':1},h);el('path',{d:'M764 98A40 40 0 0 0 800 164A44 44 0 0 1 764 98Z',fill:'#e9b765','fill-opacity':.45},h)});
    [[712,104,11,.86],[886,64,9,.83],[936,168,13,.78],[1012,54,10,.88],[1112,160,11,.81],[1142,72,14,.76],[668,-60,12,.8],[850,-120,15,.84],[960,-240,12,.79],[1150,-300,16,.87],[690,-370,14,.82],[1040,-500,13,.85],[860,-620,15,.8]].forEach(a=>hangStar(...a));

    // Far mountains, folded along their ridges
    const peaks=[[430,350],[520,326],[600,362],[648,346],[690,322],[764,226],[822,296],[846,284],[900,340],[962,282],[1012,346],[1060,330],[1122,276],[1180,336],[1240,300]];
    sheet(g,`M${pts(peaks)}V480H430Z`,'far');
    P(g,'M764 226L822 296L846 330L880 470H800L776 380L786 320L770 280ZM962 282L1012 346L1040 470H990L972 390L980 340ZM1122 276L1180 336L1210 470H1150L1130 380L1140 330ZM690 322L700 350L692 400L720 470H764L740 380Z',0,{fill:'#1c0f33',opacity:.10});
    P(g,'M764 226L798 267L790 276L782 264L774 284L764 268L752 288L744 272L732 280L727 274ZM962 282L984 310L974 306L966 320L956 306L944 312L938 304ZM1122 276L1146 301L1136 300L1128 314L1118 298L1106 306L1100 295Z','snow');
    // Nearer range
    sheet(g,'M430 404C520 372 570 402 640 384S740 350 800 356S880 392 940 378S1040 344 1100 358S1190 384 1240 366V490H430Z','mid');
    P(g,'M560 420q50 -20 100 -16q-50 2 -100 16ZM720 396q46 -22 96 -14q-50 0 -96 14ZM1010 398q50 -24 104 -14q-54 0 -104 14Z',0,{fill:'#fff',opacity:.16});
    // Wood
    const wf=x=>424+9*Math.sin(x/62)+5*Math.sin(x/23),trees=[];for(let x=500;x<1210;){const h=22+R()*22+(R()>.8?14:0);x+=h*.27;trees.push([x,h]);x+=h*.27+R()*5}
    sheet(g,wood(wf,430,1240,trees,500),'hill',1,.3);
    // The bay behind the headland
    sheet(g,'M430 462C560 458 700 464 820 460S1100 462 1240 460V560H430Z','sea0',.8);
    P(g,[[630,476,70],[720,486,54],[648,494,40],[770,478,44],[566,488,36]].map(a=>slit(...a)).join(''),0,{fill:'#fff',opacity:.5});

    // Lighthouse beam: two sheets of tracing paper
    const beam=lights(g,[['M846 339L560 268V392Z','#ffe7ae',.16],['M846 339L560 300V366Z','#ffe7ae',.2]]);
    // Headland
    sheet(g,'M790 520C800 486 812 470 834 462C852 455 880 458 900 450C940 434 980 440 1020 428S1130 396 1240 404V560H790Z','land');
    P(g,'M812 500C830 480 870 480 906 472S990 462 1040 448S1160 426 1240 430V442C1160 438 1090 452 1044 462S960 474 910 484S836 492 812 500Z',0,{fill:'#fff',opacity:.12});
    P(g,'M804 520C840 500 900 506 950 496S1060 470 1240 470V480C1080 482 1010 500 956 508S850 512 804 520Z',0,{fill:'#1c0f33',opacity:.12});
    // Lighthouse
    const lh=el('g',{},g);
    sheet(lh,'M838 466L845 356H867L874 466Z','wall',.7,.7);
    P(lh,'M843.6 378H868.4L870 402H842ZM840.6 426H871.4L873 450H839Z','roof');
    P(lh,'M858 356H867L874 466H860Z',0,{fill:'#1c0f33',opacity:.13});
    sheet(lh,'M839 350H873V357H839Z','roof2',.35,.5);P(lh,'M847 330H865V350H847Z','wall2');sheet(lh,'M843 331L856 314L869 331Z','roof',.4,.6);
    P(lh,'M856 314V305M839 350V343H873V350M850.500 343V350M862 343V350',0,{fill:'none',stroke:'#fff',opacity:.6,'stroke-width':1.2});
    P(lh,'M853 412h6v9h-6zM853 364h5v8h-5zM851 466v-10a5 5 0 0 1 10 0v10z',0,{fill:'#2b1a3c',opacity:.75});
    const lamp=lights(lh,[...[[30,.10],[20,.14],[12,.25]].map(([r,o])=>[disc(856,340,r),'#ffd77a',o]),['M849 332h14v16h-14z','#fff0bd',1]]);

    // Village: gabled houses and a church; windows are lit in four rounds
    let lit=['','','',''],glow=['','','',''],hole='',w=0;
    const win=(x,y,a=6,b=8)=>{const r=`M${x} ${y}h${a}v${b}h${-a}z`;hole+=r;lit[w%4]+=r;glow[w%4]+=`M${x-3} ${y-3}h${a+6}v${b+6}h${-a-6}z`;w++};
    const house=(x,y,wd,h,rf,k=0)=>{const c=wd*.36;
      sheet(g,`M${x} ${y}V${y-h}L${x+c/1} ${y-h-rf}L${x+2*c} ${y-h}V${y}Z`,k?'wall2':'wall',.55,.6);
      P(g,`M${x+2*c} ${y}V${y-h}H${x+wd+6}V${y}Z`,k?'wall':'wall2');
      sheet(g,`M${x+c} ${y-h-rf-2}H${x+wd+2}L${x+wd+11} ${y-h+2}H${x+2*c+3}Z`,k?'roof2':'roof',.35,.5);
      P(g,`M${x+c} ${y-h-rf-2}L${x-4} ${y-h+3}`,0,{stroke:'#fff',opacity:.6,'stroke-width':2});
      win(x+c-3,y-h+3);for(let i=x+2*c+6;i<x+wd;i+=12)win(i,y-h+7)};
    house(1092,411,44,20,17,1);house(1150,410,40,24,17);
    // church
    sheet(g,'M1052 422V368L1062 338L1072 368V422Z','wall',.55,.6);sheet(g,'M1048 369L1062 332L1076 369Z','roof2',.4,.5);P(g,'M1062 332V320M1058 324H1066',0,{stroke:'#fff',opacity:.8,'stroke-width':1.6});
    win(1059,378,6,11);win(1059,400,6,9);
    house(908,452,42,19,16);house(962,444,48,23,19,1);house(1018,438,44,20,17);house(1080,434,50,24,19);house(1146,430,44,21,17,1);
    const rounds=[],windows=()=>{P(g,hole,0,{fill:'#2b1a3c',opacity:.72});
      lit.forEach((d,i)=>d&&rounds.push([i,lights(g,[[glow[i],'#ffc861',.4],[d,'#ffe29a',1]])]));lit=['','','',''];glow=['','','',''];hole=''};
    windows();
    // garden pines between the houses
    [[900,462,30],[1012,446,36],[1072,440,26],[1138,436,38]].forEach(([x,y,h])=>sheet(g,`M${pts(pine(x,y,h))}Z`,'hill',.4,.35));

    // Sea in front, with the boat between two sheets
    const swell=[];
    const sea=(x,y,wd,h,k,key,slits,foot)=>{const s=el('g',{},g);sheet(s,waves(x,y,wd,h,k,foot),key,.95,.5);if(slits)P(s,slits,0,{fill:'#fff',opacity:.3});swell.push(s);return s};
    let sl='';for(let i=0;i<13;i++)sl+=slit(n(520+i*52+R()*20),n(521+R()*8),n(22+R()*22));
    sea(400,518,92,15,10,'sea1',sl,610);
    const reflect=lights(g,[[[[828,528,56],[838,535,38],[822,542,62],[930,527,26],[1000,530,34],[1088,527,30],[1010,538,20]].map(a=>slit(...a)).join(''),'#ffe29a',.8]]);
    const bo=el('g',{},g),b=el('g',{transform:'scale(1.12)'},bo);
    P(b,'M-34 -12L-24 -14L0 -62L30 -14L36 -12L24 10H-20Z',0,{fill:'#1c0f33',opacity:.13,transform:'translate(4 3)'});
    boat(b,'#d9533f','#ad3a35','#fff6e6','#f6d9b4');
    const lantern=lights(b,[[disc(28,-18,15),'#ffd77a',.14],[disc(28,-18,8),'#ffd77a',.25],[disc(28,-18,2.8),'#fff0bd',1]]);
    sl='';for(let i=0;i<11;i++)sl+=slit(n(530+i*62+R()*20),n(562+R()*7),n(26+R()*28));
    sea(420,556,118,20,8,'sea2',sl,680);

    // Near shore on the right, with tall pines
    const nf=x=>592-Math.pow(Math.max(0,x-1010)/190,1.5)*74;
    [[1192,212],[1150,150],[1104,96],[1072,58]].forEach(([x,h])=>sheet(g,`M${pts(pine(x,nf(x)+4,h))}Z`,'front',.7,.3));
    sheet(g,wood(nf,1000,1240,[],680),'front',.6,.3);

    // The near waves, and for tall windows deeper water, a whale's tail and a wooded shore with a cabin
    const slits=(y,k)=>{let d='';for(let i=0;i<k;i++)d+=slit(n(560+i*640/k+R()*20),n(y+R()*6),n(26+R()*28));return d};
    sea(390,594,128,18,8,'sea3',slits(600,9),780);
    sea(430,664,146,22,7,'sea4',slits(674,8),870);
    const tail=el('g',{transform:'translate(884 742)'},g);
    sheet(tail,'M-11 40C-8 18 -7 4 -5 -8C-14 -24 -36 -22 -50 -42C-32 -48 -10 -42 0 -26C10 -42 32 -48 50 -42C36 -22 14 -24 5 -8C7 4 8 18 11 40Z','sea2',.7,.7);
    sea(380,744,164,26,6,'sea5',slits(756,7),1010);
    sea(420,832,180,28,6,'sea4',slits(846,6),1080);
    const shore=x=>952+9*Math.sin(x/70)-Math.pow(Math.max(0,x-960)/240,1.6)*46;
    [[640,150],[676,205],[722,128],[1010,96],[1062,150],[1116,214],[1172,176]].forEach(([x,h])=>sheet(g,`M${pts(pine(x,shore(x)+6,h))}Z`,'front',.7,.3));
    sheet(g,wood(shore,490,1230,[],1160),'front',.8,.3);
    house(838,966,64,28,24);windows();
    const grove=(f,min,max,key,foot)=>{const l=[];for(let x=520;x<1210;){const h=min+R()*(max-min);x+=h*.25;l.push([x,h]);x+=h*.25+R()*16}sheet(g,wood(f,490,1230,l,foot),key,.9,.25)};
    grove(x=>1082+12*Math.sin(x/80),40,96,'front2',1330);grove(x=>1250+14*Math.sin(x/95+2),70,150,'front3',1500);

    // The page: a cloud bank of three sheets, the words lie on the topmost. Its edge runs between two depths, past every window.
    const bank=(x,wide,from)=>{const a=[[x,from]];while(a.at(-1)[1]<1500)a.push([Math.round(x+R()*wide),Math.round(a.at(-1)[1]+70+R()*36),.58]);return lobes(a)+'H-600V-900Z'};
    sheet(g,bank(576,14,-960),'rimC',1,.5);sheet(g,bank(555,13,-920),'rimB',1,.6);
    const page=bank(535,12,-940);[[5,.12],[14,.08],[28,.05]].forEach(([w,o],i)=>P(g,page,0,{fill:'none',stroke:'#1c0f33','stroke-width':w,opacity:o,transform:`translate(${1+i} ${1+i})`}));
    P(g,page,0,{fill:'#faf1e3'});P(g,page,0,{fill:'none',stroke:'#fffdf8','stroke-width':1.8});
    // paper fibres, very faint
    let fib='';for(let i=0;i<700;i++){const x=R()*1120-600,y=R()*2400-900,a=R()*6.3,l=5+R()*9;fib+=`M${n(x)} ${n(y)}q${n(l*Math.cos(a+.5))} ${n(l*Math.sin(a+.5))} ${n(2*l*Math.cos(a))} ${n(2*l*Math.sin(a))}`}
    P(g,fib,0,{fill:'none',stroke:'#8a5a3c','stroke-width':.7,opacity:.1});

    const move=(e,x,y)=>e.setAttribute('transform',`translate(${Math.round(x*2)/2} ${Math.round(y*2)/2})`);
    const ease=v=>1-(1-v)**3;
    return t=>{
      // Whatever is large changes together, 48 times in the song; what is small moves in between.
      const step=Math.floor(t*48+1e-6),s=step/48,v=s*4,i=Math.min(3,Math.floor(v)),f=v-i;
      // Halfway from blue to orange lies grey: light sheets take a detour by way of rose.
      const rose=i==2?f*(1-f)*4:0;
      for(const[e,a,c]of inks){const m=c[i].map((q,j)=>q+(c[i+1][j]-q)*f),k=rose*(m[0]+m[1]+m[2])/560;e.setAttribute(a,`rgb(${m.map((q,j)=>Math.min(255,Math.round(q+k*[27,-3,11][j])))})`)}
      pins.forEach((p,i)=>p(part(s,.72+i*.07,.84+i*.07)));
      const l=part(s,.72,.82);lamp(l);beam(l);reflect(l);lantern(l);
      swell.forEach((e,i)=>move(e,2.5*Math.sin(step*.7+i*1.7),0));
      high.forEach((c,i)=>move(c,(s-.5)*[90,-70,110,-60,80,-90][i],0));
      const u=t/.86*Math.PI;move(sun,678+384*Math.min(1,t/.86),t>.86?328+100*part(t,.86,.98):328-222*Math.sin(u));
      clouds.forEach((c,i)=>move(c,Math.round((t-.5)*[70,-90,120][i]),0));
      move(gulls,Math.round(t*90),Math.round(-t*30));fly(part(t,.04,.14)*(1-part(t,.6,.7)));
      hung.forEach(([h,a,y])=>move(h,0,-y*(1-ease(part(t,a,a+.1)))));
      rounds.forEach(([i,r])=>r(part(t,.66+i*.07,.72+i*.07)));
      move(bo,674+316*t,545+1.6*Math.sin(t*75));
    }},
  panel(g){ // low waves of darker paper that run out towards the middle, and the panel's cut edge
    let l='M0 90V74',r='';const k=[13,12,10,8,5];
    for(const h of k)l+=`c22 0 38 ${n(-h*.25)} 46 ${-h}c-2.600 ${n(h*.55)} 5 ${h} 20 ${h}`;
    r='H2270';for(const h of[...k].reverse())r+=`c15 0 22.600 ${n(-h*.45)} 20 ${-h}c8 ${n(h*.75)} 24 ${h} 46 ${h}`;
    const d=l+r+'V90Z';
    el('path',{d,fill:'none',stroke:'#a5321f','stroke-opacity':.07,'stroke-width':5},g);el('path',{d,fill:'#f3e4d0'},g);
    el('rect',{x:.8,y:.8,width:2598.4,height:86.4,rx:17.9,fill:'none',stroke:'#fff','stroke-width':1.6},g)},
  bar(g,w){ // a strip of waves is laid behind the little boat
    const d=(()=>{let s='M0 6V1';for(let i=0;i<w/20;i++)s+='c7 0 11.500 -1.500 14 -5c-.6 2.800 1.400 5 6 5';return s+'V6Z'})();
    const c=el('rect',{x:0,y:-20,height:32},el('clipPath',{id:'papercut-bar'},el('defs',{},g)));
    el('path',{d,fill:'#d9c0ac'},g);el('path',{d,fill:'#a5321f','clip-path':'url(#papercut-bar)'},g);
    const b=el('g',{},g),s=el('g',{transform:'scale(.27)'},b);boat(s,'#a5321f','#7d2118','#35253d','#8a6a78');
    return t=>{const x=Math.round(w*t*2)/2;c.setAttribute('width',x);b.setAttribute('transform',`translate(${x} 0)`)}}
})})()
