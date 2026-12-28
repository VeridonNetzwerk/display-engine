# Measurements

Measured with `de bench` (release build). RAM = private bytes of the process,
CPU = share of the whole PC (CPU time / wall time / logical cores).
Reference PC: AMD Ryzen 7 5700X3D (8 cores / 16 threads), 48 GB, Windows 11.

## Phase 0 – 2026-11-28

| Scenario | Target (design §5) | Measured | Result |
|---|---|---|---|
| 1 display (virtual, 9.2"), image, 1 image/s, 60 s after 10 s warm-up | ≤ 35 MB, ≤ 0.2 % | Ø 8.6 MB (max 8.7 MB), Ø 0.182 % (2.92 % of one core) | met |

Notes:
- The bench **re-renders every tick completely** (worst case). The engine will not re-render
  an unchanged image later; then the CPU load drops toward zero.
- No USB transfer included (virtual display). Encoding (PNG/JPEG) and USB are added in
  Phase 1 and will be measured there.
- A window is not included. The Phase-0 window (minifb) used about 33 MB working set
  in the task manager.

Command:

```powershell
target\release\display-engine.exe bench testbild.png --virtual turzx-9.2-usb --seconds 60 --warmup 10 --fps 1
```

## Phase 1 – with encoding as when sending

Measured on 2026-11-28 with `--encode` (PNG, JPEG fallback above 950 000 bytes), release build,
1 image/s, 40 s after 5 s warm-up, 9.2" virtual. Every image is re-rendered **and** re-encoded.

| Image | Target | Result |
|---|---|---|
| Test image (areas, PNG fits) | ≤ 35 MB, ≤ 0.2 % | Ø 9.7 MB (max 9.8), Ø 0.178 % |
| Noise 1920×480 (PNG too large → JPEG) | ≤ 35 MB, ≤ 0.2 % | Ø 9.4 MB (max 9.8), Ø 0.286 % |
| Test image without `--encode` (comparison) | – | Ø 8.9 MB, Ø 0.188 % |

Notes:
- Noise is the worst case and lies in the idle cycle above 0.2 %. A fixed image
  is however only sent **once**; afterwards the Display Engine no longer computes anything. For a
  static image the target is thus met. For sensor themes (Phase 4) rendering only occurs on change.
- USB transfer itself has not yet been measured; this is only possible on the real device.

## Phase 2 – Window and info area

Measured on 2026-11-28 with `tools/measure-ui.ps1` (Release, built without admin manifest with
`DE_AS_INVOKER=1`, `--virtual-only`, 6 images in the library, last image restored).
30 s each; 12 s waiting time after closing.

| State | Target | OpenGL (discarded) | Software drawing |
|---|---|---|---|
| Window open, idle | ≤ 150 MB, ≤ 0.5 % | 134.5 MB, 0.00 % | **21.0 MB**, 0.00 % |
| Info area only | ≤ 20 MB, ≤ 0.05 % | 94.1 MB | **12.1 MB**, 0.00 % |

The graphics driver remains loaded after closing; that is why the window draws in software.
When closing, preview and tile images are also released.

## Phase 3 – GIF, video, slideshow

Measured on 2026-11-29 with `tools/measure-ui.ps1` (Release, `DE_AS_INVOKER=1`, `--virtual-only`),
20 s each. The content runs on the virtual display (without JPEG and USB). The test videos themselves
were generated (color areas, H.264, 30 frames/s).

| Content | Window open | Info area only |
|---|---|---|
| GIF 960×240, 16 frames/s | 35.9 MB, 0.90 % | 27.1 MB, 0.92 % |
| Slideshow (8 s per image) | 35.0 MB, 0.01 % | 25.4 MB, 0.01 % |
| Video 1280×720 | 125.8 MB, 3.18 % | 117.0 MB, 3.60 % |
| Video 1920×1080 | 228.4 MB, 4.44 % | 217.7 MB, 5.07 % |

Time per image (`cargo run --release -p de-ui --example anim_timing`, 9.2" wide):

| Source | Decode | Fit | JPEG | App path (parallel) |
|---|---|---|---|---|
| GIF 960×240 | 1.2 ms | 6.1 ms | 12.8 ms | 75 images/s |
| Video 720p | 6.2 ms | 6.4 ms | 12.5 ms | 73 images/s |
| Video 1080p | 14.3 ms | 2.3 ms | 13.3 ms | 60 images/s |

Before the improvements (fitting via tiny-skia, everything sequentially) 1080p achieved 19 images/s
and the GIF cost 2.0 % CPU.

Memory during pure decoding (Windows H.264 decoder): 240p 22 MB, 480p 51 MB, 720p 93 MB,
1080p 191 MB. Other output formats (NV12 instead of RGB32) and fewer decoder threads changed
nothing; the decoder no longer accepts the thread count after setup
(`E_INVALIDARG`). 1080p is therefore above the target of 150 MB.

### Phase 3 Part 2 – Web page and window

Measured on 2026-11-29, Release, `--virtual-only`, window open, 20 s, 5 images/s. Counted are
display-engine.exe and the WebView2 processes with the data folder of Display Engine.

| Content | display-engine.exe | with WebView2 | Total CPU |
|---|---|---|---|
| Own HTML clock | 25.5 MB | 215.7 MB | 3.13 % |
| Window (editor) | 35.8 MB | – | 0.29 % |

After switching to a still image: 0 WebView2 processes, 25 MB.

With browser helper without admin rights (forced with `DISPLAY_ENGINE_WEB_HELPER=1`): main program
26 MB, helper 5 MB, together with WebView2 220.7 MB, CPU 3.24 %.

## Phase 4 – Sensors and themes

Measured on 2026-11-29 with `tools/measure-ui.ps1` (Release, `--virtual-only`), 20 s each,
example theme "Systemmonitor" (8 sensors, 1 image/s).

| State | RAM | CPU |
|---|---|---|
| Window open | 45.3 MB | 0.039 % |
| Info area only | 35.6 MB | 0.039 % |

Memory per sensor source (own test program, only this source):

| Source | RAM |
|---|---|
| RAM, runtime (Windows) | 1 MB |
| Performance indicators (CPU, network, GPU load) | 7–9 MB |
| DXGI + D3DKMT (GPU temperature, clock, VRAM) | 1.9 MB |
| NVML (only for fan % and watts) | 22.6 MB |

Before: 142 MB in the info area with fontdue (21 MB per font face) and NVML for all GPU values.
Drawing an image of the theme: 2.2 ms. `de sensors --watch` (all sensors, 1/s): 28.5 MB, 0.029 % CPU.

### Theme editor (Phase 4 part 3)

Measured on 2026-11-29 by hand (Release, `--virtual-only`), RAM = private bytes.

| State | RAM | CPU |
|---|---|---|
| Editor open, template "System monitor" with live values | 56–74 MB | – |
| After closing the window (theme keeps running), 20 s | 36.6 MB | 0.07 % |

When closing, the editor frees sensors, font list and a saved theme and reloads
it the next time it is opened. Only unsaved changes remain in memory.
