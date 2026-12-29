# Security Policy

## Reporting a vulnerability

Please don't open a public issue or post about it on Discord.

Report it privately through
[GitHub's vulnerability form](https://github.com/fleetyards/fy-overlay/security/advisories/new).
If you can't use GitHub, write to info@fleetyards.net.

Tell me what is affected, how to reproduce it, and what an attacker could do with it.

## What to expect

Fleetyards is a one-person project. I aim to answer within a week and will keep you
posted until the issue is fixed. Please give me the chance to ship a fix before you
publish anything. I'm happy to credit you in the advisory. There is no bug bounty.

## Supported versions

Only the latest release gets fixes. The overlay updates itself; the `.deb` and `.rpm` packages update through the package repository.

## Scope

In scope:

- The Fleetyards login and the stored credentials, including the telemetry passphrase
- The updater, the release files and the package repositories
- Code execution through downloaded data, game logs or telemetry
- Data leaving the computer that the [privacy section](../README.md#privacy) doesn't list, or that you switched off

Out of scope:

- The Fleetyards website and API: report those in
  [fleetyards](https://github.com/fleetyards/fleetyards/security/policy)
- Star Citizen itself, including its telemetry service
- The Windows warning about an unknown publisher: the installer isn't signed with a certificate yet
- Attacks that need control over your user account on the computer
- Denial of service, load testing, spam and social engineering
- Scanner output and missing best practices without a demonstrated impact

## Testing

Only use accounts and data that belong to you. If you come across someone else's data,
stop there, don't keep a copy, and include it in your report.
