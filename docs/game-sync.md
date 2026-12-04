# Game sync

The overlay reads Star Citizen's local telemetry service and syncs a few
records to the user's Fleetyards account. Scope and reasoning:
[fleetyards/fleetyards#6631](https://github.com/fleetyards/fleetyards/issues/6631).
This file is the exact contract the overlay implements.

## Pieces

| File | What it does |
|---|---|
| `src-tauri/proto/` | The game's `sc.game.telemetry.v1` service, rebuilt from `StarCitizen.exe` (`scripts/telemetry-proto`). |
| `src-tauri/src/telemetry.rs` | Finds `StarCitizen.exe` and connects to `127.0.0.1:2942`, the 5.0 port. If that fails, it tries the other ports the game listens on. It reads the game version from `<channel>/build_manifest.id`. `FY_OVERLAY_TELEMETRY=host:port` skips the process lookup. |
| `src-tauri/src/inspector.rs`, `src/TelemetryDashboard.vue` | The telemetry dashboard (tray → Telemetry dashboard): every section live, the event log, the sync records, ● Record to JSON Lines. |
| `scripts/mock-game/` | A stand-in for the 5.0 API, serving a recording with the 5.0-only fields added, for testing while no 5.0 build opens the API. |
| `src-tauri/src/session.rs` | Turns frames into records: flight sessions, aUEC balance, tracked contract. Everything else in a frame is dropped. Unit tests run with `cargo test`. |
| `src-tauri/src/auth.rs` | OAuth Authorization Code + PKCE. Refresh token in the Windows Credential Manager, access token only in memory. |
| `src-tauri/src/sync.rs` | Disk-backed queue, uploads, the RSI handle check, handling the per-session results. |
| `src/components/SyncPanel.vue` | Connect/disconnect, the three toggles, status, "which ship" choices, add-to-hangar suggestions. |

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
- The in-game player name is never uploaded. Sessions carry it locally and are
  dropped if it isn't the account's RSI handle. With no RSI handle on the
  account, nothing is uploaded. If the game sends no name, the session is
  accepted, because there is nothing to check.

## OAuth client

Fleetyards needs to register an OAuth application for the overlay:

- **Confidential:** no, a public client. It uses PKCE `S256`, and there is no secret.
- **Redirect URI:** `http://localhost:47615/callback`. Fleetyards'
  `force_ssl_in_redirect_uri` already allows plain http for `localhost`.
- **Scopes:** `public profile:read hangar:read hangar:write game:write`.
  `game:write` is new.
- **Endpoints used:** `GET /oauth/authorize`, `POST /oauth/token` (authorization_code, refresh_token), `POST /oauth/revoke`.

The client ID is compiled in with `FY_OVERLAY_CLIENT_ID`, or set in the
environment for development. `FY_OVERLAY_AUTH` and `FY_OVERLAY_API` point the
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
    { "sessionId": "…", "status": "unmatched" }
  ]
}
```

What the overlay does with each:

- **`logged`:** removes the session from its queue. Fleetyards should also set the
  vehicle's `location` from `endLocation` when it can resolve it.
- **`ambiguous`:** holds the session and asks the user which hangar ship it was.
  It then resends with `vehicleId` and remembers the pick for that class name.
- **`notInHangar`:** with a `model`, offers "Add as in-game ship". That calls
  `POST /v1/vehicles {modelId, boughtVia: "ingame", wanted: false}`, then resends
  the session with the new vehicle's ID. "Don't ask again" drops it. A
  remembered `vehicleId` that is no longer in the hangar also comes back as `notInHangar`.
- **`unmatched`:** drops the session and lists the class name as not known to Fleetyards yet.

### Other answers

| HTTP | Overlay |
|---|---|
| 401 | Gets a new access token and retries later. |
| 403 | Asks the user to reconnect (scope missing). |
| 404 | "Fleetyards doesn't offer game sync yet". The queue is kept. |
| other | Shows the error and retries with backoff (5 → 60 min). The queue is kept, up to 500 sessions. |

## Disconnect

The overlay revokes the refresh token (`POST /oauth/revoke`) and deletes it,
together with the queue. Deleting the data already synced needs a Fleetyards
endpoint; that's open question 5 in the issue.
