# Releasing

A release is made in three moves: a person starts the **release** workflow, a
person approves its signing step, and a person reads the draft it makes and
publishes it. Nothing here makes a tag or a public release by itself. Nothing
here puts a key in the repository.

## One time: the signing key (about 10 minutes)

The Android app is signed with a key that only its owner has. Whoever has it can
publish updates that every installed app accepts, and losing it means no update
can ever be installed over the old app again. So it is made on your own computer,
backed up, and given to GitHub only as encrypted secrets of a protected
environment. Nobody else, and no tool, ever needs to see the file.

1. Make the key. You choose one password and keep it in your password manager. A keystore
   made by `keytool` today is of type PKCS12 (whatever the file is called), which has one
   password for the store and the key: `keytool` asks for it twice and never asks for a
   key password, and if you pass a different `-keypass` it warns "Different store and key
   passwords not supported for PKCS12 KeyStores" and ignores it.

   ```
   keytool -genkeypair -v -keystore srsendd-release.jks -alias srsendd \
     -keyalg RSA -keysize 4096 -validity 10000
   ```

2. Back it up now: copy `srsendd-release.jks` to two places that are not this
   computer (an encrypted drive, a password manager's file storage).
3. Write down the certificate fingerprint. It is not secret.

   ```
   keytool -list -v -keystore srsendd-release.jks -alias srsendd | grep 'SHA256:'
   ```

4. Make the environment. On GitHub: **Settings > Environments > New environment**,
   name it `release`. Tick **Required reviewers** and add yourself (and anyone who
   may approve a release). Under **Deployment branches and tags** allow only
   `main` and `develop`.
5. In that environment add four **secrets** (Add environment secret):

   | Name | Value |
   |---|---|
   | `SRSENDD_KEYSTORE` | the file as one line of text: `base64 -w0 srsendd-release.jks` (on macOS `base64 -i srsendd-release.jks`) |
   | `SRSENDD_KEYSTORE_PASSWORD` | the password |
   | `SRSENDD_KEY_ALIAS` | `srsendd` |
   | `SRSENDD_KEY_PASSWORD` | the same password again (the workflow asks for it as a separate secret) |

6. Add one **variable** (not a secret), in the repository or the environment:
   `SRSENDD_CERT_SHA256` = the fingerprint from step 3, as printed (with colons).
   The workflow compares it with the APK's certificate ignoring colons, spaces and
   capitals (`apksigner` prints it without colons, in small letters), and it has to be 64
   hex digits. The workflow stops if the APK it signed has another certificate. Without it the
   workflow only warns.
7. Delete the base64 text from anywhere you pasted it. Keep the `.jks` only in the
   backups.

## Every release

1. Set the version once, in `[workspace.package]` of the root `Cargo.toml` (and
   `fuzz/Cargo.toml`). The Android versionName and versionCode follow from it:
   `python3 apps/android/scripts/version.py check` says whether everything agrees.
   Move the `Unreleased` part of `CHANGELOG.md` under the new version. Merge that
   into `main` the usual way.
2. **Actions > release > Run workflow**, on `main`. The inputs:

   - `macos`: build for macOS. If GitHub has no macOS runner for you (the job sits
     in the queue), cancel the run and start it again with this off. The draft then
     says in its first lines that macOS was left out on purpose.
   - `android`: build and sign the APK. The run stops at the `android` job until a
     reviewer approves the `release` environment.
   - `attest`: sign build attestations (a public record of where each file came from).
   - `draft`: make the draft release (with `install.sh` and `install.ps1`, which are downloaded from the release).
   - `allow_missing`: make the draft even when an expected file is missing. By
     default nothing is made then, because a release with a file silently absent is
     worse than none. The draft lists what is missing.

3. Approve the environment when GitHub asks.
4. Open **Releases**. The draft has: the CLI archives (each with its third-party
   licences), the signed APK, the licences of the app, `SHA256SUMS`, and generated
   notes that name every merged pull request and who made it, with a section for
   first-time contributors.
5. Read it. Download the APK, check `sha256sum -c SHA256SUMS`, install it once on a
   phone. Then **Publish release**: that is the moment the tag `vX.Y.Z` is made, on
   the commit the workflow ran on.

Installed apps of the GitHub build check for the new release once a day (if the
person agreed), download it on Wi-Fi, verify the hash from `SHA256SUMS` and that
the package, the signing key and the version are what they must be, and install it
when no transfer is running. The version must be a plain `vMAJOR.MINOR.PATCH`;
drafts and pre-releases are ignored.

## If the key is lost or stolen

- **Lost**: the app can no longer be updated in place. Publish a new app under a
  new key, tell people to install it beside the old one and remove the old one.
  This is why step 2 matters.
- **Stolen**: say so publicly at once, remove the secrets from the environment,
  publish a new app as above. Everyone who installed the old one must reinstall.

## What the CI checks without the real key

`android-update` makes its own throwaway keys, builds three versions, and on an
emulator checks that: a newer build with the same key is installed without anyone
touching the screen; a newer build with another key, another package, and an
older build are all refused and the installed version stays.
