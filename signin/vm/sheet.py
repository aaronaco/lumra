# Puts the pictures of one try next to each other: sheet.py <name>
import sys, glob
from PIL import Image
d = 'D:/VMs/lumra-signin/shots/'
f = sorted(glob.glob(d + sys.argv[1] + '-[0-9]-*.png'))
s = Image.new('RGB', (len(f) * 620, 465))
for k, n in enumerate(f):
    s.paste(Image.open(n).convert('RGB').resize((620, 465), Image.LANCZOS), (k * 620, 0))
s.save(d + sys.argv[1] + '-sheet.png')
