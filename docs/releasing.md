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
   Move the `Unreleased` part of `CHANGELOG.md` under the new version: the draft
   shows it under "What is new", and there is no draft without it.
   Update the "What's new" lines of the Android app in both languages
   (`whats_new` and `whats_new_for` in `values/strings.xml`, the first also in
   `values-in/strings.xml`). The old lines do not go away:
   they move to the "All versions" list with the date of their release (a
   `version_x_y_z` array and a `version_x_y_z_date` string in both files, and a
   row at the top of `OLDER` in `WhatsNew.kt`). Merge that into `main` the usual way.
2. **Actions > macos > Run workflow**, on `main`, and wait until it is green. The Mac
   tests run only this way: GitHub often has no Mac to give, so they are not started
   by a push. A run that stays in the queue or is cancelled tested nothing: start it again.
3. **Actions > release > Run workflow**, on `main`. The inputs:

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

4. Approve the environment when GitHub asks.
5. Open **Releases**. The draft has: the CLI archives (each with its third-party
   licences), the signed APK, the licences of the app, `SHA256SUMS`, and generated
   notes that name every merged pull request and who made it, with a section for
   first-time contributors.
6. Read it. Download the APK, check `sha256sum -c SHA256SUMS`, install it once on a
   phone. Then **Publish release**: that is the moment the tag `vX.Y.Z` is made, on
   the commit the workflow ran on.

The website offers the newest published release, so its APK button stays on the
old version until then. Publishing starts the **pages** workflow, which moves it.

Installed apps of the GitHub build check for the new release once a day (if the
person agreed). They only say that it is out. Update opens the
APK of the release in the browser, and the person installs it there. The app
installs nothing. The version must be a plain `vMAJOR.MINOR.PATCH`;
drafts and pre-releases are ignored.

## crates.io

When a release `vX.Y.Z` is published, the **crates** workflow publishes
`srsendd-proto`, `srsendd-core` and `srsendd` to crates.io, in that order. It
never runs for a pre-release. It stops when the tag and the version in
`Cargo.toml` differ, and it skips a crate whose version is already there. A
first job builds them in a dry run and cannot publish; only the second job,
in the environment, gets the token.

No token is stored: crates.io trusts the workflow `crates.yml` in the
environment `crates-io` (Trusted Publishing) and gives it a token for 30
minutes. Each of the three crates has this set under **Settings > Trusted
Publishing** on crates.io.

## Nightly builds

The **nightly** workflow runs after every push to `develop` that changes the
programs (`crates/`, `apps/android/`, the Cargo files or the workflow itself).
It builds Linux x86_64 and arm64, Windows, the Termux command line and the
Android app, and keeps one pre-release: tag `nightly`, title "srsendd Nightly".
Each run replaces the files and moves the tag to the commit it built. It is
never the latest release, so the normal `install.sh`, the website and the
normal app do not see it. Nobody makes this tag or release by hand.

- The version is `<workspace version>-nightly.<run number>+<short commit>`.
  `srsendd --version`, the full screen and the app show it. The Android
  versionCode is the run number of the workflow.
- The files have fixed names: the archives as in a release,
  `srsendd-nightly-android.apk`, `SHA256SUMS`, `nightly.json` (the versionCode
  and versionName of the APK, and the commit) and the licences.
- It has its own `install.sh` and `install.ps1`, made from the normal ones by
  `tests/install/nightly.sh`. They install `srsendd-nightly` beside `srsendd`.
- The nightly app is another application, `id.sentrixgroup.srsendd.nightly`,
  named "srsendd Nightly", with a purple icon background. It installs beside the
  normal app. It looks for a newer build only in the `nightly` release, which
  has to be marked as a pre-release, and takes the versionCode from
  `nightly.json`, which has to be the file `SHA256SUMS` names. The normal app
  never looks at a nightly build, and the nightly app never at a release.
- It is signed with its own key, not the release key. The key is in the
  environment `nightly` (only the branch `develop`, no reviewer) as the secrets
  `NIGHTLY_KEYSTORE` (base64 of the keystore) and `NIGHTLY_KEYSTORE_PASSWORD`
  (store and key), alias `srsendd-nightly`. Only the APK job uses that
  environment. It stops when the certificate of the APK is not
  `NIGHTLY_CERT_SHA256` in `nightly.yml`, and removes the key file at the end.
- Only the publish job may write to the repository. If the token may not move
  the tag (GitHub refuses that when workflow files differ between the two
  commits), the tag stays where it is and the release text names the commit
  the files are from.

## If the key is lost or stolen

- **Lost**: the app can no longer be updated in place. Publish a new app under a
  new key, tell people to install it beside the old one and remove the old one.
  This is why step 2 matters.
- **Stolen**: say so publicly at once, remove the secrets from the environment,
  publish a new app as above. Everyone who installed the old one must reinstall.

## What the CI checks without the real key

`android-update` makes its own throwaway keys, builds two versions of the normal
app and two nightly builds, and on an emulator checks that: a check says that
the newer version is out and downloads nothing, Update opens the APK of that
version, and the installed version stays. The nightly build also refuses a
nightly release that is not a pre-release. Every APK that `release-apk.sh`
builds is refused when it asks for a permission to install packages.
