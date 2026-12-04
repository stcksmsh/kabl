//! The factory composite scenes of `chrome_capture`: each card of the bank in a small rack.
use kabl_ui::PatchEditor;
use std::path::PathBuf;

/// A clock at 120 BPM into the factory composite `kabl.<name>` v1 (Drum Kit, a Sequenced
/// Part) into the output: the clock left of the card and the output under or beside it, so no
/// cable crosses a face. Glue Bus has no clock: it is wired as its demo is (`glue_bus_composite`),
/// the clock plays Drum Kit, whose Kick keys Duck In and whose Out goes dry to a mixer, and a
/// midi.in plays an Analog Voice bass through In, the bus's Out going to the mixer too. See
/// [`GLUE`] for where each card sits. Analog Voice is a voice:
/// a midi.in left of it plays Pitch and Gate, and the output sits under the midi.in, next to the
/// Out jack at the face's left edge.
pub(crate) fn factory_patch(name: &str) -> PatchEditor {
    use kabl_ui::composites;
    let mut e = PatchEditor::new();
    let voice = name == "analog-voice";
    let source = if voice {
        e.add_module("midi.in", kabl_core::Vec2 { x: 24.0, y: 20.0 })
    } else {
        let pos = if name == "glue-bus" {
            GLUE.clock
        } else {
            kabl_core::Vec2 { x: 24.0, y: 20.0 }
        };
        let clock = e.add_module("clock", pos);
        e.set_param(clock, "bpm", 120.0);
        clock
    };
    // Sequenced Part's Out jack is above the output's face in the second row, so there the
    // output sits right of the card and its cable hangs under the card instead.
    let out_pos = match name {
        "drum-kit" => kabl_core::Vec2 { x: 210.0, y: 420.0 },
        "glue-bus" => GLUE.out,
        "analog-voice" => kabl_core::Vec2 { x: 24.0, y: 420.0 },
        _ => kabl_core::Vec2 { x: 1060.0, y: 20.0 },
    };
    let out = e.add_module("out", out_pos);
    let insert = |e: &mut PatchEditor, name: &str, pos| {
        let bank = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../composites");
        let def = format!("kabl.{name}");
        let entry = composites::factory_entries(&bank)
            .into_iter()
            .find(|f| f.definition.id == def && f.definition.version == 1)
            .expect("the definition is in the bank");
        let pkg = composites::read_factory(&entry).expect("read the definition");
        let id = composites::insert(e, &pkg).expect("insert the composite");
        let mut c = e.state().composites[&id].clone();
        c.pos = pos;
        composites::set(e, id, c).expect("move the composite");
        id
    };
    let glue = name == "glue-bus";
    let card = if glue { "drum-kit" } else { name };
    let card_pos = if glue {
        GLUE.kit
    } else {
        kabl_core::Vec2 { x: 210.0, y: 20.0 }
    };
    let id = insert(&mut e, card, card_pos);
    // The bass voice and its midi.in; inserted before the bus so that Glue Bus stays the last
    // card of the scene.
    let bass = glue.then(|| {
        let keys = e.add_module("midi.in", GLUE.keys);
        (keys, insert(&mut e, "analog-voice", GLUE.voice))
    });
    let bus = glue.then(|| insert(&mut e, name, GLUE.bus));
    let port_of = |e: &PatchEditor, id, label: &str| {
        e.state().composites[&id]
            .ports
            .values()
            .find(|x| x.label == label)
            .expect("a port of the composite")
            .target
            .clone()
    };
    let port = |e: &PatchEditor, label: &str| port_of(e, id, label);
    let jack = |id, port: &str| kabl_core::PortRef::Module {
        id,
        port: port.into(),
    };
    let mut mix = port(&e, "Out");
    if voice {
        let (pitch, gate) = (port(&e, "Pitch"), port(&e, "Gate"));
        composites::connect(&mut e, &Default::default(), jack(source, "pitch"), pitch);
        composites::connect(&mut e, &Default::default(), jack(source, "gate"), gate);
    } else {
        let (gate, reset) = (port(&e, "Clock"), port(&e, "Reset"));
        e.connect(jack(source, "gate"), gate);
        e.connect(jack(source, "reset"), reset);
    }
    if let (Some(bus), Some((keys, voice))) = (bus, bass) {
        let (pitch, gate) = (port_of(&e, voice, "Pitch"), port_of(&e, voice, "Gate"));
        composites::connect(&mut e, &Default::default(), jack(keys, "pitch"), pitch);
        composites::connect(&mut e, &Default::default(), jack(keys, "gate"), gate);
        let bus_in = port_of(&e, bus, "In");
        e.connect(port_of(&e, voice, "Out"), bus_in.clone());
        e.connect(port(&e, "Kick"), port_of(&e, bus, "Duck In"));
        // The kit goes dry to the output, as in the demo's mix: the bus is for the bass, and
        // ducking the whole kit with its own kick sounds choked.
        let mixer = e.add_module("mixer", GLUE.mixer);
        e.connect(port_of(&e, bus, "Out"), jack(mixer, "in4"));
        e.connect(mix.clone(), jack(mixer, "in1"));
        mix = jack(mixer, "out");
        let into_bus: Vec<_> = e
            .state()
            .cables
            .values()
            .filter(|c| c.to == bus_in)
            .map(|c| c.from.clone())
            .collect();
        assert_eq!(
            into_bus,
            [port_of(&e, voice, "Out")],
            "Glue Bus In takes the bass voice alone, never Drum Kit"
        );
    }
    e.connect(mix, jack(out, "in"));
    e
}

/// Where the Glue Bus scene puts each card, in world points.
struct GlueLayout {
    clock: kabl_core::Vec2,
    kit: kabl_core::Vec2,
    voice: kabl_core::Vec2,
    keys: kabl_core::Vec2,
    bus: kabl_core::Vec2,
    mixer: kabl_core::Vec2,
    out: kabl_core::Vec2,
}

/// A cable hangs from both ends, so it always reaches a jack from below; Glue Bus's jacks sit
/// at the top of its face, over its displays and knobs. Each cable into the bus is therefore
/// long and falls steeply: Drum Kit (Kick) and the bass voice (Out) share the top row and the
/// bus is two rows down, under the voice. Kick comes from the far left so it dips between the
/// Drive display and Duck In's label; the voice's Out sits just right of In. The bus's Out has to
/// leave the face sideways over the Duck display, which takes a long, flat cable: it climbs to a
/// mixer at the top row's right end. The clock and the output sit in the bus's row, left and right
/// of it, so the whole rack fits a 1180-point window at the smallest zoom. Positions found by
/// sampling the cable curve (`cable_look::points`) against the face's labels, displays and knobs;
/// moving any of them can lay a cable across the face.
const GLUE: GlueLayout = GlueLayout {
    clock: kabl_core::Vec2 { x: 420.0, y: 760.0 },
    kit: kabl_core::Vec2 { x: 24.0, y: 20.0 },
    voice: kabl_core::Vec2 { x: 884.0, y: 20.0 },
    keys: kabl_core::Vec2 { x: 1744.0, y: 20.0 },
    bus: kabl_core::Vec2 { x: 914.0, y: 760.0 },
    mixer: kabl_core::Vec2 { x: 2012.0, y: 20.0 },
    out: kabl_core::Vec2 {
        x: 2100.0,
        y: 760.0,
    },
};
