# For tests: looks whether one of our own processes makes a sound, and mutes only that process, so nobody hears it.
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
namespace SO {
  [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Devices {}
  [Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IDevices { int Enum(int f, int s, out IntPtr d); int Usual(int flow, int role, out IDevice d); }
  [Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IDevice { int Activate(ref Guid id, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); }
  [Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IManager { int A(IntPtr a, int b, out IntPtr c); int B(IntPtr a, int b, out IntPtr c); int Sessions(out ISessions s); }
  [Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface ISessions { int Count(out int n); int Get(int i, out ISession s); }
  [Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface ISession { int State(out int s); int N(out IntPtr n); int SN(IntPtr n, IntPtr g); int I(out IntPtr n); int SI(IntPtr n, IntPtr g); int G(out Guid g); int SG(IntPtr n, IntPtr g); int R(IntPtr n); int U(IntPtr n); int Id(out IntPtr n); int Id2(out IntPtr n); int Pid(out uint p); }
  [Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IVolume { int Set(float v, IntPtr g); int Get(out float v); int Mute(bool m, IntPtr g); int Muted(out bool m); }
  public static class Session {
    // -1 without a sound session, else 0 silent, 1 playing, 2 over
    public static int Of(uint[] pids, int mute) {
      object o; IDevice d; ISessions all; int n, state = -1; Guid id = typeof(IManager).GUID;
      if (((IDevices)new Devices()).Usual(0, 0, out d) != 0 || d.Activate(ref id, 23, IntPtr.Zero, out o) != 0) return -1;
      ((IManager)o).Sessions(out all); all.Count(out n);
      for (int i = 0; i < n; i++) { ISession s; uint p; int t; all.Get(i, out s); s.Pid(out p); if (Array.IndexOf(pids, p) < 0) continue; s.State(out t); if (t > state || t == 1) state = t; if (mute >= 0) ((IVolume)s).Mute(mute == 1, IntPtr.Zero); }
      return state;
    }
  }
}
'@
