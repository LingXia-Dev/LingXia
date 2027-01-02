# Launch screen

The launch screen of a mobile host: the OS launch frame, the cover the app
draws on its first frame, and the campaign a host may show after them. The
`splash:` block of `lingxia.yaml` (`image`, `landscapeImage`, `mark`,
`minDuration`, all optional) drives all of it; hosts build none of it by hand.

| Piece | Owner |
| --- | --- |
| Resource generation | `lingxia-cli` |
| Hold time, home-ready signal | `lingxia-host-config` |
| Campaign hook and store | `lingxia` (`lingxia::splash`) |
| Overlay | Android, Apple, and HarmonyOS platform SDKs |

Invariants:

- The launch face is build-time art. No runtime hook may substitute it.
- Nothing heavier than building the first app frame runs before it: runtime
  initialization happens under the cover, never in front of it.
- The cover timeout is fixed at 6 s, with a grace period for late Android home starts.
- `splash:` has one face for every appearance.

## The face of a window

Android, iOS and HarmonyOS tablets choose in this order:

1. The window is wider than high and there is a `landscapeImage`: that image.
2. The window is an upright phone's, not wider than high and under 600 points
   wide (dp, vp): `image`, whatever its shape.
3. Filling the window leaves at least 70 % of `image` in sight: `image`.
4. The ground with the centred icon: `mark`, or without one the app icon.

It is one pure function per platform with the same test cases: `Face::choose`
(CLI), `LaunchFace.choose` (Android, Apple), `chooseLaunchFace` (HarmonyOS).
Change all four together.

- The icon never scales with the window. A mark is three pixels to a point
  (dp, vp); the app icon is 96 points.
- An `image` wider than high, or a `landscapeImage` higher than wide, fails the
  build. The CLI warns if an upright tablet (768×1024) shows the icon instead of
  `image` and notes a sideways fallback (1024×768) without `landscapeImage`.
  Different edge colours and marks over 192 visible points also trigger warnings.
  The CLI trims clear margins symmetrically and rejects marks over 1024 px
  on either side after trimming.
- The cover chooses again when the window turns under it.

## Two beats

The OS composes two frames: the launch frame, then the app's first frame,
which is the cover, held until the chosen page first renders. Both show the
same face, so nothing moves between them. Where the OS cannot know the window,
its frame is the ground alone: never one picture and then another. The ground
is the edge colour of `image`, else of `landscapeImage`, else the host theme's
`canvas`.

| Platform | Launch frame |
| --- | --- |
| iOS | A generated launch storyboard whose constraints follow the rule, for any window |
| HarmonyOS devices other than tablets | `image` full-screen in the start window (fit `Cover`, blank `startWindowIcon`) |
| HarmonyOS tablet | The ground alone, from the `tablet` profile |
| HarmonyOS without art | `mark`, else the project's own icon, centred at its own pixels |
| Android 12+ | The ground and the icon slot only: blank with art, the launcher icon without; `mark` is unused |
| Android before 12 | The ground, as the window background |

- On HarmonyOS only a `tablet` waits on the ground for a window size and
  chooses again on rotation. All other devices keep the start window's `image`
  from the first frame, even before layout, sideways or unfolded.
- The iOS storyboard ships precompiled, so the image's limits are not in it:
  the CLI replaces two placeholder multipliers in the compiled nib. Neither size
  classes nor code could tell an iPad's two ways.
- The cover is fully opaque. On Android the system splash's own exit is the one
  transition onto it.

Without art the app holds instead: Android suspends the first draw so the
system splash stays until home is ready; HarmonyOS and iOS draw a first frame
that reproduces the launch frame.

## Dismissal

- The signal is the once-per-process first render of home or the main opened by
  a launch link or notification, held by the core until
  `minDuration` (default 600 ms, capped at 6000 ms) measured from process
  start. Android measures its hold again from the cover's own first draw,
  because its system splash cannot carry the art.
- A provider may hold the face past home's first render: its gate
  (`set_launch_reveal_gate`), asked once at that render, keeps the face up for
  a native `Cover` page (see the container doc), whose own first render then
  lifts it — the user goes from the face straight to that page. The cover
  ending unrendered, or `release_launch_hold`, falls back to home.
- Desktops have no face. The first window waits for the opening page on
  screen but out of sight and out of reach (macOS fully transparent, Windows
  cloaked). The gate is asked before showing it. A `true` or a `Cover` already
  requested makes the window wait for that cover instead.
- A desktop's 6 s start as the window is held, and end without any page's
  help: the shell shows, and the `Cover` stays out of sight and out of the way
  until it has drawn.
- A page that fails counts as rendered so the recovery panel can show at once.
  A native main without home, a tray popover and a headless host need no home frame.
- Android counts the 6 s timeout from bootstrap. For a cover with art, the
  watchdog gives home at least 1.5 s from attachment to draw. Home readiness
  can still lift the cover sooner.
- On Android both activities lay the cover out under the system bars, so they
  choose one face, and the bar icons keep `lingxia_splash_light_bars` until it
  lifts.
- While up, the cover swallows input.

## One face, every appearance

`splash:` has no dark counterpart. An appearance pair can only follow the
system, never an in-app choice (HarmonyOS `setColorMode` does not survive
process death; iOS has no lever), so the two halves would disagree at launch.
The runtime still pushes an in-app appearance into the platform's own night
mode where one persists (Android `UiModeManager`, API 31 and later), for
everything the app draws after the launch.

## Campaign hook

A host may implement `HostAddon::select_campaign` to show its own screen after
the launch face, with a countdown the user can skip.

- Selection runs after runtime init on its own thread, picks only among files
  already on disk, and is dropped if it misses the moment the launch face
  lifts. A launch that waits on a campaign is worse than one with no campaign.
- Acquisition (downloading) goes through `lingxia::spawn`, must not block
  selection, and lands for a later launch. The runtime downloads nothing
  itself.
- Duration defaults to 3 s and is capped at 8 s; the host owns the duration,
  the framework owns the ceiling.
- The store sits under app data, not the OS cache, so a launch finds the art
  offline and nothing evicts it. `splash::store` writes it atomically under an
  identifier key; `splash::retain` bounds it.
- The hook cannot choose the background or the launch face: both are baked
  into the launch frame before the process exists, and a runtime choice could
  only disagree with what is already on screen.

## Resource contract

Generated resource names are the contract between the CLI and the SDKs:

| Platform | Names |
| --- | --- |
| Android | `lingxia_splash_background`, `lingxia_splash_image`, `lingxia_splash_landscape`, `lingxia_splash_mark`, `lingxia_splash_light_bars`, `Theme.LingXia.Splash` |
| Apple | `LingXiaSplashBackground`, `LingXiaSplash`, `LingXiaSplashLandscape`, `LingXiaSplashMark`, `LingXiaSplashGround`, `LingXiaLaunchMark`, storyboard `LingXiaLaunchScreen` |
| HarmonyOS | `$color:lingxia_splash_background`, `$media:lingxia_splash`, `$media:lingxia_splash_landscape`, `$media:lingxia_splash_mark`, `$media:lingxia_splash_blank`, `$profile:start_window` (base and `tablet`); reads the project's `$media:startIcon` |

A build without `splash:` takes the generated HarmonyOS resources back out of the
module and gives its ability a new project's start window.

Without splash resources only a cold `quickStart` holds the first frame. iOS
keeps the window background, HarmonyOS uses `start_window_background` and Android
holds the first draw on its normal theme. None adds a minimum hold.

On Apple the runtime half must not depend on the compiled asset catalog,
because `actool` can fail: the art and the icon ship as plain bundle resources
and the colour as the `LingXiaSplashBackground` Info.plist key. The catalog
colour is only a fallback when that key is absent.

Desktop shells take no overlay. On Windows the ready signal shows the first home
window (`window_host/first_window.rs`), which every launch cloaks for two DWM
passes so that its parts appear together. The app's own cloak is not a hidden
page: only one that Windows sets, for another virtual desktop, sends `onHide`.
