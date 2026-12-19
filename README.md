# Fleetyards Overlay

An unofficial Star Citizen overlay for quick lookups while playing:

- Press **Insert** in game and type an item or ship name. The key can be changed in the overlay's footer; prefer a key without Ctrl/Shift/Alt, as those are bound in game. Star Citizen must run in borderless windowed mode.
- See its stats.
- Compare two items side by side.

Data comes from [Fleetyards](https://fleetyards.net). The overlay reads the LIVE and PTU exports and keeps a copy, so it also works offline.

The overlay is a separate window. It never reads the game's memory and never injects into it: live data comes from
the local telemetry service Star Citizen offers itself, and only once you enable it. In game, use borderless windowed mode so the window can draw on top.

## Game sync (preview)

With a connected Fleetyards account, the overlay reads Star Citizen's local
telemetry service (5.0+, enable it in the game console with
`server.game.telemetry.enabled 1`). It logs your flights on your hangar ships
and keeps track of where you left them. The aUEC balance and the tracked
contract are opt-in. The button next to the pin opens the settings. The
contract with Fleetyards is in [docs/game-sync.md](docs/game-sync.md); the
Fleetyards side is [fleetyards/fleetyards#6631](https://github.com/fleetyards/fleetyards/issues/6631).

## Vitals HUD (preview)

Tray → **Vitals HUD** shows a small panel over the game with your health,
oxygen (when it matters), food and water, heart rate and body temperature, and
whether you are downed or dead, with a timer. While you sit in a ship it also
shows the hull and shields, and "Under fire" while it is being hit. The panel
only shows while Star Citizen is running. It sits in the bottom left corner of the screen
until you move it. It reads the same telemetry as the game sync and
needs no Fleetyards account. Clicks go through it to the game; tray → **Move
vitals HUD** unlocks it so you can drag it, and **Lock** puts it back.

The game has no event for being revived or hit: the HUD treats a clear rise in
health while downed as revived, and shows "Under fire" until 5 seconds after the
ship's hit light was last on.

## Start with Windows

Tray → **Start with Windows** (off by default) starts the overlay in the tray when
you sign in. Starting it again while it runs opens the running one.

## Squads (preview)

The squad button in the top bar creates a squad or joins one by its 6-character
code, and shows the members' live status: condition, health, ship, hull, shields
and "Under fire". The vitals HUD shows a card for each member who shares
their status, and a blue icon while you share yours. A squad joined on the website shows up too.

In a squad, the others see your own status by itself while you play. Switch it off in
the squad panel and it stays off for that squad, also after a restart. Where you are is
a separate switch, off until you turn it on. If you connected your account with
0.1.0, choose **Update permissions** in the sync panel once. For testing,
[scripts/mock-fleetyards](scripts/mock-fleetyards/README.md) stands in for Fleetyards.

## Install (beta, Windows)

Download `Fleetyards-Overlay-Setup.exe` from the
[latest release](https://github.com/fleetyards/fy-overlay/releases/latest). It installs
for your user only and needs no admin rights. The installer isn't signed yet,
so Windows may warn about an unknown publisher: **More info → Run anyway** starts
it. The `.sha256` file next to it lets you check the download. To remove the
overlay, use Windows' **Settings → Apps → Installed apps**.

From 0.3.0 on, the overlay updates itself. It looks for a new release when it
starts and every six hours, downloads it, and installs it once Star Citizen is
closed and the overlay is out of sight. To update right away, use the button at
the bottom of the overlay or the entry in the tray menu. Updates that aren't
signed with the project's key are refused.

Report bugs in the [issues](https://github.com/fleetyards/fy-overlay/issues).

## Development

Requirements: Node 20+, Rust (stable), and the MSVC build tools on Windows.

```
npm install
dev.bat          # vcvars + `tauri dev`
```

`FY_OVERLAY_DATA` overrides the data source: an https base URL, or a local folder in the export layout. The format is in [issue #1](https://github.com/fleetyards/fy-overlay/issues/1).

### Releasing

[release-please](https://github.com/googleapis/release-please) keeps a release pull
request open with the next version and the changelog. Merging it creates the
release, and the Release workflow builds the installer and attaches it. Until
that is done, the previous release stays the latest one.

The workflow signs the installer with the repository secret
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

- **Without an account:** it downloads the item and ship data and the pictures
  from Fleetyards, and looks for new versions on GitHub, which it downloads and
  installs by itself. As with any download, these servers see your IP address.
- **With a connected Fleetyards account:** your flights: the ship, your role on
  board, the times, the places you started, jumped to and left the ship, the game version and
  whether it was LIVE or PTU. This starts once you connect, and you can switch it
  off in the sync panel. Your aUEC balance and your tracked contract are only sent if you switch
  them on. A ship is only added to your hangar when you click the button.
- **While you play in a squad:** your condition, health, oxygen,
  heart rate and ship (with hull, shields and whether it is under fire) to the squad's members, through Fleetyards. You can
  switch that off in the squad panel. Where you are is only sent if you switch it on.

Your in-game name is never sent. The login and a pasted telemetry passphrase are kept in the
Windows Credential Manager, and the passphrase only goes to the game on your computer. Telemetry
recordings stay on your computer. **Disconnect** in the sync panel ends the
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
