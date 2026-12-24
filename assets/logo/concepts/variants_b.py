"""Variants of concept B, one line that lifts: python variants_b.py"""
from math import cos, sin, radians, hypot
from build import f, P, outline, word, save

def centre(segs):
    """Points along ('L',x0,y0,x1,y1), ('A',cx,cy,r,deg0,deg1) and ('C',x0,y0,...,x3,y3) segments."""
    pts=[]
    for s in segs:
        for i in range(1 if pts else 0,41):
            t=i/40; u=1-t
            if s[0]=='L':p=(s[1]*u+s[3]*t,s[2]*u+s[4]*t)
            elif s[0]=='A':a=radians(s[4]*u+s[5]*t);p=(s[1]+s[3]*cos(a),s[2]+s[3]*sin(a))
            else:p=tuple(u**3*s[1+k]+3*u*u*t*s[3+k]+3*u*t*t*s[5+k]+t**3*s[7+k] for k in(0,1))
            pts.append(p)
    return pts

def swell(segs,w0,w1,ease=1,n=22,box=216):
    """The line as one filled shape whose width goes from w0 to w1, fitted into 256 x 256."""
    p=centre(segs); acc=[0]
    for a,b in zip(p,p[1:]):acc.append(acc[-1]+hypot(b[0]-a[0],b[1]-a[1]))
    def at(d):
        i=next((i for i in range(1,len(acc)) if acc[i]>=d),len(acc)-1)
        t=(d-acc[i-1])/((acc[i]-acc[i-1])or 1); return tuple(p[i-1][k]+(p[i][k]-p[i-1][k])*t for k in(0,1))
    T=acc[-1]; L=[];R=[]
    for i in range(n+1):
        d=T*i/n; x,y=at(d); a,b=at(max(0,d-1.5)),at(min(T,d+1.5)); m=hypot(b[0]-a[0],b[1]-a[1])
        nx,ny=(b[1]-a[1])/m,-(b[0]-a[0])/m; h=(w0+(w1-w0)*(i/n)**ease)/2
        L.append((x+nx*h,y+ny*h));R.append((x-nx*h,y-ny*h))
    xs=[q[0] for q in L+R]+[p[0][0]-w0/2,p[-1][0]+w1/2]; ys=[q[1] for q in L+R]+[p[0][1]+w0/2,p[-1][1]-w1/2]
    k=box/max(max(xs)-min(xs),max(ys)-min(ys)); ox=128-k*(max(xs)+min(xs))/2; oy=128-k*(max(ys)+min(ys))/2
    z=lambda q:P(ox+q[0]*k,oy+q[1]*k)
    def curve(q):
        o=''
        for i in range(len(q)-1):
            a,b,c,d=q[max(i-1,0)],q[i],q[i+1],q[min(i+2,len(q)-1)]
            o+=f'C{z((b[0]+(c[0]-a[0])/6,b[1]+(c[1]-a[1])/6))} {z((c[0]-(d[0]-b[0])/6,c[1]-(d[1]-b[1])/6))} {z(c)}'
        return o
    R=R[::-1]; r1,r0=f(w1/2*k),f(w0/2*k)
    return f'<path d="M{z(L[0])}{curve(L)}A{r1} {r1} 0 0 1 {z(R[0])}{curve(R)}A{r0} {r0} 0 0 1 {z(L[0])}Z"/>'

def note_lift(w=33):
    """The lifting line starting from a note head at the lower left."""
    h=w/2; x=91; g=66; rx,ry,hy=47,38,190; th=radians(-20)
    line=outline([('L',x,186,x,108),('A',x+g/2,108,g/2,180,360),('L',x+g,108,x+g,182),('A',x+g*1.5,182,g/2,180,0),('L',x+2*g,182,x+2*g,40)],w)
    ex=hypot(rx*cos(th),ry*sin(th)); cx=x+h-ex; ye=hy+(rx*rx-ry*ry)*sin(th)*cos(th)/ex
    q=lambda v:(cx+rx*cos(v)*cos(th)-ry*sin(v)*sin(th),hy+rx*cos(v)*sin(th)+ry*sin(v)*cos(th))
    v=next(radians(-d) for d in range(60,170) if x-h-q(radians(-d))[0]>=.5*w); a=q(v); b=q(v+.01)
    L=x-h-a[0]; m=(b[1]-a[1])/(b[0]-a[0]); y=a[1]-L*.9
    return line+(f'<path d="M{P(x-h,y)}L{P(x+h,y)}V{f(ye)}A{rx} {ry} -20 1 1 {P(*a)}'
      f'C{P(a[0]+L*.6,a[1]+L*.6*m)} {P(x-h,y+L*.55)} {P(x-h,y)}Z"/>')

V={
'b1-crescendo':swell([('C',30,206,30,116,34,52,76,52),('C',76,52,116,52,112,104,115,136),('C',115,136,119,186,122,226,164,226),('C',164,226,212,226,218,150,218,52)],18,58,n=48),
'b2-loop':swell([('C',28,206,28,116,32,44,76,44),('C',76,44,112,44,112,82,134,108),('C',134,108,156,134,212,148,212,200),('C',212,200,212,252,96,252,96,200),('C',96,200,96,140,224,130,224,24)],36,36,n=64),
'b3-note-lift':note_lift(),
}
if __name__=='__main__':
    for n,b in V.items():
        save(n,256,b); t,e=word(312,92,1.35); save(n+'-lockup',e+16,b+t)
