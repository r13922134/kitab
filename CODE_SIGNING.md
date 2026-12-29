# Code signing policy

**Status:** Kitab's downloads on GitHub are not code-signed yet. We are applying to SignPath Foundation. This policy applies to the Windows downloads from the first signed release on; its release notes will say so. The Microsoft Store build is signed by Microsoft and isn't covered here.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

## What gets signed

Only Windows files built from this repository's source by its GitHub Actions [release workflow](.github/workflows/release.yml), from a version tag. Nothing built on a personal computer is signed. Each release also lists the SHA-256 checksum of every file.

## Team roles

- **Authors** (may change the source without additional review): [TriptoAfsin](https://github.com/TriptoAfsin)
- **Reviewers** (review every change proposed by anyone else, build scripts and workflows included): [TriptoAfsin](https://github.com/TriptoAfsin)
- **Approvers** (approve each signing request by hand): [TriptoAfsin](https://github.com/TriptoAfsin)

Everyone with a role must use multi-factor authentication on GitHub and SignPath.

## Privacy

See the [privacy policy](PRIVACY.md). Kitab has no account, analytics or telemetry. It checks for updates by default, which can be turned off in Settings › About; the policy lists this and every other connection it can make.

## Uninstalling

Installed with Setup: Windows Settings › Apps › Installed apps › Kitab Reader › Uninstall. Portable: delete the folder.

## Reporting a problem

If a signed Kitab file looks wrong or harmful, [open an issue](https://github.com/t21dev/kitab/issues) or write to SignPath at support@signpath.io.
