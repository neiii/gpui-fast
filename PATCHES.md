# The `faim` branch

FAIM's GUI builds on gpui-fast (neiii/faim-http, ADR-0017). This branch is
longbridge/gpui-fast at `v0.1.19` with NativeGPUI's `gpui_macos` patches ported onto
gpui-fast's `crates/gpui_macos`, one commit each. FAIM pins it by `rev`.

NativeGPUI (Cafekery/NativeGPUI) wrote its seven patches against zed's `gpui_macos` at
`90d8514` (9 Oct 2026). gpui-fast 0.1.14 imported zed at `d2a4fb6` (8 Nov 2026), 0.1.17 at `78f5d74` (synced 16 Nov 2026), and 0.1.19 at `f126950` (synced 23 Nov 2026). In
between, zed moved `gpui_macos` from the `cocoa` crate to `objc2`, keeps window state
in an `Rc`, and paces frames with a `CAMetalDisplayLink` on macOS 14 and later. None of
the patches applied as written. Each one ported is rewritten for that code, keeping its
behaviour.

## How FAIM uses it

`faim/gpui-fast-macos/Cargo.toml` is the manifest crates.io publishes for
`gpui-fast-macos` 0.1.19 with four changes: its library path points at
`crates/gpui_macos/src`, `publish = false`, the `include` list is gone (it names paths
relative to the published crate), and it has a `[workspace]` of its own. Cargo's
generated header gives way to a comment saying what the file is. An app replaces the published crate
with `[patch.crates-io] gpui-fast-macos = { git = …, rev = … }` and keeps every other
gpui-fast crate from crates.io, so there is one copy of `gpui`. The published source
matches `crates/gpui_macos/src` at `v0.1.19` file for file.

The branch moved from `v0.1.14` to `v0.1.17` on 2026-11-21 for longbridge/gpui-fast#140 (acrylic on Windows 11). Upstream had made `MacWindowState::native_window` `pub(crate)`; the two commits that add fields after it took that, and no other commit needed a change.

It moved from `v0.1.17` to `v0.1.19` on 2026-11-29 for longbridge/gpui-fast#169 to #172, the list fixes FAIM's exchange list needs (neiii/faim-http#675). Upstream had added native views (zed#67311, zed#67316) and reuses a Metal display link across occlusion (#161). Two commits needed a change:

- 0004: `draw` now plans and applies the native views' layout around the renderer's draw. The draw is counted as a committed drawable after that layout is applied, at the end of `draw` as before.
- 0005: `start_display_link` is `pub(crate)` upstream, since `fast::display_link_lifecycle` starts a link through it when an occluded window becomes visible. The guard that returns while `initial_show_pending` is set stays at its top, so that path also leaves a held window's link stopped until launch ends.

None of the five ported patches does what native views do: they change launch order, the first frame and drags, and native views host an `NSView` inside a window.

## Ported

| NativeGPUI | What it does | Port |
| --- | --- | --- |
| 0003 | `run` calls `finishLaunching` and the app's launch callback itself, rather than waiting for LaunchServices' open-application event (about 35 ms idle on an M4). | Same logic, through `msg_send!`. |
| 0004 | Opt-in launch trace (`GPUI_LAUNCH_TRACE=1`, or a file path) and the public `on_first_drawable_completed` / `on_first_present`, released 250 ms after the first committed drawable or at the third. | The main-thread check uses gpui's `main_thread_marker`. Commits are counted on gpui-fast's `draw_composed` path too. As in the original, a draw that got no drawable still counts. |
| 0005 | `defer_initial_window_show`: windows opened in the launch callback stay hidden until it returns, then each is ordered front and draws its first frame in one `CATransaction`. | The display link starts through the window's foreground executor, since the state is an `Rc` and can't cross `DispatchQueue`; that executor dispatches to the main queue too. Presents-with-transaction goes back off after the first frame, since 0002 isn't here to keep it on. New: called after launch it does nothing, where the original left every later window hidden. |
| 0007 | The launch work `run` now does runs in its own autorelease pool, so a window the callback opens is freed when it closes. | `objc2::rc::autoreleasepool`. |
| 0001 | Windows accept file URLs and browser URL and image drags, not only Finder's file list. | Rewritten for objc2: typed `NSString`s and raw `msg_send!`, as the surrounding code does. `public.png` and `public.tiff` stand in for `NSPasteboardTypePNG` and `NSPasteboardTypeTIFF`. Changed: image data is written when the drag is dropped, not when it enters (gpui gets the path it will have on entry), and a failed write ends the drag instead of submitting it. File promises are left out: gpui takes a drag's paths on entry, so a promise would be fulfilled on every hover, writing into a new temp directory each time. |

## Not ported

- **0006 (stop an idle window's display link).** Upstream already does it on the
  Metal path: `MetalFrames::end_frame` pauses the link after a frame that drew
  nothing and asked for nothing, and `frame_waker` / `schedule_frame` wake it.
- **0002 (draw inside input events, always present with the transaction).** It
  tunes the `CVDisplayLink` `step` path, which gpui-fast now uses only before macOS
  14. On the Metal path a draw inside an input event would take `nextDrawable` while
  the link holds drawables too. Porting it means redesigning that path and measuring
  input-to-frame latency first.

## Checked

On macOS 27 (Apple silicon), with FAIM's macOS app built against this branch:
`GPUI_LAUNCH_TRACE=1` shows the launch callback starting right after
`finishLaunching`, and with `defer_initial_window_show` the window is ordered and its
first frame presented inside one transaction. In a macOS 27.2.1 VM, driven through
cua with a probe window that logs drops (FAIM's `gui/crates/faim-gui-macos/vm/`), a
Safari link arrived as its URL, a Safari image hovered over the window wrote nothing
and dropped on it was written as a valid PNG, and a Finder file arrived as its path.

## Updating

Rebase onto the gpui-fast release FAIM moves to and keep these commits. Then copy that
release's published `gpui-fast-macos/Cargo.toml` (in `~/.cargo/registry/src/*/`) over
`faim/gpui-fast-macos/Cargo.toml` and make the four changes above again. Check that the
published `src/` still matches `crates/gpui_macos/src` at the release tag apart from
licence headers.

`script/upstream-allowlist` starts with one line for each of the four `gpui_macos` files the ports change, ahead of gpui-fast's own entries for `window.rs` and `platform.rs`, since the first matching line applies. gpui-fast's CI runs `script/check-upstream` first, which allows a file imported from zed only small hooks into `fast/` modules, and its Rustfmt and Clippy steps run only once that passes. The ports change those files in place, so without the lines the check fails and the lint steps never run. Keep the lines when rebasing; a file a later port changes gets its own. `faim-0.1.17` never ran this CI, which runs only on pull requests and pushes to `main`.
