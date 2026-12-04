# Fleetyards Overlay

A Star Citizen overlay for quick lookups while playing:

- Press **Insert** in game and type an item or ship name. The key can be changed in the overlay's footer; prefer a key without Ctrl/Shift/Alt, as those are bound in game. Star Citizen must run in borderless windowed mode.
- See its stats.
- Compare two items side by side.

Data comes from [Fleetyards](https://fleetyards.net). The overlay reads the LIVE and PTU exports and keeps a copy, so it also works offline.

The overlay is a separate window. It never reads from or injects into the game. In game, use borderless windowed mode so the window can draw on top.

## Game sync (preview)

With a connected Fleetyards account, the overlay reads Star Citizen's local
telemetry service (5.0+, enable it in the game console with
`server.game.telemetry.enabled 1`). It logs your flights on your hangar ships
and keeps track of where you left them. The aUEC balance and the tracked
contract are opt-in. The button next to the pin opens the settings. The
contract with Fleetyards is in [docs/game-sync.md](docs/game-sync.md); the
Fleetyards side is [fleetyards/fleetyards#6631](https://github.com/fleetyards/fleetyards/issues/6631).

## Development

Requirements: Node 20+, Rust (stable), and the MSVC build tools on Windows.

```
npm install
dev.bat          # vcvars + `tauri dev`
```

`FY_OVERLAY_DATA` overrides the data source: an https base URL, or a local folder in the export layout. The format is in [issue #1](https://github.com/fleetyards/fy-overlay/issues/1).

## License

[GPLv3](LICENSE), the same as Fleetyards. Bundled fonts and icons are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
