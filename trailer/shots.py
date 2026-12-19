"""每個鏡頭怎麼拍。改完先試拍,滿意再錄正式的:
    py trailer/shots.py draft s14 s19     小圖試拍,看 target/trailer/draft/
    py trailer/shots.py s14 s19           正式錄(不寫鏡頭就是全部),放 target/trailer/final/
    py trailer/shots.py art               商店的主視覺圖(4K,沒有文字)
指令都在 recorder.rs 的 exec()。座標就是遊戲裡的座標,世界最高 64 格。
"""
import math
import sys

from lib import *

HERO='wear 0 0 0 0'
def yard(s):
    """神社前的院子:拿掉擋鏡頭的樹,四角多放石燈籠(遊戲裡的方塊)"""
    s('notree -34 -32 -14 -12')
    for x,z in((-31,-20),(-17,-20),(-31,-30),(-17,-30)): s(f'set {x} 23 {z} {TOURO}')

# ---- 一、天亮 ----
@shot('s01',4.0)
def _(s):
    s('me -70 45 -24 0 0','ready','tod 0 0.2475','tod 4 0.273')
    s.cam((0,(-105,22.5,-34.5),(-46,34.5,-22),42),(4,(-91,23.4,-27),(-46,35.5,-22),42))

@shot('s02',4.0)
def _(s):
    # 正面穿過鳥居:主角和狗走向神社,鏡頭慢慢跟進去(第 15 鏡晚上同一個角度)
    s('fly off','self on',HERO,'me -23.6 23 -19.2 0 0','ready','tod 0 0.300','tod 4 0.308')
    s('path -0.6 -23.7 23 -19.1','path 4.6 -23.7 23 -27.4')
    s('pclear','pet 0 -22.5 23 -18.6 180 1 1','pwalk 0 9')
    for q in(-.6,4.6): s(f'ppath 0 {q} -22.45 23 {-19.1-(q+.6)*1.596+.75:.3f}')
    s.cam((0,(-23.3,25.7,-15.35),(-23.5,24.8,-26),55),(4,(-23.45,25.0,-19.2),(-23.5,25.5,-27.5),55))

# ---- 二、過日子 ----
CROPCOL={-43:4,-42:16,-41:3,-39:24,-38:10,-37:12,-35:5,-34:8,-33:13,-31:22,-30:19,-29:16}
@shot('s03',4.0)
def _(s):
    s('flat -47 -56 -22 -35 22 11')
    for x in range(-43,-28):
        for z in range(-47,-35): s(f'set {x} 22 {z} {PLANK if x==-36 else WATER if x in(-40,-32) else FARM_W}')
    for x,z in((-44,-48),(-28,-48),(-44,-35),(-28,-35)): s(f'set {x} 23 {z} {TOURO}')
    s('fly off','self on',HERO,'me -35.5 23 -45 180 0','ready','tod 0.36')
    s('path -0.5 -35.5 23 -45.6','path 4.5 -35.5 23 -36.6')
    for x,c in CROPCOL.items():
        for z in range(-47,-35): s(f'crop {x} 23 {z} {c} 0')
    for k in range(12):
        for x,c in CROPCOL.items():
            t=0.25*k+abs(x+35.5)*0.02
            for st in(1,2,3): s.at(max(0.001,t)+(st-1)*0.09,f'crop {x} 23 {-47+k} {c} {st}')
    s.cam((0,(-29.2,27.6,-53.2),(-36.4,23.4,-42.5),48),(4,(-31.6,28.6,-50.6),(-38.2,25.0,-38),50))

@shot('s04',4.0,0.5)
def _(s):
    # 主角帶頭、動物在後面排隊走:鏡頭從隊尾往前移
    s('flat -60 -8 -33 34 42 11','fly off','self on',HERO,'me -46 43 12 180 0','ready','tod 0.655')
    v=1.9; T=[-.5+.1*i for i in range(52)]
    s('path -.5 -46 43 %.3f'%(13.6-.5*v),'path 4.6 -46 43 %.3f'%(13.6+4.6*v))
    W=[(8,1.0,0,5.0),(6,2.2,0,9),(2,3.2,0,10),(5,4.5,0,9),(3,6.2,0,7),(4,7.8,.34,9),(9,9.2,0,10),(1,10.6,0,10),(0,12.0,0,10),(7,3.9,1.5,9),(10,5.3,1.75,9),(11,8.6,1.5,9),(12,10.6,2.15,9)]
    s('pclear')
    for i,(k,z0,h,w) in enumerate(W):
        s(f'pet {k} -46 43 {z0} 0 1 1',f'pwalk {i} {w}')
        for q in T:
            y=43+(abs(math.sin(q*6.3+i))*h if k==4 else h+math.sin(q*2.6+i)*.09 if h else 0)
            s(f'ppath {i} {q:.2f} {-46+(.25 if i%2 else -.15):.2f} {y:.3f} {z0+q*v:.3f}')
    s.cam((0,(-52.2,43.75,3.4),(-46,43.95,3.6),38),(2,(-52.0,43.75,10.6),(-46,44.1,11.0),39),(4,(-51.8,43.8,19.7),(-46,44.35,20.0),41))

@shot('s05',6.0)
def _(s):
    s('fill -53 25 -29 -39 62 -15 0','notree -40 -17 -27 -6','me -44 50 0 0 0','ready','build 4 -41 25 -22 1 0 3.45 14','ready')
    s('tod 0.40','day 2')
    for t,d in((4.5,4),(5.0,6),(5.5,8)): s.at(t,f"day {d}")
    s.cam((0,(-28.5,35.5,-6.5),(-45.5,28,-21.5),50),(3.4,(-23.5,39.5,-2.5),(-45.5,39.5,-21.5),55),(6,(-21.8,40.6,-.6),(-45.5,40.5,-21.5),55))

# ---- 三、飛 ----
def fly(s,pts,cam0,cam1,wing,armor,tod,fov=55,tilt=.6,T=2.0):
    """沿著路線飛:鏡頭在後面跟著。pts 是 (時間, 位置)"""
    s('self on',f'wear {wing} {armor} {armor} {armor}','fly on')
    for t,p in pts: s(f'path {t} {p[0]:.2f} {p[1]:.2f} {p[2]:.2f}')
    s(f'pathtilt {tilt}',f'tod {tod}')
    s.cam((0,)+cam0+(fov,),(T,)+cam1+(fov,),mode='body')
BEHIND=((-1.6,1.9,-4.6),(0.3,.6,6)); BEHIND2=((1.4,1.6,-4.4),(-.2,.5,6))
@shot('s06',2.0)
def _(s):
    s('me -20 55 10 0 0','ready')
    fly(s,[(-.6,(-9,53,27)),(0,(-14.5,53.2,21)),(1,(-23,51,12)),(2.3,(-34,45.5,-.5))],((-2.2,1.7,-4.2),(.5,.2,6)),((1.8,1.8,-4.4),(-.4,.4,6)),1,0,0.385)
def region(name,x,z,y,a,wing,armor,tod,wx=0,extra=(),dy=0,side=1,cam=None,fov=55):
    @shot(name,2.0,0.6)
    def _(s):
        s(f'me {x} {y+8} {z} 0 0','ready',f'wx {wx}'); s(*extra)
        if wx: s('wait 240')
        dx,dz=math.sin(a),math.cos(a); v=11.0
        P=[(t,(x+dx*v*(t-1)+math.sin(t*1.4)*dz*1.2*side,y+dy*(t-1),z+dz*v*(t-1)-math.sin(t*1.4)*dx*1.2*side)) for t in(-.7,0,.7,1.4,2.3)]
        c=((-1.7*side,1.7,-4.4),(.3*side,.5,6)),((1.5*side,1.5,-4.2),(-.3*side,.5,6))
        c=cam or c; fly(s,P,c[0],c[1],wing,armor,tod,fov=fov)
region('s07',0,262,25.2,math.pi+.4,3,1,.40,cam=(((3.6,1.3,-3.0),(-.3,.65,1.5)),((4.5,.7,-1.2),(-.1,.75,.9))),fov=52)
region('s08',-309,-46,35,.4,2,2,.64,dy=-1.2,cam=(((-2.2,.1,4.8),(.5,.75,0)),((-1.0,.5,5.4),(.2,.75,0))),fov=52)
region('s09',300,-32,53,math.pi+.4,4,4,.47,wx=2,extra=('overcast 0 .42',),dy=-1.5,cam=(((1.4,3.6,-4.4),(-.2,-.2,4)),((-1.2,3.2,-4.4),(.3,-.1,4))))
region('s10',300,272,41.5,.4,5,5,.754,dy=.6,cam=(((-1.7,1.7,-4.4),(.3,.5,6)),((1.5,1.5,-4.2),(-.3,.5,6))))

# ---- 四、天黑 ----
@shot('s11',3.0)
def _(s):
    # 太陽從塔後面落下去,天黑,神社的燈亮著
    s('notree -20 -42 -2 -16','notree -34 -32 -19 -10','me -30 45 -22 0 0','ready','tod 0 .729','tod 3 .784')
    s.cam((0,(-6.5,29.6,-29.8),(-40,33.6,-23.8),50),(3,(-10.5,29.2,-29.0),(-42,34.4,-23.6),50))
def face(name,dur,k,d=3.2,lamp=(-2.0,2.2,.9),up=1.5,cy=1.5,fov=40,turn=0,walk=0,adv=0,tod=.80,side=.9):
    @shot(name,dur,.5)
    def _(s):
        x,z=-23.5,-24.5
        yard(s); s('me -23.5 40 -10 0 0',f'set {x+lamp[0]} 23 {z+lamp[2]} {TORCH}',f'set {x+lamp[1]} 23 {z+lamp[2]} {TORCH}','ready',f'tod {tod}')
        s(f'mob a {k} {x} 23 {z} 0')
        for t in(-.5,0,dur): 
            u=max(0,min(1,(t+.5)/(.9)))
            s(f'mpath a {t} {x} 23 {z+adv*(t+.5):.2f} {turn*(1-u):.1f}')
        s(f'mwalk a {walk}')
        s.cam((0,(x+side,23+cy,z+d),(x,23+up,z),fov),(dur,(x+side*.8,23+cy,z+d-.35),(x,23+up,z),fov))
face('s12a',1.0,3,d=4.6,lamp=(-1.0,1.2,1.3),up=1.5,cy=1.2,turn=150)
face('s12b',.5,2,d=1.85,up=1.28,cy=1.3,side=.55)
face('s12c',.5,0,d=2.9,up=1.6,cy=1.5)
face('s12d',.5,5,d=3.4,up=2.1,cy=1.6)
face('s12e',.5,7,d=4.3,up=.9,cy=.75,walk=9,adv=2.2,lamp=(-2.6,2.9,1.2))

# ---- 五、打 ----
DUSK=.757
IN='fly off'
@shot('s13',2.0,.5)
def _(s):
    # 院子裡被妖怪圍住,旋風斬:第一下打中,第二下全部倒下。背景是亮燈的神社和樹
    yard(s); s('creative off','self on','wear 0 3 3 3',IN,'me -23.4 23 -25.2 180 -4','ready',f'tod {DUSK}','job 0 30','bar 0 1','hold 123')
    for i,(k,a) in enumerate([(6,14),(2,44),(3,78),(1,112),(5,146),(4,178),(6,206)]):
        a=math.radians(a); r=4.9
        s(f'mob m{i} {k} {-23.4+r*math.sin(a):.2f} 23 {-25.2+r*.72*math.cos(a):.2f} 0',f'mset m{i} hp 26',f'mset m{i} mx 60')
    s.at(.984,'cast 0'); s.at(1.0,'kick 1.4 .35'); s.at(1.484,'cast 0'); s.at(1.5,'kick 1.8 .4')
    s.cam((0,(-28.6,25.2,-23.4),(-22.8,23.9,-25.5),50),(2,(-27.7,24.7,-22.4),(-22.9,23.95,-25.3),48))
def fp(s): s('hud on','grab on','cammode game')
@shot('s14',2.0,1.8)
def _(s):
    yard(s); s('creative off',IN,'wear 0 4 4 4','me -23.5 23 -28.4 180 -3','ready',f'tod {DUSK}','job 0 4','hold 123'); fp(s)
    s('path -1 -23.5 23 -28.4','path 3 -23.5 23 -28.4')
    s('mob a 0 -23.9 23 -24 180','mob b 0 -21.9 23 -22.6 180')
    for m,x,z0,z1 in(('a',-23.8,-22.2,-26.0),('b',-22.3,-20.6,-25.7)):
        s(f'mpath {m} -.5 {x} 23 {z0} 180',f'mpath {m} {.2 if m=="a" else .7} {x} 23 {z1} 180',f'mset {m} ck 9',f'mpath {m} .85 {x} 23 {z1} 180',f'mpath {m} 3 {x} 23 {z1} 180',f'mwalk {m} 10')
        for q in(0,.3,.6,.9,1.02,1.1,1.2,1.3,1.4): s.at(q,f'mset {m} ck 9'); s.at(q,f'mset {m} at 0')
    s('aim a 1.1 9')
    for q in(.25,.5): s.at(q,'click')
    s.at(.5,'mkill a'); s.at(.62,'aim b 1.1 8')
    for q in(1.0,1.5): s.at(q,'click')
    s.at(1.5,'mkill b')
def crowd(s,M,z=-25.4,walk=6,hp=60):
    for i,(k,dx,dz) in enumerate(M):
        s(f'mob m{i} {k} {-23.5+dx} 23 {z+dz} 180',f'mset m{i} hp {hp}',f'mset m{i} mx {max(hp,60)}',f'mpin m{i} {-23.5+dx} 23 {z+dz} 180 {walk}')
@shot('s15',1.0,.6)
def _(s):
    # 弓手站在鳥居下,箭雨落在神社前面那一群
    yard(s); s('creative off','self on','wear 0 2 2 2',IN,'me -24.3 23 -21.4 0 -18','ready',f'tod {DUSK}','job 1 30','fac 1','bar 11 2')
    for i,(k,dx,dz) in enumerate([(0,-1.7,.2),(1,.5,.9),(4,2.0,.6),(6,-.4,-1.0),(0,1.4,-.9),(3,2.9,-1.1)]):
        s(f'mob m{i} {k} {-23.3+dx} 23 {-25.6+dz} 0',f'mset m{i} hp 60',f'mset m{i} mx 60',f'mpin m{i} {-23.3+dx} 23 {-25.6+dz} 0 5')
    s.at(.07,'cast 0'); s.at(.5,'kick .9 .3')
    s.cam((0,(-23.0,25.1,-16.6),(-23.4,24.6,-26),55),(1,(-23.1,24.8,-17.4),(-23.4,24.5,-26),55))
@shot('s16',1.0,.6)
def _(s):
    # 陰陽師從左邊丟,流星砸在中間;後面是五重塔
    yard(s); s('notree -18 -26 -12 -20','set -21 23 -26 0','set -18 23 -27 35','creative off','self on','wear 0 5 5 5',IN,'me -24.0 23 -21.5 0 -17','ready',f'tod {DUSK}','job 2 30','fac 0','bar 12 4')
    for i,(k,dx,dz) in enumerate([(8,.1,-.5),(0,-1.9,.3),(6,1.2,.7),(1,-1.0,-1.6)]):
        s(f'mob m{i} {k} {-23.8+dx} 23 {-26.0+dz} 0',f'mset m{i} hp 60',f'mset m{i} mx 60',f'mpin m{i} {-23.8+dx} 23 {-26.0+dz} 0 5')
    s.at(-.02,'cast 0'); s.at(.5,'kick 1.8 .5')
    s.cam((0,(-18.3,23.8,-23.5),(-24.8,25.7,-24.3),62),(1,(-18.7,23.7,-23.7),(-24.8,25.1,-24.4),62))
@shot('s17',2.0,.5)
def _(s):
    # 召喚:陣在腳前面亮起來,小龍、狐狸衝出去
    yard(s); s('set -21 23 -26 0','set -19 23 -24 35','creative off','self on','wear 0 6 6 6',IN,'me -23.5 23 -26.9 180 -4','ready',f'tod {DUSK}','job 3 30','fac 1','bar 15 7')
    crowd(s,[(0,-1.1,.6),(8,-3.0,1.3)],z=-22.4,walk=0,hp=900)
    s.at(0.0,'cast 0'); s.at(.5,'cast 1')
    s.cam((0,(-19.9,24.0,-27.4),(-23.5,23.9,-24.9),54),(2,(-19.5,24.1,-26.3),(-23.6,24.1,-24.0),54))

# ---- 六、五區 Boss ----
ARENA=[(-255.5,32,-561.5,1),(-344.5,30,-430.5,1),(-93.5,24,626.5,-1),(-272.5,24,543.5,-1),(-329.5,49,340.5,-1)]
def boss(name,r,tod,wx=0,d=5.4,up=2.1,cy=.7,fov=55,side=1.7,roar=.0,off=4.5):
    @shot(name,1.0,.5)
    def _(s):
        x,y,z,f=ARENA[r]; bz=z+f*off; yaw=0 if f>0 else 180
        s(f'me {x} {y+16} {z} 0 0',f'wx {wx}','ready',f'tod {tod}')
        if wx: s('wait 240')
        s(f'mob b {9+r} {x} {y} {bz} {yaw}',f'mpin b {x} {y} {bz} {yaw}')
        s.at(roar,'mset b rr 1.1'); s.at(roar+.02,'kick 1.0 .6')
        s.cam((0,(x+side,y+cy,bz+f*d),(x,y+up,bz),fov),(1,(x+side*.82,y+cy+.1,bz+f*(d-.7)),(x,y+up+.1,bz),fov))
boss('s18a',0,.757,d=4.4,up=1.6,side=1.5)
boss('s18b',1,.757,d=4.9,up=2.5,side=1.5,off=3.6)
boss('s18c',2,.742,d=5.4,up=1.5,side=1.9)
boss('s18d',4,.764,wx=2,d=4.9,up=2.6,side=1.5,off=3.6)
@shot('s19',2.0,1.8)
def _(s):
    x,y,z,f=ARENA[3]
    s('creative off','fly off','wear 0 5 5 5',f'me {x+1.6} {y} {z-8.2} 164 4','ready','tod .775','job 0 30','fac 0','bar 0 1','hold 123'); fp(s)
    s(f'path -1 {x+1.5} {y} {z-8.0}',f'path 3 {x+1.5} {y} {z-8.0}')
    s(f'mob b 12 {x} {y} {z-3} 160','mset b hpk .30')
    s(f'mpath b -.6 {x-.6} {y} {z-1.2} 160',f'mpath b .3 {x+.6} {y} {z-5.2} 163',f'mpath b .45 {x+.6} {y} {z-5.2} 163',f'mpath b 3 {x+.6} {y} {z-5.2} 163','mwalk b 8','aim b 1.5 7')
    for q in(0,.4,.6,.9,1.1,1.3): s.at(q,'mset b ck 9')
    for t,h in((.5,.22),(1.0,.09),(1.5,0)):
        s.at(t-.001,'click')
        if h: s.at(t+.02,f'mset b hpk {h}')
    s.at(.984,'cast 0'); s.at(1.47,'mset b hp 1'); s.at(1.52,'mkill b')

# ---- 七、朋友 ----
LOOK=[(5,5),(2,2),(4,4),(6,3),(5,6),(3,0),(4,1),(6,2)]
def friends(s,P,lead,v,T,yaw=90):
    for i,(dx,dz,dy) in enumerate(P):
        w,c=LOOK[i]; s(f'pl {i+1} P{i+1} {i} {w} {c} {lead[0]+dz} {lead[1]+dy} {lead[2]+dx} {yaw}')
    s('wait 3')
    for i,(dx,dz,dy) in enumerate(P):
        s(f'plfly {i+1} on')
        for q in T:
            s(f'plpath {i+1} {q} {lead[0]+dz+q*v[0]:.2f} {lead[1]+dy+q*v[1]+math.sin(q*1.5+i*1.9)*.22:.2f} {lead[2]+dx+q*v[2]:.2f}')
TT=(-.7,0,.7,1.4,2.6)
@shot('s20a',2.0,.6)
def _(s):
    s('me -100 45 -30 0 0','ready','tod 0 .270','tod 2 .275')
    friends(s,[(0,0,0),(-2.7,-1.6,.1),(2.5,-1.5,-.1),(-5.0,-3.6,.4),(4.9,-3.4,.3),(-1.4,-4.2,.8),(1.7,-4.8,1.0),(0.2,-7,1.6)],(-108,30.5,-31),(8,.2,0),TT)
    s.cam((0,(-2.9,.35,4.2),(.6,1.0,-1.6),50),(2,(-.4,.5,4.9),(.1,.95,-1.2),50),mode='other 1')
@shot('s20b',2.0,.6)
def _(s):
    s('me -80 45 -30 0 0','ready','tod 0 .262','tod 2 .270')
    friends(s,[(-2.0,4.5,1.5),(-4.0,6.8,2.5),(-5.6,10.0,3.7),(0,0,0),(1.0,7.5,3.2),(-2.9,12,4.4),(-.8,15,5.0),(-5.0,16.5,5.9)],(-99,31.0,-33),(8,.5,.8),TT)
    s.cam((0,(-1.9,.5,-3.9),(-1.3,1.9,6),52),(2,(-1.5,.4,-3.4),(-1.0,2.0,6),52),mode='other 4')

# ---- 八、標題 ----
G={'V':['X...X','X...X','X...X','X...X','X...X','.X.X.','..X..'],'O':['.XXX.','X...X','X...X','X...X','X...X','X...X','.XXX.'],
   'X':['X...X','X...X','.X.X.','..X..','.X.X.','X...X','X...X'],'E':['XXXXX','X....','X....','XXXX.','X....','X....','XXXXX'],'L':['X....']*6+['XXXXX']}
@shot('s21',4.0,.4)
def _(s):
    # 跟商店海報一樣:鏡頭正對著字,村子在下面,紅漆方塊一格一格排在天空(世界只有 64 格高,字頂到最上面)
    cx,cy,cz=16,52,0; x0,yt,pit=-18,63,2.2
    s('me 2 55 0 0 0','ready','tod 0 .350','tod 4 .356')
    cells=[(i*6+c,r) for i,ch in enumerate('VOXEL') for r,row in enumerate(G[ch]) for c,v in enumerate(row) if v=='X']
    cells.sort(key=lambda q:(q[0]+q[1]*.6,q[1])); n=len(cells)
    for j,(u,r) in enumerate(cells):
        tt=.02+.94*j/n
        for dx in(0,1): s.at(tt,f'set {x0-dx} {yt-r} {cz+14-u} {LACQ}')
        if j%3==0: s.at(tt,f'puff {x0+1.2} {yt-r+.5} {cz+14.5-u} ebe1cd 3 1.0 1.5')
    # 主角(海報上那一身)從左下飛進來停住,朋友從右邊飛向塔
    M=[(6,3,[(-.5,14.2,51.4,8.6),(0,12.4,51.0,7.2),(1,9.0,50.5,4.9),(2,7.8,50.3,4.1),(3,7.3,50.3,3.9),(4.5,6.7,50.4,3.7)]),
       (4,4,[(-.5,16,52.0,-3.4),(0,12.2,51.7,-4.0),(1,4.4,50.2,-5.4),(2,-3.4,49.5,-7.4),(3,-11,48.8,-9.8),(4.5,-22.5,47.8,-14)]),
       (5,5,[(-.5,18,50.0,-1.8),(0,14.4,49.8,-2.4),(1,6.8,48.9,-4.0),(2,-.8,47.4,-6),(3,-8.4,46.8,-8.4),(4.5,-19.6,46,-12)]),
       (2,2,[(-.5,20,49.6,-6.0),(0,16.2,49.4,-6.8),(1,8.4,48.8,-8.6),(2,.4,48.2,-10.8),(3,-7.6,47.6,-13.4),(4.5,-19,46.8,-17.5)])]
    for i,(w,c,P) in enumerate(M): s(f'pl {i+1} P{i+1} {i} {w} {c} {P[0][1]} {P[0][2]} {P[0][3]} 270')
    s('wait 3')
    for i,(w,c,P) in enumerate(M):
        s(f'plfly {i+1} on')
        for q,x,y,z in P: s(f'plpath {i+1} {q} {x} {y+math.sin(q*1.7+i*2)*.12:.2f} {z}')
    k=math.tan(math.radians(pit))
    s.cam(*[(q,(cx-f,cy,cz+.5),(cx-f-40,cy+40*k,cz+.5),50) for q,f in((0,-1.2),(1,0),(4,2.2))])

# 商店頁最上面那張大圖:不能有文字和介面,主角放中間,重點不要在最下面三分之一
HERO_ART = """
creative on
npcclear
fly on
day 1
wx 0
self off
me 2 45 -10 0 0
ready
tod 0.352
pl 1 P 2 6 3 6.3 42 -12.6 0
wait 2
plfly 1 on
plpath 1 0 6.3 42.0 -12.6
plyaw 1 -110
wait 60
cammode free
cam 0 15 43 -15 -22.7 41.0 -1.6 50
wait 3
still hero_art
"""

if __name__ == '__main__':
    a = sys.argv[1:]
    if a == ['art']:
        print(run_game(write_script('hero_art', HERO_ART.lstrip()), WORK, 2, 3840, 2160))
    else:
        mode = a.pop(0) if a and a[0] in ('draft', 'final') else 'final'
        record(mode, a or list(SHOTS))
