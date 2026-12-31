// Two-tone icons drawn for fleetyards.net (GPLv3, fleetyards/fleetyards: shared/glyphs,
// Locations/KindIcon and Hardpoints/CategoryIcon), on Font Awesome's grid: a faded
// layer under a full one. The site's other icons are Font Awesome Pro, which can't ship here.
export interface Glyph {
  /** 512 unless it is a wide one. */
  width?: number;
  /** Masks; `{id}` is replaced per rendered icon, so two on a page never share one. */
  defs?: string;
  secondary: string;
  primary: string;
}

/** Places, by the kind the starmap gives them. */
export const PLACE_GLYPHS: Record<string, Glyph> = {
  star: {
    secondary: '<circle cx="256" cy="256" r="236" fill-opacity="0.5"/><circle cx="256" cy="256" r="196"/>',
    primary: '<circle cx="256" cy="256" r="150"/>',
  },
  planet: {
    defs: '<mask id="{id}-back" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><path d="M110 256 A146 146 0 0 1 402 256 Z" fill="#000"/></mask><mask id="{id}-gap" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g transform="rotate(-22 256 256)"><path d="M20 256 A236 76 0 0 0 492 256" fill="none" stroke="#000" stroke-width="76"/></g></mask>',
    secondary: '<g transform="rotate(-22 256 256)" mask="url(#{id}-back)"><ellipse cx="256" cy="256" rx="236" ry="76" fill="none" stroke="currentColor" stroke-width="34"/></g>',
    primary: '<circle cx="256" cy="256" r="146" mask="url(#{id}-gap)"/>',
  },
  moon: {
    defs: '<mask id="{id}-shade" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><circle cx="336" cy="196" r="172" fill="#000"/></mask>',
    secondary: '<circle cx="256" cy="256" r="200"/>',
    primary: '<circle cx="256" cy="256" r="200" mask="url(#{id}-shade)"/>',
  },
  station: {
    secondary: '<rect x="24" y="136" width="120" height="104" rx="10"/><rect x="24" y="272" width="120" height="104" rx="10"/><rect x="368" y="136" width="120" height="104" rx="10"/><rect x="368" y="272" width="120" height="104" rx="10"/>',
    primary: '<rect x="132" y="242" width="248" height="28" rx="10"/><rect x="242" y="56" width="28" height="400" rx="12"/><circle cx="256" cy="256" r="72"/><circle cx="256" cy="56" r="26"/>',
  },
  city: {
    defs: '<mask id="{id}-windows" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="#000"><rect x="132" y="232" width="24" height="28" rx="4"/><rect x="132" y="290" width="24" height="28" rx="4"/><rect x="132" y="348" width="24" height="28" rx="4"/><rect x="292" y="196" width="24" height="28" rx="4"/><rect x="292" y="254" width="24" height="28" rx="4"/><rect x="292" y="312" width="24" height="28" rx="4"/><rect x="292" y="370" width="24" height="28" rx="4"/></g></mask>',
    secondary: '<rect x="196" y="120" width="72" height="320" rx="10"/><rect x="360" y="232" width="96" height="208" rx="10"/><rect x="216" y="64" width="12" height="60" rx="6"/>',
    primary: '<g mask="url(#{id}-windows)"><rect x="104" y="200" width="88" height="240" rx="10"/><rect x="264" y="164" width="88" height="276" rx="10"/></g><rect x="40" y="432" width="432" height="40" rx="12"/>',
  },
  spaceport: {
    secondary: '<ellipse cx="256" cy="436" rx="236" ry="60"/><rect x="212" y="306" width="32" height="34" rx="8"/><rect x="268" y="306" width="32" height="34" rx="8"/>',
    primary: '<path d="M256 16 L328 166 L448 276 L448 306 L330 296 L318 320 L194 320 L182 296 L64 306 L64 276 L184 166 Z"/><ellipse cx="256" cy="436" rx="150" ry="30" fill="none" stroke="currentColor" stroke-width="20"/>',
  },
  outpost: {
    secondary: '<path d="M56 416 A152 152 0 0 1 360 416 Z"/>',
    primary: '<rect x="32" y="408" width="448" height="40" rx="12"/><rect x="170" y="336" width="76" height="80" rx="14"/><rect x="404" y="108" width="28" height="308" rx="10"/><path d="M432 108 L496 140 L432 172 Z"/>',
  },
  asteroid: {
    defs: '<mask id="{id}-craters" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><circle cx="214" cy="226" r="40" fill="#000"/><circle cx="300" cy="320" r="28" fill="#000"/><circle cx="318" cy="208" r="18" fill="#000"/></mask>',
    secondary: '<path d="M402 70 L452 84 L466 128 L436 156 L392 142 L380 98 Z"/><path d="M70 392 L108 380 L132 410 L118 450 L78 456 L56 424 Z"/>',
    primary: '<path mask="url(#{id}-craters)" d="M168 112 L284 96 L372 150 L410 252 L380 360 L280 420 L170 404 L104 324 L96 212 Z"/>',
  },
  jump_point: {
    secondary: '<g fill="none" stroke="currentColor" stroke-width="34" stroke-linecap="round"><path d="M256 40 A216 216 0 0 1 472 256"/><path d="M256 472 A216 216 0 0 1 40 256"/><path d="M118 118 A196 196 0 0 1 200 66"/><path d="M394 394 A196 196 0 0 1 312 446"/></g>',
    primary: '<path d="M256 136 A120 120 0 1 1 136 256" fill="none" stroke="currentColor" stroke-width="40" stroke-linecap="round"/><circle cx="256" cy="256" r="48"/>',
  },
  district: {
    secondary: '<path d="M40 340 L472 340 L404 452 L108 452 Z"/>',
    primary: '<rect x="96" y="200" width="88" height="128" rx="10"/><rect x="212" y="104" width="88" height="224" rx="10"/><rect x="328" y="168" width="88" height="160" rx="10"/><rect x="40" y="320" width="432" height="36" rx="12"/>',
  },
  point_of_interest: {
    defs: '<mask id="{id}-hole" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><circle cx="256" cy="196" r="58" fill="#000"/></mask>',
    secondary: '<ellipse cx="256" cy="450" rx="150" ry="38"/>',
    primary: '<path mask="url(#{id}-hole)" d="M256 24 C356 24 432 98 432 196 C432 300 320 396 256 448 C192 396 80 300 80 196 C80 98 156 24 256 24 Z"/>',
  },
  nav_point: {
    secondary: '<circle cx="256" cy="256" r="164" fill="none" stroke="currentColor" stroke-width="40"/>',
    primary: '<rect x="238" y="16" width="36" height="128" rx="14"/><rect x="238" y="368" width="36" height="128" rx="14"/><rect x="16" y="238" width="128" height="36" rx="14"/><rect x="368" y="238" width="128" height="36" rx="14"/><circle cx="256" cy="256" r="48"/>',
  },
  clinic: {
    secondary: '<rect x="40" y="40" width="432" height="432" rx="72"/>',
    primary: '<rect x="216" y="104" width="80" height="304" rx="16"/><rect x="104" y="216" width="304" height="80" rx="16"/>',
  },
};
/** A place of a kind this version doesn't know. */
export const OTHER_PLACE_GLYPH: Glyph = {
  secondary: '<circle cx="256" cy="256" r="216"/>',
  primary: '<circle cx="256" cy="256" r="80"/>',
};

/** An RSI Zeus Mk II. */
export const SHIP_GLYPH: Glyph = {
  width: 640,
  defs: '<mask id="{id}-zeus" maskUnits="userSpaceOnUse" x="-10" y="-10" width="660" height="500"><rect x="-10" y="-10" width="660" height="500" fill="#fff"/><path d="M82 228.8Q82 212 98.36 208.19L142.2 198Q168 192 194.24 188.38L263.69 178.8Q284 176 303.2 168.8L328.8 159.2Q348 152 368.51 152L442 152Q470 152 495.92 162.6L547.33 183.64Q558 188 565.2 197L574.8 209Q582 218 582 229.53L582 250.47Q582 262 574.8 271L565.2 283Q558 292 547.33 296.36L495.92 317.4Q470 328 442 328L368.51 328Q348 328 328.8 320.8L303.2 311.2Q284 304 263.69 301.2L194.24 291.62Q168 288 142.2 282L98.36 271.81Q82 268 82 251.2ZM14 233.2Q14 223 23.78 220.11L44.8 213.9Q58 210 58 223.76L58 256.24Q58 270 44.8 266.1L23.78 259.89Q14 257 14 246.8Z" fill="#000"/></mask>',
  secondary: '<path transform="translate(320 256) scale(1.1586) translate(423.3 -31.2) rotate(149)" mask="url(#{id}-zeus)" d="M0 232Q0 220 10.55 214.28L33.6 201.8Q48 194 63.77 189.59L289.18 126.61Q320 118 349.38 105.33L414.51 77.23Q422 74 426.8 67.4L433.2 58.6Q438 52 445.45 48.66L545.79 3.68Q554 0 561.2 5.4L570.8 12.6Q578 18 573.73 25.92L558.4 54.4Q550 70 560.95 83.93L585.77 115.52Q594 126 604.8 133.8L619.2 144.2Q630 152 618 157.78L586.81 172.79Q576 178 585.6 185.2L598.4 194.8Q608 202 608 214L608 266Q608 278 598.4 285.2L585.6 294.8Q576 302 586.81 307.21L618 322.22Q630 328 619.2 335.8L604.8 346.2Q594 354 585.77 364.48L560.95 396.07Q550 410 558.4 425.6L573.73 454.08Q578 462 570.8 467.4L561.2 474.6Q554 480 545.79 476.32L445.45 431.34Q438 428 433.2 421.4L426.8 412.6Q422 406 414.51 402.77L349.38 374.67Q320 362 289.18 353.39L63.77 290.41Q48 286 33.6 278.2L10.55 265.72Q0 260 0 248Z"/>',
  primary: '<path transform="translate(320 256) scale(1.1586) translate(423.3 -31.2) rotate(149)" d="M82 228.8Q82 212 98.36 208.19L142.2 198Q168 192 194.24 188.38L263.69 178.8Q284 176 303.2 168.8L328.8 159.2Q348 152 368.51 152L442 152Q470 152 495.92 162.6L547.33 183.64Q558 188 565.2 197L574.8 209Q582 218 582 229.53L582 250.47Q582 262 574.8 271L565.2 283Q558 292 547.33 296.36L495.92 317.4Q470 328 442 328L368.51 328Q348 328 328.8 320.8L303.2 311.2Q284 304 263.69 301.2L194.24 291.62Q168 288 142.2 282L98.36 271.81Q82 268 82 251.2ZM14 233.2Q14 223 23.78 220.11L44.8 213.9Q58 210 58 223.76L58 256.24Q58 270 44.8 266.1L23.78 259.89Q14 257 14 246.8Z"/>',
};
/** An RSI Idris with two Aegis Gladius escorts. */
export const FLEET_GLYPH: Glyph = {
  width: 640,
  defs: '<mask id="{id}-fleet" maskUnits="userSpaceOnUse" x="-10" y="-10" width="660" height="380"><rect x="-10" y="-10" width="660" height="380" fill="#fff"/><path d="M18 175.2Q18 168 24.87 165.84L67 152.6Q88 146 109.52 141.39L155.31 131.58Q172 128 188.8 125L211.2 121Q228 118 245.07 118L325.58 118Q340 118 353.8 113.8L372.2 108.2Q386 104 397.32 112.94L413.86 125.99Q424 134 436 138.8L452 145.2Q464 150 476.76 147.94L508.57 142.81Q526 140 543.4 143L574.47 148.36Q584 150 592.4 154.8L607.8 163.6Q612 166 614.4 170.2L617.6 175.8Q620 180 617.6 184.2L614.4 189.8Q612 194 607.8 196.4L592.4 205.2Q584 210 574.47 211.64L543.4 217Q526 220 508.57 217.19L476.76 212.06Q464 210 452 214.8L436 221.2Q424 226 413.86 234.01L397.32 247.06Q386 256 372.2 251.8L353.8 246.2Q340 242 325.58 242L245.07 242Q228 242 211.2 239L188.8 235Q172 232 155.31 228.42L109.52 218.61Q88 214 67 207.4L24.87 194.16Q18 192 18 184.8Z" fill="#000"/></mask>',
  secondary: '<path transform="translate(320 256) scale(1.2194) translate(368 -10) rotate(149)" mask="url(#{id}-fleet)" d="M0 176Q0 170 5.6 167.85L18.2 163Q26 160 33.4 156.12L137.65 101.52Q152 94 168.2 94L200.91 94Q206 94 209.6 90.4L214.4 85.6Q218 82 223.09 82L322.83 82Q336 82 342.6 70.6L352.86 52.87Q358 44 367.6 40.4L380.4 35.6Q390 32 400.25 32L501.99 32Q524 32 530.6 53L542.54 91Q546 102 555 109.2L567 118.8Q576 126 586.48 130.8L617.43 144.99Q624 148 628.8 153.4L635.2 160.6Q640 166 640 173.22L640 186.78Q640 194 635.2 199.4L628.8 206.6Q624 212 617.43 215.01L586.48 229.2Q576 234 567 241.2L555 250.8Q546 258 542.54 269L530.6 307Q524 328 501.99 328L400.25 328Q390 328 380.4 324.4L367.6 319.6Q358 316 352.86 307.13L342.6 289.4Q336 278 322.83 278L223.09 278Q218 278 214.4 274.4L209.6 269.6Q206 266 200.91 266L168.2 266Q152 266 137.65 258.48L33.4 203.88Q26 200 18.2 197L5.6 192.15Q0 190 0 184ZM448.72 103.14Q454 110 461.2 114.8L470.8 121.2Q478 126 486.29 128.49L506.51 134.55Q518 138 513.47 126.89L500.53 95.11Q496 84 484 84L443.84 84Q434 84 440 91.8ZM440 268.2Q434 276 443.84 276L484 276Q496 276 500.53 264.89L513.47 233.11Q518 222 506.51 225.45L486.29 231.51Q478 234 470.8 238.8L461.2 245.2Q454 250 448.72 256.86ZM188 64.8Q188 60 192.2 57.67L200.6 53Q206 50 212.18 50L272.34 50Q278 50 282.8 53L289.42 57.14Q294 60 294 65.4L294 72.63Q294 78 289.2 80.4L282.8 83.6Q278 86 272.63 86L212.18 86Q206 86 200.6 83L192.2 78.33Q188 76 188 71.2ZM188 288.8Q188 284 192.2 281.67L200.6 277Q206 274 212.18 274L272.63 274Q278 274 282.8 276.4L289.2 279.6Q294 282 294 287.37L294 294.6Q294 300 289.42 302.86L282.8 307Q278 310 272.34 310L212.18 310Q206 310 200.6 307L192.2 302.33Q188 300 188 295.2ZM428 12.8Q428 8 432.51 6.36L443.4 2.4Q450 0 457.02 0L521.82 0Q528 0 533.4 3L541.8 7.67Q546 10 546 14.8L546 21.2Q546 26 541.71 28.15L534.8 31.6Q530 34 524.63 34L457.25 34Q450 34 443.4 31L432.37 25.99Q428 24 428 19.2ZM428 340.8Q428 336 432.37 334.01L443.4 329Q450 326 457.25 326L524.63 326Q530 326 534.8 328.4L541.71 331.85Q546 334 546 338.8L546 345.2Q546 350 541.8 352.33L533.4 357Q528 360 521.82 360L457.02 360Q450 360 443.4 357.6L432.51 353.64Q428 352 428 347.2ZM230 82Q230 74 238 74L250 74Q258 74 258 82L258 98Q258 106 250 106L238 106Q230 106 230 98ZM230 262Q230 254 238 254L250 254Q258 254 258 262L258 278Q258 286 250 286L238 286Q230 286 230 278ZM468 28Q468 20 476 20L488 20Q496 20 496 28L496 46Q496 54 488 54L476 54Q468 54 468 46ZM468 314Q468 306 476 306L488 306Q496 306 496 314L496 332Q496 340 488 340L476 340Q468 340 468 332Z"/>',
  primary: '<path transform="translate(320 256) scale(1.2194) translate(368 -10) rotate(149)" d="M18 175.2Q18 168 24.87 165.84L67 152.6Q88 146 109.52 141.39L155.31 131.58Q172 128 188.8 125L211.2 121Q228 118 245.07 118L325.58 118Q340 118 353.8 113.8L372.2 108.2Q386 104 397.32 112.94L413.86 125.99Q424 134 436 138.8L452 145.2Q464 150 476.76 147.94L508.57 142.81Q526 140 543.4 143L574.47 148.36Q584 150 592.4 154.8L607.8 163.6Q612 166 614.4 170.2L617.6 175.8Q620 180 617.6 184.2L614.4 189.8Q612 194 607.8 196.4L592.4 205.2Q584 210 574.47 211.64L543.4 217Q526 220 508.57 217.19L476.76 212.06Q464 210 452 214.8L436 221.2Q424 226 413.86 234.01L397.32 247.06Q386 256 372.2 251.8L353.8 246.2Q340 242 325.58 242L245.07 242Q228 242 211.2 239L188.8 235Q172 232 155.31 228.42L109.52 218.61Q88 214 67 207.4L24.87 194.16Q18 192 18 184.8ZM224 -64.77Q224 -65.92 224.93 -66.6L229.04 -69.62Q231.2 -71.2 233.38 -72.76L243.35 -79.88Q244.64 -80.8 246.22 -80.8L248.34 -80.8Q249.92 -80.8 249.61 -82.35L248.28 -88.99Q248 -90.4 249.44 -90.4L251.36 -90.4Q252.8 -90.4 253.58 -89.19L257.17 -83.68Q259.04 -80.8 262.36 -79.91L269.27 -78.07Q273.44 -76.96 277.76 -76.96L286.52 -76.96Q288.8 -76.96 290.96 -77.68L293.84 -78.64Q296 -79.36 297.55 -81.03L313.41 -98.05Q315.68 -100.48 314.67 -103.65L313.32 -107.88Q312.32 -111.04 312.32 -114.35L312.32 -118.77Q312.32 -122.08 315.54 -122.86L327.95 -125.88Q330.08 -126.4 329.22 -124.38L328.06 -121.7Q327.2 -119.68 328.69 -118.07L341.55 -104.14Q344.48 -100.96 348.12 -98.63L360.68 -90.61Q361.76 -89.92 362.91 -90.5L364.45 -91.26Q365.6 -91.84 366.89 -91.84L369.3 -91.84Q370.88 -91.84 371.61 -90.43L375.88 -82.2Q377.6 -78.88 373.86 -78.88L366.56 -78.88Q365.12 -78.88 365.98 -77.73L367.14 -76.19Q368 -75.04 369.41 -74.76L376.05 -73.43Q377.6 -73.12 377.6 -71.54L377.6 -69.42Q377.6 -67.84 376.03 -67.63L367.75 -66.5Q367.04 -66.4 367.04 -65.68L367.04 -64.72Q367.04 -64 367.04 -63.28L367.04 -62.32Q367.04 -61.6 367.75 -61.5L376.03 -60.37Q377.6 -60.16 377.6 -58.58L377.6 -56.46Q377.6 -54.88 376.05 -54.57L369.41 -53.24Q368 -52.96 367.14 -51.81L365.98 -50.27Q365.12 -49.12 366.56 -49.12L373.86 -49.12Q377.6 -49.12 375.88 -45.8L371.61 -37.57Q370.88 -36.16 369.3 -36.16L366.89 -36.16Q365.6 -36.16 364.45 -36.74L362.91 -37.5Q361.76 -38.08 360.68 -37.39L348.12 -29.37Q344.48 -27.04 341.55 -23.86L328.69 -9.93Q327.2 -8.32 328.06 -6.3L329.22 -3.62Q330.08 -1.6 327.95 -2.12L315.54 -5.14Q312.32 -5.92 312.32 -9.23L312.32 -13.65Q312.32 -16.96 313.32 -20.12L314.67 -24.35Q315.68 -27.52 313.41 -29.95L297.55 -46.97Q296 -48.64 293.84 -49.36L290.96 -50.32Q288.8 -51.04 286.52 -51.04L277.76 -51.04Q273.44 -51.04 269.27 -49.93L262.36 -48.09Q259.04 -47.2 257.17 -44.32L253.58 -38.81Q252.8 -37.6 251.36 -37.6L249.44 -37.6Q248 -37.6 248.28 -39.01L249.61 -45.65Q249.92 -47.2 248.34 -47.2L246.22 -47.2Q244.64 -47.2 243.35 -48.12L233.38 -55.24Q231.2 -56.8 229.04 -58.38L224.93 -61.4Q224 -62.08 224 -63.23ZM224 423.23Q224 422.08 224.93 421.4L229.04 418.38Q231.2 416.8 233.38 415.24L243.35 408.12Q244.64 407.2 246.22 407.2L248.34 407.2Q249.92 407.2 249.61 405.65L248.28 399.01Q248 397.6 249.44 397.6L251.36 397.6Q252.8 397.6 253.58 398.81L257.17 404.32Q259.04 407.2 262.36 408.09L269.27 409.93Q273.44 411.04 277.76 411.04L286.52 411.04Q288.8 411.04 290.96 410.32L293.84 409.36Q296 408.64 297.55 406.97L313.41 389.95Q315.68 387.52 314.67 384.35L313.32 380.12Q312.32 376.96 312.32 373.65L312.32 369.23Q312.32 365.92 315.54 365.14L327.95 362.12Q330.08 361.6 329.22 363.62L328.06 366.3Q327.2 368.32 328.69 369.93L341.55 383.86Q344.48 387.04 348.12 389.37L360.68 397.39Q361.76 398.08 362.91 397.5L364.45 396.74Q365.6 396.16 366.89 396.16L369.3 396.16Q370.88 396.16 371.61 397.57L375.88 405.8Q377.6 409.12 373.86 409.12L366.56 409.12Q365.12 409.12 365.98 410.27L367.14 411.81Q368 412.96 369.41 413.24L376.05 414.57Q377.6 414.88 377.6 416.46L377.6 418.58Q377.6 420.16 376.03 420.37L367.75 421.5Q367.04 421.6 367.04 422.32L367.04 423.28Q367.04 424 367.04 424.72L367.04 425.68Q367.04 426.4 367.75 426.5L376.03 427.63Q377.6 427.84 377.6 429.42L377.6 431.54Q377.6 433.12 376.05 433.43L369.41 434.76Q368 435.04 367.14 436.19L365.98 437.73Q365.12 438.88 366.56 438.88L373.86 438.88Q377.6 438.88 375.88 442.2L371.61 450.43Q370.88 451.84 369.3 451.84L366.89 451.84Q365.6 451.84 364.45 451.26L362.91 450.5Q361.76 449.92 360.68 450.61L348.12 458.63Q344.48 460.96 341.55 464.14L328.69 478.07Q327.2 479.68 328.06 481.7L329.22 484.38Q330.08 486.4 327.95 485.88L315.54 482.86Q312.32 482.08 312.32 478.77L312.32 474.35Q312.32 471.04 313.32 467.88L314.67 463.65Q315.68 460.48 313.41 458.05L297.55 441.03Q296 439.36 293.84 438.64L290.96 437.68Q288.8 436.96 286.52 436.96L277.76 436.96Q273.44 436.96 269.27 438.07L262.36 439.91Q259.04 440.8 257.17 443.68L253.58 449.19Q252.8 450.4 251.36 450.4L249.44 450.4Q248 450.4 248.28 448.99L249.61 442.35Q249.92 440.8 248.34 440.8L246.22 440.8Q244.64 440.8 243.35 439.88L233.38 432.76Q231.2 431.2 229.04 429.62L224.93 426.6Q224 425.92 224 424.77Z"/>',
};
export const RADAR_GLYPH: Glyph = {
  defs: '<mask id="{id}-scope" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="none" stroke="#000" stroke-width="25"><path d="M256 0 L256 512 M0 256 L512 256"/><circle cx="256" cy="256" r="144"/></g></mask><mask id="{id}-knockout" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="40" stroke-linejoin="round" color="#000"><path d="M256 256 L464 256 A208 208 0 0 1 403 403 Z"/><circle cx="256" cy="256" r="40"/><circle cx="160" cy="160" r="32"/></g></mask>',
  secondary: '<g mask="url(#{id}-knockout)"><circle cx="256" cy="256" r="232" mask="url(#{id}-scope)"/></g>',
  primary: '<path d="M256 256 L464 256 A208 208 0 0 1 403 403 Z"/><circle cx="256" cy="256" r="40"/><circle cx="160" cy="160" r="32"/>',
};
export const SCANNERS_GLYPH: Glyph = {
  defs: '<mask id="{id}-knockout" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="40" stroke-linejoin="round" color="#000"><g fill="none" stroke="currentColor" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"><path d="M164 290 A184 184 0 0 1 348 290"/><path d="M112 204 A288 288 0 0 1 400 204"/></g><circle cx="256" cy="440" r="52"/></g></mask>',
  secondary: '<g mask="url(#{id}-knockout)"><path d="M256 448 L72 128 A368 368 0 0 1 440 128 Z" stroke="currentColor" stroke-width="32" stroke-linejoin="round"/></g>',
  primary: '<g fill="none" stroke="currentColor" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"><path d="M164 290 A184 184 0 0 1 348 290"/><path d="M112 204 A288 288 0 0 1 400 204"/></g><circle cx="256" cy="440" r="52"/>',
};
/** Drawn for the overlay: the brackets around something locked on. */
export const TARGET_GLYPH: Glyph = {
  secondary: '<path d="M256 136 L376 256 L256 376 L136 256 Z"/>',
  primary: '<g fill="none" stroke="currentColor" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"><path d="M48 160 L48 48 L160 48"/><path d="M352 48 L464 48 L464 160"/><path d="M464 352 L464 464 L352 464"/><path d="M160 464 L48 464 L48 352"/></g><circle cx="256" cy="256" r="44"/>',
};
export const CONTROLLER_GLYPH: Glyph = {
  defs: '<mask id="{id}-knockout" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="40" stroke-linejoin="round" color="#000"><rect x="128" y="64" width="72" height="128" rx="28"/><rect x="304" y="192" width="72" height="128" rx="28"/><rect x="200" y="320" width="72" height="128" rx="28"/></g></mask>',
  secondary: '<g mask="url(#{id}-knockout)"><g fill="none" stroke="currentColor" stroke-width="44" stroke-linecap="round" stroke-linejoin="round"><path d="M48 128 L464 128"/><path d="M48 256 L464 256"/><path d="M48 384 L464 384"/></g></g>',
  primary: '<rect x="128" y="64" width="72" height="128" rx="28"/><rect x="304" y="192" width="72" height="128" rx="28"/><rect x="200" y="320" width="72" height="128" rx="28"/>',
};
export const COMPUTERS_GLYPH: Glyph = {
  defs: '<mask id="{id}-die" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><path d="M200 160 L312 160 L352 200 L352 312 L312 352 L200 352 L160 312 L160 200 Z" fill="#000" stroke="#000" stroke-width="16" stroke-linejoin="round"/></mask><mask id="{id}-knockout" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="40" stroke-linejoin="round" color="#000"><g mask="url(#{id}-die)"><path d="M184 112 L328 112 L400 184 L400 328 L328 400 L184 400 L112 328 L112 184 Z" stroke="currentColor" stroke-width="40" stroke-linejoin="round"/></g><rect x="208" y="208" width="96" height="96" rx="20"/></g></mask>',
  secondary: '<g mask="url(#{id}-knockout)"><g transform="rotate(0 256 256)"><rect x="158" y="16" width="36" height="80" rx="18"/><rect x="238" y="16" width="36" height="80" rx="18"/><rect x="318" y="16" width="36" height="80" rx="18"/></g><g transform="rotate(90 256 256)"><rect x="158" y="16" width="36" height="80" rx="18"/><rect x="238" y="16" width="36" height="80" rx="18"/><rect x="318" y="16" width="36" height="80" rx="18"/></g><g transform="rotate(180 256 256)"><rect x="158" y="16" width="36" height="80" rx="18"/><rect x="238" y="16" width="36" height="80" rx="18"/><rect x="318" y="16" width="36" height="80" rx="18"/></g><g transform="rotate(270 256 256)"><rect x="158" y="16" width="36" height="80" rx="18"/><rect x="238" y="16" width="36" height="80" rx="18"/><rect x="318" y="16" width="36" height="80" rx="18"/></g></g>',
  primary: '<g mask="url(#{id}-die)"><path d="M184 112 L328 112 L400 184 L400 328 L328 400 L184 400 L112 328 L112 184 Z" stroke="currentColor" stroke-width="40" stroke-linejoin="round"/></g><rect x="208" y="208" width="96" height="96" rx="20"/>',
};
export const ARMOR_GLYPH: Glyph = {
  defs: '<mask id="{id}-knockout" maskUnits="userSpaceOnUse" x="-64" y="-64" width="640" height="640"><rect x="-64" y="-64" width="640" height="640" fill="#fff"/><g fill="#000" stroke="#000" stroke-width="40" stroke-linejoin="round" color="#000"><path d="M256 32 L80 96 Q64 102 64 120 L64 240 C64 360 144 440 256 480 Z" transform="translate(-10 0)"/></g></mask>',
  secondary: '<g mask="url(#{id}-knockout)"><path d="M256 32 L432 96 Q448 102 448 120 L448 240 C448 360 368 440 256 480 Z"/></g>',
  primary: '<path d="M256 32 L80 96 Q64 102 64 120 L64 240 C64 360 144 440 256 480 Z" transform="translate(-10 0)"/>',
};
