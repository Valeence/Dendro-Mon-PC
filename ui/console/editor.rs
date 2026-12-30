//! Le panneau inférieur garde la même géométrie pendant le réglage de la courbe
//! et de la consigne fixe. Les coordonnées du graphe et du curseur sont
//! partagées avec le traitement du glisser dans cooling.
use super::*;
use crate::{
    cooling::{Action as F, Cooling, Mode, TEMPS},
    telemetry::Telemetry,
};
use A::Fan;

const BAR: Box2 = [110, 542, 766, 198];

impl View {
    pub(crate) fn pc_home_regulate(&mut self, s: &App, a: A) {
        if !s.controls_visible() {
            return;
        }
        let mut ui = Panel {
            c: self.surface.canvas(),
            hover: Some(a),
            zones: Vec::new(),
            bar: Bar::default(),
        };
        ui.controls(s);
        self.surface.repaint(ui.c, &[BAR]);
    }
}

impl Panel {
    pub(super) fn controls(&mut self, s: &App) {
        let c = &s.cooling;
        let floor = i32::from(c.floor());
        let port = c.channel(c.selected);
        let mode = c.setting.mode;
        self.c.rect(BAR, 0, BG);
        self.c.rect([BAR[0], BAR[1], BAR[2], 1], 0, EDGE);
        self.c.text(
            [110, 556, 24, 24],
            format!("{:02}", c.build.rig.slot_number(c.selected)),
            12,
            FADE,
        );
        self.c
            .text([136, 556, 264, 24], c.position(c.selected), -18, WHITE);
        let mut subtitle = c.slot_label().to_owned();
        if let Some(ch) = port {
            subtitle.push_str(&format!("  ·  Canal {}", ch.index + 1));
            if let Some(rpm) = ch.rpm.filter(|_| Telemetry::fresh(c)) {
                subtitle.push_str(&format!("  ·  {rpm} tr/min"));
            }
        }
        self.c.text([110, 580, 294, 19], subtitle, 12, SUB);
        let gpu = c.role() < 4;
        self.c.panel(
            [110, 606, if gpu { 262 } else { 165 }, 34],
            8,
            0x131311,
            EDGE,
        );
        let mut left = 113;
        for (m, name, width) in [
            (Mode::Cpu, "Courbe CPU", 95),
            (Mode::Gpu, "Courbe GPU", 95),
            (Mode::Flat, "Fixe", 62),
        ] {
            if m == Mode::Gpu && !gpu {
                continue;
            }
            let b = [left, 609, width, 28];
            let hover = !c.sending && self.bind(b, Fan(F::Mode(m)));
            if m == mode || hover {
                self.c.rect(b, 5, if m == mode { 0x292926 } else { CARD });
            }
            self.c.mid(
                b,
                name,
                if m == mode { -13 } else { 13 },
                if m == mode || hover { WHITE } else { SUB },
            );
            left += width + 2;
        }
        self.c.text(
            [110, 647, 290, 19],
            format!("Minimum {floor} %   ·   100 % à 85 °C"),
            12,
            SUB,
        );
        if mode == Mode::Flat {
            self.fixed_speed(c, floor);
        } else {
            self.speed_curve(c);
        }
        let connected = c.connected() || cfg!(test) && c.live.is_some();
        let ready = c.prepare(false);
        let unlinked = connected && !c.linked(c.selected);
        let linked = c.group().len() > 1;
        let can_edit = !c.sending && !c.connecting;
        self.pc_button(
            [110, 708, 93, 32],
            if c.edited { "Annuler" } else { "Fermer" },
            A::CloseFan,
            false,
            !c.sending,
        );
        let (label, act, ok) = if !connected {
            (
                if c.connecting {
                    "Connexion…"
                } else {
                    "Connecter"
                },
                F::Connect,
                can_edit,
            )
        } else if unlinked {
            ("Associer", F::Map, can_edit)
        } else {
            ("Appliquer", F::Apply, can_edit && ready.is_ok())
        };
        self.pc_button([212, 708, 112, 32], label, Fan(act), true, ok);
        if c.selected != 6 {
            self.pc_button(
                [332, 708, 72, 32],
                if linked { "Groupe" } else { "Lier" },
                A::FanGroup,
                false,
                can_edit && connected,
            );
        }
        let hint = if c.connecting {
            c.connection_hint()
        } else if c.sending {
            "Commande en cours…"
        } else if let Some(e) = c.error.as_deref() {
            e
        } else if !connected {
            "Capteurs déconnectés. Aperçu uniquement."
        } else if unlinked {
            "Associe un canal avant de régler la vitesse."
        } else if let Err(e) = &ready {
            e
        } else if linked {
            "Canal partagé. Réglage pour tout le groupe."
        } else if c.edited {
            "Aperçu. Confirme pour modifier la vitesse."
        } else if port.is_some_and(|p| p.active.is_some()) {
            if c.startup.includes(c.role()) {
                "Reprise au démarrage activée."
            } else {
                "Dendro pilote ce canal pour cette session."
            }
        } else {
            "La carte mère pilote ce canal."
        };
        let ink = if c.error.is_some() || connected && !unlinked && !c.sending && ready.is_err() {
            RED
        } else {
            SUB
        };
        let (a, b) = super::super::text::two_lines(hint, 46);
        self.c.text([110, 668, 294, 17], a, 12, ink);
        self.c.text([110, 685, 294, 17], b, 12, ink);
    }

    fn speed_curve(&mut self, c: &Cooling) {
        let mode = c.setting.mode;
        let curve = c.setting.points();
        // La valeur du point survolé ou en cours de glisser reste lisible
        // même quand plusieurs points atteignent la ligne des 100 %.
        let focus = match self.hover {
            Some(Fan(F::Point(i))) if i < 4 => i,
            _ => 1,
        };
        self.c.text(
            [414, 556, 238, 22],
            if mode == Mode::Gpu {
                "Température GPU"
            } else {
                "Température CPU"
            },
            12,
            SUB,
        );
        self.c.right(
            [668, 556, 203, 22],
            format!("{} % à {} °C", curve[focus], TEMPS[focus]),
            -13,
            WHITE,
        );
        let [x, y, w, h] = HOME_GRAPH;
        let coords: [(i32, i32); 5] = std::array::from_fn(|i| {
            (
                x + (TEMPS[i] as i32 - 35) * w / 50,
                y + h - (curve[i] as i32 * h + 50) / 100,
            )
        });
        let mut poly = coords.to_vec();
        poly.extend([(x + w, y + h), (x, y + h)]);
        self.c.polygon(&poly, 0x101822);
        for i in 0..5 {
            let py = y + h * i / 4;
            self.c
                .text([414, py - 9, 39, 18], format!("{}%", 100 - i * 25), 11, SUB);
            self.c.tint([x, py, w, 1], 0, WHITE, 28);
        }
        if let Some(t) = c.temperature(mode).filter(|_| Telemetry::fresh(c)) {
            let px = x + ((t - 35.).clamp(0., 50.) * w as f32 / 50.).round() as i32;
            self.c.tint([px, y, 1, h], 0, ACCENT, 110);
        }
        self.c.line(&coords, 2., ACCENT);
        for (i, (px, py)) in coords.into_iter().enumerate() {
            self.c.mid(
                [px - 20, y + h + 5, 40, 20],
                format!("{}°", TEMPS[i]),
                11,
                SUB,
            );
            let over =
                i < 4 && !c.sending && self.bind([px - 14, py - 14, 28, 28], Fan(F::Point(i)));
            self.c.dot(
                px,
                py,
                if over { 7 } else { 5 },
                if over { WHITE } else { ACCENT },
            );
            if i < 4 {
                self.c.dot(
                    px,
                    py,
                    if over { 5 } else { 3 },
                    if over { ACCENT } else { BG },
                );
            }
        }
    }

    fn fixed_speed(&mut self, c: &Cooling, floor: i32) {
        let speed = i32::from(c.setting.flat);
        self.c.text([414, 556, 238, 22], "Vitesse fixe", 12, SUB);
        self.c
            .right([668, 556, 203, 22], format!("{speed} %"), -13, WHITE);
        let [left, top, len, height] = HOME_DUTY;
        let mid = top + height / 2;
        let filled = ((speed - floor) * len / (100 - floor).max(1)).clamp(0, len);
        let hover = !c.sending
            && floor < 100
            && self.bind([left - 10, top, len + 20, height], Fan(F::Duty));
        self.c.rect([left, mid - 2, len, 4], 2, 0x373734);
        self.c.rect([left, mid - 2, filled, 4], 2, ACCENT);
        self.c
            .dot(left + filled, mid, if hover { 9 } else { 7 }, ACCENT);
        self.c.dot(
            left + filled,
            mid,
            if hover { 6 } else { 5 },
            if hover { WHITE } else { BG },
        );
        self.c
            .text([418, 661, 68, 30], format!("{floor} %"), 12, SUB);
        let max = [807, 661, 62, 30];
        let over = !c.sending && speed < 100 && self.bind(max, Fan(F::Nudge(100)));
        if over {
            self.c.rect(max, 6, CARD);
        }
        self.c.mid(
            max,
            "100 %",
            12,
            if over || speed == 100 { WHITE } else { SUB },
        );
        for (x, n, g, enabled) in [
            (580, -1, '\u{e738}', speed > floor),
            (688, 1, '\u{e710}', speed < 100),
        ] {
            let b = [x, 661, 32, 30];
            if !c.sending && enabled {
                self.icon(b, g, 14, Fan(F::Nudge(n)))
            } else {
                self.c.glyph(b, g, 14, FADE)
            }
        }
        self.c
            .mid([612, 661, 76, 30], format!("{speed} %"), -14, WHITE);
        self.c.mid(
            [414, 705, 457, 22],
            "Protection CPU jusqu’à 100 % à 85 °C",
            12,
            SUB,
        );
    }
}
