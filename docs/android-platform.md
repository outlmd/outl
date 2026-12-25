# Android platform integration

What the Android build needs that no other client does, and what it deliberately does not promise.

The user guide to the app is [mobile.md](mobile.md), and setting up the widget, quick settings tile and share target is [mobile-capture.md](mobile-capture.md#android).
What to do when the native library does not load, from the user's side, is [mobile-troubleshooting.md](mobile-troubleshooting.md#android-only).
The user-facing background-sync behaviour is [sync.md → Background sync on Android](sync.md#background-sync-on-android); the iOS counterpart of this document is [ios-platform.md](ios-platform.md).

---

## Building: set `JAVA_HOME`, or Tauri picks a JDK Gradle cannot run on

`cargo tauri android dev` prints this on its first line when `JAVA_HOME` is unset:

```text
Info Using Android Studio's default Java installation: /Applications/Android Studio.app/Contents/jbr/Contents/Home
```

That bundled runtime is **OpenJDK 25**, and the Gradle wrapper this project pins (8.14.3) does not support it.
The build dies before it compiles anything, during settings evaluation, with a message that names neither Java nor the JDK it chose:

```text
Settings file '.../gen/android/settings.gradle' line: 3
> BUG! exception in phase 'semantic analysis' in source unit '_BuildScript_' Unsupported class file major version 69
```

Major version 69 **is** Java 25. That is the only place the cause appears.

Point `JAVA_HOME` at a JDK Gradle 8.14 supports (17 through 24) and it builds:

```sh
JAVA_HOME=/Library/Java/JavaVirtualMachines/graalvm-21.jdk/Contents/Home cargo tauri android dev
```

Two things worth keeping in mind:

- **`java` on `PATH` is not what decides this.** The Tauri CLI reaches for Android Studio's bundled runtime on its own when `JAVA_HOME` is empty, so a shell whose `java -version` says 21 still gets 25.
- **Android Studio has the same problem, from the other side.** It runs Gradle under that JBR by default, so its own builds hit the ceiling too. Settings → Build, Execution, Deployment → Build Tools → Gradle → Gradle JDK is where to point it at the same JDK, which also keeps one build cache instead of two.

The durable fix is raising the Gradle wrapper to a release that supports the JDK people actually have, which also means moving the Android Gradle Plugin. That is release plumbing and belongs with the rest of it, not in a developer's shell profile.

## Where the Android-specific code lives

Fourteen files, none of which holds business logic — the same rule as every other client.

| Piece | Path | Job |
|---|---|---|
| JNI bootstrap | `crates/outl-mobile/src-tauri/src/android_jni.rs` | Prime the JVM globals iroh's TLS + DNS need |
| Capture JNI | `crates/outl-mobile/src-tauri/src/capture_jni.rs` | Write one capture through `outl_actions::capture` |
| Capture plumbing | `gen/android/…/OutlCapture.kt` | Inbox folder, the env var, the webview nudge |
| Share target | `gen/android/…/OutlShareActivity.kt` | `ACTION_SEND` → one capture, a toast, finish |
| Widget | `gen/android/…/OutlCaptureWidget.kt` | One tap opens `outl://capture` |
| Quick settings tile | `gen/android/…/OutlCaptureTile.kt` | Same, from the pull-down |
| Background sync (Rust) | `crates/outl-mobile/src-tauri/src/bg_sync.rs` | Three JNI entry points over a shared, platform-agnostic core |
| Activity | `gen/android/app/src/main/java/app/outl/mobile_app/MainActivity.kt` | Checks the native library loaded, then calls `NativeSetup.install` + `OutlBackgroundSync.install` before Tauri boots |
| Library probe | `gen/android/…/OutlNativeLibrary.kt` | The one "did `liboutl_mobile_lib.so` load?" answer, logged with ABI and page size |
| Load error screen | `gen/android/…/NativeLoadErrorActivity.kt` | Plain activity shown instead of a crash when the library will not load |
| Native binding | `gen/android/…/NativeSync.kt` | `external fun` declarations matching the JNI symbols |
| Scheduler | `gen/android/…/OutlBackgroundSync.kt` | Lifecycle observer + the two WorkManager schedules |
| Worker | `gen/android/…/SyncWorker.kt` | Drives one forced pass, then finishes |
| Multicast lock | `gen/android/…/OutlMulticast.kt` | Lifts the Wi-Fi multicast filter so mDNS peer discovery can hear an answer |

Everything under `gen/android/app/build/` is **build output** — never edit it.

---

## Font scale

`OutlTextScale.kt` reports `applyDimension(SP, 17) / applyDimension(DIP, 17)`, which already carries Android 14's non-linear curve.
`MainActivity` pins `webView.settings.textZoom = 100`, because the WebView otherwise scales text by the font scale itself and the page would grow twice.
`fontScale` is in the manifest's `configChanges`, so a size change reaches `onConfigurationChanged` and is pushed to the page instead of recreating the activity.
Verify at font scale 2.0.

## JNI bootstrap (why the app used to `SIGABRT` on launch)

iroh's relay client verifies certificates through `rustls-platform-verifier`, which calls into the JVM (the Android KeyStore) and reads a process-wide handle that nothing else primes.
So the first QUIC connection panicked, the panic poisoned a `quinn` mutex, and the next task's `.unwrap()` on the `PoisonError` aborted the process: a `SIGABRT` on a `tokio-rt-worker` thread seconds after boot.

`MainActivity.onCreate` calls `NativeSetup.install(applicationContext)` **before** `super.onCreate` boots Tauri, priming that global once.
The `rustls-platform-verifier` Kotlin component is not on Maven ([rustls/rustls-platform-verifier#115](https://github.com/rustls/rustls-platform-verifier/issues/115)).
Its `.aar` is therefore vendored under `gen/android/app/libs/`, and must be re-copied whenever the crate version bumps.

### `ndk_context` belongs to `tao`, and seeding it here aborted every launch

The system-DNS reader (`iroh-dns` → `hickory` → `LinkProperties.getDnsServers()`) reads the JavaVM and Context out of `ndk_context`, and `android_jni.rs` used to seed that alongside the verifier.
It must not, and this is the sharper of the two "crashes on open" bugs on this page, because it had nothing to do with the device.

`ndk_context::initialize_android_context` is documented as "must be called **exactly once**" and enforces it with `assert!(previous.is_none())`.
`tao`'s `ndk_glue::onCreate` already calls it, inside the `APPLICATION_CONTEXT.get_or_init` that `Java_app_outl_mobile_1app_Rust_onCreate` runs — with the same `getApplicationContext()` we were passing.
That `OnceCell` is tao's, so it could not see our `INSTALLED` flag, and seeding first did not stop the second call.
It made the second call fail:

```
F libc  : Fatal signal 6 (SIGABRT), code -1 (SI_QUEUE) in tid … (outl.mobile_app)
F DEBUG :   #09 pc … (panic_cannot_unwind)
F DEBUG :   #10 pc … (Java_app_outl_mobile_1app_Rust_onCreate+96)
```

The assert panicked, the panic unwound into an `extern "C"` frame, and `panic_cannot_unwind` aborted.
Every Android device, every clean install, from the day `android_jni.rs` landed — reproduced on a 4 KB-page emulator, so the 16 KB fix below never had anything to do with it.
It stayed invisible because the 16 KB bug sat in front of it: a device that refused the `.so` never got far enough to hit this one.

So the split is: **the verifier is ours, `ndk_context` is tao's.**
tao seeds it from inside `super.onCreate`, well before the transport opens a connection, so the DNS reader still finds it.
`outl-mobile` must not name `ndk-context` in its own `Cargo.toml` — it stays in the graph transitively, for tao to write and `iroh-dns` to read.

The general shape, which is [root invariant 11](../CLAUDE.md#critical-invariants-never-violate) read backwards: before priming a global "early, to be safe", check whether somebody downstream already owns it.
A global that tolerates a second write costs nothing either way; one that asserts costs the whole app, and the assert fires in the **other** library's frame, where nothing points back at you.

---

## When the native library does not load

A device can refuse `liboutl_mobile_lib.so` outright: a 4 KB-aligned build on a 16 KB-page phone (v0.12.0-beta.226, see [below](#the-so-has-to-be-linked-for-16-kb-pages)), or an ABI the APK does not carry.
Before this was handled, that refusal surfaced inside Tauri's generated `Rust` object, whose static initializer calls `System.loadLibrary`.
A throwing static initializer reaches the caller as `ExceptionInInitializerError` at the first line that touches the class — `super.onCreate` in `MainActivity` — so the app closed on open with nothing on screen.

`OutlNativeLibrary` now owns the question.
It loads the library once, remembers the error, and logs one line under the `outl` tag with what a report needs: supported ABIs, the kernel page size (`Os.sysconf(_SC_PAGESIZE)`), API level, device and app version.

```bash
adb logcat -s outl
# E outl: native library liboutl_mobile_lib.so did not load: abis=[arm64-v8a] pageSize=16384 sdk=35 ...
```

Every Kotlin path that reaches Rust asks it first:

| Entry point | When the library did not load |
|---|---|
| `MainActivity` | Starts `NativeLoadErrorActivity` and finishes; `NativeSetup`, the capture env var and `OutlBackgroundSync` are never reached |
| `OutlShareActivity` (via `OutlCapture.save`) | "Nothing to save." toast, no write |
| `SyncWorker` | `Result.failure()` without touching `NativeSync` |

`NativeLoadErrorActivity` is a plain `AppCompatActivity`, not a `TauriActivity`, because wry and Tauri call into the library from every lifecycle hook.
It says the app could not load its native library on this device, shows the ABI and page size as selectable text, and links to the issue tracker.

**`MainActivity` still calls `super.onCreate`, and catches what it throws.**
Android requires the call, and the part it checks (`Activity.onCreate`) runs first in the chain; wry's `Rust.onCreate` comes after and is what throws.
The activity then finishes from `onCreate`, which sends it straight to `onDestroy` and skips `onStart`, `onResume`, `onPause` and `onStop` — every other hook where wry calls `Rust`.
`onDestroy` catches the same `LinkageError` for the same reason.
This depends on wry calling `super` before `Rust` in those two hooks, which is true of wry 0.57; re-read `WryActivity.kt` when bumping it.

---

## Capture from outside the app

Three entry points, the same shapes iOS has (RFC 0363): a **share target**
(`ACTION_SEND`, `text/plain`), a **home screen widget**, and a **quick
settings tile** — the closest Android has to iOS's Lock Screen widget.

The widget and the tile write nothing. They open `outl://capture` and the
app's capture sheet does the work, which is why RFC 0363 ships that shape
first. On Android that needs the `outl` scheme registered on
`MainActivity` in `AndroidManifest.xml`; without the intent filter both
open nothing at all, which is why it landed with them.

### Android owns the format in Rust, iOS owns it in Swift

The one deliberate difference from iOS, and the reason is the platform,
not taste.

An iOS widget and share extension are separate processes with their own
sandbox and a memory ceiling far below what loading this library needs, so
a small Swift writer (`OutlKit/Capture/CaptureInbox.swift`) owns the
inbox file format there.

Android has no extension model. The share target is an ordinary activity
in **this** app's process, with `liboutl_mobile_lib.so` already loaded.
So it writes through `Java_app_outl_mobile_1app_OutlCapture_write`, and
`outl_actions::capture::write_capture` + `shared_line` stay the owners of
the file format and of "a share becomes one line". Kotlin holds the
folder and the user-facing strings; nothing else.

That also means the Android path is covered by `cargo test`, where the
Swift one needs `swift test` and the Kotlin side needs an APK build.

### No "a capture arrived" notification, and that is not an omission

iOS posts a Darwin notification after an extension's write, because an
iOS extension can write **while the app is on screen** — a share sheet
hosted over outl itself, a widget tap on the Lock Screen.

Android has no such case. A share sheet belongs to the app the user is
*in*, so outl is never foreground when the share target writes, and a
widget or tile tap opens the app rather than writing. Coming back is
therefore the only moment a capture can be new, which is why
`MainActivity.onResume` nudges the webview
(`OutlCapture.notifyWebView`) instead.

The webview's own `visibilitychange` usually fires on resume too, and the
drain is idempotent — the block id is the capture's ULID — so the two
together cost one no-op call and remove the dependency on which one the
platform actually delivers.

### Where a capture waits

`filesDir/captures`, exported to Rust as `OUTL_CAPTURE_INBOX` from
`MainActivity.onCreate` **before** `super.onCreate` boots Tauri — the
same ordering `NativeSetup.install` needs, so the variable is set before
the first `drain_capture_inbox` asks.

Not the workspace's own `.outl/captures`: the workspace root is
user-picked and a share target has not opened it. `filesDir` is the
Android equivalent of the iOS App Group container — device-local,
reachable without resolving anything.

## Background sync (Android)

Android does not suspend a backgrounded app's sockets the way iOS does, so the failure looks different but lands in the same place.

Once the app has no visible component its process becomes **cached**, and a cached process is **frozen** by the kernel cgroup freezer.
The freezer shipped in API 30, is on by default from API 31 where the kernel supports it, and on API 34+ the default debounce is ~10 seconds after the process is cached — a `DeviceConfig` value OEMs tune, not a contract.
A frozen process runs no timers and drains no socket buffer, so an iroh delta sync in flight simply stops.
The peer never sees the close-code-0 that confirms durable ingest, logs `peer did not confirm durable ingest (closed: timed out)`, and re-pushes on its next tick.
That is *safe* — no data is lost — but it is **visible**: the desktop Sync panel shows a red row every time the user pockets their phone.

> AOSP documents that a fully frozen app has its active **TCP** sockets terminated.
> It says nothing about UDP, and iroh is QUIC over UDP.
> The observable behaviour is the stall described above; do not write down a guarantee about QUIC under the freezer that no source supports.

### Two mechanisms, not iOS's three

**1. The handover — finishing the pass already running.**
On `ProcessLifecycleOwner`'s `ON_STOP`, `OutlBackgroundSync` enqueues an **expedited** `OneTimeWorkRequest`.
A job that is *running* holds the process above the cached state, and only cached processes are frozen — that is the entire mechanism.
On API 31+ WorkManager maps expedited work to a JobScheduler expedited job, guaranteed at least a minute of runtime, comfortably more than the ~20s ceiling the Rust side applies.

**2. The deferred catch-up.**
A 15-minute `PeriodicWorkRequest` (the platform floor) constrained on connectivity.
This is one schedule where iOS has two, because WorkManager has no `BGAppRefreshTask` / `BGProcessingTask` split.
Its periodic work already *is* the "whenever the scheduler feels like it, honouring Doze and App Standby" window that both iOS task types approximate.
A second identical schedule would only double the quota spend.

Both are gated on `NativeSync.peerCount() > 0`, exactly like iOS: an unpaired install must never wake for nothing.
Losing the last paired device cancels the periodic schedule on the next backgrounding rather than leaving it armed forever — periodic work survives process death and reboot, so "stop scheduling" has to be an explicit cancel.

Nothing is enqueued at launch.
At `MainActivity.onCreate` the workspace has not opened yet, so the peer count still reads 0 and the gate would refuse anyway.
Everything arms on the first backgrounding instead.
That also covers "the user paired their first device with the app open", with no Rust→Kotlin signal needed.

### Why `ProcessLifecycleOwner`, not `Activity.onStop`

"Did outl go to the background?" is an app-level question, and `ProcessLifecycleOwner`'s 700 ms debounce is precisely what keeps a configuration change — which destroys and recreates the Activity — from being reported as one.
An `onStop`-based hook would fire a sync pass every time the user rotated the phone.
`install()` is idempotent (an `AtomicBoolean`, mirroring `INSTALLED` in `android_jni.rs`) because `onCreate` runs again after an activity recreation, and a second observer would double every flush.

### What the handover does NOT guarantee

This is the honest analogue of iOS's `beginBackgroundTask` assertion, not an equivalent of it.

- **It is not immediate.**
  `beginBackgroundTask` takes effect on the calling line.
  This is a request that goes through Room and the scheduler first.
  Between `ON_STOP` (itself 700 ms after the last Activity stopped) and the job actually starting, the process can already have been cached and frozen.
  When that happens the in-flight pass is not *finished*, it is **restarted** once the job unfreezes the process — and the peer still logged one timed-out exchange.
  This shrinks the window; it does not close it.
- **Expedited quota is finite.**
  Roughly 30 minutes per rolling 24 h in the Active standby bucket, down to 5 minutes in Restricted.
  Past that, `OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST` downgrades the request to ordinary deferred work, which may not run for minutes or hours.
  Chosen over `DROP_WORK_REQUEST` because a late sync beats no sync.
- **Below API 31 it is not expedited at all.**
  WorkManager implements expedited work there via a foreground service, which would require a `getForegroundInfo()` override and put a user-visible notification on screen for a twenty-second sync.
  The freezer this exists to escape only arrived in API 30, so on older devices plain work is both sufficient and quieter, and `setExpedited` is simply not called.
- **A user force-stop, or an aggressive OEM task killer, drops it.**
  No WorkManager schedule survives those.

A **foreground service** was the other candidate and was rejected.
It needs `FOREGROUND_SERVICE_DATA_SYNC` on API 34+, a mandatory user-visible notification for what is a few seconds of work, and a 6-hour-per-24h runtime cap on API 35+.
Starting one from the background is itself restricted since API 31 (`ForegroundServiceStartNotAllowedException`).
Paying all of that for a handover is a bad trade.

### The one thing that is genuinely unlike iOS

When iOS grants a `BGProcessingTask` or `BGAppRefreshTask` it **launches the app**, so the Tauri setup hook runs and the transport is built (and then started, on request) while the handler waits for it.
See [ios-platform.md → A window that cold-launches the app](ios-platform.md#a-window-that-cold-launches-the-app).

WorkManager does not.
It starts the process and `Application.onCreate` (plus the `androidx.startup` content providers), but **no Activity** — so Tauri never boots, no `IrohSyncTransport` is ever created, and `bg_sync::register` is never called.
That is why the Android entry point is a **no-wait variant** of the pass iOS runs: iOS waits for the registration slot to leave Pending before it decides anything, and in a cold WorkManager process that would burn the whole cap on a registration that will never arrive.
A periodic run in a process that has since been killed therefore syncs nothing, and says so: `SyncWorker` logs `bg-sync: periodic pass did not settle (no transport here, not ready, timed out, or no peer reachable)` and returns `Result.success()`.
It does **not** retry — the retry would land in the same cold process, and a retry is never expedited, so it would spend quota to achieve nothing.

So the periodic schedule is a catch-up for a **frozen** app, not for a **killed** one.
On Android that is usually the case that matters, since a cached process routinely outlives the foreground session by hours.
It is still a real gap.
Closing it needs a headless transport bootstrap — open the workspace and start iroh without Tauri — which does not exist yet.

---

## The Rust ↔ Kotlin contract

`bg_sync.rs` and `capture_jni.rs` expose the JNI entry points; `NativeSync.kt` and `OutlCapture.kt` declare the matching `external fun`s.

| Kotlin | JNI symbol | Returns |
|---|---|---|
| `NativeSync.backgroundSync()` | `Java_app_outl_mobile_1app_NativeSync_backgroundSync` | `true` only when the pass ended `Synced` or `NothingPending`; `false` for every other outcome, including `Unreachable` and no transport in this process. The signature is unchanged: the outcome is not exposed to Kotlin |
| `NativeSync.peerCount()` | `Java_app_outl_mobile_1app_NativeSync_peerCount` | paired devices, read fresh from `peers.json` |
| `NativeSync.syncResumed()` | `Java_app_outl_mobile_1app_NativeSync_syncResumed` | nothing. Signals a registered transport that the app is back in the foreground, and does nothing without one |
| `OutlCapture.write(dir, text, url, source, ms)` | `Java_app_outl_mobile_1app_OutlCapture_write` | `false` = nothing saved (blank input or a failed write) |

`OutlBackgroundSync` calls `syncResumed()` from `ON_START`, only after an earlier `ON_STOP`, so the first launch never signals.
The call never blocks, asks for no transport start and records no window.

Every pass `backgroundSync()` drives is recorded with kind `android` in the same window log iOS writes, and Settings → Background sync lists it: [ios-platform.md → The window log](ios-platform.md#the-window-log).

Rules that keep this from crashing:

1. **Nothing throws and nothing panics across the boundary.**
   Each entry point goes through `EnvUnowned::with_env` (which wraps the body in `catch_unwind`) and resolves with `LogErrorAndDefault`, which logs instead of throwing — the same style as `android_jni.rs`.
   A thrown exception would fail the job; an unwind into the JVM would abort the process.
   Both degrade instead to `JNI_FALSE` / `0`, which every caller already reads as "no transport, nothing done".
2. **The Kotlin side wraps the *first* call anyway.**
   A `Worker` can be the first thing to touch the native library in a cold process, so `UnsatisfiedLinkError` and class-init failures surface there and nowhere else.
   `SyncWorker` catches them, logs, and returns `Result.failure()`; a missed sync must not become a crash report, but a defect that recurs on every run for this install must not read as success either.
   Failure never retries one-time work, the periodic schedule stays in place, and the breakage is visible in WorkManager's bookkeeping instead of only in logcat.
3. **There is no capped variant on Android, on purpose.**
   iOS has `outl_ios_bg_window_run(window, seconds)` because Swift must clamp its wait against `UIApplication.backgroundTimeRemaining`, whose budget is not contractual.
   Android exposes no equivalent number — a `Worker` learns it is out of time through `isStopped`, never as a countdown it could pass down — so a capped JNI symbol would have no honest argument to receive.
4. **`SyncWorker` is `public`, not `internal`.**
   WorkManager instantiates it reflectively from the persisted class name, and work-runtime's consumer ProGuard rule (`-keep public class * extends ListenableWorker`) only matches public classes.
   A minified release build with the class hidden fails at runtime, long after the build went green.

The Rust bodies these wrap (`drive_sync` and the peer-count read) are **not** `cfg`-gated; only the exported symbols are.
That is what keeps them covered by the host test suite, where neither platform's exports are compiled.

---

## Gradle and manifest

The app declares `minSdk = 24` (Android 7.0) and `targetSdk = 36` in `gen/android/app/build.gradle.kts`, and the release job builds for arm64 only, as an APK and an AAB.
Those two numbers are what [mobile.md](mobile.md#install) tells users.
Change them there and in the guide together.

`AndroidManifest.xml` needs **no change** for background sync, and this was verified against the merged manifest rather than assumed.
It does need one for **LAN peer discovery** — see below — and four for capture: the `outl` scheme on `MainActivity`, the share activity, the widget receiver and the tile service.
Those four were verified the same way, by reading them back out of the built APK (`aapt2 dump xmltree --file AndroidManifest.xml`) rather than from the source manifest, because a merge can drop what a source file declares.
`androidx.work:work-runtime` merges in `WAKE_LOCK`, `ACCESS_NETWORK_STATE`, `RECEIVE_BOOT_COMPLETED` and `FOREGROUND_SERVICE`, plus the `androidx.startup` `WorkManagerInitializer` that boots WorkManager with no `Configuration.Provider` of our own.

Two dependencies in `gen/android/app/build.gradle.kts`:

- `androidx.lifecycle:lifecycle-process` — `ProcessLifecycleOwner`.
- `androidx.work:work-runtime` — **not** `work-runtime-ktx`, which has been an empty artifact since 2.9.0 and survives only for compatibility.

> **Version ceiling, and it is load-bearing.**
> The module compiles with Kotlin 1.9.25 (`kotlin-gradle-plugin` in the root `build.gradle.kts`).
> `androidx.work:work-runtime:2.11.x` pulls `kotlin-stdlib:2.1.20`, whose metadata version 2.1.0 the 1.9 compiler cannot read.
> The failure is not confined to the new code — it breaks every file in the module, including Tauri's generated `WryActivity.kt`.
> `2.10.5` is the newest version that builds today.
> Raising it means bumping the Kotlin Gradle plugin first.

---

## mDNS peer discovery (the permission is not the whole story)

Same-LAN peer discovery ([issue #149](https://github.com/outlmd/outl/issues/149)) is wired once in `outl-sync-iroh`'s `bind::attach_mdns`, so Android gets it from the shared Rust path with no Android-specific code — **and it would have found nobody.**

Android's Wi-Fi driver drops multicast and broadcast frames not addressed to this device, as a battery optimisation.
That filter sits **below** the socket API, so every call `swarm-discovery` makes succeeds: the `IP_ADD_MEMBERSHIP` join returns `Ok`, queries go out on the wire, and answers are discarded before the socket ever sees them.
Nothing errors. Discovery just returns nothing, which is indistinguishable from "there are no peers on this LAN" — the exact silent-degradation shape this repo keeps paying for.

Two pieces lift it, and both are needed:

- `android.permission.CHANGE_WIFI_MULTICAST_STATE` in `AndroidManifest.xml`. It is a normal permission (no runtime prompt).
- A held `WifiManager.MulticastLock`, in `OutlMulticast.kt`.

**The lock follows `onResume` / `onPause`, not the activity's lifetime.**
Holding it is a documented battery drain — the radio stops filtering and the CPU processes every multicast frame on the network.
It is worth that only while a foreground session wants to find a peer *now*; background sync runs off known peers and the relay, which need no multicast at all.
`setReferenceCounted(false)` so one `release()` is enough however many times `acquire()` ran.

Failures are logged and swallowed, matching `attach_mdns`: a device with no `WifiManager`, or an OEM that refuses the lock, still syncs over the relay.

> Wired multicast (Android TV on Ethernet) does not go through the Wi-Fi filter and needs no lock. `getSystemService(WIFI_SERVICE)` still returns a `WifiManager` on any device with Wi-Fi hardware regardless of the active transport, so the lock is taken and simply does nothing there.

---

## Release

Every `release.yml` run builds an optimized (release) arm64 APK **and** an AAB in `build_android`, from one `cargo tauri android build --apk --aab`.
The APK is attached to the GitHub Release as `outl-android-arm64.apk`.
It is signed with **one key for every release**, so a new APK installs over the old one.
Until 0.15.0 each release was signed with a throwaway debug key, and every update cost the user an uninstall, which wipes the phone's local copy.
The AAB is the Google Play copy of the same build.
It is signed with the same key, checked against the same certificate pin, and uploaded as the `outl-android-aab` Actions artifact (kept 14 days, with R8's `mapping.txt` when there is one), not to the GitHub Release.
The `ship_play` job then uploads it to Google Play: [Google Play](#google-play).
The job is best-effort: `publish_release` waits for it but does not require its success, so a broken Android build never blocks the desktop/CLI release.
Signing, checking and uploading the AAB run after the APK is already on the draft, so a failure there turns `build_android` red without taking the APK with it.
Building it is the exception: APK and AAB come out of the same Gradle run, so a bundle task that fails loses the APK too.

**What best-effort costs, which took three releases to notice.**
The draft flips to published with or without the APK, and a published release is immutable, so "Re-run failed jobs" on the Android job arrives too late to attach anything.
It used to answer with a bare `HTTP 422: Cannot upload assets to an immutable release`, which reads like a token problem; the upload step now checks `isDraft` first and says what it actually means.
The one rerun that still does something is a published release that already has the APK: the upload step lets it through, so a failed AAB step can be retried and reach Play.
The only route to an APK on the release is a new beta, so it is the next nightly — or a manual `release.yml` dispatch if you do not want to wait.

Worse, a job's implicit `success()` reads the whole ancestor tree rather than its direct `needs`, so a failed Android build also skipped `update_tap` — through a `publish_release` that had succeeded.
v0.12.0-beta.207 shipped that way and left `Formula/outl-beta.rb` on `.206`, so `brew upgrade outl-beta` served the previous binary and nothing went red.
`update_tap` carries `!cancelled()` now, the same guard `publish_release` already had for the same reason.

`cleanup-tags.yml` used to be the third thing standing on that decision, and was deliberately left alone.
The argument was that its prune recomputes from scratch, so the next green release catches up.
A tap bump cannot: it patches the version of the release that triggered it, and a release it sat out stays skipped.

That argument had a premise worth stating out loud: **a next green release exists.**
It stopped being true.
`Release` concludes `failure` when any of its ~21 jobs fails, and `publish_npm` plus `publish_crates` have failed on essentially every run since 2026-10-19 while the betas themselves kept tagging and publishing normally.
The last `Release` to conclude `success` was 2026-10-20, and the 30 runs after it are 16 failures and 14 cancellations.
The gate held shut for 25 consecutive runs.
The beta bucket reached 101 tags, with the script meant to cap it at 2 sitting there correct and never executed.
Self-healing that needs a green run is not self-healing in a repo that has not had one in a week.

So the prune no longer asks.
`release.yml` calls `cleanup-tags.yml` from `needs: tag`, which is unreachable unless the tag landed, and a later Android failure is never consulted.
The lesson that survives is the one about `update_tap`, not the exemption: **a retry argument is only as good as the thing it retries on.**
"The next run fixes it" needs a next run, and one permanent failure anywhere in a 21-job workflow removes every one of them at once.

The NDK is pinned to `27.1.12297006` in CI, matching what the project builds against locally.
The runner image does not ship that revision, so every run downloads ~700 MB, and a truncated transfer is routine.
beta.207 died at 33% on `Error reading Zip content from a SeekableByteChannel`, which `sdkmanager` logs as a *Warning* before exiting 1.
The install retries three times, deleting the half-unzipped package and the download scratch between attempts.
It gates on the `clang` binary `cargo-ndk` will invoke, not on the exit code: a partial unzip still leaves `source.properties` behind and claims to be installed.
The same revision is `ndkVersion` in `gen/android/app/build.gradle.kts`, and the two move together.
AGP strips the Rust `.so` on its way into the release APK with that NDK's `llvm-strip`; without `ndkVersion` it looks for its own default NDK, finds none on the runner, and packages the library with full DWARF behind a warning `--quiet` Gradle never prints.
Debug builds keep the library's symbols through an `androidComponents` block scoped to the debug variant.
The Tauri template's `packaging { jniLibs.keepDebugSymbols... }` inside `getByName("debug")` is not scoped at all: a build type has no `packaging`, so Kotlin resolves it on `android {}` and it kept the symbols in the release APK too.
`scripts/check-artifact-stripped.py` reads the finished APK and is what turns that into a red job.
It reads every `lib/<abi>/*.so` inside the archive, so the same pass also fails the APK when a library carries the name of a CI runner variable (`GITHUB_RUN_ID`, `RUNNER_TEMP`, `ACTIONS_RUNTIME`, `BLACKSMITH_`), which is a dependency's build script having snapshotted the runner's environment into the crate.
That rule is separate from the strip rules and has its own escape hatch, `--allow-build-env`.
Version comes from the workspace `Cargo.toml`, injected via `cargo tauri android build --config`.
Tauri's mobile path does not fall back to `Cargo.toml` on its own — the same trap as iOS, see [`crates/outl-mobile/CLAUDE.md`](../crates/outl-mobile/CLAUDE.md).

**The APK carries the full version, `-beta.N` included.**
`versionName` is the string an OEM crash handler, a bug report and `adb shell dumpsys package` quote back.
It used to be the base version, on the reasoning that the Release tag carries the beta string.
The tag stays on GitHub; the APK goes to a phone.
Every beta of 0.13.0 therefore reported `versionName=0.13.0`, and [issue #401](https://github.com/outlmd/outl/issues/401) arrived as a `SIGABRT` from `Version='0.13.0'`, a range of builds that straddled the fix the reporter needed.
Pinning it down took the tombstone and `llvm-nm`, below.
The Rust side was already honest: `outl-telemetry` builds the Sentry release from `CARGO_PKG_VERSION`, which CI patches to the full string, so this only brings the manifest in line with Sentry.

`versionCode` is `github.run_number`, the same counter that names `beta.N`, so beta.261 ships `versionCode=261` and the two cannot disagree.
Tauri's own derivation is `major*1e6 + minor*1e3 + patch`, which ignores the prerelease and gave every 0.13.0 beta `13000`.
The new numbers start below that `13000`, which mattered only for an in-place update, and there was none while every release had its own key.
With one key there is, and Android installs over an existing app only when the new `versionCode` is higher.
`run_number` only grows, so that holds, as long as the workflow keeps its identity: renaming or recreating `release.yml` restarts the counter, and every APK after that is refused as a downgrade until the counter passes the last one shipped.
Nothing in the app or the frontend reads either field; the consumers are the OEM crash handler, Android's update check, `pm dump`, and Google Play.

### The signing key

`build_android` reads it from the `release` environment, so only `main` and `v*` tags can reach it.

| Name | Kind | Holds |
|---|---|---|
| `ANDROID_KEYSTORE_BASE64` | secret | the PKCS12 keystore, base64 |
| `ANDROID_KEYSTORE_PASSWORD` | secret | the keystore password, which is also the key's (PKCS12 keeps one) |
| `ANDROID_KEY_ALIAS` | secret | the key's alias |
| `ANDROID_SIGNING_CERT_SHA256` | variable | the certificate's SHA-256, checked against the finished APK and AAB |

On `main` and `v*` the job fails before the build when any of the four is missing, and fails after signing when the APK's or the AAB's certificate is not the pinned one.
Both are deliberate exceptions to "no step gates on a secret" in the workflow header.
A missing crash DSN costs reports.
A missing or swapped key ships an APK that cannot update the one installed, and the only way past that is an uninstall that deletes the phone's notes.
A swapped key is the dangerous one, because it signs a perfectly valid APK: the pin is the only thing that notices.
Every other ref (a fork, a pull request, a branch dry run) signs with a throwaway debug key and says so in a warning.
Those runs sign and upload no AAB.

Creating it, once:

```sh
keytool -genkeypair -v -storetype PKCS12 \
  -keystore outl-android.p12 -alias outl \
  -keyalg RSA -keysize 4096 -validity 36500 \
  -dname "CN=outl, O=outl, C=BR"
base64 -i outl-android.p12 | gh secret set ANDROID_KEYSTORE_BASE64 --env release
gh secret set ANDROID_KEYSTORE_PASSWORD --env release   # prompts for it
gh secret set ANDROID_KEY_ALIAS --env release --body outl
keytool -list -v -keystore outl-android.p12 -alias outl  # copy the SHA256: line
gh variable set ANDROID_SIGNING_CERT_SHA256 --body '<the SHA256 value>'
```

The pin is compared without colons and case, so the value can be pasted as `keytool` prints it.

**Back the keystore and its password up somewhere that is not GitHub.**
Secrets cannot be read back, and a lost key means a new one, which is one more uninstall for every Android user.
The validity is long on purpose: the key can never be replaced without an uninstall, so it has to outlive the app.

### Google Play

`ship_play` downloads the `outl-android-aab` artifact and publishes it through the Play Developer API.
It authenticates with Workload Identity Federation (WIF): the job trades its GitHub OIDC token for a short-lived Google one, so no service account key is stored anywhere.
It is skipped on a dry run and while `PLAY_WIF_PROVIDER` is unset, and no other job waits for it.

| Build | Play track | Release status |
|---|---|---|
| Nightly or manual beta | `internal` (internal testing) | `PLAY_RELEASE_STATUS` |
| `v*` GA tag | `PLAY_GA_TRACK`, default `alpha` (closed testing) | `PLAY_RELEASE_STATUS` |
| `v*` GA tag with `PLAY_GA_TRACK=production` | `production` | always `draft` |

**Promotion to production is always a human click in the Play Console.**
The release notes are the `feat`, `fix` and `perf` commit subjects since the previous tag, cut to Play's 500 characters.

| Repository variable | Holds | Unset |
|---|---|---|
| `PLAY_WIF_PROVIDER` | the WIF provider's full resource name | `ship_play` is skipped |
| `PLAY_SERVICE_ACCOUNT` | email of the service account the job impersonates | required together with the provider |
| `PLAY_GA_TRACK` | the track a `v*` tag goes to | `alpha` |
| `PLAY_RELEASE_STATUS` | `draft` or `completed` | `draft` |

These are **repository** variables, not `release` environment ones: a job's `if` only sees repository-level `vars`.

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

### Setting up Google Play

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

### Reading a crash from an old build

For an APK older than beta.261 `versionName` only says `0.13.0`, and the fallback is the tombstone's `pc`.
Match it against `llvm-nm --dynamic lib/arm64-v8a/liboutl_mobile_lib.so` from each candidate APK: `pc` is the address inside the library, and the frame's `+N` gives the symbol's own address.
That is how #401 was placed on beta.256, from `Rust_onCreate+96` at `pc 0xfeee88` (so the symbol sits at `0xfeee28`).

### Play Console: Data Safety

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

### The `.so` has to be linked for 16 KB pages

Some Android devices page at 16 KB rather than 4 KB, and there `dlopen` refuses a library whose LOAD segments are aligned to 4 KB.
The Pixel 8 and 9 families expose the mode as a developer option, newer hardware ships with it on, and since November 2025 Google Play has required support from every app update targeting Android 15+.
The app dies on its first `System.loadLibrary`, which is `NativeSetup`'s initializer in `MainActivity.onCreate` — so the whole app crashes on open, before any of our code runs, on a device where nothing else is wrong.
It now shows an error screen instead of closing ([When the native library does not load](#when-the-native-library-does-not-load)), but that only makes the failure legible; the APK is still unusable on that device until the alignment below holds.

v0.12.0-beta.226 shipped exactly that.
Its three native libraries, read out of the published APK:

| library | `p_align` |
|---|---|
| `libimage_processing_util_jni.so` (vendored AAR) | `0x4000` |
| `libsurface_util_jni.so` (vendored AAR) | `0x4000` |
| `liboutl_mobile_lib.so` (ours) | `0x1000` |

Nothing in the toolchain was going to fix that for us.
The NDK does set `max-page-size` for 64-bit targets, but it sets it in its CMake and ndk-build toolchain files, and cargo uses neither: it drives the NDK's `clang` as a bare linker.
rustc 1.95 does not pass it either.
So the flag lives in `.cargo/config.toml`, per Android 64-bit target, and the two vendored `.aar` libraries were only correct because whoever built them passed it.

Two alignments have to hold, and they come from different steps:

- **The ELF**, from the linker flag above. Governs every device, because it is a property of the library itself.
- **The zip offset**, from `zipalign -P 16` in `release.yml`. Only governs an *uncompressed* entry, which is all of them: `extractNativeLibs` defaults to false, so the libraries are mapped straight out of the APK rather than unpacked on install.

Neither says anything when it stops working — the build is green, the APK installs, the signature verifies, and the app dies on the device.
So `build_android` runs [`android-apk-page-alignment.py`](../crates/outl-mobile/scripts/android-apk-page-alignment.py) over the signed APK and fails the job.
Checking the finished artifact covers both steps at once, plus any library arriving through a dependency we do not build.
It runs over the signed AAB too, checking the ELF alignment only: Play builds the APKs from the bundle, so the zip offsets are not ours to set.
The strip check above reads the AAB as well.

To check an APK by hand:

```bash
python3 crates/outl-mobile/scripts/android-apk-page-alignment.py outl-android-arm64.apk
```

A `RUSTFLAGS` exported into the environment **replaces** the `rustflags` in `.cargo/config.toml` rather than merging with it, so a workflow that sets one has to carry the link flag itself.
`build_android` deliberately sets none.

---

## What can only be checked on a device

The whole background path.
Host and CI can prove the pieces fit — the `.so` exports exactly the three `Java_app_outl_mobile_1app_NativeSync_*` symbols `NativeSync.kt` declares, the Kotlin compiles, the manifest merges — but none of that exercises a single scheduled job.

To validate for real, on a device or emulator:

```bash
# Force the periodic/expedited job to run now.
adb shell cmd jobscheduler run -f app.outl.mobile_app <jobId>
# What WorkManager thinks is scheduled.
adb shell dumpsys jobscheduler | grep -A 20 app.outl.mobile_app
# The app's own log lines (Rust `bg-sync:` + Kotlin, tag `outl`).
adb logcat -s outl:V RustStdoutStderr:V
```

Then confirm the peer no longer reports `peer did not confirm durable ingest` when the phone is locked mid-sync.
That is the actual acceptance test, and nothing short of two paired devices produces it.

### Capture, and what an emulator *can* prove

More than the background path, because the risky seam is one call rather than a scheduler.
On an emulator, without touching the UI:

```bash
# The share target, shaped the way Chrome shares a page (subject + link).
adb shell "am start -a android.intent.action.SEND -t text/plain \
  --es android.intent.extra.SUBJECT 'a title' \
  --es android.intent.extra.TEXT 'https://outl.app' \
  -n app.outl.mobile_app/.OutlShareActivity"
# What landed in the inbox, and whether `shared_line` composed it.
adb shell run-as app.outl.mobile_app ls files/captures/
# The widget, the tile and the scheme are registered.
adb shell dumpsys appwidget | grep outl
adb shell "cmd package query-services -a android.service.quicksettings.action.QS_TILE" | grep outl
adb shell "cmd package resolve-activity -a android.intent.action.VIEW -d outl://capture"
```

That covers Kotlin → JNI → `write_capture` → a file with the right field
names, which is the part no test in this repo reaches.

What still needs a real device is the rest of the gesture: adding the
widget to a home screen and the tile to the pull-down, and the drain
landing the captures in a journal — the last one needs a workspace open,
so it needs the app actually running, not an `am start`.
