# Mock Fleetyards (login, squads, beacons, live channels)

Stands in for the parts of Fleetyards squads and beacons need, so they can be
tested without a local Fleetyards: the login, `/v1/users/me`, the kill-on-sight list, the markers and `MarkersChannel`, the squad API and
`SquadStatusChannel` (fleetyards/fleetyards#6816, #6819), beacons and `BeaconsChannel`, and a fleet with contracts. It keeps everything in
memory and has no game sync.

```sh
pip install aiohttp
python mock_fleetyards.py
```

Then start the overlay against it:

```bat
set FY_OVERLAY_AUTH=http://localhost:8270/oauth
set FY_OVERLAY_API=http://localhost:8270/v1
set FY_OVERLAY_CABLE=ws://localhost:8270/cable
dev.bat
```

With another server set, the overlay keeps its login, queue and sync settings
apart from the real ones (profile `dev`). `FY_OVERLAY_PROFILE=<name>` picks
another profile, for a second player on the same computer.

- `--bots 3`: players who join every squad and send a status each second. The last one never sends anything.
- `--event-in 16`: a fleet event the player is confirmed for, starting in 16 minutes. Its squad opens 15 minutes before; `--event-in -5` is one already running.
- `--supporter`: the player supports Fleetyards, and can use every shape and colour.
- `--token-ttl 60`: let access tokens expire quickly, to see the overlay renew them.
- `POST /test/<action>` plays what happens elsewhere:
  - `join`: the player starts a squad on the website
  - `leave`: the player leaves on the website
  - `revoke`: all access tokens end
  - `drop`: the connections break
  - `down`, `up`: the first bot goes down, and recovers
  - `beacon`: the first bot sends the mock fleet a beacon
  - `marker`: the first bot shares a marker with the player's squad, friends and fleet, or takes it back
  - `help`: the last bot answers the player's beacon
