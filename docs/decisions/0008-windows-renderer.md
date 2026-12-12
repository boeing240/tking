# ADR 0008: Windows window and renderer — winit + D3D11

- Status: accepted
- Date: 2026-12-12

## Context

M4 needs a window and a renderer that draws the background, cells and
cursor. The roadmap and the architecture sketch said "wgpu/D3D11", implying
wgpu on top of a D3D11 backend. Research on 2026-12-12 changed that:

- **wgpu has no D3D11 backend.** Its Windows backends are DX12 and (through
  EGL/GLES) GL; DX11 support was dropped years ago. On DX12, wgpu 31 depends
  on `windows` 0.62, which goes through `windows-link` (raw-dylib).
- **This host is `x86_64-pc-windows-gnu` and has no `dlltool`.** rustc calls
  `dlltool.exe` to build import libraries for raw-dylib crates; the toolchain
  ships only a stub at `lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained/
  dlltool.exe`, which fails with "could not create import library". Probes:
  `windows-sys 0.61` and `windows 0.62` both fail to build; `wgpu 31`
  `cargo check` passes but linking does not.
- **`windows 0.58` works.** It is the last release on `windows-targets 0.52`
  (bundled import libraries, no `dlltool`). A probe created a hardware
  `ID3D11Device` and compiled HLSL with `D3DCompile` successfully.
- **No MSVC toolchain is installed** (Visual Studio 2022 has no C++ workload),
  so switching the target to `windows-msvc` is not available either.
- `winit 0.30.13` builds on this host (`cargo check` in 20 s).

## Decision

- Windowing uses **winit 0.30**.
- The Windows renderer is **Direct3D 11, called directly through the
  `windows` 0.58 bindings** from `crates/app`. No wgpu on the Windows path.
- Two pipelines: solid-color quads (background, cursor, decorations) and
  textured quads (glyphs sampled from an `R8_UNORM` glyph atlas, alpha
  blended).
- Shaders are HLSL compiled at startup with `D3DCompile` (`d3dcompiler_47`
  ships with Windows), so the shader source stays readable in the repository.
- Device creation falls back to WARP when no hardware adapter is available.
- DPI: the font is loaded at `logical_size * scale_factor`; a scale change
  reloads the font, rebuilds the atlas and recomputes the grid.
- The scene builder (`crates/ui`) stays OS-free. No `Renderer`/`Window`
  traits are introduced yet: they will be extracted when the macOS renderer
  (M7) gives them a second implementation.

## Consequences

- `windows` must stay at 0.58 until the host gains `dlltool` or an MSVC
  toolchain; bumping to 0.62 fails to link on `windows-gnu`.
- The D3D11 backend is Windows-only by construction, which matches the
  roadmap: M7 gets Metal, M8 gets Vulkan/GL behind the same scene model.
- `crates/ui` can be tested without a GPU: it turns a render-state snapshot
  into quads and atlas entries.
- `crates/pty` keeps `windows-sys 0.60`; the two Windows binding crates
  coexist without conflict.
