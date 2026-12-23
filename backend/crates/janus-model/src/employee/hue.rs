//! The color someone goes by where there is no room for their picture: a square in the sidebar, a
//! row of the timeline, a silhouette. It is worked out from the picture (`Library::looks`), never
//! chosen or stored.

use janus_base::wire_enum;
use std::collections::HashMap;

wire_enum! {
    /// The seven colors people come in, the ones the default faces stand on, and the grey of an
    /// Agent itself. How each looks, light and dark, is the app's.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_hue
    #[derive(Default)]
    pub enum Hue {
        #[default]
        Grey = "grey",
        Blue = "blue",
        Green = "green",
        Orange = "orange",
        Violet = "violet",
        Cyan = "cyan",
        Pink = "pink",
        Yellow = "yellow",
    }
}

impl Hue {
    /// The ones people come in.
    pub fn people() -> &'static [Hue] {
        &Hue::ALL[1..]
    }

    /// Where it is on the color wheel, in degrees.
    fn degrees(self) -> f32 {
        match self {
            Hue::Grey => 0.0,
            Hue::Blue => 220.0,
            Hue::Green => 155.0,
            Hue::Orange => 27.0,
            Hue::Violet => 261.0,
            Hue::Cyan => 188.0,
            Hue::Pink => 333.0,
            Hue::Yellow => 53.0,
        }
    }

    /// The one nearest to a pixel's color; `None` for one with too little color to say.
    pub fn near([r, g, b]: [u8; 3]) -> Option<Hue> {
        let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let range = max - min;
        if max < 0.2 || range / max <= 0.25 {
            return None;
        }
        let sixth = if max == r {
            ((g - b) / range).rem_euclid(6.0)
        } else if max == g {
            (b - r) / range + 2.0
        } else {
            (r - g) / range + 4.0
        };
        let away = |h: &Hue| {
            let d = (h.degrees() - sixth * 60.0).abs();
            d.min(360.0 - d)
        };
        Hue::people().iter().copied().min_by(|a, b| away(a).total_cmp(&away(b)))
    }

    /// The one of someone whose picture gives none, by their id (FNV-1a): the same after every start.
    pub fn of_id(id: &str) -> Hue {
        let hash = id.bytes().fold(2_166_136_261_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
        Hue::people()[hash as usize % Hue::people().len()]
    }

    /// The color of each of the `people` seen side by side, by id, given their own and whether they
    /// lead. Everyone keeps their own while nobody before them has it (the lead first, then by id,
    /// so the order they are listed in changes nothing); the others take the ones fewest have, so a
    /// color comes twice only once all seven are taken.
    pub fn apart(people: impl IntoIterator<Item = (String, Hue, bool)>) -> HashMap<String, Hue> {
        let mut people: Vec<_> = people.into_iter().collect();
        people.sort_by(|(a, _, a_leads), (b, _, b_leads)| b_leads.cmp(a_leads).then_with(|| a.cmp(b)));
        let mut given: HashMap<String, Hue> = HashMap::new();
        let mut later = vec![];
        for (id, own, _) in people {
            if given.contains_key(&id) || later.iter().any(|(l, _)| *l == id) {
                continue;
            }
            if given.values().any(|h| *h == own) {
                later.push((id, own));
            } else {
                given.insert(id, own);
            }
        }
        for (id, own) in later {
            let taken = |h: Hue| given.values().filter(|g| **g == h).count();
            let after = own as usize;
            // From their own on, round the seven.
            let hue = (0..Hue::people().len())
                .map(|i| Hue::people()[(after - 1 + i) % Hue::people().len()])
                .min_by_key(|h| taken(*h))
                .unwrap_or(own);
            given.insert(id, hue);
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(people: &[(&str, Hue, bool)]) -> HashMap<String, Hue> {
        Hue::apart(people.iter().map(|(id, hue, lead)| (id.to_string(), *hue, *lead)))
    }

    #[test]
    fn a_pixel_is_of_the_nearest_color_unless_it_has_none() {
        for (rgb, hue) in [
            ([0x25, 0x63, 0xeb], Some(Hue::Blue)),
            ([0x0c, 0x84, 0x50], Some(Hue::Green)),
            ([0xc2, 0x56, 0x0c], Some(Hue::Orange)),
            ([0x55, 0x4f, 0xe6], Some(Hue::Violet)),
            ([0x0b, 0x84, 0x94], Some(Hue::Cyan)),
            ([0xff, 0x10, 0x60], Some(Hue::Pink)),
            ([0xa8, 0x86, 0x0a], Some(Hue::Yellow)),
            ([0x80, 0x80, 0x80], None),
            ([0xe8, 0xe0, 0xd2], None),
            ([0x10, 0x04, 0x04], None),
            ([0, 0, 0], None),
        ] {
            assert_eq!(Hue::near(rgb), hue, "{rgb:?}");
        }
    }

    /// Up to seven people have seven colors whatever their own are, whoever is listed first; the
    /// eighth is the first to share one, and clones are one person.
    #[test]
    fn people_side_by_side_are_told_apart() {
        for n in 3..=7 {
            let same: Vec<(String, Hue, bool)> = (0..n).map(|i| (format!("p{i}"), Hue::Violet, i == n - 1)).collect();
            let given = Hue::apart(same.clone());
            let distinct: std::collections::HashSet<Hue> = given.values().copied().collect();
            assert_eq!((given.len(), distinct.len()), (n, n), "{given:?}");
            assert_eq!(given[&format!("p{}", n - 1)], Hue::Violet, "the lead keeps its own");
            assert_eq!(Hue::apart(same.into_iter().rev()), given, "in any order");
        }
        let nine: Vec<(String, Hue, bool)> =
            (0..9).map(|i| (format!("p{i}"), Hue::of_id(&i.to_string()), false)).collect();
        let given = Hue::apart(nine);
        assert!(
            Hue::people().iter().all(|h| (1..=2).contains(&given.values().filter(|g| *g == h).count())),
            "{given:?}"
        );

        let team = apart(&[
            ("zhang-yiming", Hue::Violet, true),
            ("li-yanhong", Hue::Violet, false),
            ("ma-huateng", Hue::Blue, false),
            ("qiu-bojun", Hue::Green, false),
            ("qiu-bojun", Hue::Green, false),
            ("lei-jun", Hue::Orange, false),
        ]);
        assert_eq!(team.len(), 5);
        let of = |id: &str| team[id];
        assert_eq!(
            [of("zhang-yiming"), of("ma-huateng"), of("qiu-bojun"), of("lei-jun")],
            [Hue::Violet, Hue::Blue, Hue::Green, Hue::Orange]
        );
        assert_eq!(of("li-yanhong"), Hue::Cyan, "the one whose own is taken takes a free one, and moves nobody");
    }
}
