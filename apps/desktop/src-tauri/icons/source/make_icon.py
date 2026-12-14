import math, sys
from PIL import Image, ImageDraw
SS = 4
S = 1024*SS
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([40*SS, 40*SS, S-40*SS, S-40*SS], radius=220*SS, fill=(8, 8, 10, 255))
cx, cy = S/2, S*0.74
red=(208,33,59,255); light=(232,56,79,255); deep=(158,27,50,255)
def curve(a0, length, bend, width, col, tip):
    pts=[]
    for j in range(41):
        t=j/40
        a=a0+bend*t*t
        r=length*t
        pts.append((cx+r*math.cos(a), cy+r*math.sin(a)))
    d.line(pts, fill=col, width=int(width*SS), joint="curve")
    if tip:
        x,y=pts[-1]; R=tip*SS
        d.ellipse([x-R,y-R,x+R,y+R], fill=light)
# stamens: long upward fan curling outward
for i in range(9):
    a=-math.pi/2+(i-4)*0.21
    side = 0 if i==4 else (1 if i>4 else -1)
    curve(a, (560-abs(i-4)*35)*SS, side*0.55, 11, red, 17)
d.ellipse([cx-78*SS,cy-78*SS,cx+78*SS,cy+78*SS], fill=deep)
d.ellipse([cx-48*SS,cy-48*SS,cx+48*SS,cy+48*SS], fill=red)
img=img.resize((1024,1024), Image.LANCZOS)
img.save(sys.argv[1])
