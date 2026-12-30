// Une session locale, lancée par le service à la demande ou par l'assistant.
// Le calcul des courbes et la propriété des profils restent dans Rust.
using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.IO.Pipes;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;

[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
[assembly: AssemblyTitle("Dendro App — Capteurs")]
[assembly: AssemblyCompany("Dendro Studios")]
[assembly: AssemblyProduct("Dendro App")]
namespace PanoramaHardware {
    internal static class Bridge {
        [DllImport("kernel32.dll")]
        private static extern bool GetNamedPipeServerProcessId(SafePipeHandle pipe, out uint pid);

        private static Assembly Resolve(object sender, ResolveEventArgs request) {
            var name = new AssemblyName(request.Name).Name;
            if (String.IsNullOrEmpty(name) || name.IndexOfAny(new char[]{'/', '\\', ':'}) >= 0) return null;
            var resources = Assembly.GetExecutingAssembly();
            using (var stream = resources.GetManifestResourceStream(name + ".dll")) {
                if (stream == null) return null;
                using (var buffer = new MemoryStream()) {
                    stream.CopyTo(buffer);
                    return Assembly.Load(buffer.ToArray());
                }
            }
        }

        public static int Main(string[] args) {
            CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
            AppDomain.CurrentDomain.AssemblyResolve += Resolve;
#if !SIMULATED
            if (args.Length == 2 && args[0] == ServiceIdentity.Mode)
                return SensorService.Host(args[1]);
#else
            if (args.Length == 4 && (args[3] == "simulate" || args[3] == "wrong-owner")) {
                using (var identity = WindowsIdentity.GetCurrent()) {
                    var owner = args[3] == "simulate" ? identity.User :
                        new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null);
                    return SensorService.Simulate(new string[]{args[0], args[1], args[2]}, owner);
                }
            }
#endif
            return Session(args, null);
        }

        internal static bool ValidRequest(string[] args) {
            Guid nonce;
            uint expected;
            return args != null && args.Length == 3 && (args[2] == "session" || args[2] == "read") &&
                Guid.TryParseExact(args[0], "N", out nonce) && nonce != Guid.Empty && args[0] == nonce.ToString("N") &&
                UInt32.TryParse(args[1], NumberStyles.None, CultureInfo.InvariantCulture, out expected) && expected > 4 &&
                expected.ToString(CultureInfo.InvariantCulture) == args[1];
        }

        internal static int Session(string[] args, SensorService service) {
            if (!ValidRequest(args)) return 2;
            uint expected = UInt32.Parse(args[1], CultureInfo.InvariantCulture);
            try {
                using (var pipe = new NamedPipeClientStream(".", "Panorama.Thermique." + args[0],
                    PipeDirection.InOut, PipeOptions.Asynchronous, TokenImpersonationLevel.Identification)) {
                    if (service != null && !service.Attach(pipe)) return 3;
                    pipe.Connect(5000);
                    uint server;
                    if (!GetNamedPipeServerProcessId(pipe.SafePipeHandle, out server) || server != expected ||
                        (service != null && !service.Authorized(pipe, server)))
                        return 3;
                    var transport = new Transport(pipe);
                    try {
                        Run(transport, args[2] == "read", service != null);
                        transport.WriteLine("OK");
                    } catch (Exception ex) {
                        string message = ex is InvalidOperationException ? ex.Message :
                            "Accès matériel interrompu. Vérifie PawnIO et les droits Windows.";
                        message = message.Replace('\n',' ').Replace('\r',' ');
                        transport.WriteLine("ERR " + message.Substring(0, Math.Min(message.Length, 200)));
                        return 4;
                    }
                }
                return 0;
            } catch { return 5; }
        }

        // Une seule requête ASCII à la fois. Ni ligne de taille arbitraire,
        // ni attente non bornée si le client ne lit plus les mesures.
        internal sealed class Transport {
            private readonly Stream wire;
            private readonly byte[] buffer = new byte[41];
            internal Transport(Stream stream) { wire = stream; }
            internal string ReadLine(int timeout) {
                var elapsed = Stopwatch.StartNew();
                int count = 0;
                while (count < buffer.Length) {
                    int remaining = timeout - (int)elapsed.ElapsedMilliseconds;
                    if (remaining <= 0) return null;
                    var read = wire.ReadAsync(buffer, count, buffer.Length - count);
                    if (!read.Wait(remaining) || read.Result == 0) return null;
                    int end = count + read.Result;
                    for (; count < end; ++count) {
                        byte b = buffer[count];
                        if (b == 10 && count + 1 == end)
                            return Encoding.ASCII.GetString(buffer, 0, count);
                        if (b < 32 || b > 126) throw new InvalidOperationException("Requête invalide.");
                    }
                }
                throw new InvalidOperationException("Requête trop longue.");
            }
            internal void WriteLine(string line) {
                byte[] bytes = Encoding.UTF8.GetBytes(line + "\n");
                if (bytes.Length > 8192 || !wire.WriteAsync(bytes, 0, bytes.Length).Wait(2000))
                    throw new IOException();
            }
        }

        // Échéance locale, indépendante du tube, de l'interface et de la
        // fréquence des lectures. Une ancienne minuterie déjà en file ne
        // doit jamais arrêter un nouveau test.
        private sealed class Locator : IDisposable {
            private readonly object gate = new object();
            private readonly Sensors hardware;
            private Timer timer;
            private int index = -1;
            private Exception failure;

            public Locator(Sensors hardware) { this.hardware = hardware; }

            public void Check() {
                lock (gate) {
                    if (failure != null)
                        throw new InvalidOperationException("Fin de localisation non confirmée.", failure);
                }
            }

            public bool Targets(int channel) {
                lock (gate) { return index == channel; }
            }

            public bool Start(int channel) {
                lock (gate) {
                    Check();
                    if (timer != null) return false;
                    Timer current = null;
                    current = new Timer(delegate {
                        lock (gate) {
                            if (timer != current) return;
                            try { End(); }
                            catch (Exception ex) { failure = ex; }
                        }
                    }, null, 5000, Timeout.Infinite);
                    timer = current;
                    if (!hardware.TryLocate(channel)) {
                        End();
                        return false;
                    }
                    index = channel;
                    return true;
                }
            }

            public void End() {
                lock (gate) {
                    Check();
                    if (timer == null) return;
                    timer.Dispose();
                    timer = null;
                    index = -1;
                    hardware.Unlocate();
                }
            }

            public void Dispose() { End(); }
        }

        // L'assembly de prise en charge est résolu après l'installation du résolveur.
        [MethodImpl(MethodImplOptions.NoInlining)]
        private static void Run(Transport output, bool readOnly, bool service) {
            using (var hardware = new Sensors())
            using (var locator = new Locator(hardware)) {
                output.WriteLine(service ? "READY DENDRO/1" : "READY");
                // Un parent fermé, bloqué ou une connexion perdue entraîne Dispose,
                // qui redonne les commandes modifiées à la carte mère.
                var lastRead = Stopwatch.StartNew();
                bool armed = false, measured = false;
                while (true) {
                    int budget = armed ? 4500 - (int)lastRead.ElapsedMilliseconds : 4500;
                    string request = output.ReadLine(budget);
                    if (request == null || request == "stop") return;
                    if (readOnly && request != "read") throw new InvalidOperationException("Diagnostic en lecture seule.");
                    locator.Check();
                    if (request == "reset") {
                        locator.End();
                        hardware.Restore();
                        armed = measured = false;
                    } else if (request == "idle" && !armed) {
                        locator.End();
                        measured = false;
                    } else if (request == "unlocate") {
                        locator.End();
                    } else if (request.StartsWith("locate ", StringComparison.Ordinal)) {
                        if (request.Length != 8 || request[7] < '0' || request[7] > '5' ||
                            !measured || lastRead.ElapsedMilliseconds >= 2000 ||
                            !locator.Start(request[7] - '0')) {
                            // Un refus sans écriture laisse les autres régulations en place.
                            output.WriteLine("ERR Localisation refusée. Vérifie le canal et les mesures.");
                            continue;
                        }
                    } else if (request == "read") {
                        var sample = hardware.Read();
                        lastRead.Restart();
                        measured = true;
                        output.WriteLine(sample);
                        continue;
                    } else {
                        int index, role, duty;
                        var parts = request.Split(' ');
                        if (parts.Length != 4 || parts[0] != "set" ||
                            !Int32.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out index) || index > 6 ||
                            !Int32.TryParse(parts[2], NumberStyles.None, CultureInfo.InvariantCulture, out role) || role > 6 ||
                            !Int32.TryParse(parts[3], NumberStyles.None, CultureInfo.InvariantCulture, out duty) ||
                            duty < (role == 6 || index == 6 ? 80 : role >= 4 ? 50 : 40) ||
                            !measured || duty > 100 || lastRead.ElapsedMilliseconds >= 2500)
                            throw new InvalidOperationException("Consigne invalide ou trop tardive.");
                        if (locator.Targets(index)) {
                            output.WriteLine("ERR Arrête la localisation avant de régler cette sortie.");
                            continue;
                        }
                        hardware.Set(index,role,duty);
                        armed = true;
                    }
                    output.WriteLine("OK");
                }
            }
        }
    }
}
