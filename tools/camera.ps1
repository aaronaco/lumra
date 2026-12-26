# Takes quick pictures of a yellow test window and says what is in them: where the yellow is, how wide it is at the top and at
# the bottom, and whether a picture is torn: it has a gap, or gets wider further down, which a window on its way never does.
Add-Type -ReferencedAssemblies System.Drawing, System.Drawing.Common, System.Drawing.Primitives, System.Windows.Forms, System.Windows.Forms.Primitives, System.ComponentModel.Primitives, System.Collections, System.Runtime.InteropServices, System.Private.Windows.GdiPlus, System.Private.Windows.Core -TypeDefinition @"
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Windows.Forms;
public class Shot { public bool Seen; public int Ms, X, Y, Wide, Top, Bottom, WideTop, WideBottom; public bool Torn; public override string ToString() { return Ms + ":" + (Wide == 0 ? "-" : WideTop + ">" + WideBottom + "@" + X + "," + Top + "-" + Bottom + (Torn ? " TORN" : "")); } }
public static class Camera {
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  public static IntPtr Watch; // whether this window is there, too
  public static List<Shot> Film(int ms, int x, int y, int w, int h, string save) {
    var watch = Stopwatch.StartNew(); var all = new List<KeyValuePair<int, Bitmap>>(); var seen = new List<bool>();
    while (watch.ElapsedMilliseconds < ms) {
      Application.DoEvents(); seen.Add(IsWindowVisible(Watch)); int at = (int)watch.ElapsedMilliseconds;
      var b = new Bitmap(w, h, PixelFormat.Format32bppRgb); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, b.Size); all.Add(new KeyValuePair<int, Bitmap>(at, b));
    }
    var r = new List<Shot>(); int n = 0;
    foreach (var p in all) { var one = Look(p.Key, p.Value, x, y); one.Seen = seen[r.Count]; r.Add(one); if (!string.IsNullOrEmpty(save)) using (var s = new Bitmap(p.Value, w / 2, h / 2)) s.Save(save + "-" + (n++).ToString("00") + ".png"); p.Value.Dispose(); }
    return r;
  }
  static Shot Look(int ms, Bitmap b, int x, int y) {
    var s = new Shot { Ms = ms }; var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb); var line = new int[b.Width];
    int lo = 99999, hi = -1, pl = 0, pr = 0, last = -1;
    for (int j = 0; j < b.Height; j += 2) {
      Marshal.Copy(d.Scan0 + j * d.Stride, line, 0, b.Width); int l = -1, r = -1;
      for (int i = 0; i < b.Width; i++) { int c = line[i], R = c >> 16 & 255, G = c >> 8 & 255, B = c & 255; if (R > 215 && G > 165 && B < 90) { if (l < 0) l = i; r = i; } }
      if (r - l < 8) continue;
      if (last < 0) { s.Top = y + j; s.WideTop = r - l + 1; } else if (j - last > 4 || (r - l) - (pr - pl) > 8) s.Torn = true;
      last = j; pl = l; pr = r; s.Bottom = y + j; s.WideBottom = r - l + 1; lo = Math.Min(lo, l); hi = Math.Max(hi, r);
    }
    b.UnlockBits(d); if (hi >= 0) { s.Wide = hi - lo + 1; s.X = x + (lo + hi) / 2; s.Y = (s.Top + s.Bottom) / 2; } return s;
  }
}
"@
