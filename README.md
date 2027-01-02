# Fleetyards Overlay

Connects Star Citizen to your [Fleetyards](https://fleetyards.net) hangar and your squad:

- **Sync:** your flights land in the log of your hangar ships by themselves, and Fleetyards knows where you left each ship.
- **Squads:** see how everyone is doing while you play: health, ship, hull, shields, who is downed and who is under fire.
- **Vitals HUD:** the same for yourself, on top of the game.
- **Beacons:** call your squad, fleets and friends for help, with a reward if you like, and answer theirs.
- **Markers:** save a place in game or where you left your ship, find your way back to it, and share it with your squad, friends and fleets or with a code.
- **Map:** Stanton, Pyro and Nyx in 3D, with you, your squad, open beacons and your markers on it, and quantum routes for your ship.
- **Quick search:** look up items and ships in game, and compare two side by side.

![The squad page](docs/images/squad.png)

An unofficial fan project, for Windows and Linux (X11 and Wayland).

The overlay is a separate window. It never reads the game's memory and never injects into it: live data comes from
the local telemetry service Star Citizen offers itself, and only once you enable it. It sends keys to the game in two cases only:
when you press a [marker key](#markers-preview), and, if you switch that on, when you leave the pilot seat, to update
[your ship's marker](#your-ship). In game, use borderless windowed mode so the window can draw on top.

## Game sync (preview)

With a connected Fleetyards account, the overlay reads Star Citizen's local
telemetry service (5.0+, enable it in the game console with
`server.game.telemetry.enabled 1`). It logs your flights on your hangar ships
and keeps track of where you left them. Everything is on the **Fleetyards sync** page.

The aUEC balance and the tracked contract are optional and off by default.
Switch them on and they appear in the metrics on your own hangar page, so you
can follow your balance and your current contract between sessions. Nobody
else sees them. The
contract with Fleetyards is in [docs/game-sync.md](docs/game-sync.md); the
Fleetyards side is [fleetyards/fleetyards#6631](https://github.com/fleetyards/fleetyards/issues/6631).

It also adds the blueprints you received to your hangar. It reads them from the
game's logs (`Game.log` and `logbackups/` of LIVE and HOTFIX) when it starts and
when the game closes, so there is no folder to drop on the website. Only the
blueprint names leave your computer. If a name stands for more than one
blueprint, the sync page asks which one you got.

![The Fleetyards sync page in the settings](docs/images/settings.png)

## Squads (preview)

The **Squad** page creates a squad or joins one by its 6-character
code, and shows the members' live status: condition, health, ship, hull, shields,
"Under fire", and whether they play on your server. Members are listed by the ship they are in, or were in last. The vitals HUD shows them the same way in game, and the squad button in the
quick search opens the same list. A squad joined on the website shows up too.

Fleet events have a squad too. From 15 minutes before the start, the overlay reminds you of
an event you're confirmed for with a desktop notification and one on the HUD. While you play, it also joins the
event's squad for you, where everybody confirmed for the event meets. It leaves you in the squad
you're in, if any, and doesn't bring you back into one you left. Switch
**Join the squads of my events by itself** off on the Squad page to join by hand. An event
without an end counts as over after 4 hours. You stay in its squad until you leave, or until you
start the game more than 2 hours after the event's end.

In a squad, the others see your own status by itself while you play, and the game server
you're on. Switch it off in the list of members and it stays off for that squad, also after a
restart. Where you are, from the system down to the place, and where you're going is a separate switch, off until you turn it on, with one of its own for the squads of events. If you connected your account with
0.1.0, choose **Update permissions** on the sync page once. For testing,
[scripts/mock-fleetyards](scripts/mock-fleetyards/README.md) stands in for Fleetyards.

## Vitals HUD (preview)

<img src="docs/images/hud.png" alt="The vitals HUD: the ship's hull and shields, a big health bar and a slim one for oxygen" width="280" align="right">

The HUD shows your health first: it is the biggest value, with your oxygen as a slim line below it.
Around them are your heart rate, body temperature, food and
water, and your ship's hull and shields while you sit in one. Blue bars mean all is well. Orange and
red mean something is wrong, also on the bars at the frame's top and bottom edge.
"Under fire" appears beside the ship's name.

Notifications pop up at the top centre of the same screen, or where you move them: "Downed", "Dead", missing air and radiation for
as long as they apply, a missing helmet for 30 seconds after you leave a seat, or until you put it on where there is
no air, new [beacons](#beacons-preview) for 30 seconds, and your fleet events from 15 minutes before the start until
2 minutes after it. They are sized with the vitals. **Move** unlocks them too, with an example to drag;
**Top centre** on it puts them back.

<img src="docs/images/hud-toasts-move.png" alt="The example notification while the HUD is being moved" width="345">

<img src="docs/images/hud-toasts.png" alt="Notifications: downed, no helmet where there is no air, radiation, a fleet event, and no helmet after leaving a seat" width="690">

During a quantum jump it also names the destination and counts down to the arrival, unless you
switch that off. **Where I am** adds the name of the place you're in. It is off at first, as others can read it
on a stream. Neither switch changes what your squad sees.

Switch it on under **Vitals HUD** or in the tray. It shows while Star Citizen is
running, in the bottom left corner until you choose **Move**, which also works
without the game: drag the HUD to its place, or pull a corner to size it. In the
upper half of the screen it grows downwards. Clicks go through it.

In game, the **move key** (Home, changeable under **Vitals HUD**) unlocks it without a mouse
cursor: the arrow keys move it, Shift for bigger steps, and + and − or the mouse wheel size it
from 60 to 200 %. Tab switches to the squad list and the notifications. Enter or the key again locks them and hands the keyboard back to the game.
The HUD reads the same telemetry as the game sync and needs no Fleetyards account.

The game has no event for being revived or hit: the HUD treats a clear rise in
health while downed or dead as being back up, and shows "Under fire" until 10 seconds after the
ship's hit light was last on.

### Squad list

Your squad has a window of its own, with a tile for each member who shares their status, like raid frames. It looks the same for two
members as for forty. **Move** unlocks it together with the vitals, and you place and size each by itself; until then it is beside the vitals.
Pull a corner, or press Ctrl and an arrow key, to make room for more tiles beside and below each other; **+** and **−** size the text.
When not all members fit, those who are down or dead come first, and the list says how many are left out.

Each ship has a box with its crew, those who are in it or were in it last:

- **The ship** is at the top of the box, with its hull and shields as those aboard report them, in orange or red when they're low, and a red frame while it is under fire.
- **Health** fills a member's tile, blue at first, then orange and red, with the number beside the name.
- **The place** they're in, or are jumping to with the time left, is below the name. It only shows for members who share it.
- **Oxygen and pulse** are the small numbers at the bottom, orange or red when something is wrong.
- **A frame** marks who is downed (orange) or dead (red), with the time since in place of the pulse.
- A small server sign marks members on another server than yours.

<img src="docs/images/hud-squad.png" alt="The squad list with 4 members, one of them downed" width="340"> <img src="docs/images/hud-squad-wide.png" alt="A bigger squad list with 39 members in four columns" width="640">

The status only says which type of ship a member is in: two ships of the same type are one group, with the lower hull and shields of the two.

## Dashboard (preview)

The first tab of the overlay's window, laid out like a cockpit: flight instruments, warning lights, a hologram of the ship you're in with its shields around it, what is switched on, fuel or the quantum route,
weapons, your vitals, location and contract, and how the game runs. The arrow button moves it to a window of its own for a second screen, where the pin
keeps it on top; **Bring it back here** on the page, or closing that window, moves it back. It reads the same telemetry as the HUD, needs no Fleetyards account except for the fleet contracts and the names of your ships, and nothing on it is uploaded; for a contract you accept, it looks up on Fleetyards what it can bring, without your account. Move, size and hide its
panels, and choose what each one shows, with the sliders button. While you do, the panels are filled with example data and stand where they do in game, so you can
arrange them without it running. Switch between **In a ship**, **Route set**, **Quantum jump** and **On foot** to see them all: they share one layout. A panel that
has something to show in both can be kept to one of them in its options.

The flight instruments, the hologram, the warnings, your body and the surroundings stand without a frame, as they show what they are. The square button on them gives them one while you customize.

**Surroundings** is a strip of small gauges above the hologram: the air, your body heat, and the temperature, pressure, gravity and radiation outside. Orange is a warning.
**Performance** has the frame rate with its last minute, and beside it the server's frame rate, ping, packet loss and video memory, in orange or red once they are slow or full. Both stay low and leave the room to the others.
**Actions** has buttons for you on foot: flashlight, helmet, wiping the visor, mobiGlas, inventory and emotes. They work like the ones of the Ship panel and need the same **Game Telemetry Actions**. The game doesn't tell whether your helmet is on, so without air to breathe its button takes two taps. Pick from 40, the starmap and 34 emotes among them, in the panel's options while you customize. There are none for combat or healing.

![The dashboard on foot, with the surroundings at the top left and the performance below](docs/images/dashboard-foot.png)

With a connected Fleetyards account, the dashboard shows the name and serial your ship has in your hangar while you fly it. The game only tells the model, so if you have several of one, it asks once which it is. The button with the two arrows beside the name changes that. Your flights are logged on the same ship.

**Flight** has a compass, with your ship from above in the look's color, between scales for your speed and height, with boost, vertical speed and g-force. The height is the one over the
ground, with the altitude under it. A ship's radar finds the ground up to about 500 m below; higher up, the scale is named **Altitude** and shows that, and in space
there is neither. The game tells no pitch or roll, so there is no artificial horizon. In a low or narrow panel, the compass becomes a strip with the figures under it.

![The compass with a Carrack from above](docs/images/compass-ship.png)

**Warnings** is the annunciator panel from the ships: ten lamps in two rows, each always in its place. Outlined in the look's colour is normal, filled orange a caution, filled red a warning, grey off. What can't wait blinks: a hit, or on foot health at 30 % or less. Shields that are down and weapons that are offline don't. Nothing blinks if Windows' animation effects are off. A missile or a hit
also takes the place of the ship's name beside the tabs. In the **Hologram**, the ship turns with your heading: north is away from you, or up in the top view. The game tells no pitch or roll, so how far the nose points up or down is estimated from speed and climb: right when you fly forward, not when you slide sideways or lift straight up, and left out at low speed. **Follow the flight** in its options switches both off, and the views of one side only tilt. In a quantum jump you see the ship from above and behind. Drag it to look around: it holds still until a few seconds after you let go, then turns back. The ship is orange or red when its hull is low. So is each part of the ring around it when the shields are at 30 % or 5 %, and the bubble with all of them; shields that are off are grey. **Ship** shows what is out or switched on: gear, doors, lights, VTOL and the flight assists. Its tiles are buttons: tap one to raise the gear, close the doors or switch the lights. For that, switch on **Game Telemetry Actions** in the game's options, under
**Comms, FOIP, VR & Head Tracking**; it is off by default. The game does it itself, without any of your keys. A tile pulses until the ship has followed, and the panel says why if the game refuses. Locked doors take two taps, and **Cruise** only shows, as the game offers no action for it. **Unlock ports** opens the locks of all ports; the game doesn't tell whether they are locked, so the button only says that it was sent. **ATC** asks for permission to land, or to take off when you are docked or on a pad, like the game's own key; the answer comes in the game. Pick the buttons and their order in the panel's options while you customize: there are also door lock, lock ports, a loading area from ATC, night vision, wings, SCM or navigation mode, and the gravity, wind, proximity and stability assists.
**Fuel** makes way for **Quantum travel** while a route is set, which has the fuel too. During the jump, stars rush along the ship in the **Hologram**, from nose to tail, with the destination, the time left and the way covered under it; no panel moves for it.

![A quantum jump on the dashboard](docs/images/dashboard-jump.png)

![Customizing the dashboard with example data in a ship](docs/images/dashboard-customize.png)

![The options of the Ship panel, with its buttons in their order](docs/images/dashboard-ship-options.png)

![The same layout on foot](docs/images/dashboard-customize-foot.png)

With **Fit to screen**, the panels fill the height of the window and nothing scrolls. Each takes a third, half, two thirds or
all of it, on an upright screen also a sixth or a quarter: pull its corner, or choose in its options. A low panel leaves out what matters
least, a long list scrolls in its panel, and one with nothing to show leaves its place to those above and below it.
It is on unless you pulled a panel to a height of your own in an earlier version. Switched off, each panel is as high as its content or as you pull it, and the page scrolls. It also scrolls in a small window.

![Choosing the height of a panel](docs/images/dashboard-slots.png)

![The Dash tab while the dashboard is in a window of its own](docs/images/dashboard-moved.png)

Out of a ship, the lamps are about you: health, oxygen, food, water, body heat, air, radiation, injuries, armistice zones and your crime stat. Where there is
room, the You panel also traces your heartbeat, in orange or red when your
health is low or your pulse is too high. Under **Customize** it can have a panel of its own. The Body panel shows you as a hologram in
the armour you wear, with the parts the game reports as injured in orange or red;
the You panel lists those injuries with their treatment tier. The game notes injuries in its
`Game.log` but not their treatment, so they stay until you die or start the game again. What you
wear comes from the same log; a piece Fleetyards has no 3D model of is left out. The
location shows its path and whether it is an armistice zone.

**Contracts** lists all contracts you have accepted in the game: the tracked one with its progress and the time left,
then the others, each with its steps ticked off as you do them, and the last ones you finished since the game started. On the right stand the reputation a contract
gives and the blueprints it can give (point at them for the details), from the mission catalogue on Fleetyards; a click opens its page there. What a contract pays isn't shown:
the game works that out itself and tells neither its log nor its telemetry. How much of a delivery is done is only known for the
tracked contract. For a shorter list, switch **Objectives** off in the panel's options.

![The dashboard with the contracts accepted in the game](docs/images/dashboard-missions.png)

**Fleet contracts** lists the contracts of your fleets on Fleetyards: the ones you work on with what is delivered, then the open ones
with their reward and deadline. A click opens one on the website, where you take it. It needs a connected account and shows up when there
is something on a board. If you connected yours before it existed, update its permissions on the **Fleetyards sync** page.

![The dashboard with fleet contracts](docs/images/dashboard-contracts.png)

The expand button next to **Settings**, or **F11**, makes the overlay's window full screen, whichever tab is open.
With more than one screen, **Settings → General → Screen** moves the window to another one; on an Edge it fills the screen. The window opens where you last
closed it, also after an update.
In its own window, the expand button fills the screen the dashboard is on, and **Screen** in the customize bar
picks another; it opens there again next time. **Open the dashboard with the game**, under
**Game connection**, opens that window whenever Star Citizen starts, without taking the focus from the
game; if the overlay's window is already open on that screen, it shows its Dash tab instead. It is off by default. **Presets** lay the panels out for a CORSAIR
Xeneon Edge (2560×720), wide or tall, and fill it if it's connected. With an Edge connected, the dashboard
offers this by itself until you answer or arrange it yourself. On an Edge, a layout you never changed becomes the one for that screen, and **Reset** goes back to it. Wide, the hologram or the
body stands on the left at the screen's full height, with the flight instruments next to it; tall, the instruments are on top
with the rest in two columns under them. Both use **Fit to screen**. If you used one of them, or the usual layout, without moving anything, it becomes the new one by itself; one you arranged keeps its places and gets the **Flight** and **Warnings** panels added. The body, and a ship that doesn't follow the flight, hold still until dragged; **Turn by
itself** in their options makes them turn. On a touch screen, two fingers zoom them, and the map too.

On an Edge, the tabs, buttons and other things to tap are larger in every tab, to fit a finger.

In a wide window, **Squad**, **Beacons**, **Markers**, **KOS** and **Targets** use the full width too: their lists stand beside the settings and forms, in several columns if there is room.

![The Beacons tab on a Xeneon Edge](docs/images/edge-beacons.png)

![The Squad tab on a Xeneon Edge](docs/images/edge-squad.png)

![The Markers tab on a Xeneon Edge](docs/images/edge-markers.png)

![The KOS tab on a Xeneon Edge](docs/images/edge-kos.png)

On Windows, the game keeps the keyboard while you tap or click in the main window, the dashboard or the map, so you can keep flying. Only a text field, a list or the recording of a hotkey takes it, and gives it back after Enter, Esc, your choice or a tap elsewhere. Switch this off in the settings under **Game connection** with **Taps leave the keyboard to the game**. On Linux, a tap takes the keyboard as usual.

![The Dash tab on a Xeneon Edge](docs/images/edge.png)

![A quantum jump on a Xeneon Edge](docs/images/edge-jump.png)

![Under fire, close to the ground](docs/images/edge-fight.png)

![Out of the ship](docs/images/edge-foot.png)

![The dashboard on an upright Xeneon Edge](docs/images/dashboard-tall.png)

## Ship (preview)

Your ships from your Fleetyards hangar. The **Ship** page opens on the one you are in, or you pick another. What you change here is changed on Fleetyards too.

![The loadouts of a Cutlass Black](docs/images/ship-loadouts.png)

- **Loadout:** the ship's loadouts, and which one is active. A hologram shows the hull with the parts in it, as on the website: point at one to see what it is, click it to swap it. Create, copy and change loadouts slot by slot; each part shows how it compares with the one it replaces. Only for ships that can be flown in the game.
- **Inventory:** what is on board. Put goods in, take them out, and look at the log.
- **Cargo grid:** your cargo in the ship's holds, in the crates the game hauls it in. The edges have the colour of the goods in the list. With more than 250 crates they are plain boxes, to spare the graphics card. Switch on **Move crates** to stand them where you want them; **R** turns the one you hold. Every move is saved.

Inventory and cargo grid only show for ships that have room for them. The game doesn't tell the overlay what you load or fit, so nothing here changes by itself.

![Changing a part of a loadout](docs/images/ship-parts.png)

![The cargo grid of a C2 Hercules](docs/images/ship-grid.png)

On a Xeneon Edge or another very wide screen, the loadouts, the hologram, the figures and the slots stand side by side, and inventory and cargo grid share one page.

![The Ship page on a Xeneon Edge](docs/images/ship-edge.png)

The page needs a connected account. If you own several of one model, pick yours: the game only names the model.

## Quick search

Press **Insert** in game and type an item or ship name. You see its stats and can
compare two side by side. The data comes from Fleetyards' LIVE and PTU exports; the
LIVE/PTU toggle only shows while the PTU is open (its build is newer than LIVE's). The
overlay keeps a copy, so the search also works offline. The key can be changed under
**Quick search**; prefer one without Ctrl/Shift/Alt, as those are bound in game.

![The quick search comparing two ship guns](docs/images/search.png)

## Beacons (preview)

<img src="docs/images/hud-beacon.png" alt="The notification of a new beacon: who needs medical help, the reward, the place and the note" width="345" align="right">

Out of fuel, bleeding out, or a hold full of cargo and nobody to carry it? The **Beacons** page calls your squad, the fleets you pick,
your friends on Fleetyards, or all of them. Say what you need, how many helpers, and offer a reward if you like. Fleetyards doesn't move any aUEC: you pay each other in game.
A beacon ends when you say so, or after an hour, and you can have one at a time.

A new beacon shows at the top centre of the screen for 30 seconds, and as a desktop notification when the HUD is off. Your own stays on the vitals HUD until it ends. Set a **beacon key** on the page to
answer it in game with **I'm on my way**. You choose which kinds you want to hear about. While the game isn't running, look at the page.

A beacon names the place you are at, unless you switch that off. With **Locate me** you can add your exact position, as for a
[marker](#markers-preview). Only those on their way to you get it, and their HUD guides them to you. That marker goes when the beacon ends.
You can send a helper away; they can't answer that beacon again.

Beacons need a connected account. If you connected yours before they existed, update its permissions on the **Fleetyards sync** page.

![The Beacons page](docs/images/beacons.png)

![Your own beacon, with a helper on the way](docs/images/beacons-own.png)

## Markers (preview)

<img src="docs/images/hud-guide.png" alt="The HUD guiding to a marker: 12.3 km away, course 078°, 640 m higher" width="280" align="right">

Save where you are, and let the vitals HUD guide you back: which system or planet to travel to first, then the
distance, the course and how much higher or lower the place is. In a ship, an arrow shows which way to turn.

Press the **marker key**, End unless you change it on the **Markers** page. The game only tells your exact position when asked with its chat command
`/showlocation`, so on Windows the key does that for you: it opens the chat with Enter, pastes the command, sends it, and reads the
coordinates the game puts on the clipboard. Text you had copied is put back afterwards; anything else, like a picture, is not. Your own keys don't reach the game for that second, so they can't end up in the message.
Don't press it while you are writing in the chat: that message would be sent. All marker keys only work in game, and can be removed. **Mark where I am** on the
page needs no key: it switches to the game for a moment, asks it the same way, and comes back. On Linux, type the command yourself after either.

To name a marker right away, set a **marker key with a name** on the same page; it has none at first. It saves the marker where you are, also while the HUD guides you to another
one, then opens a small window over the game: type the name and press **Enter**. **Esc**, or clicking back into the game, keeps the name of the place.

<img src="docs/images/marker-name.png" alt="The window that asks for the name of a marker just saved" width="600">

**New marker** on the page adds one with the name, kind and note you enter: where you are, or at coordinates you paste, as `/showlocation` gives them. Planets and moons turn, so
coordinates on the ground are only right at the moment the game told them. To rename a marker, click its name in the list, or the pen beside it. The dashboard has both too, in its
**Markers** panel: it is hidden at first, and **Customize** shows it.

<img src="docs/images/dashboard-markers.png" alt="The Markers panel on the dashboard: a form for a new marker, and the list" width="726">

The game doesn't tell the overlay where you move. While you fly over a planet or moon, the overlay estimates it from your ship's heading, speed and
climb, so the way and the arrow follow you; the HUD then says **Estimated**. Once the game says you are at the marker, the guiding ends. The estimate gets worse the further you fly, most of all when you fly sideways
or backwards: press the key again to correct it. In space, on foot, as a passenger and after a quantum jump there is no estimate, and the HUD says how
old your position is. Markers and beacons only ever use the exact position.
Markers follow the turning of planets and moons. On a fast one, expect a place to be off by up to a few hundred metres to the east or west.

<img src="docs/images/hud-there.png" alt="The HUD at a marker, and when it was chosen where you were 5 minutes ago" width="664">

### Your ship

Press the **ship marker key**, Delete unless you change it on the same page, to mark where your ship is. Each ship you fly has one marker: the key moves it to where you are and keeps
the name and note you gave it. The overlay takes the last ship you sat in the pilot seat of; two of the same model share a marker.

When you leave the pilot seat, the vitals HUD reminds you of the key once you stand, or a notification does when the HUD is off. Not after leaving a
turret or a ground vehicle, or during a quantum jump.

On Windows you can switch on **Update the ship marker by itself**. The overlay then asks the game for your position when you leave the pilot seat
of a ship that already has a marker, and only tells you that the marker was updated. It is off by default, because it types into the chat without
a key press: a message you are writing at that moment would be sent.

### Sharing

**With your squad, friends and fleets:** the share button next to a marker lets you choose who sees it: the [squad](#squads-preview) you are in, your friends on Fleetyards, and any of
your fleets. They find it under **Shared with you** and on the map, and can let the HUD guide them there. Your squad also gets a notice. They see your later changes too.
It is gone for them when you stop sharing it, remove it, or one of you leaves the squad or fleet or ends the friendship, unless they chose **Keep**, which copies it to their own markers.
This needs a connected Fleetyards account, for them too.

**With a code:** the copy button copies a code. Whoever adds it on their **Markers** page gets the marker with its name and note, without an account.

A marker that leads to somebody's beacon can't be shared this way: that is for whoever sent it to decide.

### On Fleetyards

With a [connected account](#game-sync-preview), your markers are kept there too: you have them on every computer, and the website's star map shows them, with those others share with you. A fleet's star map shows the ones shared with that fleet.
Only you see the ones you don't share. A login from an earlier version needs **Update permissions** there first.
Without an account, your markers stay on your computer and only need the [game connection](#game-sync-preview).

![The Markers page](docs/images/markers.png)

## Map (preview)

The star map of [fleetyards.net](https://fleetyards.net/locations/starmap/) as a page of the overlay, with what the game says on top of it. Like the dashboard, it can move to
a window of its own for a second screen. Drag to turn it, scroll or double-click to zoom in, click a planet or place to go there, or pick it from the list.
**Escape** steps back out, up to all systems and the jump points between them.

- **You:** the place the game says you are at, and your quantum jump with its destination. **Follow me** keeps the map on you.
- **Your squad:** members who share their location.
- **Beacons:** open ones that name their place. You can answer them here too.
- **Your markers,** and those shared with you: one you are guided to has a line to it. You can share yours from here.
- **Your ships, friends and fleet mates:** where Fleetyards knows them to be, with a [connected account](#game-sync-preview).

Under **Route**, pick a ship, a start and a destination, in another system too. The map shows the jumps with their distance, time and fuel, and where
to refuel on the way; **Fly the route** plays them. It takes the ship's standard quantum drive, or the one in a loadout of a ship in your hangar.

The game names the place you are at, but not your exact position, so a pin stands at that place. In open space the game only names the
system, and the map can't show you there. During a jump your position is estimated from the distance left. A marker on a planet or moon stands
at the place it was saved near, with a dashed outline, because the ground turns; the HUD still guides you to the exact spot.

The places come from Fleetyards and need no account. They are kept on your computer, so the map also opens offline after the first time, then without the pictures of the planets.

![The map of Stanton with the player, a squad member and a marker](docs/images/map.png)

![A route from Orison to Levski in Nyx, through the jump point](docs/images/map-route.png)

![The map close to the moon Daymar, with its outposts](docs/images/map-moon.png)

## Kill on sight

Keep a list of players you want to recognise again, each with a note. Add them on the **KOS**
page, or in game: press **Insert**, type the name and press **Shift+Enter**. If you search for a player
who is already on the list, the quick search says so and shows your note. The game doesn't tell the
overlay who attacks you, so you type the names yourself.

The list works without an account. With a connected Fleetyards account it is saved there too, so you have
it on every computer. Only you see it, and you can switch the syncing off on the **Fleetyards sync**
page. Changes made offline are sent later. A login from before this feature needs
**Update permissions** on that page once.

## Target info

Pick the ships you're up against on the **Targets** tab, as many as you like. They stay in a list with their hull, DPS and speed next to each other.
Click one for its hologram, how much each part of the hull takes, its guns and its turn rates. Star Citizen doesn't tell the
overlay what you have targeted, so you pick the ships yourself and nothing about them is live.

While you're in a ship, each target also says how dangerous it is to that ship, from **Very low** to **Extreme**. That weighs its
guns and hull against yours, and how fast both ships turn. It is an estimate: it takes the standard guns with
a full crew aboard, and leaves out shields, missiles and how well anybody flies. Ground vehicles and ships without figures
aren't rated. On foot, the last ship you were in counts.

![Three targets on the Targets tab](docs/images/targets.png)

## Appearance

The **Appearance** page changes the look of the overlay. A look is a shape and a colour: 8 shapes decide
the panels' corners, bars and lettering, and 11 colours go with each of them. Red and orange always mean trouble,
in every look.

- **For everybody:** Fleetyards (the default), Fleetyards Cut and Shipyard.
- **For [supporters of Fleetyards](https://fleetyards.net/support/):** every shape with every colour, and
  **Match my ship**, which takes the look of your ship's maker while you're in it.

You can try out all of them on the page without being a supporter; only the free ones are saved. A look you chose as a supporter
stays until you pick another. Switch **Change the HUD too** off to keep the default look on
top of the game. The map and the telemetry page always have the default look.

## Start with the computer

**General** → **Start with Windows**, or **Start when you sign in** on Linux (off by default), starts the overlay in the tray when
you sign in. Starting it again while it runs opens its window.

## Install (beta)

### Windows

Download `Fleetyards-Overlay-Setup.exe` from the
[latest release](https://github.com/fleetyards/fy-overlay/releases/latest). It installs
for your user only and needs no admin rights. The installer isn't signed yet,
so Windows may warn about an unknown publisher: **More info → Run anyway** starts
it. The `.sha256` file next to it lets you check the download. To remove the
overlay, use Windows' **Settings → Apps → Installed apps**.

### Linux

From the [latest release](https://github.com/fleetyards/fy-overlay/releases/latest):

- `Fleetyards-Overlay.AppImage` runs on any distribution with glibc 2.35 or newer and
  updates itself. Make it executable and start it: `chmod +x Fleetyards-Overlay.AppImage`.
- `Fleetyards-Overlay.deb` and `Fleetyards-Overlay.rpm` use your system's WebKitGTK. Try them if the
  AppImage's windows stay empty. To get updates with your other packages, install from the
  repository instead:

**Debian, Ubuntu and derivatives**

```
sudo mkdir -p /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/fleetyards-overlay.asc https://fleetyards.github.io/fy-overlay/fleetyards-overlay.asc
echo "deb [signed-by=/etc/apt/keyrings/fleetyards-overlay.asc] https://fleetyards.github.io/fy-overlay/deb ./" | sudo tee /etc/apt/sources.list.d/fleetyards-overlay.list
sudo apt update && sudo apt install fleetyards-overlay
```

**Fedora and other dnf-based distributions**

```
sudo curl -fsSLo /etc/yum.repos.d/fleetyards-overlay.repo https://fleetyards.github.io/fy-overlay/rpm/fleetyards-overlay.repo
sudo dnf install fleetyards-overlay
```

The overlay finds Star Citizen in Wine and Proton by itself, including its telemetry port and
passphrase. Saving the login needs a password store: GNOME Keyring, KWallet or another Secret Service.

On **Wayland**, the overlay's own windows run through XWayland, because Wayland doesn't let a program put
its windows on top of a game. The key for the quick search works like this:

- If the game runs through XWayland, as it does by default, the key works in game right away.
- For everywhere else, also a game on Wine's Wayland driver, the overlay asks your desktop for a shortcut
  at the first start (KDE Plasma, GNOME 48 or newer, Hyprland).
- If your desktop doesn't offer that, bind a key to the overlay's program with `--search` in its own
  settings. It opens and closes the search. The **Quick search** page shows the full command.

GNOME shows no tray icons without an extension. Start the overlay again to open its window;
**General** → **Quit the overlay** ends it.

### Updates

From 0.3.0 on, the overlay updates itself. It looks for a new release when it
starts and every six hours, downloads it, and installs it once Star Citizen is
closed and the overlay is out of sight. A notification tells you when one is
ready, and **Update now** there, on the **Updates** page or in the tray menu doesn't wait. Updates that aren't
signed with the project's key are refused.

Report bugs in the [issues](https://github.com/fleetyards/fy-overlay/issues).

## Development

Requirements: Node 20.19+ or 22.12+, [pnpm](https://pnpm.io/installation), Rust (stable), and the MSVC build tools on Windows or these packages on Ubuntu and Debian:
`libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev`.

```
pnpm install
dev.bat             # Windows: vcvars + `tauri dev`
pnpm tauri dev      # Linux
```

What differs between the two is in `hotkey/`, `startup/` and `telemetry/` (`windows.rs` and `linux.rs` each) and
in `linux.rs`, all in `src-tauri/src`.

`FY_OVERLAY_DATA` overrides the data source: an https base URL, or a local folder in the export layout. The format is in [issue #1](https://github.com/fleetyards/fy-overlay/issues/1).

### Shared with the web app

The map is the web app's: `src/web` holds its files unchanged, listed in `web-shared.json`, and `src/web-adapters` what they
import that is different here. Change them in [the web app](https://github.com/fleetyards/fleetyards), never here.

```
pnpm web-shared             # has the web app changed since?
pnpm web-shared --update    # take its files; lists adapted ones to look through
pnpm web-shared --seen      # those are done
```

CI fails if a file in `src/web` was edited here. The **Web app drift** workflow compares with the web app every day and fails when it has changed.

### Releasing

[release-please](https://github.com/googleapis/release-please) keeps a release pull
request open with the next version and the changelog. Merging it creates the
release, and the Release workflow builds the Windows installer and the Linux
packages and attaches them. Until
that is done, the previous release stays the latest one.

The workflow signs the installer and the AppImage with the repository secret
`TAURI_SIGNING_PRIVATE_KEY` and adds `latest.json`, where installed overlays look
for updates. The public key is in `src-tauri/tauri.conf.json`. If the private key
is lost, installed overlays can't update any more, so keep a backup.

It reads the commit messages on `main`, so they follow
[Conventional Commits](https://www.conventionalcommits.org): `feat(squads): …` raises the
minor version, `fix(hud): …` the patch version. Other messages start no release.

## Code signing policy

Releases aren't signed with a Windows certificate yet. Once SignPath has accepted the project, this applies:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

- **What gets signed:** only installers and programs that the
  [Release workflow](.github/workflows/release.yml) builds from a tagged version in this repository.
- **Committers and reviewers:** [mortik](https://github.com/mortik). Changes proposed by others are reviewed before they are merged.
- **Approvers:** [mortik](https://github.com/mortik). Every release is approved by hand before it is signed.

### Privacy

The overlay has no analytics and no ads. This is all it sends over the internet:

- **Without an account:** it downloads the item and ship data, the pictures and the 3D models of ships and
  of the armour you wear from Fleetyards, and looks for new versions on GitHub, which it downloads and
  installs by itself. As with any download, these servers see your IP address.
- **With a connected Fleetyards account:** your flights: the ship, your role on
  board, the times, the places you started, jumped to and left the ship, the game version and
  whether it was LIVE or PTU. This starts once you connect, and you can switch it
  off on the sync page. Your aUEC balance and your tracked contract are off by default and only
  sent if you switch them on; they only appear in the metrics on your own hangar page. A ship is only added to your hangar when you click the button.
- **Received blueprints:** with a connected account, the names of the blueprints in your LIVE and
  HOTFIX game logs. The rest of a log stays on your computer. You can switch it off on the sync page.
- **Your kill-on-sight list:** with a connected account, the names on it, your notes and when you added them.
  Only you see it. Switching this off on the sync page or disconnecting stops the syncing; what is already on Fleetyards stays there.
- **Your markers:** with a connected account, each with its exact position, when you marked it, its name, note and kind, the place the game named, and the ship it belongs to.
  Only you see them, except for those you share with your squad, your friends or your fleets: they see those, and that they are yours. The markers that lead to a beacon are not sent.
  They always sync while the account is connected. After disconnecting, what is already on Fleetyards stays there, and a shared marker stays shared until you stop that, or leave the squad or fleet.
- **While you play in a squad:** your condition, health, oxygen,
  heart rate, ship (with hull, shields and whether it is under fire) and the time left in a quantum jump to the squad's members, through Fleetyards. You can
  switch that off on the squad page. Where you are and the jump's destination are only sent if you switch it on.
  For a fleet event you're confirmed for, the overlay joins the squad by itself unless you switch that off,
  so the event's other confirmed members see the same.

- While the dashboard is open, the name of each contract you accept in the game is looked up in the
  mission catalogue on Fleetyards, without your account.
- **When you send a beacon:** what you entered, the server you're on and, unless you switch it off, the place you are at, to the squad, friends and fleets you
  picked. Your exact position is only added if you tick it, and only those on their way get it. When you answer one, the caller and everybody else who sees the beacon
  see your name on it. Fleetyards deletes a beacon a day after it ran out.

A marker code you copy contains the place, when you marked it, and the marker's name and note, not who you are.

Your in-game name is never sent. The login and a pasted telemetry passphrase are kept in the
Windows Credential Manager, or your desktop's password store on Linux, and the passphrase only goes to the game on your computer. Telemetry
recordings stay on your computer. **Disconnect** on the sync page ends the
login and deletes flights that are still waiting.

What Fleetyards does with the data is in its
[privacy policy](https://fleetyards.net/privacy-policy/); for GitHub, see the
[GitHub privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

## Disclaimer

<img src="docs/images/community-logo.png" alt="Made by the Community" width="100" align="left">

This is an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of companies.

All content in this project not authored by its host or users are property of their respective owners.

Star Citizen®, Squadron 42®, Roberts Space Industries®, and Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC. All rights reserved.

<br clear="left">

## License

[GPLv3](LICENSE), the same as Fleetyards. Bundled fonts and icons are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
