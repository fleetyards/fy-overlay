# Mock Fleetyards (login, squads, live channel)

Stands in for the parts of Fleetyards the squad feature needs, so it can be
tested without a local Fleetyards: the login, `/v1/users/me`, the squad API and
`SquadStatusChannel` (fleetyards/fleetyards#6816, #6819). It keeps everything in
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
set FY_OVERLAY_SCOPES=public profile:read hangar:read game:write game:live
dev.bat
```

With another server set, the overlay keeps its login, queue and sync settings
apart from the real ones (profile `dev`). `FY_OVERLAY_PROFILE=<name>` picks
another profile, for a second player on the same computer.

- `--bots 3`: players who join every squad and send a status each second. The last one never sends anything.
- `--token-ttl 60`: let access tokens expire quickly, to see the overlay renew them.
- `POST /test/<action>` plays what happens elsewhere:
  - `leave`: the player leaves on the website
  - `revoke`: all access tokens end
  - `drop`: the connections break
  - `down`, `up`: the first bot goes down, and recovers
