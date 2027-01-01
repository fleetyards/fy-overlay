# Game sync

The overlay reads Star Citizen's local telemetry service and syncs a few
records to the user's Fleetyards account. Scope and reasoning:
[fleetyards/fleetyards#6631](https://github.com/fleetyards/fleetyards/issues/6631).
This file is the exact contract the overlay implements.

## Pieces

| File | What it does |
|---|---|
| `src-tauri/proto/` | The game's `sc.game.telemetry.v1` service, rebuilt from `StarCitizen.exe` (`scripts/telemetry-proto`). |
| `src-tauri/src/telemetry.rs` | Finds `StarCitizen.exe` and tries the ports it listens on: first `grpc.client.server.port` from the channel's `user.cfg`, then 2942 (the 5.0 default), then the others. Sends the passphrase 5.0.205+ asks for (see below). It reads the game version from `<channel>/build_manifest.id`. `FY_OVERLAY_TELEMETRY=host:port` skips the process lookup. |
| `src-tauri/src/inspector.rs`, `src/TelemetryDashboard.vue` | The telemetry inspector (the **Telemetry** page, or tray → Telemetry inspector): every section live, the event log, the sync records, **Record** to JSON Lines. |
| `src-tauri/src/dashboard.rs`, `src/Dashboard.vue` | The dashboard (a page of the main window, or tray → Dashboard): flight, ship, quantum travel, weapons, location and vitals. Nothing from it is uploaded. |
| `src-tauri/src/actions.rs`, `src/lib/shipActions.ts`, `src/components/ShipTile.vue` | The buttons on the dashboard's **Ship** panel, through `TriggerGameAction`. Only the actions listed there are ever sent, one for each tap, and always for the state to go to, not to toggle. The game tells no state of the ports, so locking and unlocking them are two buttons. `PERMISSION_DENIED` means that Game Telemetry Actions is off in the game. |
| `src-tauri/src/missions.rs`, `src/components/GameContracts.vue` | The dashboard's contracts accepted in the game: followed in `Game.log`, with reputation and blueprints from `GET /v1/missions/{slug}`, asked without a token. |
| `src-tauri/src/contracts.rs`, `src/components/FleetContracts.vue` | The dashboard's fleet contracts: `GET /v1/fleets/my`, then each fleet's `/contracts`, every two minutes while the panel is there. Read only. |
| `src-tauri/src/popout.rs`, `src/lib/live.ts` | The live pages: which windows show them, so nothing is converted for a page nobody sees, and moving the dashboard or the map to a window of its own. |
| `src/lib/flight.ts`, `src/components/FlightDeck.vue` | The flight instruments. `radar_altitude` is only the height over the ground up to about 500 m; beyond, the game repeats `altitude` in it, and sends the largest float in space. |
| `src/lib/board.ts`, `src/components/PanelBoard.vue` | The dashboard's layout and its edit mode. It is kept in the window's local storage. |
| `src-tauri/src/holo.rs`, `src/components/ShipHolo.vue` | The hologram on the dashboard: finds the ship by its class name in the item data, loads its 3D model from `GET /v1/models/{slug}` and keeps the last 20 in the cache. |
| `src/lib/loadoutScene.ts`, `src/lib/loadoutHolo.ts`, `src/components/LoadoutHolo.vue` | The hologram on the Ship page, in the look of the website's: the hull and where its parts sit come from `GET /v1/models/{slug}/loadout-preview`. `holo.rs` loads the models and keeps the last 400 parts in the cache. |
| `src-tauri/src/outfit.rs`, `src/components/BodyHolo.vue` | The armour on the player's hologram: follows what `Game.log` puts on and takes off, finds each piece by its class name (`scKey` in the item data, else the slug's ending, else the name an installed `global.ini` gives it) and loads its model from `GET /v1/equipment/{slug}`. |
| `src-tauri/src/vitals.rs`, `src/VitalsHud.vue` | The vitals HUD. Nothing from it is uploaded, except to the player's squad, unless they switch that off. |
| `src-tauri/src/vitals/toasts.rs`, `src/ToastHud.vue` | The HUD's notifications at the top centre of the screen: warnings, beacons and fleet events. Whether the helmet is on comes from `outfit.rs`. |
| `src-tauri/src/squad.rs`, `src/components/SquadPanel.vue` | Squads: the API, the live channel, and sharing the own status (fleetyards/fleetyards#6814). |
| `src-tauri/src/squad/events.rs`, `src/components/SquadEvents.vue` | Fleet events: the reminder, and joining an event's squad (`GET /v1/squads/events`, `POST /v1/squads/events/{id}/members`). |
| `scripts/mock-game/` | A stand-in for the 5.0 API, serving a recording with the 5.0-only fields added, for testing without the game. |
| `src-tauri/src/session.rs` | Turns frames into records: flight sessions, aUEC balance, tracked contract. Everything else in a frame is dropped. Unit tests run with `cargo test`. |
| `src-tauri/src/auth.rs` | OAuth Authorization Code + PKCE. Refresh token in the Windows Credential Manager (Secret Service on Linux), access token only in memory. |
| `src-tauri/src/sync.rs` | Disk-backed queue, uploads, the RSI handle check, handling the per-session results. |
| `src-tauri/src/blueprints.rs` | Reads received blueprints from `Game.log` and `logbackups/`, with a translation's `global.ini` if there is one. Follows fleetyards/fleetyards `blueprintLog.ts` and `blueprintTranslation.ts`. |
| `src-tauri/src/enemies.rs`, `src/components/EnemiesPanel.vue` | The kill-on-sight list: a local file, kept in step with Fleetyards. |
| `src-tauri/src/markers.rs`, `src-tauri/src/markers/`, `src/components/MarkersPanel.vue`, `src/components/HudGuide.vue` | Markers: asking the game for the position (`chat.rs`), the way to one (`geo.rs`), following the player between two positions (`reckon.rs`), leaving the pilot seat (`chair.rs`), the planets' positions and day lengths (`bodies.rs`), the file and the share codes (`book.rs`), and keeping them in step with Fleetyards and those they are shared with (`cloud.rs`). |
| `src-tauri/src/beacons.rs`, `src/components/BeaconsPanel.vue`, `src/components/HudBeacon.vue`, `src/ToastHud.vue` | Beacons: the API, the live channel, telling the player, and the marker that leads a helper there. |
| `src-tauri/src/starmap.rs`, `src/MapWindow.vue`, `src/web/`, `src/web-adapters/`, `src/lib/starmap.ts` | The map: the web app's own starmap (`src/web`, see `src/web-adapters/README.md`) with the player, the squad and beacons on it. Systems and places are cached for 12 hours; the ships, friends and fleet mates on it come from `GET /v1/hangar/starmap` and `GET /v1/locations/people`. The telemetry's places are found on it by name (`findPlace`). Nothing from it is uploaded. |
| `src/components/SyncPanel.vue` | Connect/disconnect, the toggles, status, "which ship" choices, add-to-hangar suggestions, the telemetry passphrase. |

## Telemetry passphrase

Since 5.0.205 the game only answers requests with
`authorization: Bearer <passphrase>`. The overlay uses the first one it finds:

1. `FY_OVERLAY_TELEMETRY_PASSPHRASE`, for development;
2. the one pasted under Fleetyards sync → **Passphrase…**, kept in the Windows Credential Manager (Secret Service on Linux);
3. `server.game.telemetry.passphrase` in the channel's `user.cfg`;
4. the one the game generated (Options → Game Telemetry), from the profile's `attributes.xml`.

It is read again on every connection attempt, and only sent to the local game.

## Session rules

- A session starts when the player is in a vehicle seat, and ends when they
  leave it, die, leave the game (`GameFrame.state` is no longer `IN_GAME`),
  switch to another ship, or the stream ends.
- If the player returns to the same ship within 120 s, the same session continues.
- Sessions shorter than 60 s are dropped.
- A quantum jump is recorded when `VehicleQuantumTravel.state` leaves `TRAVELING`.
- `endLocation` is the player's location when they left the seat, so it is
  where the ship was left.

## Privacy rules (enforced in the overlay)

- Nothing is collected while no account is connected or the flights toggle is off.
  Switching a toggle off drops whatever was waiting for it.
- The aUEC balance and the tracked contract are only collected with their own toggles on.
  Both are off by default. Fleetyards only shows them to the account owner, in the
  metrics on their hangar page.
- The in-game player name is never uploaded. Sessions carry it locally and are
  dropped if it isn't the account's RSI handle. With no RSI handle on the
  account, nothing is uploaded. If the game sends no name, the session is
  accepted, because there is nothing to check.
- From the game logs, only blueprint names are uploaded, and only from LIVE and
  HOTFIX logs. The logs don't name the player in a way the overlay reads, so
  unlike flights, blueprints aren't checked against the RSI handle.

## OAuth client

The overlay is a first-party OAuth application on Fleetyards, defined in
`app/models/oauth/application.rb` (`OVERLAY_*`):

- **Confidential:** no, a public client. It uses PKCE `S256`, and there is no secret.
- **Redirect URI:** registered as `http://127.0.0.1/callback`. The overlay listens
  on a free port and sends `http://127.0.0.1:<port>/callback`; Fleetyards ignores
  the port of a loopback IP redirect (RFC 8252, 7.3).
- **Scopes:** `public profile:read hangar:read hangar:write game:write game:wallet game:contract game:live game:enemies game:beacons game:markers fleet:read`.
  Asking for a scope the application doesn't have is refused, so Fleetyards has to
  know a new scope before an overlay that asks for it is released. `hangar:write` is
  for "Add as in-game ship", `game:live` for squads, `game:enemies` for the kill-on-sight list, `game:beacons` for beacons, `game:markers` for the markers, `fleet:read` for the fleet contracts on the dashboard. Older logins lack some of them;
  the sync page offers to update them, which is a second login without a
  disconnect, so the queue is kept.
- **Endpoints used:** `GET /oauth/authorize`, `POST /oauth/token` (authorization_code, refresh_token), `POST /oauth/revoke`.

The client ID is built in. `FY_OVERLAY_CLIENT_ID`, at build or run time, replaces it. `FY_OVERLAY_AUTH` and `FY_OVERLAY_API` point the
overlay at a local Fleetyards.

## Upload: `POST /v1/hangar/game-sync`

Bearer token. Up to 50 sessions per request. Resending a session ID must not log it twice.

```jsonc
{
  "client": { "name": "fy-overlay", "version": "0.1.0" },
  "sessions": [{
    "id": "4b0e…",                       // UUID, idempotency key
    "className": "AEGS_Gladius",          // game entity class
    "name": "Aegis Gladius",              // the game's display name
    "manufacturer": "Aegis Dynamics",
    "vehicleType": "spaceship",           // spaceship | ground | gravlev | boat
    "crewRole": "pilot",                  // pilot | gunner | crew | ""
    "gameVersion": "5.0.203.36261",
    "channel": "ptu",                     // install folder: live | ptu | eptu | …
    "startedAt": "2026-12-04T18:02:11Z",
    "endedAt": "2026-12-04T19:40:03Z",
    "startLocation": {                    // optional
      "id": "…", "displayName": "Lorville",
      "hierarchy": [{ "id": "…", "displayName": "Stanton" }, { "id": "…", "displayName": "Hurston" }, { "id": "…", "displayName": "Lorville" }],
      "jurisdiction": { "id": "…", "displayName": "Hurston Dynamics" },   // optional
      "armisticeZone": true
    },
    "endLocation": { /* same shape; where the ship was left */ },
    "quantumJumps": [{ "at": "…", "destination": { "id": "…", "displayName": "Crusader" } }],
    "vehicleId": "…"                      // optional: the user's pick after "ambiguous", or the ship just added
  }],
  "wallet": { "uecBalance": 1234567, "at": "…" },              // optional
  "contract": {                                                 // optional; null = no contract tracked any more
    "contractId": "…", "title": "…", "giverName": "…",
    "currentObjective": "…", "objectivesCompleted": 2, "objectivesTotal": 5,
    "endsAt": "…", "at": "…"
  }
}
```

`sessions` may be empty when only the wallet or the contract changed. The
overlay sends those at most every 15 minutes.

### Expected answer (2xx)

```jsonc
{
  "results": [
    { "sessionId": "…", "status": "logged", "vehicleId": "…", "logEntryId": "…" },
    { "sessionId": "…", "status": "ambiguous", "candidates": [{ "id": "…", "name": "Gladius \"Valkyrie\"" }] },
    { "sessionId": "…", "status": "notInHangar", "model": { "id": "…", "name": "Gladius", "slug": "gladius" } },
    { "sessionId": "…", "status": "unmatched" },
    { "sessionId": "…", "status": "invalid" }
  ]
}
```

What the overlay does with each:

- **`logged`:** removes the session from its queue. Fleetyards should also set the
  vehicle's `location` from `endLocation` when it can resolve it.
- **On the dashboard:** `ships.rs` reads the hangar ships of the flown model (`GET /v1/hangar`, `modelSlugIn`) for their name and serial, and shares the remembered choice with the sync.
- **`ambiguous`:** holds the session and asks the user which hangar ship it was.
  It then resends with `vehicleId` and remembers the pick for that class name.
- **`notInHangar`:** with a `model`, offers "Add as in-game ship". That calls
  `POST /v1/vehicles {modelId, boughtVia: "ingame", wanted: false}`, then resends
  the session with the new vehicle's ID. "Don't ask again" drops it. A
  remembered `vehicleId` that is no longer in the hangar also comes back as `notInHangar`.
- **`unmatched`:** drops the session and lists the class name as not known to Fleetyards yet.
- **`invalid`:** Fleetyards can't store the session, and resending it won't help.
  Drops it, logs it, and shows the flight in the sync page for 7 days.
- **Anything else, or no answer for a session:** keeps it and tries again after 15 minutes.

Fleetyards takes and answers this format as of fleetyards/fleetyards#6827.
Before that it refuses uploads with a 400, and the sessions stay queued.

### Other answers

| HTTP | Overlay |
|---|---|
| 401 | Gets a new access token and retries later. |
| 403 | Asks the user to reconnect (scope missing). |
| 404 | "Fleetyards doesn't offer game sync yet". The queue is kept. |
| other | Shows the error and retries with backoff (5 → 60 min). The queue is kept, up to 500 sessions. |

## Blueprints: `PUT /v1/hangar/blueprint-imports/match` and `PUT /v1/hangar/blueprint-imports`

The same endpoints the website's log import uses (scope `hangar:write`).

- **When:** at start, when the game closes, when the toggle is switched on, and on **Sync now**.
- **Which logs:** `<install>/LIVE` and `<install>/HOTFIX`, each `Game.log` and
  `logbackups/*.log`. `<install>` is remembered from the running game; on
  Windows the launcher's default folder is tried before the game first runs. A log whose
  header names another channel is skipped. A backup is read once; `Game.log` every time.
- **Translations:** every `data/Localization/*/global.ini` adds its wording of
  the notification and is sent as `nameKeys`.
- **Matching:** a name with one blueprint is imported, unless it's already in the
  hangar. A name with several is shown on the sync page, which imports the
  picked ones. A name with none is sent once as `unmatchedNames`, and looked up
  again on every read in case the catalogue gains it.
- Nothing is sent when every name was handled before, so not every read leaves an import on Fleetyards.

## Kill-on-sight list: `/v1/enemies`

Scope `game:enemies`. An entry is `{ "name": "…", "note": "…", "addedAt": "…" }`; the name is an
RSI handle and is compared ignoring case.

| Request | What it does |
|---|---|
| `GET /v1/enemies` | The whole list. |
| `PUT /v1/enemies/{name}` | Adds the player or changes the note. Body: `note` (left out: a stored note stays) and `addedAt` (only used for a new player). 400: not taken, e.g. the list is full. |
| `DELETE /v1/enemies/{name}` | Removes the player; also fine if they're not on the list. |

- **When:** at start, after a login, after every change, when the list or the quick search is opened (at
  most once a minute), and every 15 minutes.
- Changes are marked in `kill-on-sight.json` until Fleetyards has them. A sync sends the
  removals, then the marked entries, then gets the list, which replaces everything unmarked. If
  two computers change the same player, the last one to sync wins.
- With another account, entries that came from the first one leave this computer. Players added here
  that were never synced go to the new account.
- Switched off or disconnected, the list stays as it is on this computer and on Fleetyards.

## Markers: `/v1/markers`

Scope `game:markers`. The overlay picks the id, a UUID.

| Request | What it does |
|---|---|
| `GET /v1/markers` | `markers`, the player's own; `shared`, the latest 500 others share with them, each with its `user`; `fleets` and `friendCount`, whom the player can share with. |
| `PUT /v1/markers/{id}` | Adds or changes one. Body: `name`, `note`, `kind`, `near`, `ship`, `received` (came from somebody else), `position`. 400: not taken, e.g. there are 500. |
| `DELETE /v1/markers/{id}` | Removes one; also fine if it's gone. |
| `PUT /v1/markers/{id}/sharing` | Sets who sees it: `squad`, `friends` and `fleetIds`, all of them each time. Nobody ends the sharing. 409: they are in no squad, or share 50 markers already. |

- `position` is `{ system, body, pos, at, gameTime }`, as for a beacon. Fleetyards also answers with the `location` it shows the marker at on its star map, and the `path` to it; the overlay
  doesn't use them.
- **Changes** are marked in `markers.json` until Fleetyards has them, and merged as for the kill-on-sight list. Markers from before the sync count as added here.
  If two computers marked the same ship, the latest place wins, and the other one becomes a marker that doesn't move.
- **Sharing** is a request of its own, so that a later change never shares a marker with anybody else. A shared marker is only visible while both are in that squad or fleet, or are friends;
  leaving a squad or fleet ends the sharing with it, also after joining again. Each marker says whom it is shared with (`squad`, `friends`, `fleets`), but of somebody else's only what the reader is part of.
- **Notices** are only for new markers of the squad, not of friends or fleets.
- What comes from others is checked like a share code, and replaced as a whole at every look.
- **Beacons:** the marker that leads to a caller (`helper`) is somebody else's position. It is never sent and can't be shared.
- **Always:** there is no toggle; a connected account with the scope is enough.
- **When:** at start, after a login, after every change, when the squad changes, when a page or window with markers is opened (at most every 20 seconds), and every 15 minutes.
- **Live:** `MarkersChannel`, with no parameters, on the connection of `BeaconsChannel`. It only says `{ "type": "changed" }`; the overlay then syncs.

## Disconnect

The overlay revokes the refresh token (`POST /oauth/revoke`) and deletes it,
together with the queue. Deleting the data already synced needs a Fleetyards
endpoint; that's open question 5 in the issue.

## Beacons: `/v1/beacons`

Scope `game:beacons`.

| Request | What it does |
|---|---|
| `GET /v1/beacons` | `own`, the player's open beacon or null; `beacons`, the open ones of their squad, fleets and friends; `fleets`, the ones to choose from; `friendCount`, how many friends one would reach. |
| `POST /v1/beacons` | Sends one. Body: `kind`, `note`, `reward`, `helpersWanted`, `squad`, `friends`, `fleetIds`, `place`, `position`, `shard`. 400: not taken, e.g. there is an open one. |
| `PUT /v1/beacons/{id}/close` | Ends the own one. Body: `outcome` (`done` or `cancelled`). |
| `POST /v1/beacons/{id}/response` | On the way. Answers with the beacon, now with `position`. 409: enough helpers, or the caller sent the player away. |
| `DELETE /v1/beacons/{id}/response` | Not coming after all. |
| `DELETE /v1/beacons/{id}/helpers/{userId}` | Sends a helper away from the own one. |

- `place` has the shape of a squad member's `location`. `position` is `{ system, body, pos, at, gameTime }`, as a marker keeps it:
  metres from the system's centre, and the time it was true for, because planets turn. The overlay checks it like a share code.
- **Live:** `BeaconsChannel` on the same `/cable` as squads, with no parameters. It only says `{ "type": "changed", "id": "…" }`; the overlay
  then gets the list again. It is connected while the game runs. The connection carries `X-Fleetyards-Presence: off`, so
  hearing of beacons doesn't show the player as online.
- Without the game, the open page asks every 20 seconds.
- `beacons.json` keeps the muted kinds and which marker belongs to the answered beacon, so that it goes with the beacon even after a restart.
