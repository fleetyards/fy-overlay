//! Where the planets and moons are, and how long a day on them takes. From the
//! game files (5.0.205): positions and radii in metres in the system's frame, as
//! `/showlocation` gives them, and `planetRotationSpeed` of each planet's container.
//!
//! Nyx II and Nyx III are only on the map: the game has no container for them, so
//! no ground to stand on.

use super::Body;

#[rustfmt::skip]
pub const BODIES: &[Body] = &[
    Body { id: "Stanton1", name: "Hurston", system: "stanton", center: [12850457093.0, 0.0, 0.0], radius: 1000000.0, hours: 2.48 },
    Body { id: "Stanton1a", name: "Arial", system: "stanton", center: [12892673308.861, -31476128.84, 0.0], radius: 344500.0, hours: 5.51 },
    Body { id: "Stanton1b", name: "Aberdeen", system: "stanton", center: [12905757636.431, 40955550.56, 0.0], radius: 274000.0, hours: 2.6 },
    Body { id: "Stanton1c", name: "Magda", system: "stanton", center: [12792686359.418, -74464580.982, 0.0], radius: 340833.0, hours: 1.94 },
    Body { id: "Stanton1d", name: "Ita", system: "stanton", center: [12830194715.813, 114913608.6, 0.0], radius: 325000.0, hours: 4.85 },
    Body { id: "Stanton2", name: "Crusader", system: "stanton", center: [-18962176000.0, -2664960000.0, 0.0], radius: 7450000.0, hours: 5.1 },
    Body { id: "Stanton2a", name: "Cellin", system: "stanton", center: [-18987611119.233, -2709009660.705, 0.0], radius: 260333.0, hours: 4.45 },
    Body { id: "Stanton2b", name: "Daymar", system: "stanton", center: [-18930539539.535, -2610158765.499, 0.0], radius: 295167.0, hours: 2.48 },
    Body { id: "Stanton2c", name: "Yela", system: "stanton", center: [-19022916798.927, -2613996151.998, 0.0], radius: 313000.0, hours: 1.82 },
    Body { id: "Stanton3", name: "ArcCorp", system: "stanton", center: [18587664739.856, -22151916920.313, 0.0], radius: 800000.0, hours: 3.11 },
    Body { id: "Stanton3a", name: "Lyria", system: "stanton", center: [18703607171.556, -22121650133.864, 0.0], radius: 223000.0, hours: 6.43 },
    Body { id: "Stanton3b", name: "Wala", system: "stanton", center: [18379649309.867, -22000466768.038, 0.0], radius: 283833.3, hours: 6.32 },
    Body { id: "Stanton4", name: "microTech", system: "stanton", center: [22462085252.485, 37185744964.83, 0.0], radius: 1000000.0, hours: 4.12 },
    Body { id: "Stanton4a", name: "Calliope", system: "stanton", center: [22398369308.247, 37168840679.011, 0.0], radius: 240333.0, hours: 4.59 },
    Body { id: "Stanton4b", name: "Clio", system: "stanton", center: [22476728220.51, 37091020074.376, 0.0], radius: 337167.0, hours: 3.25 },
    Body { id: "Stanton4c", name: "Euterpe", system: "stanton", center: [22488109735.701, 37081123564.679, 0.0], radius: 212833.0, hours: 4.28 },
    Body { id: "Pyro1", name: "Pyro I", system: "pyro", center: [-7920920786.491, -2386976562.767, 0.0], radius: 411700.0, hours: 2.42 },
    Body { id: "Pyro2", name: "Monox", system: "pyro", center: [6057267247.224, -8724931001.031, 0.0], radius: 529500.0, hours: 3.11 },
    Body { id: "Pyro3", name: "Bloom", system: "pyro", center: [-16103894597.734, 7587938564.801, 0.0], radius: 413900.0, hours: 5.03 },
    Body { id: "Pyro4", name: "Pyro IV", system: "pyro", center: [-3704136995.582, -43071659154.45, 0.0], radius: 321400.0, hours: 4.09 },
    Body { id: "Pyro5", name: "Pyro V", system: "pyro", center: [-3912426189.469, -42758732445.237, 0.0], radius: 7812300.0, hours: 5.1 },
    Body { id: "Pyro5a", name: "Ignis", system: "pyro", center: [-3965334859.064, -42774798593.104, 0.0], radius: 393170.0, hours: 3.44 },
    Body { id: "Pyro5b", name: "Vatra", system: "pyro", center: [-3889836650.227, -42688068259.698, 0.0], radius: 365810.0, hours: 3.42 },
    Body { id: "Pyro5c", name: "Adir", system: "pyro", center: [-3815640767.06, -42729093410.55, 0.0], radius: 431000.0, hours: 2.37 },
    Body { id: "Pyro5d", name: "Fairo", system: "pyro", center: [-3946434500.12, -42879838567.699, 0.0], radius: 392240.0, hours: 5.08 },
    Body { id: "Pyro5e", name: "Fuego", system: "pyro", center: [-3780111824.685, -42827195910.57, 0.0], radius: 465670.0, hours: 0.0 },
    Body { id: "Pyro5f", name: "Vuur", system: "pyro", center: [-4049991719.021, -42648947152.08, 0.0], radius: 452830.0, hours: 5.16 },
    Body { id: "Pyro6", name: "Terminus", system: "pyro", center: [-48118274316.303, 48503130950.337, 0.0], radius: 285000.0, hours: 2.87 },
    Body { id: "Nyx1", name: "Nyx I", system: "nyx", center: [6469339219.763, -3794425469.167, 0.0], radius: 1000000.0, hours: 2.48 },
];
