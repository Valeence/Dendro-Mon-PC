//! Vue de la tour et liste de ventilation, dans le style de Capture.
//! La scène et les indicateurs se rafraîchissent sans interroger le matériel ici.
mod editor;
mod group;
use super::*;
use crate::{
    chassis::Part,
    cooling::{Action as F, Mode, SLOT_ORDER},
    inventory::Action as D,
    telemetry::Telemetry,
};
use A::Fan;
pub(super) const TILE: Ink = 0x1b1b19;
pub(super) const HOME_ZOOM: Box2 = [186, 714, 50, 18];
const MUTED: Ink = 0x88857f;
const RULE: Ink = 0x252523;
const BLUE_HI: Ink = 0x9cc4ff;
const FIRST_ROW: i32 = 66;
const ROW_H: i32 = 70;
const LIST_X: i32 = 900;

impl Panel {
    pub(super) fn console(&mut self, s: &App) {
        let c = &s.cooling;
        self.pc_navigation(s);
        if s.notice.is_none() {
            let name = if c.build.rig.reference(Part::Case) {
                "NZXT H5 Flow RGB"
            } else if s.inventory.busy() {
                "Lecture des composants…"
            } else {
                c.build.rows[0].title.as_str()
            };
            self.c.text([110, 63, 54, 25], "Boîtier", 211, MUTED);
            self.c.text(
                [171, 63, if s.fan_grid() { 420 } else { 292 }, 25],
                name,
                -15,
                WHITE,
            );
        }
        self.telemetry(s);
        let scene = s.scene_box();
        let frame = if s.controls_visible() {
            [110, 101, 766, 385]
        } else if s.fan_grid() {
            [110, 101, 766, 590]
        } else {
            [110, 101, 636, 590]
        };
        self.c.panel(
            frame,
            12,
            PC_BG,
            if self.hover == Some(Fan(F::Rotate)) {
                0x484742
            } else {
                EDGE
            },
        );
        self.c.animated_sprite(scene, &s.tower_frame(self.hover));
        self.bind(scene, Fan(F::Rotate));
        self.camera_bar(s);
        match s.console {
            Console::Controls if c.mapping_open => self.ports(c),
            Console::Controls if c.startup_open => self.options(c),
            Console::Controls => {
                self.fan_list(s);
                if s.controls_visible() {
                    self.controls(s)
                }
            }
            Console::Locations => self.locations(s),
            Console::Group => self.fan_group(s),
            Console::Piece(p) => self.device_card(s, p),
        }
    }

    fn pc_navigation(&mut self, s: &App) {
        let c = &s.cooling;
        self.c.text([108, 0, 85, 45], "DENDRO PC", 211, SUB);
        self.bar.columns = [194, 768];
        for (x, w, label, action, active) in [
            (
                194,
                85,
                "Ventilation",
                A::Ventilation,
                !c.mapping_open && !c.startup_open,
            ),
            (281, 119, "Branchements", Fan(F::Map), c.mapping_open),
            (402, 82, "Réglages", Fan(F::Startup), c.startup_open),
        ] {
            let b = [x, 7, w, 31];
            let enabled = !c.sending && !c.connecting && (!c.testing() || action == Fan(F::Map));
            let hover = enabled && self.bind(b, action);
            if hover {
                self.c.rect(b, 7, CARD);
            }
            self.c.mid(
                b,
                label,
                if active { -14 } else { 14 },
                if active || hover {
                    WHITE
                } else if enabled {
                    SUB
                } else {
                    FADE
                },
            );
            if active {
                self.mark(x + w / 2 - 3, 41)
            }
        }
        let (status, ink) = self.sensor_status(c);
        let right = if crate::suite::hosted() { 1178 } else { 1005 };
        let b = [right - 119, 8, 119, 29];
        self.c.panel(b, 6, PC_PANEL, 0x41403d);
        self.c.rect([b[0] + 10, 19, 6, 6], 1, ink);
        self.c.mid([b[0] + 17, 8, 98, 29], status, 13, SUB);
    }

    fn camera_bar(&mut self, s: &App) {
        let c = &s.cooling;
        let y = if s.controls_visible() { 512 } else { 723 };
        for (x, g, f) in [
            (110, '\u{e76b}', F::Spin(-10)),
            (137, '\u{e76c}', F::Spin(10)),
            (162, '\u{e738}', F::Zoom(-120)),
            (241, '\u{e710}', F::Zoom(120)),
            (286, '\u{e72c}', F::Home),
            (
                316,
                if c.paused { '\u{e768}' } else { '\u{e769}' },
                F::Pause,
            ),
        ] {
            let width = if x < 241 { 22 } else { 30 };
            self.icon([x, y - 15, width, 30], g, 13, Fan(f));
        }
        self.c.rect([278, y - 8, 1, 16], 0, RULE);
        let [x, _, w, h] = HOME_ZOOM;
        let b = [x, y - h / 2, w, h];
        self.bind(b, Fan(F::Home));
        super::cooling::paint_zoom(&mut self.c, c.view.zoom, Some(b));
        let shift = if s.fan_grid() { 0 } else { -130 };
        let b = [644 + shift, y - 16, 108, 32];
        let hover = self.bind(b, Fan(F::Flow));
        if c.flow || hover {
            self.c.rect(b, 6, CARD)
        }
        let color = if c.flow { BLUE_HI } else { SUB };
        for (u, v, w) in [(0, -5, 9), (-2, 0, 15), (0, 5, 8)] {
            let x = b[0] + 12 + u;
            self.c.line(
                &[(x, y + v), (x + w, y + v), (x + w + 2, y + v - 2)],
                1.4,
                color,
            );
        }
        self.c.text(
            [b[0] + 36, y - 15, 70, 30],
            "Flux d’air",
            13,
            if hover || c.flow { WHITE } else { SUB },
        );
        self.c.rect([756 + shift, y - 8, 1, 16], 0, RULE);
        let b = [762 + shift, y - 16, 114, 32];
        let enabled = !c.sending && !c.testing();
        let hover = enabled && self.bind(b, A::Customize);
        if hover {
            self.c.rect(b, 6, CARD)
        }
        let ink = if hover {
            WHITE
        } else if enabled {
            SUB
        } else {
            FADE
        };
        self.c.glyph([b[0] + 5, b[1], 24, 32], '\u{e713}', 15, ink);
        self.c
            .text([b[0] + 34, b[1], 80, 32], "Configurer", 13, ink);
    }
    fn pc_button(&mut self, b: Box2, label: &str, action: A, primary: bool, enabled: bool) {
        let enabled = enabled && crate::suite::modules().action(action);
        let hover = enabled && self.bind(b, action);
        if primary && enabled {
            self.c.rect(b, 7, if hover { 0xffffff } else { WHITE });
        } else {
            self.c.panel(
                b,
                7,
                if hover { CARD } else { BG },
                if hover { SUB } else { 0x3c3b39 },
            );
        }
        self.c.mid(
            b,
            label,
            -13,
            if !enabled {
                FADE
            } else if primary {
                BG
            } else {
                WHITE
            },
        );
    }

    fn fan_list(&mut self, s: &App) {
        let c = &s.cooling;
        // Une association existante reste accessible même si la maquette change.
        let visible = |i: usize| c.build.rig.slot(i) || c.linked(i);
        let slots = c.build.rig.slot_order().filter(|&i| visible(i));
        let n = slots.clone().count() as i32;
        let row_height = ROW_H.min((640 - FIRST_ROW) / n.max(1));
        let mut y = FIRST_ROW;
        for i in slots {
            self.fan_row(s, i, y, row_height);
            y += row_height;
        }
        let count = n - i32::from(visible(6));
        if y == FIRST_ROW {
            self.c.mid(
                [LIST_X, 258, 276, 36],
                "Aucun ventilateur configuré",
                -16,
                WHITE,
            );
            self.pc_button(
                [925, 315, 226, 40],
                "Configurer la tour",
                A::Customize,
                true,
                !c.sending,
            );
        } else {
            self.c.rect([LIST_X, y, 276, 1], 0, RULE);
        }
        let enabled = !c.sending && !c.connecting;
        if c.connected() || cfg!(test) && c.live.is_some() {
            let b = [LIST_X, 650, 276, 60];
            let hover = enabled && self.bind(b, A::Locations);
            self.c
                .text([LIST_X, 652, 230, 23], "Emplacements", 211, MUTED);
            let name = if count == 1 {
                "1 ventilateur".into()
            } else {
                format!("{count} ventilateurs")
            };
            self.c.text([LIST_X, 674, 112, 30], name, -14, WHITE);
            if visible(6) {
                self.c
                    .text([LIST_X + 112, 674, 105, 30], "1 pompe", 13, SUB)
            }
            self.c.glyph(
                [1156, 673, 19, 30],
                '\u{e76c}',
                11,
                if hover { WHITE } else { MUTED },
            );
        } else {
            self.c
                .text([LIST_X, 647, 276, 23], "Capteurs de ventilation", 211, SUB);
            self.pc_button(
                [LIST_X, 672, 276, 35],
                if c.connecting {
                    "Connexion…"
                } else {
                    "Connecter"
                },
                Fan(F::Connect),
                true,
                enabled,
            );
        }
        self.c.rect([LIST_X, 716, 276, 1], 0, RULE);
        let hover = self.bind([LIST_X, 718, 276, 38], A::TogglePins);
        self.c.text(
            [LIST_X, 719, 225, 36],
            "Repères au survol",
            211,
            if hover { WHITE } else { SUB },
        );
        self.c.rect(
            [1150, 730, 26, 14],
            7,
            if c.hide_pins { 0x393834 } else { ACCENT },
        );
        self.c
            .dot(if c.hide_pins { 1157 } else { 1169 }, 737, 4, WHITE);
    }

    fn fan_row(&mut self, s: &App, i: usize, y: i32, h: i32) {
        let c = &s.cooling;
        let over = !c.sending && self.bind([LIST_X, y, 276, h], Fan(F::Select(i)));
        let selected = s.controls_visible() && c.selected == i;
        let tint = if selected || over { BLUE_HI } else { SUB };
        self.c
            .rect([LIST_X, y, 276, 1], 0, if over { 0x464540 } else { RULE });
        let mid = y + h / 2;
        if selected {
            self.c.rect([890, mid - 13, 2, 26], 1, ACCENT)
        }
        self.c.text(
            [LIST_X, y, 24, h],
            format!("{:02}", c.build.rig.slot_number(i)),
            211,
            if over || selected { tint } else { MUTED },
        );
        self.fan_symbol(943, mid, i == 6, tint);
        let shared = SLOT_ORDER
            .into_iter()
            .any(|j| i != j && c.shares_channel(i, j));
        self.c.text(
            [966, mid - 25, if shared { 137 } else { 190 }, 24],
            c.position(i),
            -15,
            WHITE,
        );
        if shared {
            let label = c
                .channel(i)
                .map_or_else(|| "Liés".to_owned(), |p| format!("FAN {}", p.index + 1));
            self.c.right([1102, mid - 25, 49, 24], label, 210, BLUE_HI);
        }
        let channel = c.channel(i).filter(|_| Telemetry::fresh(c));
        let mode = channel.and_then(|ch| ch.active);
        let mut left = 966;
        if let Some(rpm) = channel.and_then(|ch| ch.rpm) {
            let label = if rpm >= 1000 {
                format!("{} {:03} tr/min", rpm / 1000, rpm % 1000)
            } else {
                format!("{rpm} tr/min")
            };
            left += self.fan_tag(left, mid + 3, &label, if rpm == 0 { RED } else { SOFT }) + 5;
        }
        let mode = match mode {
            Some(setting) => match setting.mode {
                Mode::Flat => format!("Fixe · {} %", setting.flat),
                Mode::Cpu => "Courbe CPU".into(),
                Mode::Gpu => "Courbe GPU".into(),
            },
            None if !c.linked(i) => "À associer".into(),
            None if channel.is_none() => "En attente".into(),
            None => "Carte mère".into(),
        };
        self.fan_tag(left, mid + 3, &mode, SUB);
        let dir = if selected { (0, 1) } else { (1, 0) };
        let end = if over || selected { tint } else { MUTED };
        let pts = [(-5, 0), (5, 0), (1, -4), (5, 0), (1, 4)]
            .map(|(x, y)| (1166 + x * dir.0 - y * dir.1, mid + x * dir.1 + y * dir.0));
        self.c.line(&pts, 1.35, end);
    }

    fn fan_tag(&mut self, x: i32, y: i32, name: &str, ink: Ink) -> i32 {
        let width = (name.chars().count() as i32 * 7 + 12).min(1150 - x);
        self.c.panel([x, y, width, 19], 4, 0x1c1c1a, 0x363634);
        self.c.mid([x, y, width, 19], name, 210, ink);
        width
    }
    fn fan_symbol(&mut self, x: i32, y: i32, pump: bool, tint: Ink) {
        if pump {
            let pts = [
                (0, -8),
                (-4, -2),
                (-5, 1),
                (-5, 4),
                (-3, 6),
                (0, 7),
                (3, 6),
                (5, 4),
                (5, 1),
                (4, -2),
                (0, -8),
            ]
            .map(|(u, v)| (x + u, y + v));
            self.c.line(&pts, 1.4, tint);
            self.c.line(&[(x - 3, y + 2), (x - 2, y + 4)], 1.2, tint);
        } else {
            for (u, v) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let blade = [
                    (-1, -2),
                    (-2, -5),
                    (-1, -7),
                    (1, -8),
                    (3, -7),
                    (4, -6),
                    (2, -4),
                    (1, -2),
                ]
                .map(|(a, b)| (x + a * u - b * v, y + a * v + b * u));
                self.c.line(&blade, 1.2, tint);
            }
            self.c.dot(x, y, 2, tint);
        }
    }
    fn locations(&mut self, s: &App) {
        let c = &s.cooling;
        self.c
            .text([799, 49, 323, 45], "Ventilateurs et pompe", -24, WHITE);
        self.icon([1127, 51, 39, 39], '\u{e711}', 16, A::ShowControls);
        let slots = c
            .build
            .rig
            .slot_order()
            .filter(|&i| i < 7 || c.linked(i) || c.build.rig.slot(i));
        let h = 70.min(506 / slots.clone().count() as i32);
        for (row, i) in slots.enumerate() {
            let b = [799, 109 + h * row as i32, 370, (h - 3).min(61)];
            let y = b[1];
            let active = i == c.selected;
            let on = !c.sending && self.bind(b, Fan(F::Select(i)));
            self.c.rect(
                b,
                10,
                if active {
                    ACCENT_BG
                } else if on {
                    EDGE
                } else {
                    TILE
                },
            );
            let ink = if active { ACCENT } else { WHITE };
            self.c.text([816, y + 3, 214, 24], c.position(i), -16, ink);
            let channel = c.channel(i);
            let label = if let Some(ch) = channel {
                ch.duty
                    .map_or_else(|| ch.name.clone(), |d| format!("{}  ·  {d} %", ch.name))
            } else if c.linked(i) {
                "Associé · Capteurs hors ligne".into()
            } else if c.build.rig.slot(i) {
                "À associer".into()
            } else {
                "Hors maquette".into()
            };
            self.c.text([816, y + 26, 220, 23], label, 13, SUB);
            if let Some(rpm) = channel.and_then(|ch| ch.rpm) {
                self.c.right([1026, y + 5, 120, 26], rpm, -16, WHITE);
                self.c.right([1026, y + 26, 120, 23], "tr/min", 13, SUB)
            } else {
                self.c.glyph([1113, y, 39, b[3]], '\u{e76c}', 13, SUB)
            }
        }
        if c.mapping_open {
            self.button(
                [799, 660, 370, 44],
                "Retour aux branchements",
                A::ShowControls,
                true,
                true,
            );
            return;
        }
        self.button(
            [799, 625, 370, 42],
            "Branchements et localisation",
            Fan(F::Map),
            true,
            !c.sending,
        );
        self.button(
            [799, 681, 370, 42],
            "Options de ventilation",
            Fan(F::Startup),
            false,
            !c.sending,
        );
    }
    fn device_card(&mut self, s: &App, part: Part) {
        let pc = &s.inventory;
        let piece = s.cooling.build.rows.iter().find(|row| row.part == part);
        let id = s.device_index();
        let entry = id.and_then(|i| pc.entries.get(i));
        let linked = entry.is_some() && pc.selected == id;
        let gpu = part == Part::Gpu;
        let category = match part {
            Part::Gpu => "Carte graphique",
            Part::Cpu => "Processeur",
            Part::Board => "Carte mère",
            Part::Memory => "Mémoire vive",
            Part::Capture => "Acquisition",
            Part::Cooler => "Refroidissement",
            Part::Rear | Part::Front => "Ventilation",
            Part::Case => "Boîtier",
            _ => "Stockage",
        };
        self.c.text([799, 49, 322, 42], category, -25, WHITE);
        self.icon([1127, 51, 39, 39], '\u{e711}', 16, A::ShowControls);
        self.c.panel([799, 104, 370, 85], 12, TILE, EDGE);
        let title = entry
            .map(|e| e.name.as_str())
            .or_else(|| piece.map(|p| p.title.as_str()))
            .unwrap_or("Aucun périphérique identifié");
        let (a, b) = super::text::two_lines(title, 33);
        self.c.text(
            [817, 114, 335, if b.is_empty() { 62 } else { 32 }],
            a,
            -17,
            WHITE,
        );
        self.c.text([817, 146, 335, 30], b, -16, WHITE);
        let mut y = 215;
        if part == Part::Cpu || gpu {
            let i = usize::from(gpu);
            let t = Telemetry::values(&s.cooling)[i];
            let value = t.map_or("—".into(), |v| format!("{v:.0} °C"));
            self.c.text([799, y, 170, 24], "Température", 15, SUB);
            self.c.text([799, y + 18, 175, 63], value, -38, WHITE);
            self.spark(s, i, [1008, y + 18, 156, 46]);
            y += 91;
        }
        let mut details = Vec::<(&str, String)>::new();
        if let Some(e) = entry {
            if gpu
                && e.name.starts_with("NVIDIA")
                && pc
                    .entries
                    .iter()
                    .filter(|e| e.kind == "gpu" && e.name.starts_with("NVIDIA"))
                    .count()
                    == 1
            {
                let live = s
                    .cooling
                    .live
                    .as_ref()
                    .filter(|_| s.cooling.last.is_some_and(|t| t.elapsed().as_secs() < 4));
                if let Some(freq) = live.and_then(|l| l.gpu_mhz) {
                    details.push(("Fréquence", format!("{freq:.0} MHz")))
                }
                if let Some(watts) = live.and_then(|l| l.gpu_watts) {
                    details.push(("Puissance", format!("{watts:.1} W").replace('.', ",")))
                }
            }
            if !e.maker.is_empty() {
                details.push(("Fabricant", e.maker.clone()))
            }
            if !e.driver.is_empty() {
                details.push(("Pilote", e.driver.clone()))
            }
            if !e.bus.is_empty() {
                details.push(("Interface", e.bus.clone()))
            }
            if !e.firmware.is_empty() {
                details.push(("Firmware", e.firmware.clone()))
            }
            if !e.detail.is_empty() {
                details.push(("Détails", e.detail.clone()))
            }
        } else if let Some(piece) = piece {
            let (a, b) = super::text::two_lines(&piece.detail, 43);
            self.c.text([800, y, 367, 28], a, 15, SOFT);
            self.c.text([800, y + 29, 367, 28], b, 15, SOFT);
        }
        for (k, v) in details.into_iter().take(5) {
            self.c.rect([799, y, 370, 1], 0, EDGE);
            self.c.text([799, y, 110, 43], k, 14, SUB);
            self.c.right([910, y, 259, 43], v, -14, WHITE);
            y += 43;
        }
        if crate::suite::modules().drivers && linked && pc.vendor().is_some() {
            let status = if pc.this_check() {
                "Recherche auprès du constructeur…"
            } else {
                match pc.result() {
                    Some(Ok(txt) | Err(txt)) => txt.as_str(),
                    _ => "Vérification sur le site du constructeur.",
                }
            };
            let (a, b) = super::text::two_lines(status, 49);
            self.c.text([800, 538, 367, 22], a, 13, SOFT);
            self.c.text([800, 560, 367, 22], b, 13, SOFT);
            self.button(
                [799, 590, 370, 43],
                "Rechercher une mise à jour",
                A::Hardware(D::Check),
                true,
                !pc.busy() && !pc.checking(),
            );
        } else if part == Part::Cooler || part == Part::Front || part == Part::Rear {
            self.button(
                [799, 590, 370, 43],
                "Régler la ventilation",
                A::ShowControls,
                true,
                true,
            );
        } else if entry.is_none() {
            self.button(
                [799, 590, 370, 43],
                "Personnaliser la tour",
                A::Customize,
                true,
                !s.cooling.sending,
            );
        }
        self.button(
            [799, 647, 370, 41],
            "Vue isolée",
            A::ViewPiece,
            false,
            piece.is_some() && !s.cooling.sending,
        );
        self.button(
            [799, 699, 370, 41],
            "Retour à la ventilation",
            A::ShowControls,
            false,
            true,
        );
    }
}
