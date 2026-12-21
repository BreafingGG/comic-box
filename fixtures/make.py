"""Draws sample comics into fixtures/out for testing. Needs Pillow, Chrome and 7-Zip."""
import os, subprocess, zipfile, shutil, io, tempfile
from PIL import Image, ImageDraw, ImageFont
here=os.path.dirname(os.path.abspath(__file__)); out=os.path.join(here,"out"); lib=os.path.join(out,"Comics")
shutil.rmtree(out,ignore_errors=True); os.makedirs(lib)
sheet=os.path.join(out,"sheet.png")
subprocess.run([r"C:\Program Files\Google\Chrome\Application\chrome.exe","--headless=new","--hide-scrollbars","--user-data-dir="+os.path.join(tempfile.gettempdir(),"looks-chrome"),"--window-size=3200,3600","--screenshot="+sheet,"file:///"+os.path.join(here,"art.html").replace("\\","/")],stderr=subprocess.DEVNULL)
im=Image.open(sheet).convert("RGB")
cell=lambda i: im.crop((i%4*800,i//4*1200,i%4*800+800,i//4*1200+1200))
names=["moth","tide","crow","orbit","bus","fox","glass","iron"]
covers={n:cell(i) for i,n in enumerate(names)}; pages=[cell(8),cell(9)]
for n,c in covers.items(): c.save(os.path.join(out,n+".jpg"),quality=88)
font=ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf",26)
def jpg(img,q=86):
    b=io.BytesIO(); img.save(b,"JPEG",quality=q); return b.getvalue()
def page(n):
    p=pages[(n-1)%2].copy(); ImageDraw.Draw(p).text((400,1183),str(n+1),fill="#111",font=font,anchor="mm"); return p
cache=[jpg(page(i)) for i in range(1,260)]
for i in range(6): open(os.path.join(out,f"p{i+1}.jpg"),"wb").write(cache[i])
wide=Image.new("RGB",(1600,1200)); wide.paste(pages[1].resize((1600,2400)).crop((0,60,1600,1260)))
def book(path,cover,n,info=None,wide_at=None):
    p=os.path.join(lib,path); os.makedirs(os.path.dirname(p),exist_ok=True)
    with zipfile.ZipFile(p,"w",zipfile.ZIP_STORED) as z:
        z.writestr("page1.jpg",jpg(covers[cover]))
        for i in range(1,n): z.writestr(f"page{i+1}.jpg",jpg(wide) if i==wide_at else cache[i-1])
        z.writestr("__MACOSX/._page1.jpg",b"junk")
        if info: z.writestr("ComicInfo.xml",info)
ci=lambda **k:"<?xml version='1.0' encoding='utf-8'?><ComicInfo>"+"".join(f"<{a}>{b}</{a}>" for a,b in k.items())+"</ComicInfo>"
book("Mystery/Moth Signal 003 (2024).cbz","moth",40,ci(Series="Moth Signal",Number="3",Title="The Lamp Went Dark",Writer="Marcus Vance",Penciller="Elena Thorne"),wide_at=20)
book("Mystery/Moth Signal 004 (2024).cbz","moth",24)
book("Mystery/Kettle & Crow 02.cbz","crow",22)
book("Mystery/Paper Fox 002.cbz","fox",18)
book("Sci-Fi/Night Bus 005.cbz","bus",26); book("Sci-Fi/Red Orbit 01.cbr","orbit",20)
book("Adventure/Low Tide 003.cbz","tide",30); book("Adventure/The Glass Desert 001.cbz","glass",20)
book("Indie Manga/Ironwood v07.cbz","iron",250,ci(Series="Ironwood",Volume="7",Manga="YesAndRightToLeft"))
book("Işık Şehri Öyküsü 1.cbz","tide",12)
open(os.path.join(lib,"Broken 01.cbz"),"wb").write(b"PK\x03\x04 not really a zip"*20)
d=os.path.join(out,"tmp7"); os.makedirs(d); open(d+"/page1.jpg","wb").write(jpg(covers["bus"]))
for i in range(2,14): open(f"{d}/page{i}.jpg","wb").write(cache[i-2])
subprocess.run([r"C:\Program Files\7-Zip\7z.exe","a","-t7z",os.path.join(lib,"Sci-Fi","Night Bus 006.cb7"),d+"/*"],stdout=subprocess.DEVNULL)
shutil.rmtree(d); os.remove(sheet)
for r,_,f in os.walk(lib):
    for x in f: print(os.path.relpath(os.path.join(r,x),lib),os.path.getsize(os.path.join(r,x))//1024,"KB")

# A genuine RAR5 archive (stored, not compressed), written by hand because RAR tools can't be bundled.
import zlib, struct
def vint(n):
    b=bytearray()
    while True:
        b.append((n&127)|(128 if n>127 else 0)); n>>=7
        if not n: return bytes(b)
def block(body):
    b=vint(len(body))+body; return struct.pack("<I",zlib.crc32(b))+b
def rar(path,files):
    with open(path,"wb") as f:
        f.write(b"Rar!\x1a\x07\x01\x00"+block(vint(1)+vint(0)+vint(0)))
        for name,data in files:
            n=name.encode()
            f.write(block(vint(2)+vint(2)+vint(len(data))+vint(4)+vint(len(data))+vint(32)+struct.pack("<I",zlib.crc32(data))+vint(0)+vint(0)+vint(len(n))+n)+data)
        f.write(block(vint(5)+vint(0)+vint(0)))
rar(os.path.join(lib,"Sci-Fi","Şafak Yolu 01.cbr"),[("Bölüm 1/sayfa1.jpg",jpg(covers["orbit"]))]+[(f"Bölüm 1/sayfa{i}.jpg",cache[i-2]) for i in (10,2,3,4,5,6,7,8,9,11,12)])

# A heavy book: 60 pages the size of real scans, with paper grain so the files are as large as real ones.
ref=os.path.join(here,"mockup.jpg")
if os.path.exists(ref):
    src=Image.open(ref).convert("RGB"); halves=[src.crop((474,153,1000,937)).resize((2000,3000)),src.crop((1000,153,1526,937)).resize((2000,3000))]
    grain=Image.effect_noise((2000,3000),28).convert("RGB"); halves=[Image.blend(h,grain,.12) for h in halves]
    big=ImageFont.truetype("C:/Windows/Fonts/segoeuib.ttf",70)
    with zipfile.ZipFile(os.path.join(lib,"Mystery","Big Scan 01.cbz"),"w",zipfile.ZIP_STORED) as z:
        for i in range(60):
            p=halves[i%2].copy(); ImageDraw.Draw(p).text((1000,2960),str(i+1),fill="#111",font=big,anchor="mm"); z.writestr(f"{i+1}.jpg",jpg(p,84))
    print("Big Scan",os.path.getsize(os.path.join(lib,"Mystery","Big Scan 01.cbz"))//60//1024,"KB per page")
