(()=>{
const GROUND='#123B66',WHITE='#F1F7FC',PALE='#A9CDEA',YELLOW='#F4D06A';
// Pale ink over the ground, k of it: opaque, so that lines may cross.
const tint=k=>'#'+[1,3,5].map(i=>{const a=parseInt(GROUND.slice(i,i+2),16),b=parseInt(PALE.slice(i,i+2),16);return Math.round(a+(b-a)*k).toString(16).padStart(2,'0')}).join('');
const r1=v=>Math.round(v*10)/10,line=(pts,close)=>'M'+pts.map(p=>r1(p[0])+' '+r1(p[1])).join('L')+(close?'Z':'');
const ring=(x,y,r)=>`M${x+r} ${y}A${r} ${r} 0 1 1 ${x-r} ${y}A${r} ${r} 0 1 1 ${x+r} ${y}Z`;
const box=(x,y,x2,y2)=>`M${x} ${y}H${x2}V${y2}H${x}Z`;
const range=(a,b,n,f)=>Array.from({length:n+1},(_,i)=>f(a+(b-a)*i/n));
// Upright single-stroke lettering in the manner of ISO 3098: [width, strokes], ten units high.
const O='M3 0Q6 0 6 3L6 7Q6 10 3 10Q0 10 0 7L0 3Q0 0 3 0Z',PP='M0 10L0 0L3.3 0Q6 0 6 2.8Q6 5.6 3.3 5.6L0 5.6';
const GLYPHS={' ':[3.5,''],A:[7,'M0 10L3.5 0L7 10M1.2 6.7L5.8 6.7'],B:[6,'M3.5 4.8L0 4.8M0 0L0 10L3.5 10Q6 10 6 7.4Q6 4.8 3.5 4.8Q5.6 4.8 5.6 2.4Q5.6 0 3.5 0Z'],
C:[6,'M6 2.5Q5.5 0 3 0Q0 0 0 3L0 7Q0 10 3 10Q5.5 10 6 7.5'],D:[6,'M0 0L0 10L2.5 10Q6 10 6 6.5L6 3.5Q6 0 2.5 0Z'],E:[5,'M5 0L0 0L0 10L5 10M0 4.8L4 4.8'],F:[5,'M5 0L0 0L0 10M0 4.8L4 4.8'],
G:[6,'M6 2.5Q5.5 0 3 0Q0 0 0 3L0 7Q0 10 3 10Q6 10 6 7L6 5.3L3.5 5.3'],H:[6,'M0 0L0 10M6 0L6 10M0 4.8L6 4.8'],I:[0,'M0 0L0 10'],J:[4,'M4 0L4 7Q4 10 1.6 10Q.4 10 0 9.4'],K:[6,'M0 0L0 10M6 0L0 6M2.2 4L6 10'],
L:[5,'M0 0L0 10L5 10'],M:[8,'M0 10L0 0L4 6.5L8 0L8 10'],N:[6,'M0 10L0 0L6 10L6 0'],O:[6,O],P:[6,PP],Q:[6,O+'M3.7 7.3L6.4 10.4'],R:[6,PP+'M3 5.6L6 10'],
S:[6,'M5.8 2.2Q5.4 0 3 0Q.2 0 .2 2.5Q.2 4.4 3 4.9Q6 5.4 6 7.5Q6 10 3 10Q.4 10 0 7.6'],T:[6,'M0 0L6 0M3 0L3 10'],U:[6,'M0 0L0 7Q0 10 3 10Q6 10 6 7L6 0'],V:[6.4,'M0 0L3.2 10L6.4 0'],
W:[9,'M0 0L2.2 10L4.5 2L6.8 10L9 0'],X:[6,'M0 0L6 10M6 0L0 10'],Y:[6,'M0 0L3 5L6 0M3 5L3 10'],Z:[6,'M0 0L6 0L0 10L6 10'],
0:[5.2,'M2.6 0Q5.2 0 5.2 2.8L5.2 7.2Q5.2 10 2.6 10Q0 10 0 7.2L0 2.8Q0 0 2.6 0Z'],1:[2.6,'M0 2.4L2.6 0L2.6 10'],2:[5.2,'M.2 2.6Q.3 0 2.7 0Q5 0 5 2.6Q5 4.2 3.6 5.8L0 10L5.2 10'],
3:[5.2,'M.2 0L5 0L2.4 3.9Q5.2 3.9 5.2 6.9Q5.2 10 2.5 10Q.4 10 0 8'],4:[5.6,'M3.6 0L0 7.4L5.6 7.4M4.2 4.8L4.2 10'],5:[5.2,'M4.8 0L.7 0L.3 4.6Q1.2 3.9 2.6 3.9Q5.2 3.9 5.2 6.9Q5.2 10 2.5 10Q.5 10 0 8.2'],
6:[5.2,'M4.2 0Q0 4 0 7Q0 10 2.6 10Q5.2 10 5.2 7Q5.2 4.2 2.6 4.2Q.9 4.2 .2 5.8'],7:[5.2,'M0 0L5.2 0L1.8 10'],8:[5.2,'M2.6 4.6Q.3 4.6 .3 2.3Q.3 0 2.6 0Q4.9 0 4.9 2.3Q4.9 4.6 2.6 4.6Q0 4.6 0 7.3Q0 10 2.6 10Q5.2 10 5.2 7.3Q5.2 4.6 2.6 4.6Z'],
9:[5.2,'M1 10Q5.2 6 5.2 3Q5.2 0 2.6 0Q0 0 0 3Q0 5.8 2.6 5.8Q4.3 5.8 5 4.2'],'Ø':[6,O+'M-.6 10.8L6.6 -.8'],'°':[2.6,'M1.3 0Q2.6 0 2.6 1.3Q2.6 2.6 1.3 2.6Q0 2.6 0 1.3Q0 0 1.3 0Z'],
':':[1.4,'M.7 3L.7 3.6M.7 9.2L.7 9.8'],'.':[1,'M.5 9.2L.5 9.8'],'/':[4,'M0 10.6L4 -.6'],'-':[3.5,'M0 5.2L3.5 5.2']};
// A word as one path; (x, y) is the middle of its base line, or its start. turn is in radians.
function letters(x,y,s,size,{start,turn=0,track=0}={}){
  const z=size*.074,gap=2.1+track,c=Math.cos(turn)*z,n=Math.sin(turn)*z;s=String(s);let d='',w=-gap;for(const h of s)w+=GLYPHS[h][0]+gap;
  let at=start?0:-w/2;for(const h of s){const [adv,g]=GLYPHS[h];d+=g.replace(/(-?[\d.]+) (-?[\d.]+)/g,(_,a,b)=>{a=+a+at;b-=10;return r1(x+a*c-b*n)+' '+r1(y+a*n+b*c)});at+=adv+gap}
  return d}
// A gear seen from its face: n teeth on pitch radius r.
function gear(x,y,r,n,h){const p=[];for(let i=0;i<n;i++)[[-.29,-h],[-.17,h],[.17,h],[.29,-h]].forEach(([a,o])=>{const f=(i+a)/n*2*Math.PI;p.push([x+(r+o)*Math.cos(f),y+(r+o)*Math.sin(f)])});return line(p,1)}
// The two walls of a tube along a cubic curve, its radius going from ra to rb.
function tube(b,ra,rb){const w=[[],[]];range(0,1,18,k=>{const m=1-k,at=i=>m*m*m*b[0][i]+3*m*m*k*b[1][i]+3*m*k*k*b[2][i]+k*k*k*b[3][i],
  dv=i=>m*m*(b[1][i]-b[0][i])+2*m*k*(b[2][i]-b[1][i])+k*k*(b[3][i]-b[2][i]),l=Math.hypot(dv(0),dv(1)),r=ra+(rb-ra)*k;
  w[0].push([at(0)-dv(1)/l*r,at(1)+dv(0)/l*r]);w[1].push([at(0)+dv(1)/l*r,at(1)-dv(0)/l*r])});return w}
// Section lines at 45 degrees inside a polygon; dir 1 or -1.
function hatch(poly,gap,dir=1){let d='';const c=poly.map(([x,y])=>y+dir*x);
  for(let k=Math.ceil(Math.min(...c)/gap)*gap+.01;k<Math.max(...c);k+=gap){const hit=[];
    poly.forEach(([x,y],i)=>{const [X,Y]=poly[(i+1)%poly.length],a=y+dir*x-k,b=Y+dir*X-k;if(a*b<0)hit.push([x+(X-x)*a/(a-b),y+(Y-y)*a/(a-b)])});
    hit.sort((a,b)=>a[0]-b[0]);for(let i=0;i+1<hit.length;i+=2)d+=line([hit[i],hit[i+1]])}return d}

// The horn, in its own axes: s from the throat along the axis, r across it.
const THROAT=[880,336],LEN=275,U=[-.8241,-.5665],V=[.5665,-.8241],P=(s,r)=>[THROAT[0]+s*U[0]+r*V[0],THROAT[1]+s*U[1]+r*V[1]];
const lobe=f=>Math.abs(Math.sin(5*f)),deg=Math.PI/180;
const along=q=>LEN*(q-.06*q**10),radius=q=>8+26*q+106*q**5;
const horn=(q,f)=>[along(q)+13*lobe(f)**.8*q**12,radius(q)*(1+.057*lobe(f)*q**3-.03*(1-lobe(f))*q**6)];
const side=(q,f)=>{const [a,r]=horn(q,f*deg);return P(a,r*Math.cos(f*deg))};
// The outermost point of the petals as the elevation shows them, and as the view from the front does.
const [TA,TR]=horn(1,18*deg),TIP=[TA,TR*Math.cos(18*deg)];

THEMES.push({
id:'blueprint',
scene(g){
  el('rect',{x:-600,y:-900,width:1800,height:2400,fill:GROUND},g);
  // Drafting paper: 10 and 50 unit squares, quieter behind the words.
  const grid=(x0,x1,step,k)=>{let d='';for(let x=Math.ceil(x0/step)*step;x<x1;x+=step)if(step==50||x%50)d+=`M${x} -900V1500`;for(let y=-900;y<=1500;y+=step)if(step==50||y%50)d+=`M${x0} ${y}H${x1}`;el('path',{d,fill:'none',stroke:tint(k),'stroke-width':step==50?.7:.5},g)};
  grid(-600,536,10,.06);grid(-600,536,50,.11);grid(548,1200,10,.13);grid(548,1200,50,.23);
  // The sheet's edge, with its zones; left of it is the margin.
  el('path',{d:'M536 -900V1500',stroke:tint(.7),'stroke-width':.8},g);el('path',{d:'M548 -900V1500',stroke:WHITE,'stroke-width':1.8},g);
  let ticks='',zones='';[...'ABCDEFGHJKLMNPQR'].forEach((c,i)=>{const y=-900+150*i;if(i)ticks+=`M536 ${y}H548`;zones+=letters(542,y+78.5,c,9)});
  el('path',{d:ticks,stroke:PALE,'stroke-width':.8},g);el('path',{d:zones,fill:'none',stroke:PALE,'stroke-width':.8,'stroke-linecap':'round','stroke-linejoin':'round'},g);

  const under=el('g',{fill:'none',stroke:PALE,'stroke-width':.6},g),fills=el('g',{},g),ink=el('g',{fill:'none','stroke-linejoin':'round'},g);
  // The work, in the order it is drawn. Each stage has its own stretch of the song; from the eighth on they are for the sheet's far parts, beside the others.
  const STAGES=[[0,.09],[.09,.44],[.44,.74],[.74,.84],[.84,.925],[.925,.978],[.98,.994],[.03,.46],[.44,.94],[.05,.62],[.6,.9],[.14,.95],[.03,.8],[.24,.97]],work=STAGES.map(()=>[]);
  // Pen strokes: every part of d that begins with M is one.
  function pen(st,d,w=1,color=WHITE,fill){
    const f=fill&&el('path',{d,fill,visibility:'hidden'},ink);
    d.split(/(?=M)/).forEach((s,i)=>{const e=el('path',{d:s,stroke:color,'stroke-width':w,pathLength:1,'stroke-dasharray':'1 1','stroke-dashoffset':1,visibility:'hidden'},ink),len=e.getTotalLength();
      work[st].push({e,len,f:i?null:f,cost:3+Math.sqrt(len),a:e.getPointAtLength(0),b:e.getPointAtLength(len)})})}
  // Things that are there at once.
  function show(st,e,x,y,cost=4,x2=x,y2=y){e.setAttribute('visibility','hidden');work[st].push({e,whole:1,cost,a:{x,y},b:{x:x2,y:y2}});return e}
  // Many short lines, a few at a time.
  function sweep(st,d,w=.6,color=PALE,cost=11,n=4){const l=d.split(/(?=M)/),k=Math.ceil(l.length/n);
    for(let i=0;i<k;i++){const e=el('path',{d:l.slice(i*n,i*n+n).join(''),stroke:color,'stroke-width':w},ink),a=e.getPointAtLength(0),b=e.getPointAtLength(1e5);show(st,e,a.x,a.y,cost/k,b.x,b.y)}}
  const label=(st,x,y,s,size=10,{fill=WHITE,...o}={})=>show(st,el('path',{d:letters(x,y,s,size,o),stroke:fill,'stroke-width':r1(Math.max(.9,size*.085)),'stroke-linecap':'round'},ink),x,y-size/3,3);

  // 0. On the sheet before the song begins: axes and setting-out, in faint pencil.
  const A=[1073,138],K=.56,CX=744;
  const axes=line([P(-52,0),P(LEN+34,0)])+`M${CX} 376V540M560 336H930M914 326V412M776 466H830M800 438V496M${A[0]-98} ${A[1]}H${A[0]+98}M${A[0]} ${A[1]-98}V${A[1]+98}M990 315H1118`;
  let setout='M560 64H960M560 532H960M636 396V572M852 404V572M600 414H884M610 428H878M610 510H878M650 399.5H838';
  [.25,.5,.7,.85,1].forEach(q=>{const s=along(q),r=q==1?162:radius(q)+14;setout+=line([P(s,-r),P(s,r)])});
  setout+=line([P(-20,8),P(LEN+20,34)])+line([P(-20,-8),P(LEN+20,-34)])+line([P(LEN*.5,TIP[1]),P(LEN+18,TIP[1])])+line([P(LEN*.5,-TIP[1]),P(LEN+18,-TIP[1])]);
  setout+=ring(...A,TR*K)+ring(...A,34*K)+ring(...A,78*K)+ring(792,378,15)+ring(800,466,31)+ring(764,454,17)+'M1000 260H1122M1000 370H1122M1040 246V384M1084 246V384';
  el('path',{d:setout,stroke:tint(.42)},under);el('path',{d:axes,'stroke-dasharray':'14 3 3 3','stroke-width':.8,stroke:tint(.6)},under);
  el('path',{d:box(966,440,1180,586),stroke:tint(.6)},under);
  // The song's first strokes go over the axes.
  const dash={'stroke-dasharray':'14 3 3 3',stroke:PALE,'stroke-width':.9};
  axes.split(/(?=M)/).slice(0,6).forEach(d=>{const m=d.match(/[\d.]+/g).map(Number);show(0,el('path',{d,...dash},ink),m[0],m[1],5)});
  pen(0,line([P(LEN,-150),P(LEN,150)])+'M604 532H884M620 414H870',.7,PALE);

  // 1. Outlines, from the horn down.
  const edge=(f,a=0,b=1)=>line(range(a,b,30,q=>side(q,f)));
  pen(1,edge(0),1.9);pen(1,edge(180),1.9);
  pen(1,line(range(0,180,150,f=>side(1,f))),1.9);
  pen(1,line(range(180,0,150,f=>{const [a,r]=horn(.985,f*deg);return P(a,r*Math.cos(f*deg))})),.8);
  [72,108,36,144].forEach(f=>pen(1,edge(f,.033),1.1));
  pen(1,line([P(-3,11),P(9,11),P(9,-11),P(-3,-11)],1),1.4);
  const bend=tube([[880,336],[902,351],[914,352],[914,372]],8,9);
  pen(1,line(bend[0])+line(bend[1]),1.9);
  pen(1,box(901,372,927,377)+box(904,377,924,392)+box(901,392,927,396),1.5);
  const arm=tube([[904,385],[868,385],[846,374],[807,378]],5.5,3.6);
  pen(1,line(arm[0])+line(arm[1]),1.7);
  pen(1,ring(792,378,15),1.9);
  pen(1,'M922 396C922 440 892 460 858 464M906 396C906 420 890 432 858 434',1.7);pen(1,box(852,430,858,470),1.4);
  pen(1,box(662,397,826,399.6),1.1);pen(1,'M665 399.6H823V404Q823 408 819 408H669Q665 408 665 404ZM732 408V414M756 408V414',1.7);
  pen(1,'M741.5 397V390Q744 386.5 746.500 390V397',1.3);
  pen(1,'M622 414H866V420C866 424 852 422 852 428H636C636 422 622 424 622 420Z',1.9);
  pen(1,'M636 428V510M852 428V510',1.9);
  pen(1,'M636 510H852C852 517 868 514 868 520V526H620V520C620 514 636 517 636 510Z',1.9);
  pen(1,'M626 526V532H652V526M836 526V532H862V526',1.6);
  const petals=f=>{const [,r]=horn(1,f*deg);return[A[0]+r*K*Math.sin(f*deg),A[1]-r*K*Math.cos(f*deg)]};
  pen(1,line(range(0,360,300,petals),1),1.8);
  pen(1,ring(...A,34*K)+ring(...A,9*K),1.2);
  pen(1,'M1040 260H1052V370H1040V326H1006V304H1040Z',1.7);pen(1,'M1052 260H1086V274H1052ZM1052 356H1086V370H1052Z',1.7);

  // 2. Details: motor behind the broken-out side, ribs of the horn, sound box.
  const BREAK='M688 414C680 421 686 426 678 432C668 440 676 452 668 462C661 472 672 482 667 492C664 500 670 505 665 510';
  pen(2,BREAK,1.1);
  pen(2,'M690 424H842V506H667',1.2);
  pen(2,box(692,428,838,432)+box(692,498,838,501),1.1);pen(2,'M696 432V498M701 432V498M830 432V498M835 432V498',.8);
  pen(2,gear(800,466,31,40,1.8),1,WHITE,GROUND);
  pen(2,ring(800,466,26.500),1.3);
  pen(2,line(range(0,1,220,k=>{const r=24.5-18*k**.8,f=k*7*2*Math.PI;return[800+r*Math.cos(f),466+r*Math.sin(f)]})),.8,PALE);
  pen(2,box(741.5,414,746.5,498),1.1,WHITE,GROUND);
  pen(2,gear(764,454,17,26,1.6),1,WHITE,GROUND);pen(2,ring(764,454,12.500)+ring(764,454,2.200),.8);
  sweep(2,range(0,5,5,i=>{const a=i*Math.PI/2.5;return line([[764+4*Math.cos(a),454+4*Math.sin(a)],[764+12*Math.cos(a),454+12*Math.sin(a)]])}).join(''),1.2,WHITE,5);
  pen(2,gear(764,454,7,11,1.4),.8);
  pen(2,box(738,443,749,465),1,WHITE,GROUND);sweep(2,range(0,5,5,i=>`M738 ${447.500+i*3.4}L749 ${443.500+i*3.4}`).join(''),.8,WHITE,5);
  pen(2,box(727,478,761,486),1,WHITE,GROUND);sweep(2,range(0,14,14,i=>`M${729+i*2.200} 478V486`).join(''),.6,PALE,5);
  // The governor: three weights on bowed springs.
  pen(2,'M674 480.500H766V483.500H674Z',.9,WHITE,GROUND);
  pen(2,box(735,477,752,487),1,WHITE,GROUND);sweep(2,range(0,4,4,i=>`M${735.500+i*3.300} 487L${738.500+i*3.300} 477`).join(''),.7,WHITE,5);
  pen(2,box(684,470,688,494)+box(688,477,693,487)+box(723,477,729,487),1.1,WHITE,GROUND);
  pen(2,'M693 479C701 465 715 465 723 479M693 485C701 499 715 499 723 485M693 482H723',1);
  pen(2,ring(708,468.500,5)+ring(708,482,5)+ring(708,495.500,5),1.1,WHITE,GROUND);
  pen(2,'M681 498V475H677V498M763 498V475H767V498M694 432V452L686 462V470',.9);
  // Crank over the case.
  pen(2,'M803 459C826 462 846 474 866 481C876 484.500 886 484 894 488A9 9 0 0 1 887 504C880 500 870 493 860 490C842 484 822 478 797 473A7.500 7.500 0 0 1 803 459Z',1.7,WHITE,GROUND);
  pen(2,ring(890,496,5)+ring(800,466,4),1);pen(2,box(797.700,463.700,802.300,468.300),.8);
  // The case's uncut end, bracket and arm.
  pen(2,'M640 428V510M648 428V510M673 436H654V502H664M668 441H659V497H665',.8,PALE);
  pen(2,'M914 402C913 428 890 444 866 448',.8,PALE);pen(2,ring(872,443,5)+ring(896,430,3),.9);
  pen(2,ring(855,436,1.300)+ring(855,464,1.300)+ring(908,384.500,1.500)+ring(920,384.500,1.500),.7);
  pen(2,ring(792,378,12)+ring(792,378,3),.9);pen(2,'M789.500 392.500L786.500 397M792 381L790 392H793.500',1);
  // Ribs, and shade lines beside each seam.
  [18,54,90,126,162].forEach(f=>pen(2,edge(f,.3,.985),.7,PALE));
  pen(2,line(range(0,180,40,f=>{const [a,r]=horn(.13,f*deg);return P(a,r*Math.cos(f*deg))}))+line(range(0,180,40,f=>{const [a,r]=horn(.17,f*deg);return P(a,r*Math.cos(f*deg))})),.8,PALE);
  // View A and detail B.
  const ray=(f,a,b)=>line(range(a,b,16,q=>{const [,r]=horn(q,f*deg);return[A[0]+r*K*Math.sin(f*deg),A[1]-r*K*Math.cos(f*deg)]}));
  pen(2,range(0,9,9,i=>ray(36*i,.55,1)).join(''),1);
  pen(2,line(range(0,360,300,f=>{const [,r]=horn(.95,f*deg);return[A[0]+r*K*Math.sin(f*deg),A[1]-r*K*Math.cos(f*deg)]}),1),.7,PALE);
  pen(2,'M1006 309H1052M1006 321H1052',.9);pen(2,'M1069 274V356M1071 274V356',.9);
  pen(2,ring(1065.500,277,3)+ring(1074.500,277,3)+ring(1065.500,353,3)+ring(1074.500,353,3),.9);
  pen(2,'M1062 311.500H1096C1101 311.500 1103 315 1102.500 320L1099 380V394H1091V380L1096 318H1062Z',1.4,WHITE,GROUND);
  pen(2,'M1093.500 394L1095 411L1096.500 394M1086 363H1092M1099 387H1104V391H1099',1);pen(2,ring(1095,363,3),1);

  // 3. Section lines and shading.
  const wood=[[[688,414],[866,414],[866,420],[852,424],[682,424]],[[842,424],[852,424],[852,510],[842,510]],[[667,506],[842,506],[842,510],[852,510],[856,516],[666,516]]];
  wood.forEach((p,i)=>sweep(3,hatch(p,3.6,i==1?-1:1),.7,WHITE,i?9:14));
  let shade='';[0,36,72,108,144].forEach(f=>[3,6.5,10.5].forEach((d,i)=>shade+=edge(f+d,.5+.13*i,.975)));
  [168,171,174,177].forEach((f,i)=>shade+=edge(f,.1+.05*i,.55+.04*i));
  sweep(3,shade,.6,PALE,34,1);
  sweep(3,line(range(0,1,18,k=>[arm[0][Math.round(k*18)][0],arm[0][Math.round(k*18)][1]-2]))+line(bend[0].map(([x,y],i)=>[x-3.5*(bend[0][i][0]-bend[1][i][0])/17,y-3.5*(bend[0][i][1]-bend[1][i][1])/17])),.6,PALE,8);
  sweep(3,range(0,26,26,i=>`M${668+i*5.900} 401.500V406`).join(''),.6,PALE,10);
  let rays='';for(let i=0;i<10;i++)[2.5,5.5,9].forEach((d,j)=>rays+=ray(36*i+d,.72+.06*j,.95));sweep(3,rays,.6,PALE,16,3);
  sweep(3,hatch([[1040,260],[1052,260],[1052,309],[1006,309],[1006,304],[1040,304]],4)+hatch([[1040,370],[1052,370],[1052,321],[1006,321],[1006,326],[1040,326]],4),.7,WHITE,12);
  sweep(3,hatch([[1052,260],[1086,260],[1086,274],[1052,274]],4,-1)+hatch([[1052,356],[1086,356],[1086,370],[1052,370]],4,-1),.7,WHITE,9);
  // A thin wash over what is not cut.
  const wash=d=>show(3,el('path',{d,fill:WHITE,'fill-opacity':.07},fills),...d.match(/[\d.]+/g).slice(0,2).map(Number),6);
  wash(line([...range(0,1,30,q=>side(q,0)),...range(0,180,150,f=>side(1,f)),...range(1,0,30,q=>side(q,180))],1));
  wash(box(636,428,667,510));wash(line(range(0,360,300,petals),1));

  // 4. Dimensions.
  function dim(x1,y1,x2,y2,s,k=.5,st=4,color=WHITE){const l=Math.hypot(x2-x1,y2-y1),a=(x2-x1)/l,b=(y2-y1)/l,head=(x,y,k)=>line([[x,y],[x+k*9*a-1.7*b,y+k*9*b+1.7*a],[x+k*9*a+1.7*b,y+k*9*b-1.7*a]],1);
    pen(st,line([[x1,y1],[x2,y2]]),.8,color);show(st,el('path',{d:head(x1,y1,1)+head(x2,y2,-1),fill:color},ink),x2,y2,2);
    const x=r1(x1+(x2-x1)*k+b*5),y=r1(y1+(y2-y1)*k-a*5);label(st,x,y,s,12,{turn:Math.atan2(b,a),fill:color})}
  const ext=(...p)=>pen(4,line(p),.6,PALE),D=TIP[0]+20;
  ext(P(TIP[0]+4,-TIP[1]),P(D+4,-TIP[1]));ext(P(TIP[0]+4,TIP[1]),P(D+4,TIP[1]));dim(...P(D,-TIP[1]),...P(D,TIP[1]),'Ø 560',.32);
  ext([616,414],[584,414]);ext([616,532],[584,532]);dim(590,532,590,414,'224');
  ext([636,536],[636,570]);ext([852,536],[852,570]);dim(636,564,852,564,'410');
  ext([746,64],[954,64]);ext([868,532],[954,532]);dim(947,532,947,64,'890');
  pen(4,line(range(0,34.5,20,a=>[THROAT[0]-158*Math.cos(a*deg),THROAT[1]-158*Math.sin(a*deg)])),.8);label(4,712,322,'35°',12);
  ext([1090,260],[1134,260]);ext([1090,370],[1134,370]);dim(1128,370,1128,260,'Ø 58');

  // 5. Letters, numbers, title block.
  const call=(n,x,y,tx,ty)=>{const l=Math.hypot(tx-x,ty-y),k=9/l;pen(5,line([[x+(tx-x)*k,y+(ty-y)*k],[tx,ty]]),.8,YELLOW);show(5,el('circle',{cx:tx,cy:ty,r:1.800,fill:YELLOW},ink),tx,ty,1);
    pen(5,ring(x,y,9),1.1,YELLOW,GROUND);label(5,x,y+4,n,11,{fill:YELLOW})};
  const parts=['HORN','ELBOW','TONEARM','SOUND BOX','TURNTABLE','GOVERNOR','SPRING','CRANK'];
  [[838,178,772,226],[884,288,905,349],[846,350,852,377],[738,358,779,372],[640,372,672,403],[694,548,706,499],[812,548,806,489],[914,518,895,502]].forEach((c,i)=>call(i+1,...c));
  show(5,el('path',{d:ring(792,380,23),'stroke-dasharray':'5 3',stroke:WHITE,'stroke-width':.9},ink),815,380);label(5,816,360,'B',13);
  const a0=P(D+42,0),a1=P(D+14,0);pen(5,line([a0,a1]),1.2);show(5,el('path',{d:line([a1,P(D+24,3.5),P(D+24,-3.5)],1),fill:WHITE},ink),...a1,1);label(5,...P(D+54,-3),'A',13);
  label(5,A[0],242,'VIEW A',11);label(5,1040,411,'DETAIL B  3:1',11);
  pen(5,box(966,440,1180,586),1.8);pen(5,'M966 496H1180',1.5);pen(5,'M966 530H1180M966 558H1180',.9);pen(5,'M1112 496V530M1037 530V586M1108 530V586',.9);pen(5,'M1073 440V496M984 440V496M1091 440V496',.6,PALE);
  const left={start:1};
  parts.forEach((s,i)=>{const x=i>3?1073:966,y=451+i%4*13.500;label(5,x+9,y+.5,i+1,9.500,{fill:YELLOW});label(5,x+23,y+.5,s,9.500,left)});
  label(5,975,519,'GRAMOPHONE',18,{...left,track:.9});
  // First-angle projection sign.
  pen(5,'M1122 508.500V517.500L1142 521V505ZM1118 513H1174',1);pen(5,ring(1160,513,8)+ring(1160,513,4.500),1);
  [['SCALE','1:4'],['SHEET','1 / 1'],['REVISION','C']].forEach(([a,b],i)=>{const x=[971,1042,1113][i];label(5,x,539,a,8,{...left,fill:PALE});label(5,x,553,b,12.500,left)});
  ['DRAWN','CHECKED','DRAWING'].forEach((a,i)=>label(5,[971,1042,1113][i],567,a,8,{...left,fill:PALE}));label(5,1113,581,'NO. 78',12.500,left);
  pen(5,'M973 580C979 570 983 569 981 576S984 582 989 575S992 581 997 576S1003 580 1008 575S1016 580 1028 573',1.2);
  // 6. Checked.
  pen(6,'M1058 574L1066 582L1090 561',2.6,YELLOW);

  // 7 to 13. The rest of the sheet, for tall windows.
  let F=7;const Q=tint(.86),far=(d,w=1)=>pen(F,d,w,Q),note=(x,y,s,size=11,o)=>label(F,x,y,s,size,{fill:Q,...o}),chain=d=>el('path',{d,stroke:tint(.5),'stroke-dasharray':'14 3 3 3','stroke-width':.8},under),pencil=d=>el('path',{d,stroke:tint(.36)},under);
  const measure=(x1,y1,x2,y2,s)=>dim(x1,y1,x2,y2,s,.5,F,Q),tie=(...p)=>pen(F,line(p),.6,tint(.6));
  // The record's groove, cut across, with the needle in it.
  const land=[[590,-100]];for(let i=0;i<11;i++){const x=609+i*48;land.push([x,-100],[x+11,-81],[x+17,-81],[x+28,-100])}land.push([1160,-100]);
  pencil('M590 -100H1160M590 -81H1160M590 -62H1160');chain('M863 -150V-56');
  far(line(land),1.4);far('M590 -100V-88L586 -80L594 -76L590 -70V-62H1160V-70L1156 -76L1164 -80L1160 -88V-100');
  sweep(F,hatch([...land,[1160,-62],[590,-62]],9),.6,tint(.6),24,6);
  far('M850 -150V-124L859 -86Q863 -80 867 -86L876 -124V-150',1.4);note(596,-124,'SECTION C-C',11,{start:1});note(690,-124,'50:1',11,{start:1});
  tie([1054,-104],[1054,-128]);tie([1102,-104],[1102,-128]);measure(1054,-122,1102,-122,'0.25');
  // Scale, and the needle.
  F++;const mm=.5268;chain('M916 706H1174');pencil(`M600 700H${r1(600+500*mm)}M600 707H${r1(600+500*mm)}`);
  far(box(600,700,r1(600+500*mm),707));sweep(F,[0,2,4].map(i=>`M${r1(600+i*100*mm)} 703.5h${r1(100*mm)}`).join(''),5,Q,6,1);
  for(let i=0;i<6;i++){const x=r1(600+i*100*mm);far(`M${x} 695V700`,.8);note(x,690,String(i*100),9)}note(r1(600+250*mm),726,'MM   SCALE 1:4',10);
  far('M928 698H1090L1158 706L1090 714H928L924 710V702Z',1.4);far('M1090 698V714',.8);sweep(F,'M936 702H1086M936 704.5H1078M1096 702.5L1130 705M1096 704.5L1116 705.5',.6,tint(.6),5,1);
  tie([924,718],[924,736]);tie([1158,711],[1158,736]);measure(924,731,1158,731,'16');note(1000,686,'NEEDLE 10:1',11);
  // Turntable and record from above.
  F++;const T=[760,-375];chain('M566 -375H1040M760 -572V-178');pencil(ring(...T,165)+ring(...T,56)+box(578,-557,942,-193)+line([T,[T[0]+117,T[1]-117]])+line([T,[T[0]-117,T[1]+117]]));
  far(box(578,-557,942,-193),1.4);far(box(586,-549,934,-201),.7);far(ring(...T,168),.8);far(ring(...T,162),1.4);
  far(ring(...T,56),1.2);far(ring(...T,4),1.2);[152,143,133,124,112,99,86,73].forEach(r=>pen(F,ring(...T,r),.6,tint(.5)));far(ring(...T,50)+ring(...T,22),.7);
  sweep(F,range(0,59,59,i=>{const a=i*6*deg;return line([[T[0]+34*Math.cos(a),T[1]+34*Math.sin(a)],[T[0]+42*Math.cos(a),T[1]+42*Math.sin(a)]])}).join(''),.6,tint(.6),10,6);
  const plan=tube([[1000,-375],[950,-352],[900,-352],[856,-318]],6,4);far(line([...plan[0],...plan[1].reverse()],1),1.4);far(ring(1000,-375,17)+ring(1000,-375,8),1.2);
  far(line([[838,-330],[868,-296],[861,-290],[831,-324]],1),1.4);note(658,-176,'TURNTABLE  1:2',11);
  // The spindle: half widths along its height.
  F++;const SX=1112,turned=[[-556,2],[-552,5],[-512,5],[-512,17],[-500,17],[-500,9],[-400,9],[-396,12],[-326,12],[-322,9],[-248,9],[-248,6],[-218,6],[-208,0]];
  chain(`M${SX} -572V-196`);pencil(box(SX-17,-556,SX+17,-208));
  far(line([...turned.map(([y,w])=>[SX+w,y]),...turned.slice(0,-1).reverse().map(([y,w])=>[SX-w,y])],1),1.4);far(turned.slice(1,-1).filter((p,i)=>i%2==0).map(([y,w])=>`M${SX-w} ${y}H${SX+w}`).join(''),.7);
  sweep(F,range(0,9,9,i=>`M${SX-12} ${-390+i*7}L${SX+12} ${-396+i*7}`).join(''),.9,Q,6,2);
  tie([SX+8,-556],[SX+48,-556]);tie([SX+4,-208],[SX+48,-208]);measure(SX+42,-208,SX+42,-556,'132');note(SX-12,-176,'SPINDLE 2:1');
  // The train of wheels, a tooth to each unit of radius.
  F++;const W1=[672,962],W2=[778,912.6],W3=[851.6,955.1],turn=(c,r)=>gear(...c,r,r,2);
  chain('M562 962H784M672 850V1074M778 830V996M690 912.6H862M851.6 894V1018M790 955.1H930M908 846V1064');pencil(ring(...W1,95)+ring(...W2,68)+ring(...W3,48)+ring(...W2,22)+ring(...W3,17));
  far(turn(W1,95),1.2);far(ring(...W1,84)+ring(...W1,20)+ring(...W1,6));
  for(let i=0;i<5;i++){const a=(i*72+18)*deg,at=(r,o)=>[W1[0]+r*Math.cos(a+o),W1[1]+r*Math.sin(a+o)];far(line([at(20,-.22),at(84,-.07)])+line([at(20,.22),at(84,.07)]),.8)}
  far(turn(W2,68),1.2);far(turn(W2,22),1.2);far(ring(...W2,5));far(turn(W3,48),1.2);far(turn(W3,17),1.2);far(ring(...W3,5));
  far(box(900,926,916,984),1.2);sweep(F,range(0,8,8,i=>`M900 ${934+i*6}L916 ${928+i*6}`).join(''),.9,Q,5,2);far('M905 926V852H911V926M905 984V1058H911V984');far(box(898,1006,918,1012)+box(898,1042,918,1048)+ring(890,1027,6)+ring(926,1027,6));far('M899 1012Q884 1018 884 1027Q884 1036 899 1042M917 1012Q932 1018 932 1027Q932 1036 917 1042',.8);
  [[1,W1,[618,846]],[2,W2,[742,820]],[3,W3,[856,868]]].forEach(([n,c,[x,y]])=>{const l=Math.hypot(c[0]-x,c[1]-y);tie([x+(c[0]-x)*9/l,y+(c[1]-y)*9/l],c);far(ring(x,y,9),.9);note(x,y+4,String(n),11)});
  note(672,1092,'GEAR TRAIN 2:1');
  far(box(976,872,1172,1014),1.2);far('M976 892H1172M1034 872V1014M1104 872V1014M976 922.500H1172M976 953H1172M976 983.500H1172',.7);
  ['AXIS','TEETH','RPM'].forEach((h,i)=>note([1005,1069,1138][i],886,h,9.5));[['1','95','18'],['2','22 / 68','78'],['3','17 / 48','312'],['4','WORM','-']].forEach((row,j)=>row.forEach((v,i)=>note([1005,1069,1138][i],911.5+j*30.5,v,11)));
  // One of the horn's ten petals, laid flat.
  F++;const flat=q=>[596+546*along(q)/along(1),radius(q)*.6],PY=-745,rim=range(-90,90,24,a=>[1142+20*Math.cos(a*deg),PY+84*Math.sin(a*deg)]);
  chain(`M574 ${PY}H1182`);pencil(`M596 ${PY-84}H1172M596 ${PY+84}H1172M1142 ${PY-100}V${PY+100}`);
  far(line([...range(0,1,40,q=>{const [x,w]=flat(q);return[x,PY-w]}),...rim,...range(1,0,40,q=>{const [x,w]=flat(q);return[x,PY+w]})],1),1.4);
  far(line([...range(0,1,40,q=>{const [x,w]=flat(q);return[x,PY-w-5]})])+line([...range(0,1,40,q=>{const [x,w]=flat(q);return[x,PY+w+5]})]),.7);
  [.15,.3,.45,.6,.75,.9].forEach((q,i)=>{const [x,w]=flat(q);tie([x,PY-w-5],[x,PY+w+5]);note(r1(x+8),PY-4,String(Math.round(radius(q)*1.3)),9)});
  tie([596,PY+12],[596,PY+112]);tie([1142,PY+92],[1142,PY+112]);measure(596,PY+106,1142,PY+106,'520');note(596,PY-62,'PETAL LAID FLAT',12,{start:1});note(596,PY-44,'10 OFF   BRASS 0.5',10,{start:1});
  // How the horn opens.
  F++;const GX=606,GY=1440,flare=q=>[GX+540*q,GY-22-radius(q)*1.35];pencil(range(1,5,4,i=>`M${GX+108*i} 1200V${GY}M${GX} ${GY-40*i}H${GX+540}`).join(''));
  far(`M${GX} 1196V${GY}H1164`,1.4);show(F,el('path',{d:`M${GX} 1188l-3 10h6zM1172 ${GY}l-10 -3v6z`,fill:Q},ink),GX,1190,2);
  far(line(range(0,1,60,flare)),1.6);[0,.2,.4,.6,.8,1].forEach((q,i)=>{const [x,y]=flare(q);tie([x,GY],[x,y+3]);far(ring(r1(x),r1(y),3));note(x,GY+16,String(i*104),9)});
  note(626,1216,'FLARE OF THE HORN',12,{start:1});note(626,1234,'RADIUS OVER LENGTH IN MM',10,{start:1});

  // Share each stage's time out by the length of the work.
  const all=[],beside=[];work.forEach((w,i)=>{const [a,b]=STAGES[i],sum=w.reduce((s,o)=>s+o.cost,0);let c=a;w.forEach(o=>{o.t0=c;c+=(b-a)*o.cost/sum;o.t1=c;o.p=-1;(i>6?beside:all).push(o)})});
  // The cross-hair at the pen.
  const cross=el('g',{stroke:YELLOW,'stroke-width':.9,fill:'none'},g);el('path',{d:'M-30 0H-7M7 0H30M0 -30V-7M0 7V30'},cross);el('circle',{r:4,'stroke-width':.8},cross);el('circle',{r:1,fill:YELLOW,stroke:'none'},cross);
  function put(o,p){if(p==o.p)return;o.p=p;
    if(o.whole)return o.e.setAttribute('visibility',p>=.5?'visible':'hidden');
    o.e.setAttribute('visibility',p?'visible':'hidden');
    if(p==1)o.e.removeAttribute('stroke-dasharray');else{o.e.setAttribute('stroke-dasharray','1 1');o.e.setAttribute('stroke-dashoffset',1-p)}
    if(o.f)o.f.setAttribute('visibility',p>=.6?'visible':'hidden')}
  return t=>{let now=0;
    // A fifth of each stroke's time goes to moving the pen there.
    all.forEach((o,i)=>{const x=part(t,o.t0,o.t1);if(x>0)now=i;put(o,part(x,.2,1))});
    beside.forEach(o=>put(o,part(t,o.t0,o.t1)));
    const o=all[now],x=part(t,o.t0,o.t1),from=now?all[now-1].b:o.a,m=part(x,0,.2),k=m*m*(3-2*m),p=o.p;
    const at=m<1?{x:from.x+(o.a.x-from.x)*k,y:from.y+(o.a.y-from.y)*k}:o.len?o.e.getPointAtLength(o.len*p):{x:o.a.x+(o.b.x-o.a.x)*p,y:o.a.y+(o.b.y-o.a.y)*p};
    cross.setAttribute('transform',`translate(${r1(at.x)} ${r1(at.y)})`);cross.setAttribute('visibility',t<1?'visible':'hidden')}
},

// A drawing's edge: a rule with the marks of a scale, counted from both ends.
panel(g){
  let d='M1300 4H4V84H1300M1300 4H2596V84H1300';for(let i=1;i<128;i++)for(const x of[4+i*10,2596-i*10])d+=`M${x} 4v${i%10?i%5?2:3.500:5.500}`;
  el('path',{d,fill:'none',stroke:'#3f6286','stroke-width':.9},g);
},

// The progress line is a dimension line; its arrow stands at the place in the song.
bar(g,w){
  let d='';for(let i=1;i<20;i++)d+=`M${w*i/20} 0V${i%5?-4:-7}`;
  el('path',{d:`M0 0H${w}M0 -9V7M${w} -9V7`+d,stroke:'#82a4c3',fill:'none'},g);
  el('path',{d:`M${w} 0l-9 -2.500v5z`,fill:PALE},g);
  const done=el('path',{stroke:YELLOW,'stroke-width':3},g),tip=el('path',{d:'M0 0l-10 -4.500v9zM-.6 -9H.6V7H-.6Z',fill:YELLOW},g);
  return t=>{const x=Math.round(w*t*2)/2;done.setAttribute('d',`M0 0H${Math.max(0,x-6)}`);tip.setAttribute('transform',`translate(${x} 0) scale(${Math.min(1,x/10)} 1)`)}
}
})})()
