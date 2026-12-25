# Google Play

How the Android build reaches Google Play: the `ship_play` job, the one-time setup that turns it on, and the Console forms no file in the repo can check.
Building and signing the AAB is [Android platform integration → Release](android-platform.md#release); this page starts where the signed bundle leaves `build_android`.

## How `ship_play` publishes

`ship_play` downloads the `outl-android-aab` artifact and publishes it through the Play Developer API.
It authenticates with Workload Identity Federation (WIF): the job trades its GitHub OIDC token for a short-lived Google one, so no service account key is stored anywhere.
It is skipped on a dry run and while `PLAY_WIF_PROVIDER` is unset, and no other job waits for it.

| Build | Play track | Release status |
|---|---|---|
| Nightly or manual beta | `PLAY_BETA_TRACK`, default `internal` (internal testing) | `PLAY_RELEASE_STATUS` |
| `v*` GA tag | `PLAY_GA_TRACK`, default `alpha` (closed testing) | `PLAY_RELEASE_STATUS` |
| `v*` GA tag with `PLAY_GA_TRACK=production` | `production` | always `draft` |

**Promotion to production is always a human click in the Play Console.**
`PLAY_BETA_TRACK` accepts `internal`, `alpha` or `beta`, and `production` is refused because a nightly build must never reach production users.
The release notes are the `feat`, `fix` and `perf` commit subjects since the previous tag, cut to Play's 500 characters.

| Repository variable | Holds | Unset |
|---|---|---|
| `PLAY_WIF_PROVIDER` | the WIF provider's full resource name | `ship_play` is skipped |
| `PLAY_SERVICE_ACCOUNT` | email of the service account the job impersonates | required together with the provider |
| `PLAY_GA_TRACK` | the track a `v*` tag goes to | `alpha` |
| `PLAY_BETA_TRACK` | the testing track a nightly or manual beta goes to | `internal` |
| `PLAY_RELEASE_STATUS` | `draft` or `completed` | `draft` |

These are **repository** variables, not `release` environment ones: a job's `if` only sees repository-level `vars`.

**Every release is meant to reach open testing.**
Open testing stays locked in the Console until the app has production access, so for now `PLAY_BETA_TRACK=alpha` and the public beta is the closed track whose testers are the open Google Group `outl-beta@googlegroups.com`.
Anyone joins the group, then opts in at `https://play.google.com/apps/testing/app.outl.mobile_app`, which is the link outl.app shows.
When the Console grants production access, set `PLAY_BETA_TRACK=beta` and `PLAY_GA_TRACK=beta`.
The opt-in link does not change, and the group can stay as the closed track's tester list.

`PLAY_RELEASE_STATUS` defaults to `draft` because, until the app is published, the API refuses anything else with `Only releases with status draft may be created on draft app`.
A draft reaches no tester until somebody rolls it out in the Console.
Set the variable to `completed` once the app has had its first release rolled out by hand and Play no longer lists it as a draft.

**The Play app signing key is our keystore.**
Android only installs an update over an app signed with the same certificate.
With one key on both sides, a user can move from the GitHub APK to Play without uninstalling, and uninstalling deletes the notes stored on the phone.
The same keystore is also the upload key, so a leaked CI secret exposes the app signing key itself, not a replaceable upload key.

**`versionCode` must keep climbing.**
Play refuses a `versionCode` it has already seen, and one lower than what a track already serves.
It is `github.run_number` (above), so renaming or recreating `release.yml` breaks Play uploads too.
Re-running `ship_play` for a bundle Play already holds skips the upload and finishes the track update.

**A commit never cancels a review.**
`edits.commit` defaults to cancelling whatever Google is reviewing and resubmitting it, and with a beta on every push a stable release could restart its review every day.
The script commits with `changesInReviewBehavior=ERROR_IF_IN_REVIEW` instead.
While a review is in progress a beta is not committed (a warning, the job stays green, the next push carries it) and a GA tag fails, to be re-run once the review is decided.

## Setting up Google Play

Done once, in this order.
The variables come last on purpose: `ship_play` stays off until everything before them exists.

**1. Create the Google Cloud side.**
No project role is granted to the service account.
The pool and provider names (`github`, `outl`) are free choices.

```sh
PROJECT_ID=...   # your Google Cloud project
PROJECT_NUMBER=$(gcloud projects describe "$PROJECT_ID" --format='value(projectNumber)')

gcloud services enable androidpublisher.googleapis.com iam.googleapis.com \
  iamcredentials.googleapis.com sts.googleapis.com cloudresourcemanager.googleapis.com \
  --project="$PROJECT_ID"

gcloud iam service-accounts create outl-play-publisher --project="$PROJECT_ID" \
  --display-name="outl Play publisher"

gcloud iam workload-identity-pools create github --project="$PROJECT_ID" \
  --location=global --display-name="GitHub Actions"

gcloud iam workload-identity-pools providers create-oidc outl \
  --project="$PROJECT_ID" --location=global --workload-identity-pool=github \
  --issuer-uri="https://token.actions.githubusercontent.com" \
  --attribute-mapping="google.subject=assertion.sub,attribute.repository=assertion.repository,attribute.environment=assertion.environment" \
  --attribute-condition="assertion.repository == 'outlmd/outl' && assertion.environment == 'release'"

gcloud iam service-accounts add-iam-policy-binding \
  "outl-play-publisher@${PROJECT_ID}.iam.gserviceaccount.com" --project="$PROJECT_ID" \
  --role=roles/iam.workloadIdentityUser \
  --member="principal://iam.googleapis.com/projects/${PROJECT_NUMBER}/locations/global/workloadIdentityPools/github/subject/repo:outlmd@291934374/outl@1248334245:environment:release"
```

The subject carries the owner and repository ids because this repository uses GitHub's immutable OIDC subjects.
The plain `repo:outlmd/outl:environment:release` form does not match, and the job fails at impersonation.
Check the current prefix with `gh api repos/outlmd/outl/actions/oidc/customization/sub`.

**2. Create the app in the Play Console and invite the service account.**
The package name is `app.outl.mobile_app`, with an underscore.
Under *Users and permissions*, invite `outl-play-publisher@PROJECT_ID.iam.gserviceaccount.com` with app-level access to that app only: *View app information (read-only)* and *Release apps to testing tracks*.
Grant **no production permission**.
Setting `PLAY_GA_TRACK=production` later would need it, which is a decision to take then.

**3. Get the first AAB from a dry run on `main`.**
It has to be `main`, because any other branch signs with a throwaway key and produces no AAB.

```sh
gh workflow run release.yml --ref main -f dry_run=true
gh run download RUN_ID -n outl-android-aab   # once build_android is green
```

**4. Replace the app signing key with ours, before any release is rolled out.**
Otherwise Google generates its own key, and a Play install cannot update the GitHub APK or the other way round.
Start the first internal testing release, open *App signing*, choose *Change app signing key*, then the option to export and upload a key from a Java keystore.
Download `pepk.jar` and the encryption public key from that dialog, and run **the command the dialog shows** against `outl-android.p12` (alias `outl`).
It has this shape:

```sh
java -jar pepk.jar --keystore=outl-android.p12 --alias=outl --output=pepk-out.zip \
  --include-cert --rsa-aes-encryption --encryption-key-path=encryption_public_key.pem
```

If it stops at `NoSuchAlgorithmException: Cannot find any provider supporting RSA/NONE/OAEPWithSHA1AndMGF1Padding`, switching JDKs does not help.
No stock JDK (17 and 21 tried) implements RSA in `NONE` mode, and the Bouncy Castle bundled inside `pepk.jar` (1.64.5) does not either.
Put a current `bcprov-jdk18on` jar **before** `pepk.jar` on the classpath and register it as a provider:

```sh
echo 'security.provider.14=org.bouncycastle.jce.provider.BouncyCastleProvider' > bc.security
java -Djava.security.properties=bc.security -cp bcprov-jdk18on-1.80.jar:pepk.jar \
  com.google.wireless.android.vending.developer.signing.tools.extern.export.ExportEncryptedPrivateKeyTool \
  --keystore=outl-android.p12 --alias=outl --output=pepk-out.zip \
  --include-cert --rsa-aes-encryption --encryption-key-path=encryption_public_key.pem
```

The order matters: with `pepk.jar` first, its old copy wins and the error comes back unchanged.
Before uploading, `unzip -p pepk-out.zip certificate.pem | openssl x509 -noout -fingerprint -sha256` should print `ANDROID_SIGNING_CERT_SHA256`.

Upload the zip, then check that the **app signing** certificate SHA-256 the Console shows equals `ANDROID_SIGNING_CERT_SHA256`.
Do not continue if it does not.

**5. Upload that AAB by hand to internal testing.**
Attach `outl-android.aab` (and `mapping.txt`) to the release from step 4 and roll it out.
Fill in [Data Safety](#play-console-data-safety) when the Console asks.

**6. Turn `ship_play` on.**

```sh
gcloud iam workload-identity-pools providers describe outl --project="$PROJECT_ID" \
  --location=global --workload-identity-pool=github --format='value(name)'
gh variable set PLAY_WIF_PROVIDER --body 'projects/PROJECT_NUMBER/locations/global/workloadIdentityPools/github/providers/outl'
gh variable set PLAY_SERVICE_ACCOUNT --body 'outl-play-publisher@PROJECT_ID.iam.gserviceaccount.com'
```

The next release run ships.
If the API rejects the track name `internal` on that first run, note that Google's current tracks page also calls the internal testing track `qa`.

The Android TV (`leanback`) feature and launcher category were removed from the manifest, because outl is not a TV app and should not be offered as one.

## Play Console: Data Safety

The Data Safety form is a Play Console answer, not a file in the repo, so nothing fails if it drifts from the app.
Before the first Play submission, and again whenever what the app sends changes, fill it in to match [`privacy.md`](privacy.md) → Crash reports:

| Question | Answer |
|---|---|
| Does the app collect or share user data? | Collects, does not share |
| Data type | App info and performance → **Crash logs** |
| Shared with third parties | **No** (Sentry processes the report for us, and a service provider acting on our behalf is not "sharing" under Play's definition) |
| Linked to the user | **No**: no account, no device id, no persistent identifier |
| Collection is optional | **Yes**: the user can turn it off in Settings, Privacy |
| Purpose | App functionality |
| Data encrypted in transit | Yes |
| Way for users to request deletion | Not applicable, nothing is linked to a user; say so in the form |

Crash reporting covers Rust panics only, not Kotlin exceptions ([RFC 0377](rfcs/0377-crash-reporting.md)), so the form must not claim broader coverage than the app has.
