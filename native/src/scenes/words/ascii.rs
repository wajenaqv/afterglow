//! The ASCII fonts of the words wallpaper: letters built out of characters.
//! Six come from figlet (assets/figfonts.txt, made by scripts/words-fonts.js)
//! and are joined the way figlet joins them; `Shadow` is our own: solid blocks
//! with a double line for a shadow, worked out from each letter's blocks.

use std::collections::HashMap;
use std::sync::LazyLock;

/// A font: each letter's rows, and how two letters are joined
pub struct Ascii {
    height: usize,
    /// figlet's smushing rules 1 to 6 as bits; 0: letters stand side by side
    rules: u8,
    /// the character that keeps a gap open (drawn as nothing)
    blank: char,
    /// empty rows between two lines, for letters that fill their height
    gap: usize,
    /// only capitals: small letters are written with them
    capitals: bool,
    letters: HashMap<char, Vec<Vec<char>>>,
}

static FIGLET: LazyLock<HashMap<&'static str, Ascii>> = LazyLock::new(|| {
    let mut fonts: HashMap<&'static str, Ascii> = HashMap::new();
    let mut lines = include_str!("../../../assets/figfonts.txt").lines();
    let mut name = "";
    while let Some(line) = lines.next() {
        let mut words = line.split(' ');
        match words.next() {
            Some("font") => {
                name = words.next().expect("a font's name");
                let mut number = || words.next().and_then(|w| w.parse::<usize>().ok()).expect("a font's numbers");
                let (height, rules) = (number(), number() as u8);
                let blank = words.next().and_then(|w| w.chars().next()).expect("a font's blank");
                fonts.insert(name, Ascii { height, rules, blank, gap: if name == "alligator" { 1 } else { 0 }, capitals: false, letters: HashMap::new() });
            }
            Some("char") => {
                let c = words.next().and_then(|w| w.parse().ok()).and_then(char::from_u32).expect("a letter's code");
                let font = fonts.get_mut(name).expect("a font before its letters");
                let mut rows: Vec<Vec<char>> = lines.by_ref().take(font.height).map(|l| l.strip_suffix('¶').unwrap_or(l).chars().collect()).collect();
                let w = rows.iter().map(Vec::len).max().unwrap_or(0);
                rows.iter_mut().for_each(|r| r.resize(w, ' '));
                font.letters.insert(c, rows);
            }
            _ => {}
        }
    }
    fonts
});

pub fn figlet(name: &str) -> &'static Ascii {
    &FIGLET[name]
}

/// Our block letters, five rows each
const BLOCKS: &[(char, &str)] = &[
    ('A', ".#####./##...##/#######/##...##/##...##"),
    ('B', "######./##...##/######./##...##/######."),
    ('C', ".######/##...../##...../##...../.######"),
    ('D', "######./##...##/##...##/##...##/######."),
    ('E', "#######/##...../#####../##...../#######"),
    ('F', "#######/##...../#####../##...../##....."),
    ('G', ".######/##...../##..###/##...##/.######"),
    ('H', "##...##/##...##/#######/##...##/##...##"),
    ('I', "##/##/##/##/##"),
    ('J', ".....##/.....##/.....##/##...##/.#####."),
    ('K', "##...##/##..##./#####../##..##./##...##"),
    ('L', "##...../##...../##...../##...../#######"),
    ('M', "###...###/####.####/##.###.##/##..#..##/##.....##"),
    ('N', "###...##/####..##/##.##.##/##..####/##...###"),
    ('O', ".#####./##...##/##...##/##...##/.#####."),
    ('P', "######./##...##/######./##...../##....."),
    ('Q', ".#####./##...##/##...##/##..##./.###.##"),
    ('R', "######./##...##/######./##..##./##...##"),
    ('S', ".######/##...../.#####./.....##/######."),
    ('T', "########/...##.../...##.../...##.../...##..."),
    ('U', "##...##/##...##/##...##/##...##/.#####."),
    ('V', "##...##/##...##/##...##/.##.##./..###.."),
    ('W', "##.....##/##..#..##/##.###.##/####.####/.##...##."),
    ('X', "##...##/.##.##./..###../.##.##./##...##"),
    ('Y', "##....##/.##..##./..####../...##.../...##..."),
    ('Z', "#######/....##./..###../.##..../#######"),
    ('0', ".#####./##..###/##.#.##/###..##/.#####."),
    ('1', ".##./###./.##./.##./####"),
    ('2', "######./.....##/.#####./##...../#######"),
    ('3', "######./.....##/..####./.....##/######."),
    ('4', "##...##/##...##/#######/.....##/.....##"),
    ('5', "#######/##...../######./.....##/######."),
    ('6', ".#####./##...../######./##...##/.#####."),
    ('7', "#######/.....##/....##./...##../...##.."),
    ('8', ".#####./##...##/.#####./##...##/.#####."),
    ('9', ".#####./##...##/.######/.....##/.#####."),
    ('.', "../../../../##"),
    (',', "../../../##/#."),
    (':', "../##/../##/.."),
    (';', "../##/../##/#."),
    ('!', "##/##/##/../##"),
    ('?', "######./.....##/..####./......./..##..."),
    ('\'', "##/#./../../.."),
    ('"', "##.##/#..#./...../...../....."),
    ('`', "##/.#/../../.."),
    ('-', "...../...../#####/...../....."),
    ('+', "....../..##../######/..##../......"),
    ('=', "...../#####/...../#####/....."),
    ('_', "......./......./......./......./#######"),
    ('/', "....##/...##./..##../.##.../##...."),
    ('\\', "##..../.##.../..##../...##./....##"),
    ('|', "##/##/##/##/##"),
    ('(', ".##/##./##./##./.##"),
    (')', "##./.##/.##/.##/##."),
    ('[', "####/##../##../##../####"),
    (']', "####/..##/..##/..##/####"),
    ('{', "..###/..##./###../..##./..###"),
    ('}', "###../.##../..###/.##../###.."),
    ('<', "...##/.##../##.../.##../...##"),
    ('>', "##.../..##./...##/..##./##..."),
    ('*', "##.##/.###./##.##/...../....."),
    ('^', "..##../##..##/....../....../......"),
    ('~', "......./.##..##/##.##../......./......."),
    ('&', ".####../##..##./.####.#/##..##./.###.##"),
    ('%', "##..##/...##./..##../.##.../##..##"),
    ('$', ".######/##.#.../.#####./...#.##/######."),
    ('#', ".##.##./#######/.##.##./#######/.##.##."),
    ('@', ".#####./##.#.##/##.####/##...../.#####."),
];

/// Solid blocks with a double line for a shadow, one cell right of them and one below
pub static SHADOW: LazyLock<Ascii> = LazyLock::new(|| {
    let mut letters: HashMap<char, Vec<Vec<char>>> = HashMap::from([(' ', vec![vec![' '; 4]; 6])]);
    for (c, rows) in BLOCKS {
        let rows: Vec<Vec<bool>> = rows.split('/').map(|r| r.chars().map(|c| c == '#').collect()).collect();
        let (w, h) = (rows[0].len(), rows.len());
        let on = |x: usize, y: usize, left: usize, up: usize| x >= left && y >= up && y - up < h && x - left < w && rows[y - up][x - left];
        let cell = |x: usize, y: usize| match (on(x, y, 0, 0), on(x, y, 1, 0), on(x, y, 0, 1), on(x, y, 1, 1)) {
            (true, ..) => '█',
            // a block beside and one above: the inside of a corner
            (_, true, true, _) => '╔',
            (_, true, _, true) => '║',
            (_, true, _, false) => '╗',
            (_, _, true, true) => '═',
            (_, _, true, false) => '╚',
            (.., true) => '╝',
            _ => ' ',
        };
        letters.insert(*c, (0..=h).map(|y| (0..=w).map(|x| cell(x, y)).collect()).collect());
    }
    Ascii { height: 6, rules: 0, blank: '\0', gap: 1, capitals: true, letters }
});

/// One character of the picture: what, where, and the letter it belongs to
pub struct Mark {
    pub c: char,
    pub row: usize,
    pub col: usize,
    pub letter: usize,
}

impl Ascii {
    fn glyph(&self, c: char) -> Option<&Vec<Vec<char>>> {
        self.letters.get(&if self.capitals { c.to_ascii_uppercase() } else { c })
    }
    pub fn writes(&self, c: char) -> bool {
        c != ' ' && self.glyph(c).is_some()
    }

    /// What two characters that meet become, or None when they can't share a
    /// place (the figfont standard's rules, in its order)
    fn meet(&self, a: char, b: char) -> Option<char> {
        let rule = |n: u8| self.rules & (1 << (n - 1)) != 0;
        if a == ' ' {
            return Some(b);
        }
        if b == ' ' {
            return Some(a);
        }
        if a == self.blank || b == self.blank {
            return (rule(6) && a == b).then_some(a);
        }
        if rule(1) && a == b {
            return Some(a);
        }
        // an underscore gives way to a line
        let line = |c: char| "|/\\[]{}()<>".contains(c);
        if rule(2) && a == '_' && line(b) {
            return Some(b);
        }
        if rule(2) && b == '_' && line(a) {
            return Some(a);
        }
        // of two kinds of line the later kind stays
        let kind = |c: char| ["|", "/\\", "[]", "{}", "()", "<>"].iter().position(|k| k.contains(c));
        if let (true, Some(x), Some(y)) = (rule(3), kind(a), kind(b)) {
            if x != y {
                return Some(if x > y { a } else { b });
            }
        }
        // a pair of brackets back to back or face to face closes to a bar
        if rule(4) && matches!((a, b), ('[', ']') | (']', '[') | ('{', '}') | ('}', '{') | ('(', ')') | (')', '(')) {
            return Some('|');
        }
        if rule(5) {
            return match (a, b) {
                ('/', '\\') => Some('|'),
                ('\\', '/') => Some('Y'),
                ('>', '<') => Some('X'),
                _ => None,
            };
        }
        None
    }

    /// Lines of text as characters on a grid from (0, 0), and the grid's size
    /// (columns, rows). Letters are numbered over all the lines, spaces left out.
    pub fn lay(&self, lines: &[Vec<char>]) -> (Vec<Mark>, usize, usize) {
        let mut marks = Vec::new();
        let mut letter = 0;
        for (n, line) in lines.iter().enumerate() {
            // each row so far: characters and whose they are
            let mut rows: Vec<Vec<(char, usize)>> = vec![Vec::new(); self.height];
            for &c in line {
                let Some(glyph) = self.glyph(c) else { continue };
                let width = glyph[0].len();
                let have = rows[0].len();
                // how far the letter can move over what is there: until the first row touches
                let mut over = if self.rules == 0 { 0 } else { width };
                if self.rules != 0 {
                    for (row, new) in rows.iter().zip(glyph) {
                        let room = row.iter().rev().take_while(|c| c.0 == ' ').count();
                        let lead = new.iter().take_while(|c| **c == ' ').count();
                        let ends = (room < have).then(|| row[have - 1 - room].0).zip(new.get(lead));
                        // and one further where the two that touch can become one
                        let shared = ends.is_some_and(|(a, &b)| have > 1 && width > 1 && self.meet(a, b).is_some());
                        over = over.min(room + lead + shared as usize);
                    }
                    over = over.min(have);
                }
                for (row, new) in rows.iter_mut().zip(glyph) {
                    for (k, &b) in new.iter().enumerate() {
                        let at = have - over + k;
                        if at < have {
                            let (a, whose) = row[at];
                            let both = self.meet(a, b).unwrap_or(b);
                            row[at] = (both, if both == a && a != ' ' { whose } else { letter });
                        } else {
                            row.push((b, letter));
                        }
                    }
                }
                if c != ' ' {
                    letter += 1;
                }
            }
            for (r, row) in rows.iter().enumerate() {
                for (col, &(c, letter)) in row.iter().enumerate() {
                    if c != ' ' && c != self.blank {
                        marks.push(Mark { c, row: n * (self.height + self.gap) + r, col, letter });
                    }
                }
            }
        }
        let (left, top) = (marks.iter().map(|m| m.col).min().unwrap_or(0), marks.iter().map(|m| m.row).min().unwrap_or(0));
        for m in &mut marks {
            m.col -= left;
            m.row -= top;
        }
        let size = |f: fn(&Mark) -> usize| marks.iter().map(f).max().map_or(0, |v| v + 1);
        let (cols, rows) = (size(|m| m.col), size(|m| m.row));
        (marks, cols, rows)
    }

    /// What it can write, in order
    #[cfg(test)]
    pub fn all(&self) -> Vec<char> {
        let mut all: Vec<char> = self.letters.keys().copied().filter(|&c| c != ' ').collect();
        if self.capitals {
            all.extend('a'..='z');
        }
        all.sort_unstable();
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(font: &Ascii, text: &str) -> Vec<String> {
        let (marks, cols, rows) = font.lay(&[text.chars().collect()]);
        let mut grid = vec![vec![' '; cols]; rows];
        for m in &marks {
            grid[m.row][m.col] = m.c;
        }
        grid.iter().map(|r| r.iter().collect::<String>().trim_end().to_string()).collect()
    }

    #[test]
    fn letters_join_as_figlet_joins_them() {
        let mut lines = include_str!("figlet-samples.txt").lines().peekable();
        let mut n = 0;
        while let Some((name, text)) = lines.next().and_then(|l| l.split_once('\t')) {
            let mut theirs: Vec<&str> = Vec::new();
            while let Some(l) = lines.next_if(|l| l.ends_with('¶')) {
                theirs.push(l.trim_end_matches('¶'));
            }
            // without the empty rows and columns round it, as ours is
            let lead = theirs.iter().filter(|l| !l.is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap();
            let first = theirs.iter().position(|l| !l.is_empty()).unwrap();
            let last = theirs.iter().rposition(|l| !l.is_empty()).unwrap();
            let theirs: Vec<&str> = theirs[first..=last].iter().map(|l| l.get(lead..).unwrap_or("")).collect();
            let ours = picture(figlet(name), text);
            assert_eq!(ours, theirs, "{name} {text:?}\n{}\n--- figlet:\n{}", ours.join("\n"), theirs.join("\n"));
            n += 1;
        }
        assert_eq!(n, 30);
    }

    #[test]
    fn our_shadow_letters_cover_the_keyboard() {
        assert!(('!'..='~').all(|c| SHADOW.writes(c)));
        for (c, rows) in BLOCKS {
            let rows: Vec<&str> = rows.split('/').collect();
            assert!(rows.len() == 5 && rows.iter().all(|r| r.len() == rows[0].len()), "{c}");
        }
        assert_eq!(picture(&SHADOW, "hi"), ["██╗  ██╗██╗", "██║  ██║██║", "███████║██║", "██╔══██║██║", "██║  ██║██║", "╚═╝  ╚═╝╚═╝"]);
    }
}
