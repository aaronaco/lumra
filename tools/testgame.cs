// A made-up game for test-game.ps1, and with another name a program that runs beside it. It looks for files in the folder it is
// given: with "full" it covers the screen, with "burn" it keeps one single processor busy. "end" ends it.
using System; using System.Diagnostics; using System.Drawing; using System.IO; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
class TestGame : Form {
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    static volatile bool burn;
    TestGame(string dir, string kind) {
        bool game = kind == "game";
        Text = "mac-shell test game"; FormBorderStyle = FormBorderStyle.None; StartPosition = FormStartPosition.Manual; BackColor = Color.FromArgb(20, 40, 30); ShowInTaskbar = false; Opacity = 0; SetBounds(0, 0, 10, 10);
        var t = new System.Windows.Forms.Timer { Interval = 50 }; bool full = false;
        t.Tick += delegate {
            burn = kind != "quiet" && File.Exists(Path.Combine(dir, "burn"));
            if (File.Exists(Path.Combine(dir, "end"))) Close();
            bool want = game && File.Exists(Path.Combine(dir, "full"));
            if (want == full) return;
            full = want;
            if (full) { Bounds = Screen.PrimaryScreen.Bounds; Opacity = 1; ShowInTaskbar = true; Bounds = Screen.PrimaryScreen.Bounds; Activate(); SetForegroundWindow(Handle); File.WriteAllText(Path.Combine(dir, "window.txt"), Handle.ToString()); }
            else { ShowInTaskbar = false; Opacity = 0; SetBounds(0, 0, 10, 10); }
        };
        t.Start();
    }
    protected override bool ShowWithoutActivation { get { return true; } }
    [STAThread] static void Main(string[] a) {
        SetProcessDpiAwarenessContext(new IntPtr(-4));
        Process.GetCurrentProcess().ProcessorAffinity = new IntPtr(1 << 6); // all copies share one processor, so the PC stays free
        new Thread(() => { while (true) { if (burn) { for (int i = 0; i < 1000000; i++) { } } else Thread.Sleep(20); } }) { IsBackground = true }.Start();
        Application.Run(new TestGame(a[0], a[1]));
    }
}
