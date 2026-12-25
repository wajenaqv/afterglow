// What a monitor's settings mean: the few codes AfterGlow uses (ddc.rs talks
// to the monitor), and which values of them to offer for a model. The names
// are the VESA MCCS standard's; the Samsung G60SD has its own.

pub const BRIGHTNESS: u8 = 0x10;
pub const CONTRAST: u8 = 0x12;
pub const COLOUR: u8 = 0x14;
pub const VOLUME: u8 = 0x62;
pub const INPUT: u8 = 0x60;
pub const SETTABLE: &[u8] = &[BRIGHTNESS, CONTRAST, COLOUR, VOLUME, INPUT];

/// One of the system's monitors, before talking to it
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// "SAM75CB#5&15243814&0&UID4353": the model and which of them
    pub key: String,
    /// "Samsung Odyssey G60SD"
    pub name: String,
    /// where its screen is, in the tools' space (screens.rs)
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// its picture's real px
    pub px: (u32, u32),
    /// how large it is, mm as it stands in its box (the longer side first); 0: it doesn't say
    pub mm: (u32, u32),
    /// the system's handle of its screen (a Mac: its display id)
    pub screen: isize,
}

impl Found {
    pub fn model(&self) -> &str {
        self.key.split('#').next().unwrap_or("")
    }
}

/// A setting's answer
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub now: u32,
    pub max: u32,
}

/// A colour temperature: the monitor's value, its name, and about how many kelvin
pub type Colour = (u32, &'static str, u32);

const COLOURS: &[Colour] = &[(0x03, "4000k", 4000), (0x04, "5000k", 5000), (0x05, "6500k", 6500), (0x06, "7500k", 7500), (0x08, "9300k", 9300)];
/// Samsung's G60SD has tones on the same code (from the odyssey-ctl project's
/// notes, checked on this model)
const G60SD: &[Colour] = &[(3, "warm 2", 4000), (2, "warm 1", 5000), (1, "standard", 6500), (0, "cool", 9300)];

const INPUTS: &[(u32, &str)] = &[
    (0x01, "VGA 1"),
    (0x02, "VGA 2"),
    (0x03, "DVI 1"),
    (0x04, "DVI 2"),
    (0x0F, "DisplayPort"),
    (0x10, "DisplayPort 2"),
    (0x11, "HDMI 1"),
    (0x12, "HDMI 2"),
    // not in the standard's list, but what most monitors with it use
    (0x1B, "USB-C"),
];

/// The colours to offer: the model's own, else the standard ones the monitor says it has
pub fn colours(model: &str, capabilities: Option<&str>) -> Vec<Colour> {
    if model == "SAM75CB" {
        return G60SD.to_vec();
    }
    match capabilities.and_then(|c| listed(c, COLOUR)) {
        Some(has) if !has.is_empty() => COLOURS.iter().copied().filter(|c| has.contains(&c.0)).collect(),
        _ => COLOURS.iter().copied().filter(|c| c.2 != 7500).collect(),
    }
}

/// The inputs to offer. Only ones the monitor lists: a guess could switch to
/// one that isn't there.
pub fn inputs(model: &str, capabilities: Option<&str>) -> Vec<(u32, &'static str)> {
    if model == "SAM75CB" {
        // (it lists every input Samsung makes)
        return vec![(0x0F, "DisplayPort"), (0x11, "HDMI 1"), (0x12, "HDMI 2")];
    }
    let has = capabilities.and_then(|c| listed(c, INPUT)).unwrap_or_default();
    INPUTS.iter().copied().filter(|i| has.contains(&i.0)).collect()
}

/// What a value of a named setting is: some monitors put other things above the low byte
pub fn low(value: u32) -> u32 {
    value & 0xFF
}

/// Samsung answers FD for a setting its picture mode has switched off
pub fn switched_off(model: &str, value: u32) -> bool {
    model.starts_with("SAM") && low(value) == 0xFD
}

/// The values a monitor lists for a code, from the `vcp(...)` part of what it
/// says, like `vcp(10 12 14(05 08 0B) 60(1101) 62)`: with or without spaces.
/// None: the code isn't in it.
pub fn listed(capabilities: &str, wanted: u8) -> Option<Vec<u32>> {
    let from = capabilities.find("vcp(")? + 4;
    let (mut depth, mut digits, mut code) = (1, String::new(), 0u8);
    let mut found: Option<Vec<u32>> = None;
    for c in capabilities[from..].chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 1 => break,
            ')' => depth -= 1,
            c if c.is_ascii_hexdigit() => {
                digits.push(c);
                if digits.len() < 2 {
                    continue;
                }
                let byte = u8::from_str_radix(&digits, 16).unwrap_or(0);
                if depth == 1 {
                    code = byte;
                    if code == wanted {
                        found = Some(Vec::new());
                    }
                } else if code == wanted {
                    found.get_or_insert_default().push(byte as u32);
                }
            }
            _ => {}
        }
        digits.clear();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMSUNG: &str = "(prot(monitor)type(lcd)model(FALCON)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 08 0B 0C) 16 18 1A 52 60(01 03 04 11 12 0F 10) 62 8D FF)mswhql(1)mccs_ver(2.0))";
    // (LG writes its values with no spaces between them)
    const LG: &str = "vcp(02 10 14(0506080B) D6(01 02 04 05) DF 60(1101) 62) mswhql(1)";

    #[test]
    fn reads_what_monitors_list() {
        assert_eq!(listed(SAMSUNG, COLOUR), Some(vec![5, 8, 0x0B, 0x0C]));
        assert_eq!(listed(LG, COLOUR), Some(vec![5, 6, 8, 0x0B]));
        assert_eq!(listed(LG, INPUT), Some(vec![0x11, 1]));
        assert_eq!(listed(LG, VOLUME), Some(vec![]));
        assert_eq!(listed(LG, CONTRAST), None);
        assert_eq!(listed("no list", BRIGHTNESS), None);
    }

    #[test]
    fn offers_only_what_is_there() {
        let names = |c: Vec<Colour>| c.iter().map(|c| c.1).collect::<Vec<_>>();
        assert_eq!(names(colours("GSM5C64", Some(LG))), ["6500k", "7500k", "9300k"]);
        assert_eq!(names(colours("GSM5C64", None)), ["4000k", "5000k", "6500k", "9300k"]);
        assert_eq!(names(colours("SAM75CB", Some(SAMSUNG)))[0], "warm 2");
        assert_eq!(inputs("GSM5C64", Some(LG)).iter().map(|i| i.1).collect::<Vec<_>>(), ["VGA 1", "HDMI 1"]);
        assert!(inputs("GSM5C64", None).is_empty());
        assert!(switched_off("SAM75CB", 0xFD) && !switched_off("GSM5C64", 0xFD));
    }
}
