// Pont x64 dédié à la TUF GAMING B850-PLUS WIFI. LHM gère le NCT6701D
// via PawnIO. Aucun accès direct aux registres, aucune installation ici.
using System;
using System.Diagnostics;
using System.Globalization;
using System.Text;
using LibreHardwareMonitor.Hardware;
using LibreHardwareMonitor.PawnIo;

namespace PanoramaHardware
{
    internal sealed class Sensors : IDisposable
    {
        private const int Count = 7;
        private const string Chip = "/lpc/nct6701d/0";
        private const string Busy = "Ferme Fan Control et Fan Xpert avant de gérer la ventilation.";
        private const string NoData = "Mesure du processeur absente ou trop ancienne.";
        private static readonly CultureInfo Culture = CultureInfo.InvariantCulture;

        // Dans LHM 0.9.6, SetSoftware déclenche d'abord le changement de mode
        // avec l'ancienne valeur. On initialise cette valeur à 100 % au lieu
        // de zéro, sans activer le mode logiciel ni relire un profil.
        private sealed class VolatileSettings : ISettings
        {
            public bool Contains(string key) { return false; }
            public void SetValue(string key, string value) { }
            public void Remove(string key) { }
            public string GetValue(string key, string fallback)
            {
                return key.StartsWith(Chip + "/control/", StringComparison.Ordinal)
                    && key.EndsWith("/control/value", StringComparison.Ordinal)
                    ? "100" : fallback;
            }
        }

        private sealed class Channel
        {
            public IControl Control;
            public int? Rpm;
            public int? Duty;
            public bool Active;
            public int Target;
            public int Role;
            public int Mismatches;
            public bool Hot;
        }

        private readonly object gate = new object();
        private readonly Channel[] channels = new Channel[Count];
        private readonly Computer computer;
        private readonly System.Threading.Mutex owner;
        private readonly Stopwatch clock = Stopwatch.StartNew();
        private IHardware chip;
        private IHardware cpu;
        private IHardware gpu;
        private Channel locating;
        private float? temperature;
        private long measuredAt;
        private bool disposed;

        public Sensors()
        {
            if (!Environment.Is64BitProcess || typeof(Computer).Assembly.GetName().Version != new Version(0, 9, 6, 0))
                throw new InvalidOperationException("Le pont requiert LibreHardwareMonitor 0.9.6 sous Windows x64.");
            CheckConflict();
            if (!PawnIo.IsInstalled)
                throw new InvalidOperationException("PawnIO est requis pour accéder à la carte mère.");
            bool created;
            owner = new System.Threading.Mutex(false, @"Global\Panorama.G9.NCT6701D", out created);
            if (!created) {
                owner.Dispose();
                throw new InvalidOperationException("Une autre session utilise déjà les capteurs.");
            }
            try
            {
                computer = new Computer(new VolatileSettings());
                // Sans aucun groupe activé, vérifier le SMBIOS avant la
                // détection des contrôleurs de la carte mère par LHM.
                computer.Open();
                BaseBoardInformation board = computer.SMBios.Board;
                if (board == null ||
                    !String.Equals(board.ManufacturerName, "ASUSTeK COMPUTER INC.", StringComparison.OrdinalIgnoreCase) ||
                    !String.Equals(board.ProductName, "TUF GAMING B850-PLUS WIFI", StringComparison.OrdinalIgnoreCase))
                    throw new InvalidOperationException("Cette carte mère ne correspond pas à la TUF GAMING B850-PLUS WIFI.");

                computer.IsMotherboardEnabled = true;
                foreach (IHardware item in computer.Hardware)
                {
                    if (item.HardwareType != HardwareType.Motherboard) continue;
                    foreach (IHardware child in item.SubHardware)
                    {
                        if (child.HardwareType != HardwareType.SuperIO) continue;
                        if (chip != null || child.Identifier.ToString() != Chip)
                            throw new InvalidOperationException("Contrôleur de ventilation inattendu.");
                        chip = child;
                    }
                }
                if (chip == null)
                    throw new InvalidOperationException("Nuvoton NCT6701D indisponible. Vérifie PawnIO et les droits du pont.");

                foreach (ISensor s in chip.Sensors)
                {
                    if (s.SensorType != SensorType.Control) continue;
                    if (s.Index < 0 || s.Index >= Count || channels[s.Index] != null || s.Control == null
                        || s.Control.ControlMode != ControlMode.Undefined || s.Control.SoftwareValue != 100f)
                        throw new InvalidOperationException("État initial du contrôleur non reconnu.");
                    channels[s.Index] = new Channel { Control = s.Control };
                }
                if (Array.Exists(channels, c => c == null))
                    throw new InvalidOperationException("Les sept canaux du NCT6701D ne sont pas tous disponibles.");

                computer.IsCpuEnabled = true;
                computer.IsGpuEnabled = true;
                foreach (IHardware item in computer.Hardware)
                {
                    if (item.HardwareType == HardwareType.Cpu) cpu = item;
                    if (item.HardwareType == HardwareType.GpuNvidia && gpu == null) gpu = item;
                }
            }
            catch
            {
                try { if (computer != null) computer.Close(); }
                finally { owner.Dispose(); }
                throw;
            }
        }

        private static void CheckConflict()
        {
            Process[] all = Process.GetProcesses();
            try
            {
                foreach (Process p in all)
                {
                    string name = p.ProcessName;
                    if (name.Equals("FanControl", StringComparison.OrdinalIgnoreCase)
                        || name.Equals("FanControl.Service", StringComparison.OrdinalIgnoreCase)
                        || name.Equals("FanControlService", StringComparison.OrdinalIgnoreCase)
                        || name.Equals("AsusFanControlService", StringComparison.OrdinalIgnoreCase)
                        || name.Equals("ArmouryFanControlService", StringComparison.OrdinalIgnoreCase)
                        || name.IndexOf("FanXpert", StringComparison.OrdinalIgnoreCase) >= 0)
                        throw new InvalidOperationException(Busy);
                }
            }
            finally
            {
                foreach (Process p in all) p.Dispose();
            }
        }

        private static bool Valid(float? value, float min, float max)
        {
            return value >= min && value <= max; // rejette également null, NaN et les infinis
        }

        private struct Reading
        {
            public float? Temperature;
            public float? Watts;
            public float? Mhz;
        }

        private static Reading Measure(IHardware device, bool processor)
        {
            Reading result = new Reading();
            if (device == null) return result;
            // Min est remis à jour lors de chaque nouvelle affectation.
            // Le vérifier évite de considérer une ancienne valeur comme fraîche
            // si le pilote n'a pas pu actualiser la température.
            foreach (ISensor s in device.Sensors)
            {
                s.ValuesTimeWindow = TimeSpan.Zero;
                if (s.SensorType == SensorType.Temperature ||
                    (!processor && (s.SensorType == SensorType.Power || s.SensorType == SensorType.Clock)))
                    s.ResetMin();
            }
            device.Update();
            foreach (ISensor s in device.Sensors)
            {
                if (!s.Min.HasValue) continue;
                if (s.SensorType == SensorType.Temperature && !result.Temperature.HasValue &&
                    Valid(s.Value, 1, 130) &&
                    (processor ? (s.Name == "Core (Tctl/Tdie)" || s.Name == "CPU Package") : s.Name == "GPU Core"))
                {
                    result.Temperature = s.Value;
                    if (processor) break;
                }
                // Données d’affichage facultatives issues de la même lecture NVIDIA.
                // LHM 0.9.6 exprime « GPU Package » en watts et « GPU Board Power » en pourcentage.
                if (!processor && s.SensorType == SensorType.Power && s.Name == "GPU Package" &&
                    Valid(s.Value, 0, 5000)) result.Watts = s.Value;
                if (!processor && s.SensorType == SensorType.Clock && s.Name == "GPU Core" &&
                    Valid(s.Value, 1, 20000)) result.Mhz = s.Value;
            }
            return result;
        }

        private static void Verify(Channel c, int index, float? cpuTemp)
        {
            if (!c.Active) return;
            if (!cpuTemp.HasValue) throw new InvalidOperationException(NoData);
            if (!(c.Rpm > 0) || !c.Duty.HasValue)
                throw new InvalidOperationException("Vitesse perdue sur le canal " + (index + 1) + ".");
            // La première lecture à 85 °C laisse la boucle de contrôle
            // répondre immédiatement. Au cycle suivant 100 % est obligatoire.
            if (cpuTemp >= 85 && c.Target < 100)
            {
                if (c.Hot) throw new InvalidOperationException("Le processeur est chaud et la consigne reste inférieure à 100 %.");
                c.Hot = true;
            }
            else c.Hot = false;

            // Une affectation acceptée par IControl ne garantit pas la
            // transmission effective. Tolérer une lecture de transition.
            if (Math.Abs(c.Duty.Value - c.Target) <= 3) c.Mismatches = 0;
            else if (++c.Mismatches >= 2)
                throw new InvalidOperationException("Consigne non confirmée sur le canal " + (index + 1) + ".");
        }

        public string Read()
        {
            lock (gate)
            {
                if (disposed) throw new ObjectDisposedException("Sensors");
                temperature = null;
                CheckConflict();
                long start = clock.ElapsedMilliseconds;
                Reading graphics = Measure(gpu, false);
                float? cpuTemp = Measure(cpu, true).Temperature;
                // SuperIOHardware peut conserver la dernière vitesse affichée
                // si le tachymètre cesse de fournir des valeurs.
                foreach (ISensor s in chip.Sensors)
                    if (s.SensorType == SensorType.Fan || s.SensorType == SensorType.Control) s.ResetMin();
                chip.Update();
                foreach (Channel c in channels) { c.Rpm = null; c.Duty = null; }
                foreach (ISensor s in chip.Sensors)
                {
                    s.ValuesTimeWindow = TimeSpan.Zero;
                    if (s.Index < 0 || s.Index >= Count || !s.Min.HasValue) continue;
                    Channel c = channels[s.Index];
                    float? v = s.Value;
                    if (s.SensorType == SensorType.Fan && Valid(v, 0, 30000))
                        c.Rpm = (int)Math.Round(v.Value);
                    if (s.SensorType == SensorType.Control && Valid(v, 0, 100))
                        c.Duty = (int)Math.Round(v.Value);
                }

                StringBuilder json = new StringBuilder(360);
                json.Append("{\"cpu\":").Append(cpuTemp.HasValue ? cpuTemp.Value.ToString("R", Culture) : "null");
                json.Append(",\"gpu\":").Append(graphics.Temperature.HasValue ? graphics.Temperature.Value.ToString("R", Culture) : "null");
                json.Append(",\"gpu_watts\":").Append(graphics.Watts.HasValue ? graphics.Watts.Value.ToString("R", Culture) : "null");
                json.Append(",\"gpu_mhz\":").Append(graphics.Mhz.HasValue ? graphics.Mhz.Value.ToString("R", Culture) : "null");
                json.Append(",\"channels\":[");
                for (int i = 0; i < Count; ++i)
                {
                    Channel c = channels[i];
                    Verify(c, i, cpuTemp);
                    if (i > 0) json.Append(',');
                    json.Append("{\"index\":").Append(i)
                        .Append(",\"rpm\":").Append(c.Rpm.HasValue ? c.Rpm.Value.ToString(Culture) : "null")
                        .Append(",\"duty\":").Append(c.Duty.HasValue ? c.Duty.Value.ToString(Culture) : "null")
                        .Append('}');
                }
                if (clock.ElapsedMilliseconds - start >= 2000) throw new InvalidOperationException(NoData);
                temperature = cpuTemp;
                measuredAt = start;
                return json.Append("]}").ToString();
            }
        }

        public void Set(int index, int role, int duty)
        {
            lock (gate)
            {
                if (disposed) throw new ObjectDisposedException("Sensors");
                if (index < 0 || index >= Count || role < 0 || role >= Count)
                    throw new ArgumentOutOfRangeException("index", "Canal ou emplacement inconnu.");
                int minimum = role == 6 || index == 6 ? 80 : role >= 4 ? 50 : 40;
                if (duty < minimum || duty > 100)
                    throw new ArgumentOutOfRangeException("duty", "Consigne hors limites.");
                Channel c = channels[index];
                if (c == locating)
                    throw new InvalidOperationException("Arrête la localisation de cette sortie avant de la régler.");
                if (c.Active && c.Role != role)
                    throw new InvalidOperationException("Rétablis le canal avant de changer son rôle.");
                if (!c.Active) CheckConflict();
                if (!temperature.HasValue || clock.ElapsedMilliseconds - measuredAt >= 2000)
                    throw new InvalidOperationException(NoData);
                if (temperature >= 85 && duty != 100)
                    throw new InvalidOperationException("À partir de 85 °C, choisis 100 %.");
                if (!(c.Rpm > 0) || !c.Duty.HasValue)
                    throw new InvalidOperationException("La vitesse du canal n’est pas confirmée.");
                if (c.Active && c.Target == duty) return;
                if (!c.Active && c.Control.SoftwareValue != 100f)
                    throw new InvalidOperationException("Le canal n’est pas prêt pour une nouvelle consigne.");
                // Marquer le canal avant l'appel pour restaurer même si LHM
                // échoue en cours de changement de mode.
                c.Active = true;
                c.Role = role;
                c.Target = duty;
                c.Control.SetSoftware(duty);
            }
        }

        public bool TryLocate(int index)
        {
            lock (gate)
            {
                if (disposed) throw new ObjectDisposedException("Sensors");
                // Canal 7 réservé à la pompe sur ce montage. Le régime seul
                // ne suffit pas à reconnaître le branchement physique.
                if (locating != null || index < 0 || index >= 6 || !temperature.HasValue ||
                    temperature >= 75 || clock.ElapsedMilliseconds - measuredAt >= 2000) return false;
                Channel c = channels[index];
                if (c.Active || !(c.Rpm > 0 && c.Rpm < 2800) || !c.Duty.HasValue) return false;
                // Même validation, surveillance et restitution qu'une commande
                // normale, sans remplacer les commandes des autres sorties.
                Set(index, 0, 100);
                locating = c;
                return true;
            }
        }

        public void Unlocate()
        {
            lock (gate)
            {
                if (locating == null) return;
                Release(locating);
                // L'ancienne mesure à 100 % ne vaut plus pour cette sortie.
                locating.Rpm = null;
                locating.Duty = null;
                locating = null;
            }
        }

        private static void Release(Channel c)
        {
            // Réarmer la consigne en mémoire pour éviter la reprise
            // d'une ancienne valeur lors de la prochaine activation.
            try
            {
                if (c.Control.ControlMode == ControlMode.Software && c.Control.SoftwareValue != 100f)
                    c.Control.SetSoftware(100);
            }
            finally { c.Control.SetDefault(); }
            c.Active = false;
            c.Mismatches = 0;
            c.Hot = false;
        }

        public void Restore()
        {
            lock (gate)
            {
                temperature = null;
                locating = null;
                Exception failure = null;
                foreach (Channel c in channels)
                {
                    if (!c.Active) continue;
                    try { Release(c); }
                    catch (Exception e) { failure = e; }
                }
                if (failure != null)
                    throw new InvalidOperationException("Retour au réglage initial non confirmé.", failure);
            }
        }

        public void Dispose()
        {
            lock (gate)
            {
                if (disposed) return;
                disposed = true;
                try { Restore(); }
                finally { try { computer.Close(); } finally { owner.Dispose(); } }
            }
        }
    }
}
