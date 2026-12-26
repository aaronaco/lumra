# Draws our own wallpaper: folded sheets with bright glass edges, in the spirit of macOS 27. Not an Apple picture.
param([string]$Out, [int]$W = 1920, [int]$H = 1200, [switch]$Light)
Add-Type -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Private.Windows.GdiPlus, System.Private.Windows.Core, System.Threading.Tasks.Parallel, System.Threading -TypeDefinition @"
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Threading.Tasks;
public static class Folds {
  // Every sheet covers everything on one side of a bent line: its angle, its place, and two bends (height, waves, start).
  static double[][] lines = {
    new[]{ -62.0, .800, .110, 3.4, 0.4, .030, 6.1, 1.0 },
    new[]{ -50.0, .640, .125, 3.1, 1.5, .028, 5.7, 2.2 },
    new[]{ -40.0, .455, .120, 3.3, 2.7, .032, 5.2, 0.3 },
    new[]{ -31.0, .250, .105, 3.6, 3.6, .026, 6.4, 1.7 },
    new[]{ -24.0, .050, .090, 3.9, 4.6, .022, 6.8, 2.9 },
  };
  static double[] C(int h) { return new double[]{(h>>16)&255,(h>>8)&255,h&255}; }
  static double S(double t) { t = Math.Max(0, Math.Min(1, t)); return t*t*(3-2*t); }
  static void To(double[] c, double[] d, double t) { t = Math.Max(0, Math.Min(1, t)); for (int k = 0; k < 3; k++) c[k] += (d[k]-c[k])*t; }
  public static void Draw(string path, int w, int h, bool light) {
    // at its edge a sheet catches the light, further in it falls into its own colour
    int[] lit  = light ? new[]{0xF3E9DC,0xF1E4D3,0xE9E1E4,0xE3E3EC,0xEAE6E2} : new[]{0x9A6A43,0x81544E,0x62507C,0x434A82,0x2F3F6B};
    int[] deep = light ? new[]{0xC79F62,0xA98970,0x8C82A6,0x8A9BB4,0xB7B4B4} : new[]{0x2E1A10,0x21121B,0x15102B,0x0C1130,0x080D20};
    int[] back = light ? new[]{0xE9D3A4,0xB98F55} : new[]{0x4A2E1A,0x140B0A};
    var glow = light ? new double[]{255,254,248} : new double[]{255,226,188};
    var buf = new byte[w*h*4]; double u0 = (double)w/h;
    Parallel.For(0, h, new ParallelOptions{ MaxDegreeOfParallelism = 4 }, y => {
      var rnd = new Random(y*7919+13);
      for (int x = 0; x < w; x++) {
        double u = (double)x/h - u0/2, v = (double)y/h - .5;
        var c = C(back[0]); To(c, C(back[1]), S((v+.5)*.9 + .25*(u/u0+.5)));
        for (int i = 0; i < lines.Length; i++) {
          var f = lines[i]; double a = f[0]*Math.PI/180, along = u*Math.Cos(a)+v*Math.Sin(a), across = -u*Math.Sin(a)+v*Math.Cos(a);
          double bend = f[2]*Math.Sin(f[3]*along+f[4]) + f[5]*Math.Sin(f[6]*along+f[7]);
          double slope = f[2]*f[3]*Math.Cos(f[3]*along+f[4]) + f[5]*f[6]*Math.Cos(f[6]*along+f[7]);
          double d = (across - bend - (.62-f[1]*1.24)) / Math.Sqrt(1+slope*slope);   // distance to the line, inside is positive
          double px = d*h, lip = 5.5 + 2.5*Math.Sin(2.3*along+i);                      // the edge is a few pixels thick
          if (px < 0) { To(c, new double[]{0,0,0}, Math.Exp(px/(46+10*i))*(light?.20:.42)); if (px < -1) continue; }
          var g = C(lit[i]); To(g, C(deep[i]), S(d/((light?.34:.25)+.05*i)) * (.80+.20*Math.Sin(2.0*along+i*1.3)));
          To(g, glow, Math.Exp(-Math.Max(0,px)/26)*(light?.55:.20));
          double shine = .62+.38*Math.Sin(2.6*along+i*2.1);
          To(g, new double[]{0,0,0}, (light?.12:.26)*Math.Max(0, 1-Math.Abs(px-lip-1)/2.2));
          To(g, glow, (light?.96:.86)*shine*(1-.45*S(px/lip))*Math.Max(0, Math.Min(1, lip-px+.5)));
          To(c, g, px+1);
        }
        int o = (y*w+x)*4; double n = rnd.NextDouble()*1.4-.7;
        for (int k = 0; k < 3; k++) buf[o+2-k] = (byte)Math.Max(0, Math.Min(255, c[k]+n+.5));
        buf[o+3] = 255;
      }
    });
    using (var b = new Bitmap(w, h, PixelFormat.Format32bppArgb)) {
      var l = b.LockBits(new Rectangle(0,0,w,h), ImageLockMode.WriteOnly, b.PixelFormat); Marshal.Copy(buf, 0, l.Scan0, buf.Length); b.UnlockBits(l); b.Save(path, ImageFormat.Png);
    }
  }
}
"@
[Folds]::Draw($Out, $W, $H, $Light.IsPresent)
Get-Item $Out | ForEach-Object { "$($_.Name) $([math]::Round($_.Length/1MB,2)) MB" }
