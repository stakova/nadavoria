"""Draws the logo concepts as filled outlines (no strokes): python build.py"""
from math import cos, sin, radians, sqrt, atan2, hypot
f=lambda v:f'{v:.2f}'.rstrip('0').rstrip('.')
P=lambda x,y:f'{f(x)} {f(y)}'

def outline(segs,w,ox=0,oy=0,k=1):
    """Round-capped outline of tangent segments: ('L',x0,y0,x1,y1) or ('A',cx,cy,r,deg0,deg1)."""
    h=w/2
    def ends(s,side):
        if s[0]=='L':
            _,a,b,c,d=s; n=hypot(c-a,d-b); nx,ny=-(d-b)/n*h*side,(c-a)/n*h*side
            return (a+nx,b+ny),(c+nx,d+ny),None
        _,cx,cy,r,a0,a1=s; cw=1 if a1>a0 else -1; R=r+h*side*-cw
        q=lambda a:(cx+R*cos(radians(a)),cy+R*sin(radians(a)))
        return q(a0),q(a1),(R,cw>0,abs(a1-a0)>180)
    t=lambda p:P(ox+p[0]*k,oy+p[1]*k)
    d=''
    for side,order in((-1,segs),(1,segs[::-1])):
        for i,s in enumerate(order):
            a,b,arc=ends(s,side)
            if side==1:a,b=b,a
            if i==0:d+=('M'+t(a)) if not d else f'A{f(h*k)} {f(h*k)} 0 0 1 {t(a)}'
            if arc:
                R,cw,big=arc
                if side==1:cw=not cw
                d+=f'A{f(R*k)} {f(R*k)} 0 {int(big)} {int(cw)} {t(b)}'
            else:d+='L'+t(b)
        last=d
    a,_,_=ends(segs[0],-1)
    return f'<path d="{d}A{f(h*k)} {f(h*k)} 0 0 1 {t(a)}Z"/>'

def ring(cx,cy,r,w):
    c=lambda R,s:f'M{P(cx+R,cy)}A{f(R)} {f(R)} 0 1 {s} {P(cx-R,cy)}A{f(R)} {f(R)} 0 1 {s} {P(cx+R,cy)}Z'
    return f'<path d="{c(r+w/2,1)}{c(r-w/2,0)}"/>'

def note_n(x,top,span,foot,w,rx,ry,hy,ox=0,oy=0,k=1):
    """A note whose flag comes round as the arch of an n. x = stem centre, top/foot = outline top and bottom."""
    h=w/2; R=span/2+h; r=span/2-h; ys=top+R; th=radians(-20)
    ex=sqrt((rx*cos(th))**2+(ry*sin(th))**2); cx=x+h-ex
    ye=hy+(rx*rx-ry*ry)*sin(th)*cos(th)/ex           # the head's rightmost point, on the stem's edge
    q=lambda a:(cx+rx*cos(a)*cos(th)-ry*sin(a)*sin(th),hy+rx*cos(a)*sin(th)+ry*sin(a)*cos(th))
    a=next(radians(-v) for v in range(60,170) if x-h-q(radians(-v))[0]>=.42*w); j=q(a); tx,ty=-rx*sin(a)*cos(th)-ry*cos(a)*sin(th),-rx*sin(a)*sin(th)+ry*cos(a)*cos(th)
    n=hypot(tx,ty); L=(x-h)-j[0]                      # fillet from the head up into the stem
    T=lambda X,Y:P(ox+X*k,oy+Y*k); S=lambda v:f(v*k)
    fy=j[1]-L*.75
    return (f'<path d="M{T(x-h,ys)}A{S(R)} {S(R)} 0 0 1 {T(x+span+h,ys)}V{f(oy+(foot-h)*k)}A{S(h)} {S(h)} 0 0 1 {T(x+span-h,foot-h)}'
      f'V{f(oy+ys*k)}A{S(r)} {S(r)} 0 0 0 {T(x+h,ys)}V{f(oy+ye*k)}'
      f'A{S(rx)} {S(ry)} -20 1 1 {T(*j)}C{T(j[0]+tx/n*L*.6,j[1]+ty/n*L*.6)} {T(x-h,fy+L*.55)} {T(x-h,fy)}Z"/>')

W=22
def word(X,Y,k,skip_n=False):
    """'nadavoria', x-height 72 between centre lines, stem 22, before scaling by k."""
    h,r=72,36; x=0; out=[]; prev=None
    stem=lambda y0:[('L',0,h,0,y0)]
    va=radians(68); vr=16                             # soft v: two straight arms on an arc
    bx,by=34,h-vr; tx,ty=vr*sin(va),vr*cos(va); arm=(by+ty)/sin(va)*cos(va)
    gap={'ss':46,'so':38,'sv':33,'vo':27,'os':38,'rs':32}
    for c in 'nadavoria':
        w,l,rr={'n':(72,'s','s'),'a':(72,'o','s'),'d':(72,'o','s'),'v':(68,'v','v'),'o':(72,'o','o'),'r':(28,'s','r'),'i':(0,'s','s')}[c]
        if prev:x+=gap[prev+l]
        o=lambda s:outline(s,W,X+x*k,Y,k)
        if c=='n' and skip_n: pass
        elif c=='n': out+=[o(stem(0)),o([('A',r,r,r,180,360),('L',h,r,h,h)])]
        if c in'ado':out.append(ring(X+(x+r-(1.5 if c!='o' else 0))*k,Y+r*k,r*k,W*k))
        if c in'ad':out.append(outline([('L',h,h,h,0 if c=='a' else -48)],W,X+x*k,Y,k))
        if c=='v':
            out.append(o([('L',bx-tx-arm,0,bx-tx,by+ty),('A',bx,by,vr,180-22,22),('L',bx+tx,by+ty,bx+tx+arm,0)]))
        if c=='r':out+=[o(stem(0)),o([('A',r,r,r,180,258)])]
        if c=='i':out+=[o(stem(0)),f'<circle cx="{f(X+x*k)}" cy="{f(Y-37*k)}" r="{f(14.5*k)}"/>']
        x+=w;prev=rr
    return ''.join(out),X+(x+W/2)*k

def save(n,w,body):
    open(n+'.svg','w',encoding='utf-8').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {round(w)} 256" width="{round(w)}" height="256" role="img"><title>Nadavoria</title><g fill="#111">{body}</g></svg>\n')

a=note_n(116,20,102,232,38,58,46,186)
s=46
b=outline([('L',43,205,43,125),('A',85.5,125,42.5,180,360),('L',128,125,128,166),('A',170.5,166,42.5,180,0),('L',213,166,213,47)],s)
eye=lambda cx:outline([('A',cx,126,24,180,360)],20)
holes=(eye(78)+eye(178)+outline([('A',128,146,27,160,20)],20)).replace('<path d="','').replace('"/>','')
c=f'<path fill-rule="evenodd" transform="rotate(-16 128 128)" d="M14 128A114 98 0 1 1 242 128A114 98 0 1 1 14 128Z{holes}"/>'
if __name__=='__main__':
    save('a-note-n',256,a);save('b-lift',256,b);save('c-bliss',256,c)
    k=1.35
    t,e=word(80,92,k,True); save('a-note-n-lockup',e+16,note_n(0,-36,72,83,W,33,26.5,57,80,92,k)+t)
    for n,m in(('b-lift',b),('c-bliss',c)):
        t,e=word(312,92,k); save(n+'-lockup',e+16,m+t)
