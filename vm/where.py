# Says what a picture of the VM shows: "pin" for Windows' own PIN box, "message" for Windows' OK button, else "other".
import sys
from PIL import Image
p = Image.open('D:/VMs/mac-signin/shots/' + sys.argv[1] + '.png').convert('RGB')
def line(y0, y1, x0, x1, ok):  # a row where every tenth pixel is fine
    return any(all(ok(p.getpixel((x, y))) for x in range(x0, x1, 10)) for y in range(y0, y1))
blue = lambda c: c[2] > 180 and 90 < c[1] < 170 and c[0] < 60
print('pin' if line(420, 600, 380, 650, blue) else 'message' if line(440, 640, 465, 560, lambda c: min(c) > 240) else 'other')
