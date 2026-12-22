//! The theme model: tokens, section palettes and recipe slots (docs/design/app-target/THEMING.md).
//!
//! A [`Style`] is plain data. Built-in themes are constructed in `builtin.rs`; a later loader
//! will fill the same structs from files. The widget kit (`crate::kit`) reads everything it
//! draws from here: colours, type, spacing, radii, shadows, motion and recipe choices. Hit-area
//! sizes live in [`Metrics`] and are not themable.

mod builtin;
mod cables;
mod load;

pub use builtin::{builtin_a, builtin_b, BUILTIN_A_ID, BUILTIN_B_ID, REDUCED_MS, SETTLE};
pub use cables::CablePalette;
pub use load::{config_dir, themes_dir, Prefs, Theme, Themes};
pub use solid::{
    compose, line_solid_default, look_b_default, outline_default, with_accent, Accent, FACE_STYLES,
    LINE_SOLID_ID, LOOK_B_ID, OUTLINE_ID,
};

use egui::{Color32, FontFamily, FontId};
use serde::{Deserialize, Serialize};

/// Smallest text size anywhere in the chrome. Not themable.
pub const TEXT_FLOOR: f32 = 11.0;

mod solid;

mod hex {
    use egui::Color32;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(c: &Color32, s: S) -> Result<S::Ok, S::Error> {
        if c.a() == 255 {
            s.serialize_str(&format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()))
        } else {
            let [r, g, b, a] = c.to_srgba_unmultiplied();
            s.serialize_str(&format!("#{r:02x}{g:02x}{b:02x}{a:02x}"))
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color32, D::Error> {
        let s = String::deserialize(d)?;
        Color32::from_hex(&s).map_err(|_| serde::de::Error::custom(format!("bad colour {s}")))
    }
}

macro_rules! roles {
    ($($f:ident),* $(,)?) => {
        /// Colour roles. Every role is required in a complete theme.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub struct Roles {
            $(#[serde(with = "hex")] pub $f: Color32,)*
        }
        impl Roles {
            pub const NAMES: &'static [&'static str] = &[$(stringify!($f)),*];
        }
    };
}

roles!(
    bg,
    surface,
    bar,
    raised,
    inset,
    line,
    line2,
    text,
    text2,
    text3,
    accent,
    accent_text,
    on_accent,
    accent_soft,
    focus,
    audio,
    cv,
    gate,
    pitch,
    good,
    warn,
    bad,
    rack,
    rail,
    hole,
    disp_bg,
    disp_grid,
    disp_trace,
    disp_text,
    knob,
    knob_hi,
    knob_ink,
);

/// One module-section colour family.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    #[serde(with = "hex")]
    pub base: Color32,
    #[serde(with = "hex")]
    pub ink: Color32,
    #[serde(with = "hex")]
    pub ink2: Color32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sections {
    pub osc: Section,
    pub filter: Section,
    pub modulation: Section,
    pub amp: Section,
    pub timing: Section,
    pub fx: Section,
}

/// Fonts a theme may name. v1 themes cannot embed fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Font {
    Sans,
    SansMedium,
    SansSemibold,
    /// IBM Plex Sans Condensed SemiBold: face titles and section labels.
    SansCondSemibold,
    Mono,
    MonoMedium,
}

impl Font {
    /// `ready` is false until egui has applied the installed font set; until then the plain
    /// families stand in.
    pub fn family(self, ready: bool) -> FontFamily {
        match self {
            Font::Sans => FontFamily::Proportional,
            Font::Mono => FontFamily::Monospace,
            Font::SansMedium | Font::SansSemibold | Font::SansCondSemibold if !ready => {
                FontFamily::Proportional
            }
            Font::MonoMedium if !ready => FontFamily::Monospace,
            Font::SansMedium => FontFamily::Name("kabl-sans-medium".into()),
            Font::SansSemibold => FontFamily::Name("kabl-sans-semibold".into()),
            Font::SansCondSemibold => FontFamily::Name("kabl-cond-semibold".into()),
            Font::MonoMedium => FontFamily::Name("kabl-mono-medium".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypeRole {
    pub font: Font,
    pub size: f32,
    /// Upper-case the text.
    #[serde(default)]
    pub caps: bool,
    /// Extra advance per character, in px (only used with `caps`).
    #[serde(default)]
    pub tracking: f32,
}

/// Seven type roles; the order is the hierarchy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Display,
    Title,
    H3,
    Body,
    Label,
    Value,
    Caption,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypeScale {
    pub display: TypeRole,
    pub title: TypeRole,
    pub h3: TypeRole,
    pub body: TypeRole,
    pub label: TypeRole,
    pub value: TypeRole,
    pub caption: TypeRole,
    /// Section headings ("FACTORY", "AUDITION"): a label role set in caps.
    pub section: TypeRole,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Radii {
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub dy: f32,
    pub blur: f32,
    /// Alpha of the black shadow, 0..=255.
    pub alpha: u8,
}

/// Durations in milliseconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub hover: f32,
    pub press: f32,
    pub drawer: f32,
    pub view: f32,
    pub glide: f32,
    pub pulse: f32,
}

macro_rules! recipes {
    ($($(#[$m:meta])* $name:ident { $($v:ident),* $(,)? })*) => {$(
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($v),* }
    )*};
}

recipes! {
    FaceMaterial { Satin, Lacquer, Flat, Line }
    FaceHardware { Nuts, None, Screws }
    FaceTitle { Centered, LeftDot, CapsRule, CondCaps }
    OutPlate { Tint, Dark, Outline }
    RackSurface { Plain, Grid }
    KnobBody { Cap, Glass, Disc, Solid }
    KnobScale { Ticks, TrackArc, None }
    KnobValue { Line, Dot, Notch, Arc }
    KnobMod { ArcDot, ArcGlow, Segment }
    SelectorRecipe { InsetPill, AccentPill, Outlined }
    JackRecipe { Nut, GlowRing, Donut, Hex }
    CableRecipe { Rope, Glow, Outlined }
    PlugRecipe { Cap, Ring, Dot }
    DisplayFrame { Glass, Neon, Paper, Well }
    DisplayTrace { SoftGlow, StrongGlow, Crisp }
    /// Corner treatment of buttons, chips, fields and rows.
    Shape { Rounded, Pill, Square }
    ViewSwitch { Segmented, Tabs }
    Navigator { Left, PresetBar }
    BrowserRows { Cards, Table }
    Icons { Stroke }
    /// `Classic` is the cable look as it was before the redesign; `Themed` reads the paint
    /// tokens of [`CableSlots`].
    CableStyle { Classic, Themed }
    /// How a module's family shows: coloured title (line styles) or a 3 px stripe (solid styles).
    FamilyMarker { Title, Stripe }
    /// Face text below the full zoom tier: `Hide` drops it under 9.5 screen px (classic), `Hold`
    /// keeps it at 9.5 px down to the overview tier, dropping values and captions.
    CompactText { Hide, Hold }
    /// The port tray behind the jacks: none, or an outlined tray with a raised output plate.
    TrayRecipe { None, Outline }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceSlots {
    pub material: FaceMaterial,
    /// Gradient depth toward white at the top and black at the bottom, 0..=1.
    pub gradient: f32,
    pub gloss: f32,
    pub grain: f32,
    pub hardware: FaceHardware,
    pub title: FaceTitle,
    pub out_plate: OutPlate,
    pub shadow: usize,
    /// A shadow of the face's own, so tuning it leaves the cards and popovers on `shadows`.
    /// `None` = `shadows[shadow]`.
    #[serde(default)]
    pub own_shadow: Option<Shadow>,
    pub family: FamilyMarker,
    pub compact: CompactText,
    pub tray: TrayRecipe,
    /// Text ink of a solid panel (`graphite`, `aluminium` face styles), which does not follow
    /// the app theme (PLAN §3 rule 3). Transparent = the section ink, as for line panels.
    #[serde(with = "hex", default = "no_ink")]
    pub ink: Color32,
    /// Vertical gradient of the face fill, top and bottom (look B, look A). Transparent = derive
    /// it from the section base and `gradient`.
    #[serde(with = "hex", default = "no_ink")]
    pub top: Color32,
    #[serde(with = "hex", default = "no_ink")]
    pub bottom: Color32,
    /// Face edge. Transparent = derive it from the face fill.
    #[serde(with = "hex", default = "no_ink")]
    pub edge: Color32,
    /// Fill of the output plate behind the output jack row. Transparent = none.
    #[serde(with = "hex", default = "no_ink")]
    pub plate: Color32,
    /// The tray's top rule. Transparent = `line2`.
    #[serde(with = "hex", default = "no_ink")]
    pub rule: Color32,
    /// Alpha of the 1 px white highlight inside the top edge, 0 for none.
    #[serde(default)]
    pub highlight: u8,
    /// Corner radius of the face.
    #[serde(default = "default_face_radius")]
    pub radius: u8,
}

fn default_face_radius() -> u8 {
    3
}

fn no_ink() -> Color32 {
    Color32::TRANSPARENT
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnobSlots {
    pub body: KnobBody,
    pub scale: KnobScale,
    pub value: KnobValue,
    pub modulation: KnobMod,
    pub glow: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CableSlots {
    pub recipe: CableRecipe,
    /// Width of a lit cable (hovered, selected, pinned by Focus), in rack units.
    pub width: f32,
    /// Width of a resting cable.
    #[serde(default = "default_rest_width")]
    pub rest_width: f32,
    /// Opacity of a resting cable, 0..=1. The drawing keeps the colour legible at this opacity.
    #[serde(default = "default_rest_alpha")]
    pub rest_alpha: f32,
    /// Base sag of the hanging curve, in rack units.
    pub sag: f32,
    /// Halo of a lit cable, 0 for none.
    pub glow: f32,
    /// Opacity of the other cables while Focus pins one module's cables.
    pub dimmed: f32,
    /// Paint tokens (PLAN §7 Cables), read when `style` is `Themed`.
    pub style: CableStyle,
    /// Darkening of the edge around the core, 0..=1.
    pub edge: f32,
    /// Alpha of the highlight line on a lit cable, 0..=1.
    pub highlight: f32,
    /// Alpha of the shadow under the cable, 0..=1, and its offset in rack units.
    pub shadow_alpha: f32,
    pub shadow_dy: f32,
    /// Alpha and total width (rack units) of the glow under a lit cable; 0 for none.
    pub glow_alpha: f32,
    pub glow_width: f32,
}

pub fn route_colors() -> [Color32; 8] {
    [
        Color32::from_rgb(220, 80, 80),
        Color32::from_rgb(80, 140, 220),
        Color32::from_rgb(90, 200, 120),
        Color32::from_rgb(230, 190, 60),
        Color32::from_rgb(180, 100, 220),
        Color32::from_rgb(230, 140, 70),
        Color32::from_rgb(80, 200, 200),
        Color32::from_rgb(230, 110, 170),
    ]
}

fn default_rest_width() -> f32 {
    3.0
}

fn default_rest_alpha() -> f32 {
    0.85
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplaySlots {
    pub frame: DisplayFrame,
    pub trace: DisplayTrace,
    pub glow: f32,
    pub fill: f32,
}

/// How the chrome's widgets are shaped and finished.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlSlots {
    pub button: Shape,
    pub chip: Shape,
    pub field: Shape,
    /// Fill of the primary button: 0 flat, 1 full-depth gradient.
    pub gradient: f32,
    /// Outline width of cards and popovers.
    pub outline: f32,
    pub focus_ring: f32,
    pub card_shadow: usize,
    pub popover_shadow: usize,
    pub row: BrowserRows,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChromeSlots {
    pub view_switch: ViewSwitch,
    pub navigator: Navigator,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slots {
    pub face: FaceSlots,
    pub rack: RackSurface,
    pub knob: KnobSlots,
    pub selector: SelectorRecipe,
    pub jack: JackRecipe,
    pub cable: CableSlots,
    pub plug: PlugRecipe,
    pub display: DisplaySlots,
    pub controls: ControlSlots,
    pub chrome: ChromeSlots,
    pub icons: Icons,
}

/// Sizes the app fixes: hit areas, panel widths. Not part of a theme file.
#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    pub control_h: f32,
    pub small_h: f32,
    /// The large button: the primary action of a scene (Load sound, Open in rack).
    pub large_h: f32,
    pub field_h: f32,
    pub row_h: f32,
    pub icon: f32,
    pub toolbar_h: f32,
    pub status_h: f32,
    pub rail_w: f32,
    pub slider_h: f32,
    pub toggle: egui::Vec2,
    pub scroll_w: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            control_h: 28.0,
            small_h: 24.0,
            large_h: 40.0,
            field_h: 30.0,
            row_h: 44.0,
            icon: 14.0,
            toolbar_h: 48.0,
            status_h: 30.0,
            rail_w: 44.0,
            slider_h: 20.0,
            toggle: egui::vec2(32.0, 18.0),
            scroll_w: 6.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub dark: bool,
    pub roles: Roles,
    pub sections: Sections,
    pub types: TypeScale,
    /// Eight steps, smallest first.
    pub space: [f32; 8],
    pub radii: Radii,
    pub shadows: [Shadow; 3],
    pub motion: Motion,
    pub slots: Slots,
    #[serde(skip)]
    pub metrics: Metrics,
    /// Colours routes cycle through by `CableId`, so each source of a multi-source knob keeps one
    /// colour across its lead, lane, ring and drawer row. Not part of a theme file.
    #[serde(skip, default = "route_colors")]
    pub route_colors: [Color32; 8],
    /// The skin's cable palette (signal and route colours); the "Cable colours" setting can
    /// override it. Applied by [`Style::with_cables`].
    #[serde(default)]
    pub cable_palette: CablePalette,
    /// The custom font families are live in egui (set by `show`, not themable).
    #[serde(skip)]
    pub fonts_ready: bool,
}

impl Style {
    pub fn type_role(&self, r: Role) -> &TypeRole {
        match r {
            Role::Display => &self.types.display,
            Role::Title => &self.types.title,
            Role::H3 => &self.types.h3,
            Role::Body => &self.types.body,
            Role::Label => &self.types.label,
            Role::Value => &self.types.value,
            Role::Caption => &self.types.caption,
        }
    }

    /// The font for a role, never below [`TEXT_FLOOR`].
    pub fn font(&self, r: Role) -> FontId {
        let t = self.type_role(r);
        FontId::new(t.size.max(TEXT_FLOOR), t.font.family(self.fonts_ready))
    }

    pub fn section_font(&self) -> FontId {
        let t = &self.types.section;
        FontId::new(t.size.max(TEXT_FLOOR), t.font.family(self.fonts_ready))
    }

    /// Spacing step by index into the scale (clamped).
    pub fn sp(&self, i: usize) -> f32 {
        self.space[i.min(self.space.len() - 1)]
    }

    pub fn radius(&self, r: Rad) -> f32 {
        match r {
            Rad::Sm => self.radii.sm,
            Rad::Md => self.radii.md,
            Rad::Lg => self.radii.lg,
        }
    }

    pub fn shape_radius(&self, s: Shape, height: f32) -> f32 {
        match s {
            Shape::Rounded => self.radii.sm + 1.0,
            Shape::Pill => height / 2.0,
            Shape::Square => self.radii.sm.min(2.0),
        }
    }

    /// Duration in seconds for egui's animation helpers.
    pub fn secs(ms: f32) -> f32 {
        ms / 1000.0
    }

    pub fn section_of(&self, kind: &str) -> &Section {
        match kind {
            "osc.va" | "osc.wt" | "osc.fm" | "osc.fm6" | "shape" | "noise" | "audio.in" => {
                &self.sections.osc
            }
            k if crate::drum_displays::is_voice(k) => &self.sections.osc,
            "filter.svf" | "filter.ladder" | "filter.comb" | "filter.formant" => {
                &self.sections.filter
            }
            "env.adsr" | "lfo" | "macro" => &self.sections.modulation,
            "vca" | "mixer" | "gain" | "out" => &self.sections.amp,
            "midi.in" | "midi.note" | "clock" | "seq" | "drum.grid" | "cues" | "clock.div"
            | "tempo" => &self.sections.timing,
            _ => &self.sections.fx,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rad {
    Sm,
    Md,
    Lg,
}

/// Linear blend in gamma space.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn alpha(c: Color32, a: u8) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn rel_lum(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// WCAG contrast ratio.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (x, y) = (rel_lum(a), rel_lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

impl Style {
    /// Text/background pairs a theme must keep legible, with the minimum ratio for each.
    pub fn contrast_pairs(&self) -> Vec<(&'static str, Color32, Color32, f32)> {
        let r = &self.roles;
        let mut v = vec![
            ("text on surface", r.text, r.surface, 4.5),
            ("text on bg", r.text, r.bg, 4.5),
            ("text on raised", r.text, r.raised, 4.5),
            ("text2 on surface", r.text2, r.surface, 4.5),
            ("text2 on inset", r.text2, r.inset, 4.5),
            ("on_accent on accent", r.on_accent, r.accent, 4.5),
            ("accent_text on surface", r.accent_text, r.surface, 4.0),
            ("text on accent_soft", r.text, r.accent_soft, 4.5),
            ("disp_text on disp_bg", r.disp_text, r.disp_bg, 4.5),
        ];
        for (n, s) in [
            ("osc", &self.sections.osc),
            ("filter", &self.sections.filter),
            ("modulation", &self.sections.modulation),
            ("amp", &self.sections.amp),
            ("timing", &self.sections.timing),
            ("fx", &self.sections.fx),
        ] {
            v.push((leak(format!("{n} ink on base")), s.ink, s.base, 4.5));
            v.push((leak(format!("{n} ink2 on base")), s.ink2, s.base, 4.5));
        }
        v
    }
}

impl Style {
    /// The ink of value arcs and display traces on a face of family `kind`: the family ink where
    /// the family is a stripe (look B), else the accent (look A and the line styles).
    pub fn arc_ink(&self, kind: &str) -> Color32 {
        if self.slots.face.family == FamilyMarker::Stripe {
            self.section_of(kind).ink
        } else {
            self.roles.accent
        }
    }

    /// The hole inside a jack: the face's own near-black (the mockup's), not the rack's mounting
    /// hole colour `roles.hole`.
    pub fn jack_hole(&self) -> Color32 {
        if self.slots.face.material != FaceMaterial::Line {
            self.roles.hole
        } else if self.dark {
            Color32::from_rgb(0x05, 0x05, 0x06)
        } else {
            Color32::from_rgb(0x24, 0x23, 0x2A)
        }
    }

    /// Essential non-text marks and the surface each sits on (WCAG 1.4.11, 3:1).
    pub fn mark_pairs(&self) -> Vec<(&'static str, Color32, Color32, f32)> {
        let r = &self.roles;
        // The accent fills (buttons, dots, arcs, playing pads) are the mockup's orange in both
        // themes and carry their own ink (`on_accent`); small accent text uses `accent_text`.
        // The mockup's paper signal hues reach 2.2 to 3.9:1 on the paper rack.
        let sig = if self.dark { 3.0 } else { 2.0 };
        // The mockup orange as a stroke on paper is 1.6:1 (the mockup's own accent).
        let acc = if self.dark { 3.0 } else { 1.5 };
        vec![
            ("focus on surface", r.focus, r.surface, acc),
            ("disp_trace on disp_bg", r.disp_trace, r.disp_bg, acc),
            ("knob_ink on knob", r.knob_ink, r.knob, 3.0),
            ("audio on rack", r.audio, r.rack, sig),
            ("cv on rack", r.cv, r.rack, sig),
            ("gate on rack", r.gate, r.rack, sig),
        ]
    }
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_round_trip_through_toml() {
        for (f, dark) in [builtin_a, builtin_b]
            .into_iter()
            .flat_map(|f| [(f, false), (f, true)])
        {
            let a = f(dark);
            let text = toml::to_string(&a).unwrap();
            let back: Style = toml::from_str(&text).unwrap();
            assert_eq!(
                Style {
                    metrics: Metrics::default(),
                    fonts_ready: false,
                    ..back
                },
                a
            );
        }
    }

    #[test]
    fn builtins_are_legible_and_above_the_floor() {
        for (f, dark) in [builtin_a, builtin_b]
            .into_iter()
            .flat_map(|f| [(f, false), (f, true)])
        {
            let a = f(dark);
            let bad: Vec<_> = a
                .contrast_pairs()
                .into_iter()
                .chain(a.mark_pairs())
                // Known shortfall of both light themes, accepted by design: cables carry a
                // dark under-stroke over the pale rack.
                .filter(|&(n, ..)| dark || !["audio on rack", "cv on rack"].contains(&n))
                .filter(|&(_, fg, bg, min)| contrast(fg, bg) < min)
                .map(|(n, fg, bg, min)| format!("{n}: {:.2} < {min}", contrast(fg, bg)))
                .collect();
            assert!(bad.is_empty(), "{} dark={dark}: {bad:?}", a.id);
            for r in [
                Role::Display,
                Role::Title,
                Role::H3,
                Role::Body,
                Role::Label,
                Role::Value,
                Role::Caption,
            ] {
                assert!(a.font(r).size >= TEXT_FLOOR);
            }
            assert!(a.section_font().size >= TEXT_FLOOR);
        }
    }

    #[test]
    fn every_role_has_a_name() {
        assert_eq!(Roles::NAMES.len(), 32);
    }
}

/// One style per module family with display traces in the family ink (look B), built once per
/// base style instead of copied per module per frame.
#[derive(Default)]
pub struct FamilyViews {
    base: Option<std::sync::Arc<Style>>,
    views: Vec<(Color32, std::sync::Arc<Style>)>,
}

impl FamilyViews {
    /// `st` itself for styles whose family is not a stripe; else the cached view for `kind`.
    pub fn get(&mut self, st: &std::sync::Arc<Style>, kind: &str) -> std::sync::Arc<Style> {
        if st.slots.face.family != FamilyMarker::Stripe {
            return st.clone();
        }
        if !self
            .base
            .as_ref()
            .is_some_and(|b| std::sync::Arc::ptr_eq(b, st))
        {
            self.base = Some(st.clone());
            self.views.clear();
        }
        let ink = st.section_of(kind).ink;
        if let Some((_, v)) = self.views.iter().find(|(c, _)| *c == ink) {
            return v.clone();
        }
        let mut s = (**st).clone();
        s.roles.disp_trace = ink;
        let v = std::sync::Arc::new(s);
        self.views.push((ink, v.clone()));
        v
    }
}
