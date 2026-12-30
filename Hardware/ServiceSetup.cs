// Assistant signé séparément. Ni interpréteur de commandes, ni pilote,
// ni chemin passé en argument. L'empreinte vient de la compilation, après
// signature du binaire des capteurs et avant celle de cet assistant.
using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Security.Principal;
using Microsoft.Win32;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
[assembly: AssemblyTitle("Dendro App — Installation des capteurs")]
[assembly: AssemblyCompany("Dendro Studios")]
[assembly: AssemblyProduct("Dendro App")]

namespace PanoramaHardware {
    internal static class ServiceSetup {
        private const uint OwnProcess = 0x10, DemandStart = 3, Stopped = 1;
        private const uint AllAccess = 0xF01FF;
        private const int Invalid = 10, NotAdmin = 11, WrongAccount = 12, Foreign = 13,
            Busy = 14, BadImage = 15, Registration = 16, Files = 17;
        internal const string FilesAcl = "O:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;FRFX;;;BU)";
        internal const string ImageAcl = "O:BAD:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;FRFX;;;BU)";

        [StructLayout(LayoutKind.Sequential)]
        private struct Config {
            internal uint type, start, error;
            internal IntPtr command, group;
            internal uint tag;
            internal IntPtr dependencies, account, display;
        }
        [StructLayout(LayoutKind.Sequential)]
        private struct Status {
            internal uint type, state, controls, error, serviceError, checkpoint, hint;
        }
        [StructLayout(LayoutKind.Sequential)]
        private struct TextInfo { internal IntPtr text; }
        [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr OpenSCManager(string machine, string database, uint access);
        [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr OpenService(IntPtr manager, string name, uint access);
        [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr CreateService(IntPtr manager, string name, string label,
            uint access, uint type, uint start, uint error, string command, string group,
            IntPtr tag, string dependencies, string account, string password);
        [DllImport("advapi32.dll", CharSet = CharSet.Unicode)]
        private static extern bool QueryServiceConfig(IntPtr service, IntPtr config, uint size, out uint required);
        [DllImport("advapi32.dll")]
        private static extern bool QueryServiceStatus(IntPtr service, out Status status);
        [DllImport("advapi32.dll", CharSet = CharSet.Unicode)]
        private static extern bool ChangeServiceConfig2(IntPtr service, uint field, ref TextInfo value);
        [DllImport("advapi32.dll")]
        private static extern bool SetServiceObjectSecurity(IntPtr service, uint parts, byte[] descriptor);
        [DllImport("advapi32.dll")]
        private static extern bool DeleteService(IntPtr service);
        [DllImport("advapi32.dll")]
        private static extern bool CloseServiceHandle(IntPtr handle);

        internal static string ServiceAcl(SecurityIdentifier owner) {
            // Les administrateurs et SYSTEM gèrent le service. Le compte
            // concerné peut seulement interroger et démarrer son instance.
            return "O:BAD:P(A;;0xF01FF;;;SY)(A;;0xF01FF;;;BA)(A;;0x15;;;" + owner.Value + ")";
        }

        private static bool SetText(IntPtr service, uint field, string value) {
            var data = new TextInfo { text = Marshal.StringToHGlobalUni(value) };
            try { return ChangeServiceConfig2(service, field, ref data); }
            finally { Marshal.FreeHGlobal(data.text); }
        }

        private static bool Restrict(IntPtr service, SecurityIdentifier owner) {
            var acl = new RawSecurityDescriptor(ServiceAcl(owner));
            byte[] binary = new byte[acl.BinaryLength];
            acl.GetBinaryForm(binary, 0);
            // Seul le parcours de dossiers est nécessaire. Le module ne
            // lance aucun programme, n'usurpe aucun utilisateur et ne débogue
            // aucun processus. Le compte système donne accès au pilote local.
            return SetText(service, 6, "SeChangeNotifyPrivilege\0") &&
                SetText(service, 1, "Mesures et régulation locale de Dendro App. Démarre sur demande et restitue la ventilation à la carte mère en fin de session.") &&
                SetServiceObjectSecurity(service, 0x5, binary);
        }

        internal static bool Matches(string command, string account, uint type, uint start, SecurityIdentifier owner) {
            return type == OwnProcess && start == DemandStart &&
                String.Equals(command, ServiceIdentity.Command(owner), StringComparison.OrdinalIgnoreCase) &&
                String.Equals(account, "LocalSystem", StringComparison.OrdinalIgnoreCase);
        }

        private static bool Owned(IntPtr service, SecurityIdentifier owner) {
            IntPtr data = Marshal.AllocHGlobal(8192);
            try {
                uint size;
                if (!QueryServiceConfig(service, data, 8192, out size)) return false;
                var cfg = (Config)Marshal.PtrToStructure(data, typeof(Config));
                return Matches(Marshal.PtrToStringUni(cfg.command), Marshal.PtrToStringUni(cfg.account),
                    cfg.type, cfg.start, owner);
            } finally { Marshal.FreeHGlobal(data); }
        }

        private static bool TrustedOwner(FileSystemSecurity info) {
            var owner = (SecurityIdentifier)info.GetOwner(typeof(SecurityIdentifier));
            return owner.IsWellKnown(WellKnownSidType.BuiltinAdministratorsSid) ||
                   owner.IsWellKnown(WellKnownSidType.LocalSystemSid);
        }

        internal static bool Protected(FileSystemSecurity security) {
            if (!TrustedOwner(security) || !security.AreAccessRulesProtected) return false;
            foreach (FileSystemAccessRule rule in security.GetAccessRules(true, true, typeof(SecurityIdentifier))) {
                var sid = (SecurityIdentifier)rule.IdentityReference;
                if (rule.AccessControlType == AccessControlType.Allow &&
                    !sid.IsWellKnown(WellKnownSidType.LocalSystemSid) &&
                    !sid.IsWellKnown(WellKnownSidType.BuiltinAdministratorsSid) &&
                    (rule.FileSystemRights & ~(FileSystemRights.ReadAndExecute | FileSystemRights.Synchronize)) != 0)
                    return false;
            }
            return true;
        }

        private static bool SafeDirectory(string folder) {
            if ((File.GetAttributes(folder) & FileAttributes.ReparsePoint) != 0 ||
                !Protected(Directory.GetAccessControl(folder))) return false;
            foreach (string entry in Directory.GetFileSystemEntries(folder)) {
                if (!String.Equals(entry, ServiceIdentity.ImagePath, StringComparison.OrdinalIgnoreCase) ||
                    (File.GetAttributes(entry) & (FileAttributes.Directory | FileAttributes.ReparsePoint)) != 0 ||
                    !Protected(File.GetAccessControl(entry))) return false;
            }
            return true;
        }

        internal static bool PayloadMatches(byte[] content) {
            using (var hash = SHA256.Create()) {
                string hex = BitConverter.ToString(hash.ComputeHash(content)).Replace("-", "");
                return String.Equals(hex, SetupImage.Sha256, StringComparison.OrdinalIgnoreCase);
            }
        }

        private static byte[] Payload() {
            string file = Path.Combine(Path.GetDirectoryName(typeof(ServiceSetup).Assembly.Location), ServiceIdentity.Image);
            using (var reader = new BinaryReader(new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read))) {
                long n = reader.BaseStream.Length;
                if (n <= 0 || n > 16777216) return null;
                var payload = reader.ReadBytes((int)n);
                return PayloadMatches(payload) ? payload : null;
            }
        }

        private static int Apply(IntPtr manager, bool remove, SecurityIdentifier owner) {
            IntPtr service = OpenService(manager, ServiceIdentity.Name, AllAccess);
            bool exists = service != IntPtr.Zero;
            if (!exists && Marshal.GetLastWin32Error() != 1060) return Foreign;
            try {
                if (exists) {
                    if (!Owned(service, owner)) return Foreign;
                    Status status;
                    if (!QueryServiceStatus(service, out status) || status.state != Stopped) return Busy;
                }
                string dir = ServiceIdentity.DirectoryPath, file = ServiceIdentity.ImagePath;
                bool present = Directory.Exists(dir);
                if (present && !SafeDirectory(dir)) return Foreign;
                if (remove) {
                    if (!exists) return 0;
                    if (!DeleteService(service)) return Registration;
                    if (present) {
                        File.Delete(file);
                        Directory.Delete(dir, false);
                    }
                    return 0;
                }
                if (!exists && present && File.Exists(file)) return Foreign;
                byte[] payload = Payload();
                if (payload == null) return BadImage;
                if (!present) {
                    var security = new DirectorySecurity();
                    security.SetSecurityDescriptorSddlForm(FilesAcl);
                    Directory.CreateDirectory(dir, security);
                    if (!SafeDirectory(dir)) return Foreign;
                }

                string nonce = Guid.NewGuid().ToString("N");
                string temp = Path.Combine(dir, nonce + ".tmp"), backup = Path.Combine(dir, nonce + ".bak");
                bool installed = false, committed = false;
                try {
                    var rules = new FileSecurity();
                    rules.SetSecurityDescriptorSddlForm(ImageAcl);
                    using (var target = new FileStream(temp, FileMode.CreateNew, FileSystemRights.Write,
                            FileShare.None, 4096, FileOptions.WriteThrough, rules)) {
                        target.Write(payload, 0, payload.Length);
                        target.Flush(true);
                    }
                    if (!Protected(File.GetAccessControl(temp)) || !PayloadMatches(File.ReadAllBytes(temp))) return BadImage;
                    if (File.Exists(file)) File.Replace(temp, file, backup);
                    else File.Move(temp, file);
                    installed = true;
                    if (!exists) {
                        service = CreateService(manager, ServiceIdentity.Name, ServiceIdentity.DisplayName,
                            AllAccess, OwnProcess, DemandStart, 1, ServiceIdentity.Command(owner),
                            null, IntPtr.Zero, null, null, null);
                        if (service == IntPtr.Zero) return Registration;
                    }
                    if (!Restrict(service, owner) || !Owned(service, owner)) return Registration;
                    // Marqueur de la version effectivement autorisée. Une mise à jour
                    // du client compatible conserve le service sans nouvelle élévation.
                    using (var parameters = Registry.LocalMachine.CreateSubKey(
                            @"SYSTEM\CurrentControlSet\Services\" + ServiceIdentity.Name + @"\Parameters"))
                    using (var sha = SHA256.Create()) {
                        parameters.SetValue("ImageSHA256", sha.ComputeHash(payload), RegistryValueKind.Binary);
                    }
                    committed = true;
                    return 0;
                } finally {
                    if (!committed) {
                        if (!exists && service != IntPtr.Zero) DeleteService(service);
                        if (installed) {
                            if (File.Exists(backup)) File.Replace(backup, file, null);
                            else File.Delete(file);
                        }
                    } else if (File.Exists(backup)) File.Delete(backup);
                    if (File.Exists(temp)) File.Delete(temp);
                    if (!present && !committed && Directory.GetFileSystemEntries(dir).Length == 0)
                        Directory.Delete(dir, false);
                }
            } finally { if (service != IntPtr.Zero) CloseServiceHandle(service); }
        }

        internal static int Main(string[] args) {
            if (args.Length != 2 || (args[0] != "install" && args[0] != "remove")) return Invalid;
            try {
                var owner = ServiceIdentity.Account(args[1]);
                using (var identity = WindowsIdentity.GetCurrent()) {
                    if (owner == null || !owner.Equals(identity.User)) return WrongAccount;
                    if (!new WindowsPrincipal(identity).IsInRole(WindowsBuiltInRole.Administrator)) return NotAdmin;
                }
                IntPtr manager = OpenSCManager(null, null, 3);
                if (manager == IntPtr.Zero) return Registration;
                try { return Apply(manager, args[0] == "remove", owner); }
                finally { CloseServiceHandle(manager); }
            } catch { return Files; }
        }
    }
}
