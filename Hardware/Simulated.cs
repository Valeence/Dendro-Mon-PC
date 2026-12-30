// Compilé uniquement dans le banc de tests. Aucune DLL ni aucun pilote matériel.
using System;
using System.Diagnostics;
namespace PanoramaHardware {
    internal sealed class Sensors : IDisposable {
        private readonly object gate = new object();
        private readonly int[] initial = { 47, 52, 0, 0, 0, 0, 84 };
        private readonly int[] duty = new int[7];
        private readonly bool[] active = new bool[7];
        private readonly Stopwatch sample = new Stopwatch();
        private int locating = -1;
        private readonly bool[] stale = new bool[7];

        public Sensors() { Restore(); }

        public string Read() {
            lock (gate) {
                sample.Restart();
                Array.Clear(stale, 0, stale.Length);
                return "{\"cpu\":47,\"gpu\":41,\"gpu_watts\":61.5,\"gpu_mhz\":1290,\"channels\":[" +
                    "{\"index\":0,\"rpm\":800,\"duty\":" + duty[0] + "}," +
                    "{\"index\":1,\"rpm\":920,\"duty\":" + duty[1] + "}," +
                    "{\"index\":2,\"rpm\":0,\"duty\":0}," +
                    "{\"index\":6,\"rpm\":3100,\"duty\":" + duty[6] + "}]}";
            }
        }

        private bool Available(int index) {
            return (index == 0 || index == 1 || index == 6) && sample.IsRunning &&
                sample.ElapsedMilliseconds < 2000 && !stale[index];
        }

        public void Set(int index, int role, int next) {
            lock (gate) {
                if (!Available(index) || index == locating)
                    throw new InvalidOperationException("Canal indisponible.");
                duty[index] = next;
                active[index] = true;
            }
        }

        public bool TryLocate(int index) {
            lock (gate) {
                if (!Available(index) || index == 6 || locating != -1 || active[index]) return false;
                Set(index, 0, 100);
                locating = index;
                return true;
            }
        }

        public void Unlocate() {
            lock (gate) {
                if (locating == -1) return;
                duty[locating] = initial[locating];
                active[locating] = false;
                stale[locating] = true;
                locating = -1;
            }
        }

        public void Restore() {
            lock (gate) {
                Array.Copy(initial, duty, initial.Length);
                Array.Clear(active, 0, active.Length);
                Array.Clear(stale, 0, stale.Length);
                locating = -1;
                sample.Reset();
            }
        }
        public void Dispose() { Restore(); }
    }
}
