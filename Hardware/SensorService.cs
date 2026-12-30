// Service à la demande. Aucune écoute persistante, aucun chemin, exécutable,
// profil ou réglage fourni par l'application ne passe au gestionnaire de services.
using System;
using System.IO;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.ServiceProcess;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace PanoramaHardware {
    internal sealed class SensorService : ServiceBase {
        private readonly SecurityIdentifier owner;
        private readonly object gate = new object();
        private readonly ManualResetEvent finished = new ManualResetEvent(true);
        private bool closing;
        private NamedPipeClientStream connection;

        private SensorService(SecurityIdentifier account) {
            owner = account;
            ServiceName = ServiceIdentity.Name;
            CanStop = CanShutdown = true;
            AutoLog = false;
        }

#if !SIMULATED
        internal static int Host(string account) {
            var sid = ServiceIdentity.Account(account);
            using (var identity = WindowsIdentity.GetCurrent()) {
                if (sid == null || !identity.IsSystem || Environment.UserInteractive ||
                    !String.Equals(typeof(SensorService).Assembly.Location, ServiceIdentity.ImagePath,
                        StringComparison.OrdinalIgnoreCase)) return 6;
            }
            using (var service = new SensorService(sid)) {
                ServiceBase.Run(service);
            }
            return 0;
        }
#else
        // Ce banc ne s'enregistre jamais auprès du SCM. Seule la classe
        // Sensors simulée est présente dans le fichier de test.
        internal static int Simulate(string[] args, SecurityIdentifier account) {
            using (var service = new SensorService(account)) {
                return Bridge.Session(args, service);
            }
        }
#endif
        protected override void OnStart(string[] args) {
            if (!Bridge.ValidRequest(args)) throw new InvalidOperationException();
            finished.Reset();
            var task = new Thread(delegate() {
                try { Bridge.Session(args, this); }
                finally {
                    bool selfStop;
                    lock (gate) {
                        connection = null;
                        selfStop = !closing;
                        finished.Set();
                    }
                    // Ne pas faire attendre OnStop sur le thread qui l'appelle.
                    if (selfStop) Stop();
                }
            });
            task.IsBackground = true;
            task.Name = "Dendro Capteurs";
            task.Start();
        }

        internal bool Attach(NamedPipeClientStream pipe) {
            lock (gate) {
                if (closing || connection != null) return false;
                connection = pipe;
                return true;
            }
        }

        [DllImport("kernel32.dll")]
        private static extern bool GetNamedPipeServerSessionId(SafePipeHandle pipe, out uint session);
        [DllImport("kernel32.dll")]
        private static extern IntPtr OpenProcess(uint mask, bool inherit, uint id);
        [DllImport("advapi32.dll")]
        private static extern bool OpenProcessToken(IntPtr process, uint mask, out IntPtr token);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern bool QueryFullProcessImageName(IntPtr process, uint flags, StringBuilder image, ref int length);
        [DllImport("kernel32.dll")]
        private static extern bool CloseHandle(IntPtr handle);

        // Le SID du serveur du tube doit correspondre au SID de l'ACL du
        // service. N'ouvre aucun fichier de l'utilisateur avec les droits SYSTEM.
        internal bool Authorized(NamedPipeClientStream pipe, uint id) {
            uint session;
            if (!GetNamedPipeServerSessionId(pipe.SafePipeHandle, out session) || session == 0) return false;
            IntPtr process = OpenProcess(0x1000, false, id); // PROCESS_QUERY_LIMITED_INFORMATION
            if (process == IntPtr.Zero) return false;
            try {
                IntPtr token;
                if (!OpenProcessToken(process, 8, out token)) return false; // TOKEN_QUERY
                try {
                    using (var caller = new WindowsIdentity(token)) {
                        if (!owner.Equals(caller.User)) return false;
                    }
                } finally { CloseHandle(token); }
#if !SIMULATED
                // Contrôle de cohérence supplémentaire. La frontière
                // d'autorisation est le compte Windows, pas le nom du fichier.
                var image = new StringBuilder(32768);
                int length = image.Capacity;
                if (!QueryFullProcessImageName(process, 0, image, ref length) ||
                    !String.Equals(Path.GetFileName(image.ToString()), "DendroApp.exe", StringComparison.OrdinalIgnoreCase))
                    return false;
#endif
                return true;
            } finally { CloseHandle(process); }
        }

        protected override void OnShutdown() { OnStop(); }

        protected override void OnStop() {
            NamedPipeClientStream pipe;
            lock (gate) {
                closing = true;
                pipe = connection;
            }
            // Une lecture bloquée s'interrompt. Le thread de mesure sort de
            // ses blocs using et restitue chaque sortie avant l'arrêt normal.
            if (pipe != null) pipe.Dispose();
            if (!finished.WaitOne(9000)) ExitCode = 1460;
        }

        protected override void Dispose(bool disposing) {
            if (disposing) finished.Dispose();
            base.Dispose(disposing);
        }
    }
}
