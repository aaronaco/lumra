# Says what a picture of the VM shows: "pin" or "password" for Windows' own boxes, "message" for Windows' OK button,
# "question" when Windows asks for administrator rights, else "other". The password box is higher up, because there is no picture and no title above it.
# With "all" as a second word also "ours" for our page and "desktop", instead of "other".
import sys
from PIL import Image
p = Image.open('D:/VMs/lumra-signin/shots/' + sys.argv[1] + '.png').convert('RGB')
def line(y0, y1, x0, x1, ok):  # a row where every tenth pixel is fine
    return any(all(ok(p.getpixel((x, y))) for x in range(x0, x1, 10)) for y in range(y0, y1))
def part(box, ok):
    c = list(p.crop(box).getdata())
    return sum(map(ok, c)) / len(c)
blue = lambda c: c[2] > 180 and 90 < c[1] < 170 and c[0] < 60
white = lambda c: min(c) > 235
asks = line(505, 560, 530, 610, blue) and line(330, 400, 420, 700, white) and line(500, 560, 320, 390, white)
w = 'question' if asks else 'password' if line(420, 500, 380, 650, blue) else 'pin' if line(500, 600, 380, 650, blue) else 'message' if line(440, 640, 465, 560, lambda c: min(c) > 240) else 'other'
if w in ('other', 'message') and len(sys.argv) > 2 and p.size == (1024, 768):
    if part((0, 725, 240, 765), lambda c: min(c) > 215) > 0.9:
        w = 'desktop'
    elif part((350, 105, 670, 215), lambda c: c[0] > 200 and c[1] > 235 and c[2] > 235) > 0.1:
        w = 'ours'
print(w)
