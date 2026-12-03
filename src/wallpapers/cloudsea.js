// Cloud sea: the glow left behind after the sun has set, seen from high above a
// rolling sea of cloud. This file only picks the look:
//
//   cloudsea-light.js  the scene's light (shared by every look, JS and GLSL)
//   cloudsea-glow.js   shimmer's treatment (default): a soft wash of the light,
//                      characters only where there is real light, points with
//                      a bloom on the crests and for the stars.
//                      ?look=ink (default: dimmer wash, more characters) | glow
//   cloudsea-old.js    the first look, every cell a coloured character
//                      (?look=old), and ?smooth, a plain image of the light
//
// Options for every look: ?tint=natural|cool|grey|warm ?dusk=0..1 ?cycle=seconds

import { params } from "./common.js";

if (params.get("look") === "old" || params.has("smooth")) import("./cloudsea-old.js");
else import("./cloudsea-glow.js");
