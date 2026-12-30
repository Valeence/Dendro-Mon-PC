// Le nom, le chemin et la version du protocole ne viennent jamais d'une
// commande du client. L'identité autorisée est fixée par l'installation.
using System;
using System.IO;
using System.Security.Principal;

namespace PanoramaHardware {
    internal static class ServiceIdentity {
        internal const string Name = "DendroCapteurs";
        internal const string DisplayName = "Dendro App — Capteurs";
        internal const string Mode = "--service-v1";
        internal const string Image = "Dendro.Capteurs.exe";

        internal static string DirectoryPath {
            get {
                string root = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
                if (String.IsNullOrEmpty(root) || !Path.IsPathRooted(root))
                    throw new InvalidOperationException();
                return Path.Combine(root, "Dendro Capteurs");
            }
        }
        internal static string ImagePath { get { return Path.Combine(DirectoryPath, Image); } }

        internal static string Command(SecurityIdentifier owner) {
            return "\"" + ImagePath + "\" " + Mode + " " + owner.Value;
        }

        internal static SecurityIdentifier Account(string value) {
            if (String.IsNullOrEmpty(value) || value.Length > 184) return null;
            try {
                var sid = new SecurityIdentifier(value);
                if (sid.IsAccountSid() && sid.Value == value) return sid;
            } catch (ArgumentException) { }
            return null;
        }
    }
}
