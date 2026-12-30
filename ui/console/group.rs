//! Un répartiteur ne fournit qu'un canal de commande et une seule mesure.
//! Les actions sont validées à nouveau par le moteur au moment du clic.
use super::*;

impl Panel {
    pub(super) fn fan_group(&mut self, s: &App) {
        let c = &s.cooling;
        let slot = c.selected;
        let rig = c.build.rig;
        let group = c.group();
        let active = group
            .iter()
            .any(|&i| c.channel(i).is_some_and(|p| p.active.is_some()));
        self.c
            .text([799, 56, 320, 36], "Ventilateurs liés", -22, WHITE);
        self.icon([1127, 54, 39, 39], '\u{e711}', 15, A::ShowControls);
        self.c.text(
            [799, 97, 370, 23],
            "Sélectionne les ventilateurs branchés sur la même",
            14,
            SUB,
        );
        self.c.text(
            [799, 118, 370, 23],
            "prise FAN. Ils partageront une seule courbe.",
            14,
            SUB,
        );
        self.c.panel([799, 155, 370, 68], 9, TILE, EDGE);
        self.c.text(
            [814, 160, 40, 29],
            format!("{:02}", rig.slot_number(slot)),
            211,
            BLUE_HI,
        );
        self.c
            .text([847, 160, 300, 29], c.position(slot), -16, WHITE);
        let scope = if let Some(ch) = c.channel(slot) {
            format!(
                "FAN {}   ·   {} ventilateur{}",
                ch.index + 1,
                group.len(),
                if group.len() == 1 { "" } else { "s" }
            )
        } else if c.linked(slot) {
            "Canal indisponible".to_owned()
        } else {
            "Choisis une prise déjà associée dans la liste.".to_owned()
        };
        self.c.text([814, 188, 340, 26], scope, 13, SUB);
        let slots = rig
            .slot_order()
            .filter(|&i| i != slot && i != 6 && (rig.slot(i) || c.linked(i)));
        let mut y = 239;
        for i in slots {
            let linked = c.shares_channel(slot, i);
            self.c.rect([799, y, 370, 1], 0, RULE);
            self.c.text(
                [799, y, 29, 53],
                format!("{:02}", rig.slot_number(i)),
                211,
                if linked { BLUE_HI } else { MUTED },
            );
            self.c
                .text([831, y + 4, 197, 24], c.position(i), -14, WHITE);
            let detail = if let Some(ch) = c.channel(i) {
                if linked {
                    format!("FAN {} · Lié", ch.index + 1)
                } else {
                    format!("FAN {}", ch.index + 1)
                }
            } else if c.linked(i) {
                "Canal indisponible".to_owned()
            } else {
                "Non associé".to_owned()
            };
            self.c.text(
                [831, y + 26, 195, 22],
                detail,
                12,
                if linked { BLUE_HI } else { SUB },
            );
            match c.share_action(i) {
                Ok(a) => self.pc_button(
                    [1061, y + 11, 108, 31],
                    if linked { "Retirer" } else { "Lier" },
                    Fan(a),
                    false,
                    !c.sending && !c.connecting,
                ),
                Err(reason) => {
                    let (a, b) = super::super::text::two_lines(reason, 21);
                    self.c.right(
                        [1026, y + if b.is_empty() { 15 } else { 6 }, 143, 21],
                        a,
                        12,
                        SUB,
                    );
                    self.c.right([1026, y + 26, 143, 21], b, 12, SUB);
                }
            }
            y += 53;
        }
        if y == 239 {
            self.c.mid(
                [799, 274, 370, 28],
                "Aucun autre ventilateur configuré.",
                14,
                SUB,
            );
        }
        self.c.rect([799, y, 370, 1], 0, RULE);
        let (a, b) = if active {
            (
                "Pour modifier ce groupe, utilise « Rétablir tout »",
                "dans Réglages pour rendre la main à la carte mère.",
            )
        } else if !c.linked(slot) {
            (
                "Aucune prise associée ? Commence par en choisir",
                "une dans Branchements. La pompe reste séparée.",
            )
        } else {
            (
                "La vitesse affichée est celle de la prise partagée.",
                "Retirer un membre ne modifie pas les autres prises.",
            )
        };
        self.c.text([799, 625, 370, 21], a, 13, SUB);
        self.c.text([799, 646, 370, 21], b, 13, SUB);
        let action = if c.mapping_open {
            A::ShowControls
        } else {
            Fan(F::Map)
        };
        self.pc_button(
            [799, 688, 182, 40],
            "Branchements",
            action,
            false,
            !c.sending,
        );
        self.pc_button(
            [991, 688, 178, 40],
            "Terminé",
            if c.mapping_open {
                A::Ventilation
            } else {
                A::ShowControls
            },
            true,
            !c.sending,
        );
    }
}
