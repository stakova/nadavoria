"""Builds the Nadavoria logo files: python kit.py <folder of the logo-design skill's render_png.py>
Needs Pillow. Everything in svg/, png/ and icons/ comes from the two paths below."""
import subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from PIL import Image
HERE=Path(__file__).parent; sys.path.insert(0,str(HERE/'concepts')); sys.dont_write_bytecode=True
from build import word

PLUM,PINK='#34203C','#F0B3C4'
SYMBOL='M20.5 194C20.5 100 32 34 75 34C122 34 121 88 127 130C131.5 161.5 135 193 158 193C181 193 181 130 181 50A27.5 27.5 0 0 1 236 50C236 160 212 236 157 236C100 236 97 180 93.5 125C91.6 95 92 63 73 63C50 63 37.5 110 37.5 194A8.5 8.5 0 0 1 20.5 194Z'
SMALL='M12 194C12 96 26 24 76 24C124 24 124 84 129 126C132.8 158 137 186 157 186C178 186 180 130 180 48A32 32 0 0 1 244 48C244 164 216 240 157 240C98 240 90 184 86 128C84 100 86 72 74 72C56 72 48 118 48 194A18 18 0 0 1 12 194Z'
path=lambda d,t='':f'<path{t} d="{d}"/>'

def art():
    """name -> (width, height, body), without colour."""
    w,e=word(312,90.5,1.35); ww,we=word(35,100,1.35)
    k=.62; ws,wide=word(20+11*k,0,k); W=wide+20
    yield 'symbol',256,256,path(SYMBOL)
    yield 'symbol-small',256,256,path(SMALL)
    yield 'horizontal',e+20,256,path(SYMBOL)+w
    yield 'stacked',W,384,path(SYMBOL,f' transform="translate({W/2-128:.1f} 0)"')+f'<g transform="translate(0 305)">{ws}</g>'
    yield 'wordmark',we+20,232,ww

def svg(w,h,body): return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {round(w)} {round(h)}" width="{round(w)}" height="{round(h)}" role="img"><title>Nadavoria</title>{body}</svg>\n'
def tile(d,k): return svg(256,256,f'<rect width="256" height="256" rx="56" fill="{PLUM}"/>'+path(d,f' fill="{PINK}" transform="translate({128-128*k:.2f} {128-129*k:.2f}) scale({k})"'))

def main(tools):
    for d in('svg','png','icons'):(HERE/d).mkdir(exist_ok=True)
    def png(src,out,w,h): subprocess.run([sys.executable,str(Path(tools)/'render_png.py'),str(src),'-o',str(out),'--width',str(w),'--height',str(h)],check=True,stdout=subprocess.DEVNULL)
    jobs=[]
    for name,w,h,body in art():
        for tone,c in(('plum',PLUM),('pink',PINK),('black','#000000'),('white','#FFFFFF')):
            f=HERE/'svg'/f'nadavoria-{name}-{tone}.svg'
            f.write_text(svg(w,h,f'<g fill="{c}">{body}</g>'),encoding='utf-8',newline='\n')
            if name!='symbol-small':
                W=1024 if name=='symbol' else 1600; jobs.append((f,HERE/'png'/f'{f.stem}.png',W,round(W*round(h)/round(w))))
    with ThreadPoolExecutor(4) as pool: list(pool.map(lambda j:png(*j),jobs))
    big={}
    for n,d,k in(('app-icon',SYMBOL,.68),('app-icon-small',SMALL,.72)):
        f=HERE/'icons'/f'{n}.svg'; f.write_text(tile(d,k),encoding='utf-8',newline='\n')
        with tempfile.TemporaryDirectory() as t:
            png(f,Path(t)/'x.png',1024,1024); big[n]=Image.open(Path(t)/'x.png').convert('RGBA').copy()
    # the thin start fades below about 48 px of mark, so icons up to 64 px use the small cut
    at=lambda n:big['app-icon-small' if n<=64 else 'app-icon'].resize((n,n),Image.LANCZOS)
    at(256).save(HERE/'icons/icon.png'); at(512).save(HERE/'icons/icon-512.png')
    (HERE/'icons/icon-64.rgba').write_bytes(at(64).tobytes())
    sizes=[16,20,24,32,40,48,64,128,256]
    at(256).save(HERE/'icons/icon.ico',sizes=[(n,n) for n in sizes],append_images=[at(n) for n in sizes[:-1]])
    assert (HERE/'icons/icon-64.rgba').stat().st_size==64*64*4
    ico=Image.open(HERE/'icons/icon.ico'); assert ico.info['sizes']=={(n,n) for n in sizes}
    ico.size=(16,16); ico.load(); assert ico.convert('RGBA').tobytes()==at(16).tobytes()  # really the small cut

if __name__=='__main__': main(sys.argv[1])
