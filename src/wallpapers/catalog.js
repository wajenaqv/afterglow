// The wallpapers AfterGlow offers and their options, for the Settings picker.
// `reacts`: the reactions it shows (signals.rs): pulse, count, flash.
// Keep the ids in sync with WALLPAPERS in src-tauri/src/settings.rs (the tray
// menu and validation) and with the scenes in native/src/scenes.rs.
//
// `by`: for a wallpaper made by someone from the community, their GitHub name.
// It puts the wallpaper in the "community built" tab (its `tag` is then not
// used), tags its card, credits them on its page, and lists it after AfterGlow's own.
//
// Each option is a query parameter the native scene takes; a choice is
// [value, label], and the empty value means the wallpaper's own default (left
// out of the query).

import { WALL_STYLES } from "./clockstyles.js";
import { DEFAULT as WORDS_TEXT, MOST as WORDS_MOST } from "./words.js";

const PALETTE = {
  key: "tint",
  label: "palette",
  choices: [["", "natural"], ["cool", "cool"], ["grey", "grey"], ["warm", "warm"]],
};

// The picker's tabs: each wallpaper's `tag` is one of these (keep `about` to
// one short line: long ones made the cards too tall)
export const TAGS = ["creatures", "nature", "abstract", "sky", "tech", "clock"];

// The side panel (Settings → wallpaper, a click on a card): what each one is in
// a few sentences, and how it reacts. "Waiting apps" is what the code calls
// lanterns: say it the user's way.
export const DETAILS = {
  jellyfish: {
    about: "See-through jellyfish pulse slowly up through dark water, trailing their tentacles.",
    message: "The nearest jelly pulses in the app's colour, then fades.",
    waiting: "Each app keeps one jelly glowing in its colour, breathing slowly. Rest your cursor on it for a moment to mark it seen.",
    many: "More jellies drift in as unread messages pile up.",
    flash: "Every jelly flares at once.",
    hover: "The jelly under your cursor dissolves into shading blocks.",
  },
  "big-jellyfish": {
    about: "One large jellyfish that stays in place and pulses, each beat rippling down its tentacles.",
    message: "It pulses in the app's colour.",
    waiting: "Its glow steps through the colours of the waiting apps. Rest your cursor on it for a moment to mark them seen.",
    flash: "It flares.",
    hover: "Its characters dissolve into shading blocks under your cursor.",
  },
  blackcat: {
    about: "A kitten as black as the night round it: you see it only by the light catching the edge of its fur and by its big round eyes, which blink and follow whatever moves. Every half minute it changes pose (sitting, a loaf, asleep, a stretch): its outline breaks into specks that drift and settle into the new one. Or pick one pose and it keeps it. Its tail sways, and now and then an ear flicks.",
    message: "Its eyes light up in the app's colour, and a little of its fur with them, then fade.",
    waiting: "Each app is a firefly in its colour drifting near the cat, and the cat's eyes follow the newest. Rest your cursor on a firefly for a moment and it flies off.",
    flash: "The moonlight on its fur brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  paws: {
    about: "An invisible cat walks across the screen, leaving glowing paw prints that slowly fade.",
    message: "Another cat walks by, its prints in the app's colour.",
    waiting: "Not yet.",
    flash: "The prints brighten.",
    hover: "Rest your cursor and the cat comes over, circles it and sits a moment.",
  },
  cloudsea: {
    about: "Seen from above after sunset: rolling swells of cloud, their crests lit from behind by the last glow on the horizon.",
    message: "A wave of the app's colour rolls in from the horizon and fades.",
    waiting: "Not yet.",
    flash: "The sky brightens.",
    hover: "None.",
  },
  shimmer: {
    about: "Open water seen from above, with the sun on it: a blaze of light far off that breaks into scattered points of glitter nearer you, moving with the waves.",
    message: "A gust crosses the water towards you, its glitter in the app's colour, which lingers faintly and fades. If that app's light is already on the water, the light flares instead.",
    waiting: "A light in the app's colour floats on the water, with a path of glitter running from it towards you. Rest your cursor on it and it goes out.",
    flash: "The light on the water flares.",
    hover: "None.",
  },
  pond: {
    about: "A still pond in the rain, seen from above under an overcast sky: pale water far off, dark water near you, and rings spreading from every drop.",
    message: "One bigger drop lands, and its spark and its rings are in the app's colour. If that app is waiting, it lands on the app's spot.",
    waiting: "A steady drip: a drop in the app's colour keeps landing on the same spot every few seconds, and the water there holds a faint tint of the colour. Rest your cursor on the spot and it stops.",
    flash: "The rings brighten.",
    hover: "None.",
  },
  manta: {
    about: "One manta ray gliding through dark water, see-through and glowing like the jellyfish. Its wide wings beat very slowly, light running out along them with each beat, and the wingtips leave a trail of sparks.",
    message: "The app's colour spreads from its heart out along both wings, then fades.",
    waiting: "Each app lights a stretch of a wing's front edge in its colour, moving with the beat. Rest your cursor on it for a moment to mark it seen: the wing goes back to its own light.",
    flash: "The whole manta brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  undersea: {
    about: "Looking up at the sea's surface from just under it: sky through the ripples, the sun broken into glitter, a net of light dancing overhead and shafts of light reaching down into the dark.",
    message: "A ring of ripples spreads on the surface, lit in the app's colour.",
    waiting: "A band of the surface where the passing swells light up in the app's colour. Rest your cursor on it for a moment to mark it seen.",
    flash: "The light on the surface flares.",
    hover: "None.",
  },
  caustics: {
    about: "Sunlight on the floor of a pool, gathered by the waves above into a slow net of bright lines that stretches, folds and joins again, with a fainter net underneath. Fine ripples make it shimmer, and its crossings glint. Clouds pass over the sun, and about once a minute a breeze crosses the water and wrinkles the light.",
    message: "A drop lands: a ripple in the app's colour runs outwards through the net, then fades.",
    waiting: "Each app gathers the light around one place into a knot in its colour. Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole net brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  sakura: {
    about: "A cherry branch at night, crossing the moon. The wind comes in gusts: the twigs sway, and petals tear loose and flutter down.",
    message: "A blossom opens in the app's colour, sheds a few petals, and fades back to pink.",
    waiting: "Each app keeps one big blossom lit in its colour. Rest your cursor on it for a moment to mark it seen: it drops its petals.",
    flash: "The whole branch lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  constellation: {
    about: "Stars gather until they make a cat, asleep, playing or reaching for a star, its Latin name underneath. It holds, the stars go out, and the next one gathers elsewhere.",
    message: "A shooting star in the app's colour, its trail lingering.",
    waiting: "Each app is a bright star in its colour in the upper sky. Rest your cursor on it for a moment to mark it seen: it shoots off.",
    flash: "Every star flares.",
    hover: "Sweep your cursor quickly across the sky for a shooting star.",
  },
  currents: {
    about: "Thousands of fine strands combed by a slow, invisible current. They bend with the flow, stretch into ribbons where it runs fast and shrink away where it is still.",
    message: "The app's colour spills into the current, drifts along with it and fades.",
    waiting: "Each app keeps a patch of strands lit in its colour, breathing slowly. Rest your cursor on it for a moment to mark it seen: the current carries it off.",
    flash: "Every strand brightens and stretches.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  magnet: {
    about: "Filings of light round invisible magnetic poles. The poles drift past each other, and the loops between them bend, part and join again.",
    message: "A pole in the app's colour appears, pulls the field round itself and fades.",
    waiting: "Each app is a pole in its colour. Rest your cursor on it for a moment to mark it seen: it lets go.",
    flash: "Every filing brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  attractor: {
    about: "Thin folded veils of light, the shape of a strange attractor: one small formula over and over. The folds breathe and slide, slowly.",
    message: "A thread in the app's colour slides through the folds and fades.",
    waiting: "Each app keeps a thread lit in its colour, with a bright bead on it. Rest your cursor on the bead for a moment to mark it seen.",
    flash: "Every fold lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  silk: {
    about: "A sheet of sheer silk falling down the screen like a veil. You see through it, and it glows where it folds over itself.",
    message: "The app's colour slides down the cloth, folding with it, and fades.",
    waiting: "Each app keeps a patch of the cloth lit in its colour, breathing slowly. Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole sheet lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  drape: {
    about: "A sheet of sheer silk gathered at one point and hanging in folds. You see through it, and it glows where it folds over itself.",
    message: "The app's colour slides down the cloth, folding with it, and fades.",
    waiting: "Each app keeps a patch of the cloth lit in its colour, breathing slowly. Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole sheet lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  marble: {
    about: "Bands of light combed through dark liquid, like marbled paper, each with a satin sheen along it: they bunch where the flow squeezes them and fade into dark pools. It drifts slowly.",
    message: "A drop of the app's colour runs along one band, spreading as it fades.",
    waiting: "Each app keeps a stretch of one band lit in its colour, breathing slowly. Rest your cursor on it for a moment to mark it seen.",
    flash: "Every band brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  satin: {
    about: "Big soft folds of satin, emerald where the light catches them and near-black in the hollows, with fine streaks running along every fold. The folds sway slowly.",
    message: "A sheen of the app's colour slides across the folds and fades.",
    waiting: "Each app keeps a patch of a fold lit in its colour, breathing slowly. Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole cloth brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  fluted: {
    about: "A wall of ribbed glass with wide, soft bands of light drifting slowly behind it. Every rib bends the light into a long leaning blade, white-hot down its middle, and thin lines of light carry on into the dark. A slow ripple runs along the bands, so the blades rise and fall.",
    message: "A round light in the app's colour crosses behind the glass and fades.",
    waiting: "Each app keeps a round light in its colour resting close behind the glass, breathing slowly. Rest your cursor on it for a moment to mark it seen.",
    flash: "Every light behind the glass brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  murmuration: {
    about: "Thousands of starlings at dusk, flying as one shape that folds, stretches and pours over a low line of trees. The sun has just gone behind the trees and lights the flock from there, so each fold shades the next.",
    message: "The app's colour ripples out through the flock from one bird, then fades.",
    waiting: "Each app keeps a knot of birds lit in its colour. Rest your cursor on it for a moment to mark it seen, and it scatters into the flock.",
    flash: "Every bird lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  rings: {
    about: "Four overlapping rings in a row, drawn in small strokes of light lying along each line, with a soft glow round them that thins into specks. Every few seconds a leaning band of light passes slowly over them from left to right.",
    message: "A wash of the app's colour passes over the rings from left to right, then fades.",
    waiting: "Each app holds one ring in its colour, breathing slowly. Rest your cursor on that ring for a moment to mark it seen.",
    flash: "All four rings brighten.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  taillight: {
    about: "A car's rear light at night: one bright line the whole width, and at each end three leaning panels of lit and dark squares, each taller than the one inside it, mirrored in a wet road. A soft swell of light travels out from the middle every few seconds, and now and then a panel's squares change over. The first lamp is the new Audi RS 5's.",
    message: "A sweep of the app's colour runs out from the middle along the lamp, like a turn signal, then fades.",
    waiting: "Each app holds one panel in its colour, breathing slowly. Rest your cursor on that panel for a moment to mark it seen.",
    flash: "The whole lamp brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  startrails: {
    about: "A long exposure of the night sky: the stars turn slowly round the pole star, each leaving a thin arc of light, above dark mountains.",
    message: "One star's trail lights up in the app's colour, then fades.",
    waiting: "Each app keeps a trail glowing in its colour. Rest your cursor on its star for a moment to mark it seen.",
    flash: "Every trail brightens.",
    hover: "None.",
  },
  eventhorizon: {
    about: "A black hole close up: a clean round shadow with a white crescent hugging it, and the glowing disk sweeping round and arching over its top, bent by its gravity. Near the hole the gas runs in white-hot streaks; further out it billows in clouds of dots, with dark gas drifting in front and the hole's light shining out through it in rays. Busy and grainy on purpose: colours change from character to character, streaks break up, patches of 0s and 1s drift by.",
    message: "A band of the app's colour is drawn in from the rim of the disk, then the crescent flares in it.",
    waiting: "Each app is a hot clump in its colour riding round near the hole. Rest your cursor on it for a moment to mark it seen: it fades away.",
    flash: "Everything brightens.",
    hover: "None.",
  },
  planet: {
    about: "A ringed planet made of specks of light, in two colours. The globe turns slowly, the dust of the rings goes round, and the planet's shadow falls across them. Rim is a dark globe with a glowing edge; lantern glows from inside; crescent is lit from behind, a thin bright sliver with a wide shadow across the rings.",
    message: "The app's colour runs outward through the rings and the glow round the globe takes it, then fades.",
    waiting: "Each app lights one lane of the rings in its colour (a small moon when there are no rings). Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole planet brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  galaxy: {
    about: "One spiral galaxy made of specks of light, tilted and turning slowly. Its arms wind out from a warm core, combed into fine threads, with dark dust along their inner edges and clusters of new stars strung along them. Stars nearer the middle go round faster, lighting up as they pass through an arm.",
    message: "The app's colour runs outward from the core through the arms, then fades.",
    waiting: "Each app lights a stretch of one arm in its colour, turning with the galaxy. Rest your cursor on it for a moment to mark it seen: the arm goes back to its own light.",
    flash: "The whole galaxy brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  star: {
    about: "One star up close, so large that only its curve shows, rising from the bottom of the screen into the black. Its edge burns, its face smoulders in fine threads, thin rays stream off it, and now and then a row of fine arches rises from the edge, glows and sinks back.",
    message: "Arches in the app's colour rise from the edge, and the colour spreads along it from their feet, then they sink.",
    waiting: "Each app raises a row of arches in its colour, which after a minute settles into a glow on the edge. Rest your cursor on it for a moment to mark it seen, and it fades.",
    flash: "The whole star brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  worldmap: {
    about: "The world at night, drawn from NASA's pictures of the Earth's lights: every lit place a character, the big cities points of white. The lights follow each place's own evening, coming on as its night falls and thinning to specks by day, or they can all stay on. A wide screen shows the whole world; a tall one, the part of it round your time zone.",
    message: "The app's colour spreads out from a big city through the lights round it, then goes out light by light.",
    waiting: "Each app lights a whole country in its colour, drawn in rings (which country says nothing about where anyone is). Rest your cursor on it for a moment to mark it seen.",
    flash: "Every light brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  ink: {
    about: "Colour folded into itself like ink poured into water, or a nebula: a slow plume with bright threads where the folds tighten, among faint stars. It drifts too slowly to see moving, only to notice it has changed. A star inside lights the ink round it; a faint veil hangs far behind.",
    message: "A drop of the app's colour blooms in the folds, then fades.",
    waiting: "Each app leaves a small stain of its colour in the ink. Rest your cursor on it for a moment to mark it seen.",
    flash: "The ink brightens.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  radar: {
    about: "A phosphor radar screen: the beam sweeps round, and everything it passes flares and slowly fades. Range rings, bearings, a stretch of coast.",
    message: "A new contact comes in from the rim in the app's colour.",
    waiting: "Each app is a contact labelled with its name, refreshed on every sweep. Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole screen flares.",
    hover: "None.",
  },
  dashboard: {
    about: "This computer at work, as a control panel in characters: gauges, temperatures, cores, charts of the last ten minutes. The numbers are read here and stay here.",
    message: "A dotted line in the app's colour marks the moment on every chart, the cpu gauge takes its colour for a while, and the alert panel lights up.",
    waiting: "Each app is a row in the alert panel with a blinking light. Rest your cursor on its row for a moment to mark it seen.",
    flash: "Everything brightens for a moment.",
    hover: "None.",
  },
  circuit: {
    about: "A dark circuit board at work: packets of bits run between the chips, the copper glows on behind them, and what arrives changes what a chip shows.",
    message: "A packet in the app's colour runs in from the edge and is passed on from chip to chip.",
    waiting: "Each app takes a chip showing its name, with a blinking LED. Rest your cursor on it for a moment to mark it seen.",
    flash: "Current surges through every trace.",
    hover: "None.",
  },
  silicon: {
    about: "Electronics in solid glowing copper: chips standing up as blocks on a board, seen at an angle, with signals running along the traces and the copper glowing on behind them.",
    message: "A signal in the app's colour runs in along one trace and out along others.",
    waiting: "Each app lights a core of a chip in its colour. Rest your cursor on it for a moment to mark it seen.",
    flash: "All the copper lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  "silicon-processor": {
    about: "One big chip seen from above in solid glowing copper, its traces fanning out on every side, with signals running along them and the copper glowing on behind them.",
    message: "A signal in the app's colour runs in along one trace and out along others.",
    waiting: "Each app lights a core of the chip in its colour. Rest your cursor on it for a moment to mark it seen.",
    flash: "All the copper lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  "silicon-dark": {
    about: "A whole circuit board in the dark: you only see its copper where a signal has just passed, glowing on for a moment behind it.",
    message: "A signal in the app's colour runs in along one trace and out along others.",
    waiting: "Each app lights a trace in its colour. Rest your cursor on it for a moment to mark it seen.",
    flash: "All the copper lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  impossible: {
    about: "An impossible shape in solid glowing pieces, each tucked under the next all the way round. A light runs along them, under and over, and never reaches the end.",
    message: "A light in the app's colour races round the shape and fades.",
    waiting: "Each app is a light in its colour going round for ever. Rest your cursor on it for a moment to mark it seen.",
    flash: "The whole shape lights up.",
    hover: "None: the cursor only marks waiting apps as seen.",
  },
  clock: {
    about: "The time, big and glowing in the middle of the screen, in any of the clock styles, with the date underneath.",
    message: "The digits glow in the app's colour, then fade.",
    waiting: "Each app is a dot in its colour under the date. Rest your cursor on it for a moment to mark it seen.",
    flash: "The digits flare.",
    hover: "The heywajih style glitches under a moving cursor; the others don't react.",
  },
  words: {
    about: "Type anything you like, a name, a line, a reminder, and pick one of ten fonts, from big ASCII letters to blackletter. Your words are written in the dark, with a candle drifting over them, and written again every ten minutes.",
    message: "The app's colour runs along the writing, then fades.",
    waiting: "Each app colours the first letter of a line, then of a word. Rest your cursor on it for a moment to mark it seen.",
    flash: "The words flare.",
  },
};

// The techy wallpapers (radar, circuit, silicon, impossible): the phosphor, and the CRT overlay
const PHOSPHOR = { key: "tint", label: "phosphor", choices: [["", "green"], ["amber", "amber"], ["ice", "ice blue"], ["white", "white"]] };
const CRT = { key: "crt", label: "scanlines", choices: [["", "on"], ["0", "off"]] };

// A wallpaper's own hover effect, or none
const fx = (text) => ({ key: "fx", label: "hover", choices: [["", text], ["0", "nothing"]] });
// What the cursor does to a jelly (a lit one is marked seen either way)
const SCRAMBLE = { key: "scramble", label: "hover", choices: [["", "scramble"], ["0", "nothing"]] };
// The jellyfish's drifting specks ("marine snow"), or plain black water
const SPECKS = { key: "specks", label: "background", choices: [["", "specks"], ["0", "black"]] };

export const WALLPAPERS = [
  {
    id: "jellyfish",
    name: "jellyfish",
    about: "Glowing jellyfish drifting up through dark water.",
    tag: "creatures",
    options: [PALETTE, { key: "count", label: "count", choices: [["", "auto"], ...Array.from({ length: 10 }, (_, i) => [String(i + 1), String(i + 1)])] }, SPECKS, SCRAMBLE],
    reacts: ["pulse", "lanterns", "count", "flash"],
  },
  {
    id: "big-jellyfish",
    name: "big jellyfish",
    about: "One big jellyfish, pulsing where it floats.",
    tag: "creatures",
    options: [PALETTE, { key: "hue", label: "colour", choices: [["", "random"], ...Array.from({ length: 6 }, (_, i) => [String(i + 1), String(i + 1)])], hues: true }, SPECKS, SCRAMBLE],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "manta",
    name: "manta",
    about: "A glowing manta ray, its wings beating slowly.",
    tag: "creatures",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "clock",
    name: "clock",
    about: "The time, big and glowing, in many styles.",
    tag: "clock",
    options: [
      {
        key: "style",
        label: "style",
        choices: WALL_STYLES.map((s) => [s === "heywajih" ? "" : s, { tube: "phosphor tube", text: "plain text" }[s] ?? s]),
      },
      { key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["grey", "grey"], ["warm", "warm"], ["green", "AfterGlow green"], ["custom", "my own colours"]] },
      // colours of your own, used while the palette is "my own colours": the
      // gradient runs from the top one to the bottom one (solid: the top one)
      { key: "colour", label: "top colour", type: "color", when: ["tint", "custom"], value: "#ff5fa2" },
      { key: "colour2", label: "bottom colour", type: "color", when: ["tint", "custom"], value: "#7a5cff" },
      { key: "fill", label: "fill", choices: [["", "gradient"], ["solid", "solid"]] },
      { key: "hours", label: "hours", choices: [["", "like my system"], ["12", "12-hour"], ["24", "24-hour"]] },
      fx("glitch (heywajih)"),
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "words",
    name: "words",
    about: "Type your own words, lit by candlelight.",
    tag: "abstract",
    options: [
      // what you type stays on this computer (words.js encode keeps it query-safe)
      { key: "text", label: "your words", type: "text", placeholder: WORDS_TEXT, most: WORDS_MOST },
      { key: "font", label: "font", choices: [["black", "blackletter"], ["italic", "italic"], ["brush", "brush"], ["line", "one line"], ["mono", "JetBrains Mono"], ["shadow", "Block shadow"], ["", "Slant"], ["big", "Big"], ["larry", "Larry 3D"], ["colossal", "Colossal"]] },
      { key: "place", label: "place", choices: [["left", "left"], ["center", "center"], ["", "right of center"]] },
      { key: "tint", label: "palette", choices: [["", "candle gold"], ["moon", "moonlight"], ["pink", "purple pink"], ["teal", "turquoise"], ["red", "vermilion"], ["green", "AfterGlow green"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "shimmer",
    name: "shimmer",
    about: "Sunlight glittering on open water.",
    tag: "nature",
    options: [
      { key: "tint", label: "palette", choices: [["", "natural"], ["warm", "warm"], ["cool", "cool"], ["red", "red"], ["grey", "grey"], ["green", "AfterGlow green"]] },
      { key: "water", label: "water", choices: [["", "soft colour"], ["black", "black"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "pond",
    name: "pond",
    about: "Rain on a still pond.",
    tag: "nature",
    options: [
      { key: "tint", label: "palette", choices: [["", "natural"], ["warm", "warm"], ["cool", "cool"], ["grey", "grey"], ["green", "AfterGlow green"]] },
      { key: "rain", label: "rain", choices: [["1", "light"], ["", "steady"], ["3.5", "heavy"]] },
      { key: "water", label: "water", choices: [["", "soft colour"], ["black", "black"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "undersea",
    name: "under the surface",
    about: "Looking up at the sea's surface from below.",
    tag: "nature",
    // times of day: each also moves the sun (palettes.js UNDERSEA)
    options: [{ key: "tint", label: "palette", choices: [["", "noon"], ["morning", "morning"], ["dusk", "dusk"], ["night", "night"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "caustics",
    name: "caustics",
    about: "Sunlight rippling on the floor of a pool.",
    tag: "nature",
    options: [{ key: "tint", label: "palette", choices: [["", "pool"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "silk",
    name: "silk",
    about: "A veil of sheer silk, glowing where it folds.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "drape",
    name: "drape",
    about: "Sheer silk gathered at one point, hanging in folds.",
    tag: "abstract",
    // blues by default, unlike silk (palettes.js drapeTint)
    options: [{ key: "tint", label: "palette", choices: [["", "blues"], ["pink", "purple pink"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "fluted",
    name: "fluted glass",
    about: "Soft bands of light behind ribbed glass.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "blue, gold & silver"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "marble",
    name: "marble",
    about: "Lines of light combed through dark liquid.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "wine"], ["emerald", "emerald"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "satin",
    name: "satin",
    about: "Soft folds of satin catching the light.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "emerald"], ["wine", "wine"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "planet",
    name: "planet",
    about: "A glowing ringed planet made of specks of light.",
    tag: "sky",
    options: [
      { key: "look", label: "light", choices: [["", "rim"], ["lantern", "lantern"], ["crescent", "crescent"]] },
      { key: "rings", label: "rings", choices: [["", "rings"], ["0", "no rings"]] },
      { key: "tint", label: "palette", choices: [["", "natural"], ["cool", "ice"], ["warm", "ember"], ["grey", "grey"], ["green", "AfterGlow green"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "galaxy",
    name: "galaxy",
    about: "A spiral galaxy of glowing specks, slowly turning.",
    tag: "sky",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "star",
    name: "star",
    about: "The burning curve of a star, seen up close.",
    tag: "sky",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "worldmap",
    name: "world map",
    about: "The world's lights at night, as seen from space.",
    tag: "sky",
    options: [
      { key: "lights", label: "lights", choices: [["", "follow the time of day"], ["always", "always on"]] },
      { key: "tint", label: "palette", choices: [["", "AfterGlow green"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["pink", "purple pink"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "ink",
    name: "ink",
    about: "Colour folded into itself like ink in water.",
    tag: "sky",
    options: [
      { key: "tint", label: "palette", choices: [["", "natural"], ["bluegold", "blue & gold"], ["red", "red"], ["green", "AfterGlow green"]] },
      { key: "light", label: "light inside", choices: [["", "on"], ["0", "off"]] },
      { key: "veil", label: "far veil", choices: [["", "on"], ["0", "off"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "currents",
    name: "currents",
    about: "Strands of light combed by a slow current.",
    tag: "abstract",
    options: [
      { key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] },
      { key: "flow", label: "flow", choices: [["", "normal"], ["calm", "calm"], ["lively", "lively"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "magnet",
    name: "magnet",
    about: "Filings of light round drifting magnetic poles.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "paws",
    name: "paw prints",
    about: "Glowing paw prints of an invisible cat.",
    tag: "creatures",
    options: [PALETTE, fx("the cat visits")],
    reacts: ["pulse", "flash"],
  },
  {
    id: "blackcat",
    name: "cat",
    about: "A cat, seen only by the light on its fur and its glowing eyes.",
    tag: "creatures",
    options: [{ key: "tint", label: "palette", choices: [["", "Lucky"], ["nooshie", "Nooshie"], ["sylvester", "Sylvester"], ["mishka", "Mishka"], ["mia", "Mia"], ["green", "AfterGlow green"]] },
      { key: "pose", label: "pose", choices: [["", "all of them"], ["sitting", "sitting"], ["loaf", "loaf"], ["asleep", "asleep"], ["stretch", "stretching"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "sakura",
    name: "sakura",
    about: "A cherry branch at night, petals on the wind.",
    tag: "nature",
    options: [
      { key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] },
      { key: "moon", label: "moon", choices: [["", "on"], ["0", "off"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "murmuration",
    name: "murmuration",
    about: "A great flock of starlings folding across the dusk.",
    tag: "nature",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "constellation",
    name: "constellation",
    about: "Cats drawn in the stars, one after another.",
    tag: "sky",
    options: [
      { key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] },
      { key: "pose", label: "cat", choices: [["", "all of them"], ["sitting", "sitting"], ["sleeping", "sleeping"], ["loaf", "loaf"], ["peeking", "peeking"], ["reaching", "reaching for a star"], ["walking", "trotting"], ["stretching", "stretching"], ["yarn", "with yarn"], ["pair", "two in love"]] },
      fx("shooting star"),
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "rings",
    name: "rings",
    about: "Four glowing rings, a band of light passing over.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "red"], ["white", "white"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "taillight",
    name: "tail light",
    about: "A car's rear light at night, on a wet road.",
    tag: "abstract",
    options: [],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "silicon",
    name: "stacked chips",
    about: "Chips stacked on a board in glowing copper, signals running through.",
    tag: "tech",
    options: [PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "silicon-processor",
    name: "processor",
    about: "One big chip in glowing copper, signals fanning out.",
    tag: "tech",
    options: [PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "silicon-dark",
    name: "in the dark",
    about: "A board you only see where a signal has just passed.",
    tag: "tech",
    options: [PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "circuit",
    name: "circuit board",
    about: "A circuit board at work, bits running between its chips.",
    tag: "tech",
    options: [{ key: "board", label: "chips", choices: [["", "mixed"], ["processor", "one big processor"]] }, { key: "traffic", label: "traffic", choices: [["", "calm"], ["busy", "busy"]] }, { key: "fill", label: "layout", choices: [["", "fill the screen"], ["clear", "clear of the icons"]] }, PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "attractor",
    name: "attractor",
    about: "Folded veils of light from one small formula.",
    tag: "abstract",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["cool", "cool"], ["warm", "warm"], ["grey", "grey"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "impossible",
    name: "impossible",
    about: "Impossible shapes with a light running through them.",
    tag: "tech",
    options: [{ key: "object", label: "shape", choices: [["", "triangle"], ["square", "square"], ["pentagon", "pentagon"], ["hexagon", "hexagon"], ["cube", "cube"], ["reutersvard", "triangle of cubes"], ["stairs", "stairs"]] }, PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "radar",
    name: "radar",
    about: "A phosphor radar sweep; waiting apps are contacts.",
    tag: "tech",
    options: [PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "cloudsea",
    name: "cloud sea",
    about: "A sea of cloud after sunset, its swells lit from behind.",
    tag: "nature",
    options: [PALETTE],
    reacts: ["pulse", "flash"],
  },
  {
    id: "startrails",
    name: "star trails",
    about: "A long exposure of the stars over mountains.",
    tag: "sky",
    options: [{ key: "tint", label: "palette", choices: [["", "natural"], ["colour", "star colours"], ["cool", "cool"], ["warm", "warm"], ["green", "AfterGlow green"]] }],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "dashboard",
    name: "dashboard",
    about: "This computer's own numbers as a control panel; waiting apps are alerts.",
    tag: "tech",
    options: [PHOSPHOR, CRT],
    reacts: ["pulse", "lanterns", "flash"],
  },
  {
    id: "eventhorizon",
    name: "event horizon",
    about: "A black hole close up, its disk of glowing gas in streaks, clouds and rays.",
    tag: "sky",
    options: [
      { key: "tint", label: "palette", choices: [["", "violet"], ["fire", "fire"], ["cool", "ice"], ["teal", "teal"], ["green", "AfterGlow green"]] },
    ],
    reacts: ["pulse", "lanterns", "flash"],
  },
];

// AfterGlow's own first, then the community's (each in the order above)
WALLPAPERS.sort((a, b) => Boolean(a.by) - Boolean(b.by));

/** The picker's tab for wallpapers made by the community (those with `by`) */
export const COMMUNITY = "community built";

/** The tab a wallpaper is in */
export const tabOf = (w) => (w.by ? COMMUNITY : (w.tag ?? ""));

/** The picker's tabs, beside "all": the community's only once it has a wallpaper */
export const TABS = WALLPAPERS.some((w) => w.by) ? [...TAGS, COMMUNITY] : TAGS;

// The big jellyfish's colour menu names the colours of the chosen palette
// (jellyfish.js TINTS order; grey has only five)
export const HUE_NAMES = {
  "": ["pink", "violet", "cyan", "peach", "gold", "mint"],
  cool: ["cyan", "blue", "aqua", "indigo", "teal", "ice"],
  grey: ["pearl", "silver", "mist", "slate", "ivory"],
  warm: ["coral", "rose", "peach", "gold", "amber", "berry"],
};

// Options object -> "k=v&k2=v2" (defaults left out)
export function queryFor(options = {}) {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(options)) if (v) q.set(k, v);
  return q.toString();
}
