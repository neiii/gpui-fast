# The `faim` branch

FAIM's GUI builds on gpui-fast (neiii/faim-http, ADR-0017). This branch is
longbridge/gpui-fast at `v0.1.23` with NativeGPUI's `gpui_macos` patches ported onto
gpui-fast's `crates/gpui_platform_macos`, one commit each. FAIM pins it by `rev`.

NativeGPUI (Cafekery/NativeGPUI) wrote its seven patches against zed's `gpui_macos` at
`90d8514` (9 Oct 2026). gpui-fast 0.1.14 imported zed at `d2a4fb6` (8 Nov 2026), 0.1.17 at `78f5d74` (synced 16 Nov 2026), 0.1.19 at `f126950` (synced 23 Nov 2026), and 0.1.23 at zed-industries/gpui's `b0c463b`, where zed's crate is now `gpui_platform_macos`. In
between, zed moved `gpui_macos` from the `cocoa` crate to `objc2`, keeps window state
in an `Rc`, and paces frames with the view's `CADisplayLink` on macOS 14 and later. None of
the patches applied as written. Each one ported is rewritten for that code, keeping its
behaviour.

## How FAIM uses it

`faim/gpui-fast-macos/Cargo.toml` is the manifest crates.io publishes for
`gpui-fast-macos` 0.1.23 with four changes: its library path points at
`crates/gpui_platform_macos/src`, `publish = false`, the `include` list is gone (it names paths
relative to the published crate), and it has a `[workspace]` of its own. Cargo's
generated header gives way to a comment saying what the file is. An app replaces the published crate
with `[patch.crates-io] gpui-fast-macos = { git = …, rev = … }` and keeps every other
gpui-fast crate from crates.io, so there is one copy of `gpui`. `faim/gpui-fast/Cargo.toml` is `gpui-fast`'s own published manifest with the same four changes, over `crates/gpui/src`, for the emoji patch and the backport below; its `build.rs` is the crate's, naming `crates/gpui` as the directory gpui-fast-apple reads the shaders' types from. The published source
matches `crates/gpui_platform_macos/src` at `v0.1.23` but for a comment line the release adds to
the files gpui-fast changed.

The branch moved from `v0.1.14` to `v0.1.17` on 2026-11-21 for longbridge/gpui-fast#140 (acrylic on Windows 11). Upstream had made `MacWindowState::native_window` `pub(crate)`; the two commits that add fields after it took that, and no other commit needed a change.

It moved from `v0.1.17` to `v0.1.19` on 2026-11-29 for longbridge/gpui-fast#169 to #172, the list fixes FAIM's exchange list needs (neiii/faim-http#675). Upstream had added native views (zed#67311, zed#67316) and reuses a Metal display link across occlusion (#161). Two commits needed a change:

- 0004: `draw` now plans and applies the native views' layout around the renderer's draw. The draw is counted as a committed drawable after that layout is applied, at the end of `draw` as before.
- 0005: `start_display_link` is `pub(crate)` upstream, since `fast::display_link_lifecycle` starts a link through it when an occluded window becomes visible. The guard that returns while `initial_show_pending` is set stays at its top, so that path also leaves a held window's link stopped until launch ends.

It moved from `v0.1.19` to `v0.1.23` on 2026-12-23 (neiii/faim-http#1777). Upstream renamed the crate from `gpui_macos` to `gpui_platform_macos`, library name included, and kept the published name; an app that names the dependency `gpui_macos` in its manifest changes no code. Three commits needed a change:

- 0001: the drag code took upstream's `NSString` conversions. Behaviour is unchanged.
- 0004: `draw` now tells the view link it presented, before anything else, and checks for a missed drawable after the renderer's draw. The trace span opens first and the draw is still counted at its end.
- 0005: frames are paced by the view's `CADisplayLink`, made paused with the window, in place of a `CAMetalDisplayLink` made at each start. The guard that returns while `initial_show_pending` is set stays at the top of `start_display_link`, so the link stays paused until the window shows. `App::open_window` is asynchronous (zed#66285): the window is made in a main-thread turn of its own, once the launch callback has returned, so showing held windows as the callback returned found none and left each one shown empty by the ordinary path. A held window now schedules its own show for the turn after it is made, and `src/launch_queue.rs` runs those turns ahead of `[NSApp run]`: the main-thread tasks the launch callback spawns wait in a line of their own, are run in order until the first held window has shown, and the rest go to the main queue. Left to the main queue they came after tens of milliseconds of AppKit's own work, and a pass of the run loop ahead of `run` did that work first too. With a show of its own no window can stay hidden, so the guard against calling `defer_initial_window_show` after launch is gone.

None of the five ported patches does what native views do: they change launch order, the first frame and drags, and native views host an `NSView` inside a window.

## Ported

| NativeGPUI | What it does | Port |
| --- | --- | --- |
| 0003 | `run` calls `finishLaunching` and the app's launch callback itself, rather than waiting for LaunchServices' open-application event (about 35 ms idle on an M4). | Same logic, through `msg_send!`. |
| 0004 | Opt-in launch trace (`GPUI_LAUNCH_TRACE=1`, or a file path) and the public `on_first_drawable_completed` / `on_first_present`, released 250 ms after the first committed drawable or at the third. | The main-thread check uses gpui's `main_thread_marker`. Commits are counted on gpui-fast's `draw_composed` path too. As in the original, a draw that got no drawable still counts. |
| 0005 | `defer_initial_window_show`: a window opened at launch stays hidden until its first frame is drawn, then is ordered front with that frame in one `CATransaction`. | The display link starts through the window's foreground executor, since the state is an `Rc` and can't cross `DispatchQueue`; that executor dispatches to the main queue too. Presents-with-transaction goes back off after the first frame, since 0002 isn't here to keep it on. The original shows the windows as the launch callback returns; here each held window shows on the main-thread turn after it is made, since `App::open_window` makes it after the callback. |
| 0007 | The launch work `run` now does runs in its own autorelease pool, so a window the callback opens is freed when it closes. | `objc2::rc::autoreleasepool`. |
| 0001 | Windows accept file URLs and browser URL and image drags, not only Finder's file list. | Rewritten for objc2: typed `NSString`s and raw `msg_send!`, as the surrounding code does. `public.png` and `public.tiff` stand in for `NSPasteboardTypePNG` and `NSPasteboardTypeTIFF`. Changed: image data is written when the drag is dropped, not when it enters (gpui gets the path it will have on entry), and a failed write ends the drag instead of submitting it. File promises are left out: gpui takes a drag's paths on entry, so a promise would be fulfilled on every hover, writing into a new temp directory each time. |

## FAIM's own

- **A prompt's keys never give its destructive answer** (neiii/faim-http#1777; `src/prompt.rs`, which `MacWindow::prompt` calls). `NSAlert` gives a first button titled Cancel Esc instead of Return, so the alert had no default button, and gpui put the starting focus on the last answer that isn't a cancel: in FAIM's *Restart Daemon…* Return did nothing and Space restarted the daemon. gpui's `PromptButton` can't say which answer destroys, so the order does, as on Windows, whose task dialog starts on its first button: the first answer takes Return and the starting focus, and the answer marked a cancel, or titled Cancel, takes Esc. When they are the same button, which holds one key equivalent, a button of no size takes Esc and presses it. gpui moved the focus so that Space could reach Don't Save in Save / Don't Save / Cancel; there Tab reaches it, with Keyboard navigation on. Not upstream in 0.1.24 either.

- **The first emoji doesn't read the whole emoji font** (neiii/faim-http#1777; `crates/gpui/src/fast/sbix_images.rs`, which `text_system/font_face_info.rs` calls). Since zed#67539 (0.1.22) a face's color glyphs are found when the face is first used, by asking for every glyph's image. In Apple Color Emoji that touches pages across 190 MB: with a cold disk cache, laying out the first emoji took 1.2 to 2.3 s on the UI thread in the macOS 27 VM, where 0.1.19 took 16 to 160 ms. The glyphs with an image are read from the largest strike's offsets instead, which takes 19 to 86 ms there. It also counts Apple's 108 `flip` images, emoji mirrored from another glyph, as in color, as 0.1.19 did; ttf-parser doesn't read that type. The same in 0.1.24.

## Backported

Two commits from a later gpui-fast release, as upstream wrote them. Drop both on the move to 0.1.24, and `faim/gpui-fast-windows` with the second.

- longbridge/gpui-fast#274 (691843f, in 0.1.24), *Decline a splice only when a copied offset changed*. Since #257 (0.1.22) a view isn't kept around a changed one when it, or anything nested in it, reads a scroll offset. A window that holds a list always reads one, so its root was built again with every change of any view, and a list's scroll layer, its content new each frame, was dropped 14 frames into a scroll. FAIM's counts gates caught both (neiii/faim-http#1777).
- longbridge/gpui-fast#268 (6b5c9c0, in 0.1.24), *windows: Avoid lost VSync wakeup when a window is not presentable*. Since zed-industries/gpui#358 (0.1.23) the VSync worker skips a window that can't be seen, without taking its request for a frame. A window asks for its first frame before it is shown, so its request stayed pending, and as only a new one wakes the worker, none ever did: FAIM's window stopped drawing after its first frame on Windows, until a pop-up's own request woke the worker or a resize painted (neiii/faim-http#1777). `faim/gpui-fast-windows` carries the crate as the other two are carried, its `build.rs` naming where the resources are.

## Not ported

- **0006 (stop an idle window's display link).** Upstream already does it on the
  view link: `DisplayLinkFrames::end_frame` pauses it after a tick that presented
  nothing and asked for nothing, and `frame_waker` / `schedule_frame` wake it.
- **0002 (draw inside input events, always present with the transaction).** It
  tunes the `CVDisplayLink` `step` path, which gpui-fast now uses only before macOS
  14. On later systems upstream now draws right after a key press itself
  (`draw_after_input`), once a refresh at most, presenting outside the transaction.

## Checked

On macOS 27 (Apple silicon), with FAIM's macOS app built against this branch:
`GPUI_LAUNCH_TRACE=1` shows the launch callback starting right after
`finishLaunching`, and with `defer_initial_window_show` the window is ordered and its
first frame presented inside one transaction. In a macOS 27.2.1 VM, driven through
cua with a probe window that logs drops (FAIM's `gui/crates/faim-gui-macos/vm/`), a
Safari link arrived as its URL, a Safari image hovered over the window wrote nothing
and dropped on it was written as a valid PNG, and a Finder file arrived as its path.

On v0.1.23, in the same VM: FAIM's *Restart Daemon…*, *Remove the capture extension?* and *Move to Applications* alerts, answered by key events posted to the desktop. Return, Space and Esc each cancelled the first two, and Return and Space moved the app while Esc declined. On the 0.1.19 branch Return left *Restart Daemon…* up and Space restarted the daemon.

## Updating

Rebase onto the gpui-fast release FAIM moves to and keep these commits. Then copy that
release's published `gpui-fast-macos/Cargo.toml` (in `~/.cargo/registry/src/*/`) over
`faim/gpui-fast-macos/Cargo.toml` and make the four changes above again. Check that the
published `src/` still matches `crates/gpui_platform_macos/src` at the release tag apart from
licence headers.

`script/upstream-allowlist` starts with one line for each of the six `gpui_platform_macos` files the ports change, ahead of gpui-fast's own entries for `window.rs` and `platform.rs`, since the first matching line applies. gpui-fast's CI runs `script/check-upstream` first, which allows a file imported from zed only small hooks into `fast/` modules, and its Rustfmt and Clippy steps run only once that passes. The ports change those files in place, so without the lines the check fails and the lint steps never run. Keep the lines when rebasing; a file a later port changes gets its own. `faim-0.1.17` never ran this CI, which runs only on pull requests and pushes to `main`.
