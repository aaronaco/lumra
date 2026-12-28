// A small program for the tests: a window with a text field. With "stay" it goes on running after its window was closed, as chat
// programs do. It writes what is in the field, and how it ended, to files. Build it with the compiler that comes with Windows.
using System; using System.Drawing; using System.IO; using System.Windows.Forms;
class TestApp : Form {
    TextBox box = new TextBox { Multiline = true, Dock = DockStyle.Fill, Font = new Font("Segoe UI", 14) };
    bool stay;
    TestApp(bool stay, string dir) {
        this.stay = stay; Text = "mac-shell test program"; StartPosition = FormStartPosition.Manual; SetBounds(60, 60, 420, 160); TopMost = true; Controls.Add(box);
        box.TextChanged += delegate { File.WriteAllText(Path.Combine(dir, "typed.txt"), box.Text); };
        FormClosing += delegate(object s, FormClosingEventArgs e) {
            if (this.stay && e.CloseReason != CloseReason.WindowsShutDown) { e.Cancel = true; Hide(); }
            else File.WriteAllText(Path.Combine(dir, "ended.txt"), e.CloseReason.ToString());
        };
    }
    [STAThread] static void Main(string[] a) { Application.EnableVisualStyles(); Application.Run(new TestApp(a[0] == "stay", a[1])); }
}
