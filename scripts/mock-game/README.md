# Mock game (5.0 telemetry API)

Stands in for the game, to test the overlay without it. The PTU opens the local
telemetry API again as of 5.0.205, after it was off in 5.0.202 and 5.0.203. The
mock asks for no passphrase, unlike the game. It replays a recording made with the telemetry inspector (**Record**) and
adds the 5.0-only fields:
- header and game state;
- player name;
- location moving from Area18 to Baijini Point;
- operator mode while seated;
- a tracked contract;
- one quantum jump while seated.

```sh
pip install grpcio protobuf
python mock_game.py "%APPDATA%\net.fleetyards.overlay\telemetry-recordings\<file>.jsonl" --player <your RSI handle>
```

Then start the overlay against it, with the inspector open:

```bat
set FY_OVERLAY_TELEMETRY=127.0.0.1:2942
set FY_OVERLAY_DASHBOARD=1
dev.bat
```

Injuries come from the game's `Game.log`, which the mock doesn't write. Set
`FY_OVERLAY_GAME_LOG` to a file of your own and append lines like
`<2026-12-28T18:00:00.000Z> [Notice] <SHUDEvent_OnNotification> Added notification "Moderate Injury Detected - Left arm - Tier 2 Treatment Required : " [54]`.
The overlay reads only what is added after it starts.

The armour on the hologram comes from the same file, which is read from its start for it:
`<2026-12-28T18:00:00.000Z> [Notice] <AttachmentReceived> Player[you] Attachment[rsi_odyssey_undersuit_01_01_01_1, rsi_odyssey_undersuit_01_01_01, 1] Status[persistent] Port[Armor_Undersuit] Elapsed[1.0]`.

`--combat` adds a 100 s injury cycle for the vitals HUD: damage, downed,
revived, dead, respawn, then low oxygen. While you're seated, hull and shields
take damage too, and the hit light blinks. A death ends the flight session, so leave it out when testing
sessions.

The buttons on the dashboard's **Ship** panel work with the mock, which changes the state at once.
`--no-actions` refuses them, like the game does with Game Telemetry Actions off. For
the ignored test `actions::tests::switches_the_mock`, run it with `--loop --port 2977`, and a second one with
`--loop --port 2978 --no-actions`. Both need a recording that starts in a ship.

Replay at `--speed 1` when testing sessions: the overlay times sessions by the
clock and drops any shorter than 60 s. When the recording ends, the mock sends
`GAME_STATE_FRONT_END`, which ends the session. `--loop` replays it forever instead.

Recordings contain your player name, location and balance. Keep them out of the repo.
`*.proto.desc` come from StarCitizen.exe (PTU 5.0.203, 13340069). Refresh them with
`scripts/telemetry-proto` when a new build changes the API.
