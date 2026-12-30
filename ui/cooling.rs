use super::*;
use crate::cooling::{Action as F, Cooling, Mode, ServiceChange, ServiceState, SCENE};
const WARM: Ink = 0xffb676;
const CYAN: Ink = 0x8bcfff;
const DARK: Ink = 0x0b0b0a;
const COUNTDOWN: Box2 = [815, 655, 338, 5];

const ZOOM: Box2 = [391, 518, 54, 34];

pub(super) fn paint_zoom(canvas: &mut Canvas, zoom: f32, home: Option<Box2>) {
    let (b, size) = if let Some(b) = home {
        let [x, y, w, h] = b;
        canvas.panel(
            [x - 2, y - 2, w + 4, h + 4],
            6,
            super::console::TILE,
            0x363634,
        );
        (b, 210)
    } else {
        (ZOOM, -13)
    };
    canvas.mid(b, format!("{:.0} %", zoom * 100.), size, WHITE);
}

fn countdown(remaining: f32) -> tiny_skia::Pixmap {
    let [_, _, w, h] = COUNTDOWN;
    let width = (w as f32 * remaining / crate::cooling::locate::LENGTH.as_secs_f32()).round();
    Canvas::progress(w, h, width as i32, DARK, EDGE, ACCENT)
}

impl View {
    pub(super) fn pc_zoom_label(&mut self, zoom: f32) {
        let mut c = self.surface.canvas();
        // Un pixel de marge évite d'échantillonner le fond du panneau
        // au bord de la zone quand le facteur DPI n'est pas entier.
        let home = match self.layout {
            LayoutKind::Home | LayoutKind::HomeDetail => Some(super::console::HOME_ZOOM),
            LayoutKind::HomeEditor => {
                let mut b = super::console::HOME_ZOOM;
                b[1] -= 211;
                Some(b)
            }
            _ => None,
        };
        let b = home.unwrap_or(ZOOM);
        let [x, y, w, h] = b;
        c.rect([x - 3, y - 3, w + 6, h + 6], 0, DARK);
        paint_zoom(&mut c, zoom, home);
        self.surface.repaint(c, &[b]);
    }
    // Utilise l’animation existante du boîtier, sans relire les capteurs.
    pub(super) fn pc_tick_countdown(&mut self, c: &Cooling) -> Option<windows_sys::Win32::Foundation::RECT> {
        if !c.mapping_open {
            return None;
        }
        let remaining = c
            .trial?
            .deadline()?
            .saturating_duration_since(std::time::Instant::now());
        Some(
            self.surface
                .patch(COUNTDOWN, &countdown(remaining.as_secs_f32())),
        )
    }
}
impl Panel {
    pub(super) fn inspection(&mut self, app: &App) {
        let c = &app.cooling;
        let editor = c.build.editor;
        let detail = match self.hover {
            Some(A::Fan(F::Rotate | F::Pan)) => {
                "Glisser : tourner   ·   Clic droit : déplacer   ·   Molette : zoom"
            }
            Some(A::Fan(F::Home)) => "Rétablir l’angle, le zoom et la position",
            Some(A::Fan(F::Zoom(_))) => "Zoom   ·   Utilise aussi la molette sur le boîtier",
            Some(A::Fan(F::Pause)) => "Suspendre ou reprendre l’animation",
            _ if app.inventory.busy() && !(cfg!(test) && c.live.is_some()) => {
                "Lecture de la configuration Windows…"
            }
            _ if app.inventory.error.is_some() => {
                "Inventaire indisponible   ·   Actualise les composants"
            }
            _ => "Sélectionne une pièce pour l’observer en détail.",
        };
        if editor.is_some() {
            self.title(
                "Ma configuration",
                "Aperçu en direct   ·   Tes réglages de ventilation restent inchangés.",
            );
        } else {
            self.title("Ma tour 3D", detail);
            for (x, name, mode) in [(793, "CPU", Mode::Cpu), (924, "GPU", Mode::Gpu)] {
                let reading = c.temperature(mode);
                self.c.rect([x, 56, 120, 42], 10, CARD);
                self.c.text([x + 13, 56, 36, 42], name, -12, SUB);
                self.c.right(
                    [x + 48, 56, 58, 42],
                    reading.map_or("— °C".into(), |v| format!("{v:.0} °C")),
                    -16,
                    if reading.is_some_and(|t| t >= 80.) {
                        WARM
                    } else if mode == Mode::Cpu {
                        ACCENT
                    } else {
                        CYAN
                    },
                );
            }
        }
        self.c.panel([287, 117, 446, 444], 14, DARK, EDGE);
        self.c.animated_sprite(SCENE, &c.frame());
        self.bind(SCENE, A::Fan(F::Rotate));
        self.icon([295, 518, 30, 34], '\u{e76b}', 14, A::Fan(F::Spin(-10)));
        self.icon([326, 518, 30, 34], '\u{e76c}', 14, A::Fan(F::Spin(10)));
        self.c.rect([358, 525, 1, 20], 0, EDGE);
        for (x, label, delta) in [(361, "−", -120), (445, "+", 120)] {
            let b = [x, 518, 30, 34];
            if self.bind(b, A::Fan(F::Zoom(delta))) {
                self.c.rect(b, 7, EDGE);
            }
            self.c.mid(b, label, 20, SOFT);
        }
        self.bind(ZOOM, A::Fan(F::Home));
        paint_zoom(&mut self.c, c.view.zoom, None);
        self.icon([477, 518, 32, 34], '\u{e72c}', 15, A::Fan(F::Home));
        self.icon(
            [511, 518, 32, 34],
            if c.paused { '\u{e768}' } else { '\u{e769}' },
            15,
            A::Fan(F::Pause),
        );
        let flow = [553, 518, 166, 34];
        if let Some(tab) = editor {
            self.chip(flow, "Recentrer", A::Fan(F::Home), false, true);
            self.configuration(app, tab);
            return;
        }
        self.chip(
            flow,
            "Vue d’ensemble",
            A::Fan(F::Component(crate::chassis::Part::Case)),
            c.view.part == crate::chassis::Part::Case,
            true,
        );
        self.components(c);
    }

    fn components(&mut self, c: &Cooling) {
        use crate::chassis::Part;
        use crate::configuration::{Action as M, Source};
        let build = &c.build;
        let (page, pages) = build.page();
        let start = build.page_start(page);
        let end = build.page_start(page + 1).min(build.rows.len());
        let part = c.view.part;
        for (i, piece) in build.rows[start..end].iter().enumerate() {
            let p = piece.part;
            let y = 117 + i as i32 * 56;
            let b = [748, y, 296, 53];
            let hover = self.bind(
                b,
                if page == 0 {
                    A::Fan(F::Component(p))
                } else {
                    A::Model(M::Row(start + i))
                },
            );
            let active = start + i == build.active;
            if active {
                self.c.panel(b, 10, ACCENT_BG, 0x346458)
            } else if hover {
                self.c.rect(b, 10, CARD)
            }
            let category = piece.category();
            let model = &piece.title;
            self.c.text(
                [765, y + 4, 241, 23],
                category,
                -14,
                if active { ACCENT } else { WHITE },
            );
            self.c.text(
                [765, y + 26, 251, 21],
                model,
                13,
                if active { SOFT } else { SUB },
            );
            self.c.glyph(
                [1006, y + 9, 26, 34],
                '\u{e76c}',
                12,
                if active { ACCENT } else { FADE },
            );
        }
        self.button(
            [749, 517, 89, 41],
            "Inventaire",
            A::ShowHardware,
            false,
            true,
        );
        self.button(
            [846, 517, 78, 41],
            if page + 1 == pages && pages > 1 {
                format!("‹  {pages} / {pages}")
            } else {
                format!("{} / {pages}  ›", page + 1)
            },
            A::Model(M::Next),
            false,
            pages > 1,
        );
        self.button(
            [932, 517, 112, 41],
            "Terminé",
            A::Fan(F::Inspect),
            true,
            true,
        );
        let current = build.current();
        self.c.panel([288, 575, 756, 171], 14, DARK, EDGE);
        self.c.text([308, 585, 540, 32], &current.title, -19, WHITE);
        self.c.text([309, 620, 707, 26], &current.detail, 13, SOFT);
        self.chip(
            [865, 584, 159, 34],
            "Personnaliser",
            A::Model(M::Edit),
            true,
            true,
        );
        let source = if matches!(part, Part::Front | Part::Rear) && build.rig.reference(part) {
            "CAO Noctua simplifiée"
        } else {
            current.source.label()
        };
        self.c.right(
            [700, 659, 323, 29],
            source,
            -12,
            match current.source {
                Source::Detected | Source::Catalogue => ACCENT,
                Source::Missing => WARM,
                _ => CYAN,
            },
        );
        self.c.rect([308, 656, 716, 1], 0, EDGE);
        self.c.text([308, 665, 718, 21], "ANGLES DE VUE", -11, SUB);
        let front = if matches!(part, Part::Front | Part::Rear | Part::Memory) {
            90
        } else {
            0
        };
        for (i, (name, yaw, pitch)) in [
            ("Face", front, 0),
            ("Trois quarts", if front == 90 { 55 } else { 35 }, 20),
            ("Dessus", front, 74),
            ("Dessous", front, -74),
            ("Dos", front - 180, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let current = (c.view.yaw - yaw as f32).rem_euclid(360.) < 0.01
                && (c.view.pitch - pitch as f32).abs() < 0.01;
            self.chip(
                [308 + i as i32 * 145, 691, 136, 38],
                name,
                A::Fan(F::Angle(yaw, pitch)),
                current,
                true,
            );
        }
    }
    pub(super) fn sensor_status(&self, c: &Cooling) -> (&'static str, Ink) {
        if cfg!(test) && c.live.is_some() && !c.connected() {
            ("Simulé", CYAN)
        } else if c.connecting {
            ("Connexion…", SUB)
        } else if c.error.is_some() {
            ("À vérifier", WARM)
        } else if c.active() {
            ("Actif", ACCENT)
        } else if c.connected() {
            ("Connecté", 0x84d8bd)
        } else {
            ("Hors ligne", SUB)
        }
    }

    pub(super) fn options(&mut self, c: &Cooling) {
        self.c
            .text([799, 44, 324, 41], "Réglages de ventilation", -24, WHITE);
        self.icon([1130, 47, 39, 38], '\u{e711}', 15, A::Fan(F::Startup));

        let (status, ink) = self.sensor_status(c);
        self.c
            .panel([799, 103, 370, 84], 12, super::console::TILE, EDGE);
        self.c.text([817, 115, 180, 27], "Capteurs", -17, WHITE);
        self.c.dot(822, 159, 4, ink);
        self.c.text(
            [835, 145, 165, 26],
            if c.active() && c.error.is_none() {
                "Pilotage actif"
            } else {
                status
            },
            14,
            ink,
        );
        let connected = c.connected() || cfg!(test) && c.live.is_some();
        let (action, label) = if connected {
            (F::Disconnect, "Déconnecter")
        } else if c.connecting {
            (F::Connect, "Connexion…")
        } else {
            (F::Connect, "Connecter")
        };
        self.button(
            [1014, 125, 139, 40],
            label,
            A::Fan(action),
            !connected,
            !c.sending && !c.connecting,
        );
        self.service_card(c);
        self.c.text(
            [800, 307, 364, 33],
            "Au démarrage de Dendro App",
            -18,
            WHITE,
        );
        self.c.panel([799, 347, 370, 200], 12, DARK, EDGE);
        let fans = match c.saved_outputs(false) {
            0 => "Aucune consigne confirmée".to_string(),
            1 => "1 canal confirmé".to_string(),
            n => format!("{n} canaux confirmés"),
        };
        let pump = if c.saved_outputs(true) > 0 {
            "Consigne confirmée"
        } else {
            "Aucune consigne confirmée"
        };
        let prefs = c.startup;
        for (y, action, label, hint, checked) in [
            (
                350,
                F::AutoConnect,
                "Connecter les capteurs",
                match c.service {
                    ServiceState::Installed => "Via le service Windows",
                    ServiceState::Absent => "Avec l’autorisation Windows",
                    _ => "Vérifie le service Windows",
                },
                prefs.connect,
            ),
            (
                415,
                F::AutoFans,
                "Réactiver les ventilateurs",
                fans.as_str(),
                prefs.fans,
            ),
            (480, F::AutoPump, "Réactiver la pompe", pump, prefs.pump),
        ] {
            if action != F::AutoConnect {
                self.c.rect([817, y - 2, 334, 1], 0, EDGE);
            }
            let enabled =
                !c.sending && !c.connecting && (action == F::AutoConnect || prefs.connect);
            self.c.text(
                [817, y + 6, 264, 24],
                label,
                -15,
                if enabled { WHITE } else { FADE },
            );
            self.c.text(
                [817, y + 32, 265, 22],
                hint,
                13,
                if enabled { SUB } else { FADE },
            );
            self.toggle([817, y, 334, 62], A::Fan(action), checked, enabled);
        }
        let info = c.error.as_deref().unwrap_or(
            "Seules les consignes confirmées seront reprises après vérification des canaux.",
        );
        let (a, b) = super::text::two_lines(info, 54);
        let ink = if c.error.is_some() { WARM } else { SUB };
        self.c.text([800, 554, 368, 22], a, 13, ink);
        self.c.text([800, 575, 368, 22], b, 13, ink);

        self.c.rect([799, 609, 370, 1], 0, EDGE);
        self.c.text(
            [799, 620, 370, 23],
            "Rétablir tout rend la main à la carte mère",
            14,
            SOFT,
        );
        self.c.text(
            [799, 643, 370, 23],
            "et suspend la reprise sans effacer tes réglages.",
            14,
            SOFT,
        );
        self.button(
            [799, 678, 183, 45],
            "Rétablir tout",
            A::Fan(F::Restore),
            false,
            !c.sending && c.prepare(true).is_ok(),
        );
        self.button(
            [994, 678, 175, 45],
            "Terminé",
            A::Fan(F::Startup),
            true,
            !c.sending,
        );
    }

    fn service_card(&mut self, c: &Cooling) {
        let panel = super::console::TILE;
        self.c.panel([799, 198, 370, 97], 12, panel, EDGE);
        let (status, hint, ink) = if c.managing() {
            ("En attente", "Valide la demande de Windows.", CYAN)
        } else {
            match c.service {
                ServiceState::Installed if c.using_service && c.connected() => (
                    "En service",
                    "Déconnecte les capteurs avant le retrait.",
                    ACCENT,
                ),
                ServiceState::Installed if c.connected() => {
                    ("Installé", "Actif à la prochaine connexion.", CYAN)
                }
                ServiceState::Installed => {
                    ("Prêt", "Démarre à la demande, sans validation.", 0x84d8bd)
                }
                ServiceState::Absent => ("Facultatif", "Évite la demande à chaque connexion.", SUB),
                ServiceState::Incomplete => ("Incomplet", "Répare les fichiers du service.", WARM),
                ServiceState::Unavailable => (
                    "Indisponible",
                    "Vérifie ton compte et le service installé.",
                    WARM,
                ),
            }
        };
        self.c
            .text([817, 206, 205, 27], "Service Windows", -17, WHITE);
        self.c.dot(822, 248, 4, ink);
        self.c.text([835, 235, 170, 26], status, 14, ink);
        self.c.text([817, 261, 334, 23], hint, 13, SUB);
        if let Some(op) = c.service.operation() {
            let label = match op {
                ServiceChange::Install => "Installer",
                ServiceChange::Repair => "Réparer",
                ServiceChange::Remove => "Retirer",
            };
            self.button(
                [1014, 215, 139, 39],
                label,
                A::Fan(F::Service(op)),
                false,
                c.can_manage(op),
            );
        }
    }

    pub(super) fn confirm_service(&mut self, op: ServiceChange) {
        let (title, action) = match op {
            ServiceChange::Install => {
                ("Installer le service de capteurs ?", "Installer le service")
            }
            ServiceChange::Repair => ("Réparer le service de capteurs ?", "Réparer le service"),
            ServiceChange::Remove => ("Retirer le service de capteurs ?", "Retirer le service"),
        };
        let lines = if op == ServiceChange::Remove {
            [
                "Les profils, les branchements et les courbes seront conservés.",
                "Windows redemandera ton accord à chaque connexion aux capteurs.",
                "Tu pourras réinstaller le service depuis ces options.",
            ]
        } else {
            [
                "Le service ouvre les capteurs à la demande pour ton compte Windows.",
                "Il s’arrête à la déconnexion et rend la main à la carte mère.",
                "Si la reprise est activée, seules tes consignes confirmées seront utilisées.",
            ]
        };
        self.c.panel([304, 182, 726, 370], 18, 0x141412, 0x393935);
        self.c.text([340, 205, 650, 48], title, -24, WHITE);
        self.c.text(
            [340, 263, 650, 30],
            "Dendro Capteurs   ·   Autorisation administrateur requise",
            -15,
            ACCENT,
        );
        for (i, line) in lines.into_iter().enumerate() {
            self.c
                .text([340, 309 + i as i32 * 36, 650, 32], line, 15, SOFT);
        }
        self.c.rect([340, 433, 650, 1], 0, EDGE);
        self.button([340, 467, 140, 45], "Annuler", A::Cancel, false, true);
        self.button([759, 467, 230, 45], action, A::Confirm, true, true);
    }

    pub(super) fn ports(&mut self, c: &Cooling) {
        self.c.text([799, 44, 324, 41], "Branchements", -25, WHITE);
        self.icon([1130, 47, 39, 38], '\u{e711}', 15, A::Fan(F::Map));
        let b = [799, 99, 370, 53];
        let selectable = !c.sending && !c.testing();
        let hover = selectable && self.bind(b, A::Locations);
        self.c.panel(
            b,
            11,
            if hover { EDGE } else { super::console::TILE },
            0x434448,
        );
        self.c
            .text([816, 99, 208, 53], c.position(c.selected), -16, WHITE);
        let port = c.channel(c.selected);
        let hint = port.map_or_else(
            || {
                if c.linked(c.selected) {
                    "Associé"
                } else {
                    "À associer"
                }
            },
            |p| p.name.as_str(),
        );
        self.c.right([1010, 99, 108, 53], hint, 13, ACCENT);
        if selectable {
            self.c.glyph([1120, 99, 39, 53], '\u{e70d}', 15, SOFT);
        }
        let channels = c.live.as_ref().map_or(&[][..], |l| l.channels.as_slice());
        if channels.is_empty() {
            let lines = if c.connecting {
                ["Connexion en cours…", c.connection_hint()]
            } else if c.connected() {
                [
                    "Aucun canal disponible",
                    "Vérifie la détection de la carte mère.",
                ]
            } else {
                [
                    "Capteurs déconnectés",
                    "Connecte-les pour voir les canaux disponibles.",
                ]
            };
            self.c.mid([799, 276, 370, 36], lines[0], -18, WHITE);
            self.c.mid([799, 313, 370, 28], lines[1], 14, SOFT);
            if !c.connected() && !c.connecting {
                self.button(
                    [878, 363, 212, 43],
                    "Connecter",
                    A::Fan(F::Connect),
                    true,
                    !c.sending,
                );
            }
        }
        for (row, item) in channels.iter().enumerate() {
            let y = 165 + row as i32 * 54;
            let reserved = c.selected != 6
                && (item.protected() || c.channel(6).is_some_and(|p| p.id == item.id));
            let other = (0..crate::cooling::SLOTS)
                .find(|&i| i != c.selected && c.channel(i).is_some_and(|p| p.id == item.id));
            let shared_pump = c.selected == 6 && other.is_some();
            let current = port.is_some_and(|p| p.id == item.id);
            let busy = c.testing() || c.sending;
            let highlighted = c.trial.is_some_and(|t| t.index == item.index);
            let running = highlighted && c.testing();
            let on = !reserved
                && !shared_pump
                && !busy
                && self.bind([799, y, 246, 49], A::Fan(F::Link(row, item.key())));
            let b = [799, y, 370, 49];
            if highlighted || current {
                self.c
                    .panel(b, 9, if on { 0x203e68 } else { ACCENT_BG }, 0x325987);
            } else {
                self.c
                    .rect(b, 9, if on { 0x36383d } else { super::console::TILE });
            }
            self.c.text(
                [814, y + 3, 106, 22],
                &item.name,
                -14,
                if current || highlighted {
                    ACCENT
                } else {
                    WHITE
                },
            );
            self.c.right(
                [913, y + 3, 118, 22],
                item.rpm.map_or("—".into(), |rpm| format!("{rpm} tr/min")),
                -13,
                SOFT,
            );
            let info = if running {
                "Test à 100 %".to_string()
            } else if current {
                format!("✓ {}", c.position(c.selected))
            } else if let Some(i) = other {
                c.position(i).to_string()
            } else if reserved || item.index == 6 {
                "Réservé à la pompe".into()
            } else if shared_pump {
                "Déjà partagé".into()
            } else {
                item.duty.map_or("Sans commande".to_string(), |d| {
                    format!("Carte mère   ·   {d} %")
                })
            };
            self.c.text(
                [814, y + 24, 225, 21],
                info,
                12,
                if running || current {
                    ACCENT
                } else if other.is_some() || reserved {
                    WARM
                } else {
                    SUB
                },
            );
            // L'intervalle de 10 px entre associer et tester reste neutre.
            let test = [1055, y + 7, 103, 35];
            if running {
                self.c.mid(test, "En cours", -13, ACCENT);
            } else if let Err(why) = c.test_available(item) {
                self.c.mid(test, why, 12, SUB);
            } else {
                self.chip(
                    test,
                    "Tester",
                    A::Fan(F::Locate(item.index, item.key())),
                    !busy,
                    !busy,
                );
            }
        }
        if c.selected != 6 {
            self.button(
                [799, 549, 186, 40],
                "Lier des ventilateurs",
                A::FanGroup,
                true,
                selectable && !c.connecting && !channels.is_empty(),
            );
        }
        self.button(
            if c.selected == 6 {
                [799, 549, 370, 40]
            } else {
                [995, 549, 174, 40]
            },
            "Retirer l’association",
            A::Fan(F::Unlink),
            false,
            c.linked(c.selected)
                && !c.testing()
                && !c.sending
                && port.is_none_or(|fan| fan.active.is_none()),
        );
        self.locator(c);
    }

    fn locator(&mut self, c: &Cooling) {
        use crate::cooling::locate::Stage;
        self.c.panel([799, 604, 370, 139], 12, DARK, EDGE);
        let Some(t) = c.trial else {
            self.c.text([815, 612, 180, 34], "Localiser", -17, WHITE);
            self.c.rect([1002, 615, 151, 28], 8, ACCENT_BG);
            self.c
                .mid([1002, 615, 151, 28], "100 %   ·   5 secondes", -13, ACCENT);
            let help = if c.live.is_none() {
                [
                    "Une autorisation Windows est nécessaire.",
                    "Après connexion, teste un canal à la fois.",
                    "Les autres gardent leur réglage.",
                ]
            } else if c.temperature(Mode::Cpu).is_none_or(|v| v >= 75.) {
                [
                    "Le test nécessite une température CPU",
                    "disponible et inférieure à 75 °C.",
                    "Vérifie la sonde ou laisse refroidir le CPU.",
                ]
            } else {
                [
                    "Teste un canal et repère ce qui accélère.",
                    "Choisis la position sur la tour ou dans la liste.",
                    "Clique sur le nom du canal pour l’associer.",
                ]
            };
            for (i, line) in help.iter().enumerate() {
                let y = 650 + i as i32 * 26;
                self.c
                    .mid([811, y, 22, 24], format!("{}", i + 1), -13, ACCENT);
                self.c.text([838, y, 319, 24], line, 13, SOFT);
            }
            return;
        };
        let remaining = t
            .deadline()
            .map(|end| {
                end.saturating_duration_since(std::time::Instant::now())
                    .as_secs_f32()
            })
            .unwrap_or_default();
        let state = match t.stage {
            Stage::Starting => "Préparation".to_string(),
            Stage::Running(_) if remaining > 0. => format!("100 %   ·   {:.0} s", remaining.ceil()),
            Stage::Running(_) | Stage::Stopping => "Rétablissement…".to_string(),
            Stage::Done => "Test terminé".to_string(),
            Stage::Cancelled => "Test interrompu".to_string(),
        };
        self.c.text(
            [815, 613, 229, 35],
            format!("Canal {}   ·   {state}", t.index + 1),
            -15,
            WHITE,
        );
        if t.busy() {
            self.button(
                [1048, 612, 105, 35],
                "Arrêter",
                A::Fan(F::EndTest),
                true,
                t.stage != Stage::Stopping,
            );
        } else {
            self.c.right(
                [1040, 613, 113, 35],
                format!("+{} tr/min", (t.peak - t.baseline).max(0)),
                -13,
                ACCENT,
            );
        }
        self.c.animated_sprite(COUNTDOWN, &countdown(remaining));
        let current = c
            .live
            .as_ref()
            .and_then(|l| l.channels.iter().find(|f| f.key() == t.key))
            .and_then(|f| f.rpm);
        for (i, (label, value)) in [
            ("Avant", Some(t.baseline)),
            ("Pic", Some(t.peak)),
            ("Actuel", current),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 814 + i as i32 * 116;
            self.c.text([x, 666, 107, 21], label, 12, SUB);
            self.c.text(
                [x, 686, 108, 22],
                value.map_or("—".into(), |v| format!("{v} tr/min")),
                -14,
                if i == 1 { ACCENT } else { WHITE },
            );
        }
        let hint = if t.busy() {
            "Échap interrompt le test."
        } else if t.peak <= t.baseline {
            "Aucune hausse mesurée. Vérifie le branchement."
        } else {
            "Choisis la position puis le nom du canal."
        };
        self.c.text([814, 713, 342, 22], hint, 13, SOFT);
    }

    pub(super) fn confirm_fan(&mut self, c: &Cooling) {
        let Some(req) = &c.pending else { return };
        let restore = req.change.is_none();
        let lines = if let Some(change) = &req.change {
            let label = req
                .live
                .channel(&change.id)
                .map_or("—", |p| p.name.as_str());
            let members = c.group();
            let fans = if members.len() <= 3 {
                members
                    .into_iter()
                    .map(|i| c.position(i))
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                let numbers = members
                    .iter()
                    .map(|i| format!("{:02}", c.build.rig.slot_number(*i)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} ventilateurs liés ({numbers})", members.len())
            };
            let points = change.setting.points();
            let source = if change.setting.mode == Mode::Gpu {
                "GPU"
            } else {
                "CPU"
            };
            vec![
                format!("{label}   ·   {fans}"),
                format!("{source}   ·   35° {} %      50° {} %      65° {} %      75° {} %      85° 100 %",points[0],points[1],points[2],points[3]),
                "Vérifie le câblage toi-même. Réserve un canal distinct à la pompe.".into(),
                "Le réglage reste actif pour cette session, même en arrière-plan.".into(),
                "À la fermeture, Dendro App demande à la carte mère de reprendre la main.".into(),
                if c.startup.includes(c.role()) { "Dendro App reprendra cette consigne au lancement après vérification." } else {"La reprise automatique de cette consigne est désactivée."}.into(),
            ]
        } else {
            vec![
                "Tous les canaux pilotés par Dendro App sont concernés.".into(),
                "Dendro App demandera à la carte mère de reprendre leur contrôle.".into(),
                "Tes réglages sont conservés. La reprise des ventilateurs et de la pompe sera désactivée.".into(),
            ]
        };
        self.c.panel([304, 160, 726, 422], 18, 0x141412, 0x393935);
        self.c.text(
            [339, 188, 642, 48],
            if restore {
                "Rendre la main à la carte mère ?"
            } else {
                "Appliquer cette consigne ?"
            },
            -25,
            WHITE,
        );
        for (i, line) in lines.into_iter().enumerate() {
            self.c.text(
                [340, 244 + i as i32 * 39, 652, 35],
                line,
                if i == 0 { -16 } else { 15 },
                if i == 0 { ACCENT } else { SOFT },
            );
        }
        self.button([340, 500, 140, 45], "Annuler", A::Cancel, false, true);
        self.button(
            [759, 500, 230, 45],
            if restore {
                "Rétablir tous les canaux"
            } else {
                "Confirmer et appliquer"
            },
            A::Confirm,
            true,
            true,
        );
    }
}
