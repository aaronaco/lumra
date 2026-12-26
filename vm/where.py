# Says what a picture of the VM shows: "pin" or "password" for Windows' own boxes, "message" for Windows' OK button,
# "question" when Windows asks for administrator rights, else "other". The password box is higher up, because there is no picture and no title above it.
import sys
from PIL import Image
p = Image.open('D:/VMs/mac-signin/shots/' + sys.argv[1] + '.png').convert('RGB')
def line(y0, y1, x0, x1, ok):  # a row where every tenth pixel is fine
    return any(all(ok(p.getpixel((x, y))) for x in range(x0, x1, 10)) for y in range(y0, y1))
blue = lambda c: c[2] > 180 and 90 < c[1] < 170 and c[0] < 60
white = lambda c: min(c) > 235
asks = line(505, 560, 530, 610, blue) and line(330, 400, 420, 700, white) and line(500, 560, 320, 390, white)
print('question' if asks else 'password' if line(420, 500, 380, 650, blue) else 'pin' if line(500, 600, 380, 650, blue) else 'message' if line(440, 640, 465, 560, lambda c: min(c) > 240) else 'other')
