param(
  [Parameter(Mandatory = $true)][string]$ShortcutPath,
  [Parameter(Mandatory = $true)][string]$TargetPath,
  [Parameter(Mandatory = $true)][string]$IconPath,
  [Parameter(Mandatory = $true)][string]$AppId
)

$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

namespace DevNotifyShortcut
{
    [ComImport, Guid("00021401-0000-0000-C000-000000000046")]
    internal class CShellLink { }

    [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown),
     Guid("000214F9-0000-0000-C000-000000000046")]
    internal interface IShellLinkW
    {
        void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszFile, int cch, IntPtr pfd, uint fFlags);
        void GetIDList(out IntPtr ppidl);
        void SetIDList(IntPtr pidl);
        void GetDescription([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszName, int cch);
        void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string pszName);
        void GetWorkingDirectory([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszDir, int cch);
        void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string pszDir);
        void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszArgs, int cch);
        void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string pszArgs);
        void GetHotkey(out short pwHotkey);
        void SetHotkey(short wHotkey);
        void GetShowCmd(out int piShowCmd);
        void SetShowCmd(int iShowCmd);
        void GetIconLocation([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszIconPath, int cch, out int piIcon);
        void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string pszIconPath, int iIcon);
        void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string pszPathRel, uint dwReserved);
        void Resolve(IntPtr hwnd, uint fFlags);
        void SetPath([MarshalAs(UnmanagedType.LPWStr)] string pszFile);
    }

    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    internal struct PropertyKey
    {
        public Guid fmtid;
        public uint pid;
        public PropertyKey(Guid fmtid, uint pid) { this.fmtid = fmtid; this.pid = pid; }
    }

    [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown),
     Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99")]
    internal interface IPropertyStore
    {
        void GetCount(out uint cProps);
        void GetAt(uint iProp, out PropertyKey pkey);
        void GetValue(ref PropertyKey key, IntPtr pv);
        void SetValue(ref PropertyKey key, IntPtr propvar);
        void Commit();
    }

    [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown),
     Guid("0000010b-0000-0000-C000-000000000046")]
    internal interface IPersistFile
    {
        void GetClassID(out Guid pClassID);
        [PreserveSig] int IsDirty();
        void Load([MarshalAs(UnmanagedType.LPWStr)] string pszFileName, uint dwMode);
        void Save([MarshalAs(UnmanagedType.LPWStr)] string pszFileName, [MarshalAs(UnmanagedType.Bool)] bool fRemember);
        void SaveCompleted([MarshalAs(UnmanagedType.LPWStr)] string pszFileName);
        void GetCurFile([MarshalAs(UnmanagedType.LPWStr)] out string ppszFileName);
    }

    public static class Installer
    {
        [DllImport("ole32.dll")]
        private static extern int PropVariantClear(IntPtr pvar);

        private const ushort VT_LPWSTR = 31;

        /// PROPVARIANT: vt at offset 0, 6 reserved bytes, value union at offset 8.
        private static void WriteStringPropVariant(IntPtr pv, string value)
        {
            for (int i = 0; i < 64; i++) Marshal.WriteByte(pv, i, 0);
            Marshal.WriteInt16(pv, 0, unchecked((short)VT_LPWSTR));
            Marshal.WriteIntPtr(pv, 8, Marshal.StringToCoTaskMemUni(value));
        }

        private static readonly Guid AppUserModelIdFmtId =
            new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3");

        public static void Create(string shortcutPath, string targetPath, string iconPath, string appId)
        {
            var link = (IShellLinkW)new CShellLink();
            link.SetPath(targetPath);
            link.SetIconLocation(iconPath, 0);
            link.SetDescription("devnotify command notifications");

            var store = (IPropertyStore)link;
            var key = new PropertyKey(AppUserModelIdFmtId, 5);
            IntPtr pv = Marshal.AllocCoTaskMem(64);
            try
            {
                WriteStringPropVariant(pv, appId);
                store.SetValue(ref key, pv);
                store.Commit();
            }
            finally
            {
                PropVariantClear(pv);
                Marshal.FreeCoTaskMem(pv);
            }

            ((IPersistFile)link).Save(shortcutPath, true);
        }
    }
}
'@

[DevNotifyShortcut.Installer]::Create($ShortcutPath, $TargetPath, $IconPath, $AppId)
