//! Direct3D 11 backend: swap chain, pipelines and the glyph atlas texture.
//!
//! The renderer knows nothing about terminal semantics; it draws a
//! [`Scene`] of quads into a render target. `SwapChain` owns the window
//! target, `Renderer` owns the device and pipelines and is also usable with
//! an offscreen texture (the renderer test does that).

use std::collections::{HashMap, HashSet};
use std::fmt;

use tking_ui::{GlyphQuad, ImageQuad, Scene, SolidQuad, Ui};
use tking_vt_sys::GhosttyImageLayer;
use windows::Win32::Foundation::{BOOL, HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCSTR, s};

const SOLID_HLSL: &str = include_str!("shaders/solid.hlsl");
const GLYPH_HLSL: &str = include_str!("shaders/glyph.hlsl");

/// Why the GPU backend failed.
#[derive(Debug)]
pub enum GpuError {
    /// A Direct3D call returned a failure.
    Windows(String),
    /// The shader source did not compile.
    Shader(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuError::Windows(message) | GpuError::Shader(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for GpuError {}

fn hresult(context: &str, error: windows::core::Error) -> GpuError {
    GpuError::Windows(format!("{context}: {error}"))
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SolidVertex {
    x: f32,
    y: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GlyphVertex {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

struct VertexBuffer {
    buffer: ID3D11Buffer,
    capacity: u32,
}

impl VertexBuffer {
    fn new(device: &ID3D11Device, initial_capacity: u32) -> Result<VertexBuffer, GpuError> {
        let buffer = create_buffer(device, initial_capacity)?;
        Ok(VertexBuffer {
            buffer,
            capacity: initial_capacity,
        })
    }

    fn upload<T: Copy>(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        vertices: &[T],
    ) -> Result<(), GpuError> {
        let bytes = std::mem::size_of_val(vertices) as u32;
        if bytes == 0 {
            return Ok(());
        }
        if bytes > self.capacity {
            let capacity = bytes.next_power_of_two();
            self.buffer = create_buffer(device, capacity)?;
            self.capacity = capacity;
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            context.Map(
                &self.buffer,
                0,
                D3D11_MAP_WRITE_DISCARD,
                0,
                Some(&mut mapped),
            )
        }
        .map_err(|err| hresult("Map", err))?;
        // SAFETY: the mapped region is at least `capacity` bytes and the
        // source slice lives for the duration of the copy.
        unsafe {
            std::ptr::copy_nonoverlapping(
                vertices.as_ptr().cast::<u8>(),
                mapped.pData.cast::<u8>(),
                bytes as usize,
            );
            context.Unmap(&self.buffer, 0);
        }
        Ok(())
    }
}

fn create_buffer(device: &ID3D11Device, capacity: u32) -> Result<ID3D11Buffer, GpuError> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: capacity.max(16),
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let mut buffer = None;
    unsafe { device.CreateBuffer(&desc, None, Some(&mut buffer)) }
        .map_err(|err| hresult("CreateBuffer", err))?;
    buffer.ok_or_else(|| GpuError::Windows("CreateBuffer returned no buffer".into()))
}

struct AtlasTexture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: u32,
}

/// One uploaded image, keyed by `(image_id, generation)` in the renderer.
struct ImageTexture {
    #[allow(dead_code)]
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
}

/// Device, pipelines and the atlas; draw into any render target view.
pub struct Renderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    solid_vs: ID3D11VertexShader,
    solid_ps: ID3D11PixelShader,
    solid_layout: ID3D11InputLayout,
    glyph_vs: ID3D11VertexShader,
    glyph_ps: ID3D11PixelShader,
    color_ps: ID3D11PixelShader,
    glyph_layout: ID3D11InputLayout,
    solid_buffer: VertexBuffer,
    glyph_buffer: VertexBuffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    atlas: Option<AtlasTexture>,
    color_atlas: Option<AtlasTexture>,
    images: HashMap<(u32, u64), ImageTexture>,
    atlas_generation: Option<u64>,
}

impl Renderer {
    /// Create a device, falling back to WARP when no hardware adapter works.
    pub fn new() -> Result<Renderer, GpuError> {
        let (device, context) = create_device()?;
        Renderer::from_device(device, context)
    }

    /// Build the pipelines on an existing device.
    pub fn from_device(
        device: ID3D11Device,
        context: ID3D11DeviceContext,
    ) -> Result<Renderer, GpuError> {
        let solid_vs_code = compile(SOLID_HLSL, s!("VSMain"), s!("vs_5_0"))?;
        let solid_ps_code = compile(SOLID_HLSL, s!("PSMain"), s!("ps_5_0"))?;
        let glyph_vs_code = compile(GLYPH_HLSL, s!("VSMain"), s!("vs_5_0"))?;
        let glyph_ps_code = compile(GLYPH_HLSL, s!("PSMain"), s!("ps_5_0"))?;
        let color_ps_code = compile(GLYPH_HLSL, s!("PSColor"), s!("ps_5_0"))?;

        let solid_vs = create_vertex_shader(&device, &solid_vs_code)?;
        let solid_ps = create_pixel_shader(&device, &solid_ps_code)?;
        let glyph_vs = create_vertex_shader(&device, &glyph_vs_code)?;
        let glyph_ps = create_pixel_shader(&device, &glyph_ps_code)?;
        let color_ps = create_pixel_shader(&device, &color_ps_code)?;

        let solid_layout = create_input_layout(
            &device,
            &[
                (
                    s!("POSITION"),
                    DXGI_FORMAT_R32G32_FLOAT,
                    std::mem::offset_of!(SolidVertex, x) as u32,
                ),
                (
                    s!("COLOR"),
                    DXGI_FORMAT_R32G32B32A32_FLOAT,
                    std::mem::offset_of!(SolidVertex, r) as u32,
                ),
            ],
            &solid_vs_code,
        )?;
        let glyph_layout = create_input_layout(
            &device,
            &[
                (
                    s!("POSITION"),
                    DXGI_FORMAT_R32G32_FLOAT,
                    std::mem::offset_of!(GlyphVertex, x) as u32,
                ),
                (
                    s!("TEXCOORD"),
                    DXGI_FORMAT_R32G32_FLOAT,
                    std::mem::offset_of!(GlyphVertex, u) as u32,
                ),
                (
                    s!("COLOR"),
                    DXGI_FORMAT_R32G32B32A32_FLOAT,
                    std::mem::offset_of!(GlyphVertex, r) as u32,
                ),
            ],
            &glyph_vs_code,
        )?;

        let sampler = create_sampler(&device)?;
        let blend = create_blend(&device)?;
        let raster = create_raster(&device)?;
        let solid_buffer = VertexBuffer::new(&device, 16 * 1024)?;
        let glyph_buffer = VertexBuffer::new(&device, 16 * 1024)?;

        Ok(Renderer {
            device,
            context,
            solid_vs,
            solid_ps,
            solid_layout,
            glyph_vs,
            glyph_ps,
            color_ps,
            glyph_layout,
            solid_buffer,
            glyph_buffer,
            sampler,
            blend,
            raster,
            atlas: None,
            color_atlas: None,
            images: HashMap::new(),
            atlas_generation: None,
        })
    }

    /// The device behind this renderer.
    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    /// The immediate context behind this renderer.
    pub fn context(&self) -> &ID3D11DeviceContext {
        &self.context
    }

    /// Draw `scene` into `target`, which is `width` x `height` pixels.
    pub fn draw(
        &mut self,
        target: &ID3D11RenderTargetView,
        width: u32,
        height: u32,
        ui: &Ui,
        scene: &Scene,
    ) -> Result<(), GpuError> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        self.sync_atlas(ui)?;
        self.sync_images(ui, scene)?;
        let image_batches = build_images(&scene.images, &self.images, width, height);

        let atlas_size = self.atlas.as_ref().map_or(1.0, |atlas| atlas.size as f32);
        let (solid_split, glyph_split) = scene.overlay.map_or(
            (scene.solids.len(), scene.glyphs.len()),
            |(solids, glyphs)| {
                (
                    solids.min(scene.solids.len()),
                    glyphs.min(scene.glyphs.len()),
                )
            },
        );
        // The base layer then the overlay one; each paints its solids before
        // its glyphs, so an overlay panel covers the text underneath it.
        // Colour glyphs are terminal content, so they stay in the base layer.
        let opacity = scene.opacity.clamp(0.0, 1.0);
        let batches: Vec<_> = [
            (
                &scene.solids[..solid_split],
                &scene.glyphs[..glyph_split],
                &scene.color_glyphs[..],
                opacity,
            ),
            (
                &scene.solids[solid_split..],
                &scene.glyphs[glyph_split..],
                &scene.color_glyphs[..0],
                1.0,
            ),
        ]
        .into_iter()
        .map(|(solids, glyphs, color_glyphs, opacity)| {
            (
                build_solids(solids, width, height, opacity),
                build_glyphs(glyphs, atlas_size, width, height),
                build_glyphs(color_glyphs, atlas_size, width, height),
            )
        })
        .collect();

        let [br, bg, bb, _] = color(scene.background);
        let clear = [br * opacity, bg * opacity, bb * opacity, opacity];
        let viewport = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: width as f32,
            Height: height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };

        unsafe {
            self.context
                .OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            self.context.RSSetViewports(Some(&[viewport]));
            self.context.RSSetState(Some(&self.raster));
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.ClearRenderTargetView(target, &clear);
            self.draw_background(width, height, scene)?;

            for (index, (solid_vertices, glyph_vertices, color_vertices)) in
                batches.iter().enumerate()
            {
                if index == 0 {
                    self.draw_images(&image_batches, GhosttyImageLayer::BelowBackground)?;
                }
                if !solid_vertices.is_empty() {
                    self.solid_buffer
                        .upload(&self.device, &self.context, solid_vertices)?;
                    self.context
                        .OMSetBlendState(Some(&self.blend), None, 0xFFFF_FFFF);
                    self.context.IASetInputLayout(Some(&self.solid_layout));
                    bind_vertex_buffer(&self.context, &self.solid_buffer, size_of::<SolidVertex>());
                    self.context.VSSetShader(Some(&self.solid_vs), None);
                    self.context.PSSetShader(Some(&self.solid_ps), None);
                    self.context.Draw(solid_vertices.len() as u32, 0);
                }

                if index == 0 {
                    self.draw_images(&image_batches, GhosttyImageLayer::BelowText)?;
                }

                if !glyph_vertices.is_empty() {
                    self.glyph_buffer
                        .upload(&self.device, &self.context, glyph_vertices)?;
                    self.context
                        .OMSetBlendState(Some(&self.blend), None, 0xFFFF_FFFF);
                    self.context.IASetInputLayout(Some(&self.glyph_layout));
                    bind_vertex_buffer(&self.context, &self.glyph_buffer, size_of::<GlyphVertex>());
                    self.context.VSSetShader(Some(&self.glyph_vs), None);
                    self.context.PSSetShader(Some(&self.glyph_ps), None);
                    if let Some(atlas) = &self.atlas {
                        self.context
                            .PSSetShaderResources(0, Some(&[Some(atlas.view.clone())]));
                    }
                    self.context
                        .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                    self.context.Draw(glyph_vertices.len() as u32, 0);
                }

                if !color_vertices.is_empty() {
                    self.glyph_buffer
                        .upload(&self.device, &self.context, color_vertices)?;
                    self.context
                        .OMSetBlendState(Some(&self.blend), None, 0xFFFF_FFFF);
                    self.context.IASetInputLayout(Some(&self.glyph_layout));
                    bind_vertex_buffer(&self.context, &self.glyph_buffer, size_of::<GlyphVertex>());
                    self.context.VSSetShader(Some(&self.glyph_vs), None);
                    self.context.PSSetShader(Some(&self.color_ps), None);
                    if let Some(atlas) = &self.color_atlas {
                        self.context
                            .PSSetShaderResources(0, Some(&[Some(atlas.view.clone())]));
                    }
                    self.context
                        .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                    self.context.Draw(color_vertices.len() as u32, 0);
                }

                if index == 0 {
                    self.draw_images(&image_batches, GhosttyImageLayer::AboveText)?;
                }
            }
        }
        Ok(())
    }

    fn sync_atlas(&mut self, ui: &Ui) -> Result<(), GpuError> {
        let refresh = self.atlas_generation != Some(ui.atlas_generation());
        sync_texture(
            &self.device,
            &self.context,
            &mut self.atlas,
            ui.atlas(),
            refresh,
        )?;
        sync_texture(
            &self.device,
            &self.context,
            &mut self.color_atlas,
            ui.color_atlas(),
            refresh,
        )?;
        self.atlas_generation = Some(ui.atlas_generation());
        Ok(())
    }

    /// Upload the images the scene references and drop the ones it doesn't.
    fn sync_images(&mut self, ui: &Ui, scene: &Scene) -> Result<(), GpuError> {
        let mut shown: HashSet<(u32, u64)> = HashSet::new();
        let mut keys: Vec<(u32, u64)> = scene
            .images
            .iter()
            .map(|quad| (quad.image_id, quad.generation))
            .collect();
        if let Some(quad) = &scene.background_image {
            keys.push((quad.image_id, quad.generation));
        }
        for key in keys {
            if !shown.insert(key) || self.images.contains_key(&key) {
                continue;
            }
            let Some(image) = ui.image_pixels(key.0, key.1) else {
                continue;
            };
            let (texture, view) = create_image_texture(&self.device, image)?;
            self.images.insert(
                key,
                ImageTexture {
                    texture,
                    view,
                    width: image.width,
                    height: image.height,
                },
            );
        }
        self.images.retain(|key, _| shown.contains(key));
        Ok(())
    }

    fn draw_background(&mut self, width: u32, height: u32, scene: &Scene) -> Result<(), GpuError> {
        let Some(quad) = scene.background_image else {
            return Ok(());
        };
        let key = (quad.image_id, quad.generation);
        let Some(texture) = self.images.get(&key) else {
            return Ok(());
        };
        if texture.width == 0 || texture.height == 0 {
            return Ok(());
        }
        let [sx, sy, sw, sh] = quad.source;
        let u0 = sx as f32 / texture.width as f32;
        let v0 = sy as f32 / texture.height as f32;
        let u1 = (sx + sw) as f32 / texture.width as f32;
        let v1 = (sy + sh) as f32 / texture.height as f32;
        let opacity = quad.opacity.clamp(0.0, 1.0);
        let mut vertices = Vec::with_capacity(6);
        push_quad(
            &mut vertices,
            width,
            height,
            quad.x,
            quad.y,
            quad.width,
            quad.height,
            |x, y, right, bottom| GlyphVertex {
                x,
                y,
                u: if right { u1 } else { u0 },
                v: if bottom { v1 } else { v0 },
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: opacity,
            },
        );
        self.glyph_buffer
            .upload(&self.device, &self.context, &vertices)?;
        unsafe {
            self.context
                .OMSetBlendState(Some(&self.blend), None, 0xFFFF_FFFF);
            self.context.IASetInputLayout(Some(&self.glyph_layout));
            bind_vertex_buffer(&self.context, &self.glyph_buffer, size_of::<GlyphVertex>());
            self.context.VSSetShader(Some(&self.glyph_vs), None);
            self.context.PSSetShader(Some(&self.color_ps), None);
            self.context
                .PSSetShaderResources(0, Some(&[Some(texture.view.clone())]));
            self.context
                .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.context.Draw(vertices.len() as u32, 0);
        }
        Ok(())
    }

    /// Draw every image batch of one layer.
    fn draw_images(
        &mut self,
        batches: &[(GhosttyImageLayer, (u32, u64), Vec<GlyphVertex>)],
        layer: GhosttyImageLayer,
    ) -> Result<(), GpuError> {
        for (batch_layer, key, vertices) in batches {
            if *batch_layer != layer || vertices.is_empty() {
                continue;
            }
            let Some(texture) = self.images.get(key) else {
                continue;
            };
            self.glyph_buffer
                .upload(&self.device, &self.context, vertices)?;
            unsafe {
                self.context
                    .OMSetBlendState(Some(&self.blend), None, 0xFFFF_FFFF);
                self.context.IASetInputLayout(Some(&self.glyph_layout));
                bind_vertex_buffer(&self.context, &self.glyph_buffer, size_of::<GlyphVertex>());
                self.context.VSSetShader(Some(&self.glyph_vs), None);
                self.context.PSSetShader(Some(&self.color_ps), None);
                self.context
                    .PSSetShaderResources(0, Some(&[Some(texture.view.clone())]));
                self.context
                    .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                self.context.Draw(vertices.len() as u32, 0);
            }
        }
        Ok(())
    }
}

/// Create the atlas texture when the size changed, otherwise refresh its
/// pixels when `refresh` says they moved.
fn sync_texture(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    current: &mut Option<AtlasTexture>,
    atlas: &tking_font::GlyphAtlas,
    refresh: bool,
) -> Result<(), GpuError> {
    let size = atlas.width();
    if current.as_ref().is_none_or(|texture| texture.size != size) {
        let (texture, view) = create_atlas(device, atlas)?;
        *current = Some(AtlasTexture {
            texture,
            view,
            size,
        });
        return Ok(());
    }
    if refresh && let Some(texture) = current {
        let pitch = size * atlas.channels() as u32;
        unsafe {
            context.UpdateSubresource(
                &texture.texture,
                0,
                None,
                atlas.pixels().as_ptr().cast(),
                pitch,
                pitch * atlas.height(),
            );
        }
    }
    Ok(())
}

/// A window swap chain plus the renderer that draws into it.
pub struct SwapChain {
    renderer: Renderer,
    swap_chain: IDXGISwapChain1,
    target: Option<ID3D11RenderTargetView>,
    width: u32,
    height: u32,
    /// DirectComposition objects presenting the swap chain to the window.
    _composition: Composition,
}

struct Composition {
    _device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

impl SwapChain {
    /// Create a device and a composition swap chain for `hwnd`.
    pub fn new(hwnd: isize, width: u32, height: u32) -> Result<SwapChain, GpuError> {
        let (device, context, swap_chain, composition) = create_swap_chain(hwnd, width, height)?;
        let renderer = Renderer::from_device(device, context)?;
        let mut chain = SwapChain {
            renderer,
            swap_chain,
            target: None,
            width,
            height,
            _composition: composition,
        };
        chain.target = Some(chain.create_target()?);
        Ok(chain)
    }

    /// Current target size in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Resize the swap chain buffers; a zero size is ignored.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), GpuError> {
        if width == 0 || height == 0 || (width == self.width && height == self.height) {
            return Ok(());
        }
        self.target = None;
        unsafe {
            self.swap_chain.ResizeBuffers(
                0,
                width,
                height,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )
        }
        .map_err(|err| hresult("ResizeBuffers", err))?;
        self.width = width;
        self.height = height;
        self.target = Some(self.create_target()?);
        Ok(())
    }

    /// Draw a scene into the back buffer.
    pub fn draw(&mut self, ui: &Ui, scene: &Scene) -> Result<(), GpuError> {
        let Some(target) = self.target.clone() else {
            return Ok(());
        };
        self.renderer
            .draw(&target, self.width, self.height, ui, scene)
    }

    /// Present the back buffer.
    ///
    /// No vsync interval: the UI thread must not block on the compositor, or
    /// input and PTY events queue behind a frame. DWM still paces the window.
    pub fn present(&self) -> Result<(), GpuError> {
        unsafe { self.swap_chain.Present(0, DXGI_PRESENT(0)) }
            .ok()
            .map_err(|err| hresult("Present", err))
    }

    fn create_target(&self) -> Result<ID3D11RenderTargetView, GpuError> {
        let buffer: ID3D11Texture2D =
            unsafe { self.swap_chain.GetBuffer(0) }.map_err(|err| hresult("GetBuffer", err))?;
        create_target_view(self.renderer.device(), &buffer)
    }
}

fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), GpuError> {
    let mut last_error = None;
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        match create_device_with(driver) {
            Ok(pair) => return Ok(pair),
            Err(err) => last_error = Some(err),
        }
    }
    Err(last_error.unwrap_or_else(|| GpuError::Windows("no D3D11 driver available".into())))
}

fn create_device_with(
    driver: D3D_DRIVER_TYPE,
) -> Result<(ID3D11Device, ID3D11DeviceContext), GpuError> {
    let levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE(std::ptr::null_mut()),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map_err(|err| hresult("D3D11CreateDevice", err))?;
    Ok((
        device.ok_or_else(|| GpuError::Windows("no D3D11 device".into()))?,
        context.ok_or_else(|| GpuError::Windows("no D3D11 context".into()))?,
    ))
}

fn create_swap_chain(
    hwnd: isize,
    width: u32,
    height: u32,
) -> Result<
    (
        ID3D11Device,
        ID3D11DeviceContext,
        IDXGISwapChain1,
        Composition,
    ),
    GpuError,
> {
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: BOOL(0),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: 0,
    };
    let mut last_error = None;
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let attempt = (|| {
            let (device, context) = create_device_with(driver)?;
            let dxgi_device: IDXGIDevice =
                device.cast().map_err(|err| hresult("IDXGIDevice", err))?;
            let factory: IDXGIFactory2 =
                unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }
                    .map_err(|err| hresult("CreateDXGIFactory2", err))?;
            let swap_chain =
                unsafe { factory.CreateSwapChainForComposition(&dxgi_device, &desc, None) }
                    .map_err(|err| hresult("CreateSwapChainForComposition", err))?;
            let composition_device: IDCompositionDevice =
                unsafe { DCompositionCreateDevice(&dxgi_device) }
                    .map_err(|err| hresult("DCompositionCreateDevice", err))?;
            let target = unsafe {
                composition_device
                    .CreateTargetForHwnd(HWND(hwnd as *mut core::ffi::c_void), BOOL(1))
            }
            .map_err(|err| hresult("CreateTargetForHwnd", err))?;
            let visual = unsafe { composition_device.CreateVisual() }
                .map_err(|err| hresult("CreateVisual", err))?;
            unsafe {
                visual
                    .SetContent(&swap_chain)
                    .map_err(|err| hresult("SetContent", err))?;
                target
                    .SetRoot(&visual)
                    .map_err(|err| hresult("SetRoot", err))?;
                composition_device
                    .Commit()
                    .map_err(|err| hresult("Commit", err))?;
            }
            Ok((
                device,
                context,
                swap_chain,
                Composition {
                    _device: composition_device,
                    _target: target,
                    _visual: visual,
                },
            ))
        })();
        match attempt {
            Ok(ok) => return Ok(ok),
            Err(err) => last_error = Some(err),
        }
    }
    Err(last_error.unwrap_or_else(|| GpuError::Windows("no swap chain".into())))
}

fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>, GpuError> {
    let mut code = None;
    let mut errors = None;
    let result = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(err) = result {
        let message = errors.map_or_else(String::new, |blob| blob_text(&blob));
        return Err(GpuError::Shader(format!("{err}: {message}")));
    }
    let blob = code.ok_or_else(|| GpuError::Shader("D3DCompile returned no bytecode".into()))?;
    let size = unsafe { blob.GetBufferSize() };
    let data = unsafe { blob.GetBufferPointer() }.cast::<u8>();
    // SAFETY: the blob owns `size` bytes until it is dropped at the end of
    // this function; the copy happens before that.
    Ok(unsafe { std::slice::from_raw_parts(data, size) }.to_vec())
}

fn blob_text(blob: &ID3DBlob) -> String {
    let size = unsafe { blob.GetBufferSize() };
    let data = unsafe { blob.GetBufferPointer() }.cast::<u8>();
    // SAFETY: same contract as in `compile`.
    let bytes = unsafe { std::slice::from_raw_parts(data, size) };
    String::from_utf8_lossy(bytes).into_owned()
}

fn create_vertex_shader(
    device: &ID3D11Device,
    code: &[u8],
) -> Result<ID3D11VertexShader, GpuError> {
    let mut shader = None;
    unsafe { device.CreateVertexShader(code, None, Some(&mut shader)) }
        .map_err(|err| hresult("CreateVertexShader", err))?;
    shader.ok_or_else(|| GpuError::Windows("no vertex shader".into()))
}

fn create_pixel_shader(device: &ID3D11Device, code: &[u8]) -> Result<ID3D11PixelShader, GpuError> {
    let mut shader = None;
    unsafe { device.CreatePixelShader(code, None, Some(&mut shader)) }
        .map_err(|err| hresult("CreatePixelShader", err))?;
    shader.ok_or_else(|| GpuError::Windows("no pixel shader".into()))
}

fn create_input_layout(
    device: &ID3D11Device,
    elements: &[(PCSTR, DXGI_FORMAT, u32)],
    code: &[u8],
) -> Result<ID3D11InputLayout, GpuError> {
    let descs: Vec<D3D11_INPUT_ELEMENT_DESC> = elements
        .iter()
        .map(|(name, format, offset)| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: *name,
            SemanticIndex: 0,
            Format: *format,
            InputSlot: 0,
            AlignedByteOffset: *offset,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        })
        .collect();
    let mut layout = None;
    unsafe { device.CreateInputLayout(&descs, code, Some(&mut layout)) }
        .map_err(|err| hresult("CreateInputLayout", err))?;
    layout.ok_or_else(|| GpuError::Windows("no input layout".into()))
}

fn create_sampler(device: &ID3D11Device) -> Result<ID3D11SamplerState, GpuError> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_POINT,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        BorderColor: [0.0; 4],
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
    };
    let mut sampler = None;
    unsafe { device.CreateSamplerState(&desc, Some(&mut sampler)) }
        .map_err(|err| hresult("CreateSamplerState", err))?;
    sampler.ok_or_else(|| GpuError::Windows("no sampler".into()))
}

fn create_blend(device: &ID3D11Device) -> Result<ID3D11BlendState, GpuError> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: BOOL(1),
        SrcBlend: D3D11_BLEND_ONE,
        DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: D3D11_BLEND_ONE,
        DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    let mut blend = None;
    unsafe { device.CreateBlendState(&desc, Some(&mut blend)) }
        .map_err(|err| hresult("CreateBlendState", err))?;
    blend.ok_or_else(|| GpuError::Windows("no blend state".into()))
}

fn create_raster(device: &ID3D11Device) -> Result<ID3D11RasterizerState, GpuError> {
    let desc = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        FrontCounterClockwise: BOOL(0),
        DepthBias: 0,
        DepthBiasClamp: 0.0,
        SlopeScaledDepthBias: 0.0,
        DepthClipEnable: BOOL(1),
        ScissorEnable: BOOL(0),
        MultisampleEnable: BOOL(0),
        AntialiasedLineEnable: BOOL(0),
    };
    let mut raster = None;
    unsafe { device.CreateRasterizerState(&desc, Some(&mut raster)) }
        .map_err(|err| hresult("CreateRasterizerState", err))?;
    raster.ok_or_else(|| GpuError::Windows("no rasterizer state".into()))
}

fn build_images(
    quads: &[ImageQuad],
    textures: &HashMap<(u32, u64), ImageTexture>,
    width: u32,
    height: u32,
) -> Vec<(GhosttyImageLayer, (u32, u64), Vec<GlyphVertex>)> {
    let mut batches: Vec<(GhosttyImageLayer, (u32, u64), Vec<GlyphVertex>)> = Vec::new();
    for quad in quads {
        let key = (quad.image_id, quad.generation);
        let Some(texture) = textures.get(&key) else {
            continue;
        };
        if texture.width == 0 || texture.height == 0 {
            continue;
        }
        let [sx, sy, sw, sh] = quad.source;
        let u0 = sx as f32 / texture.width as f32;
        let v0 = sy as f32 / texture.height as f32;
        let u1 = (sx + sw) as f32 / texture.width as f32;
        let v1 = (sy + sh) as f32 / texture.height as f32;
        let slot = batches
            .iter_mut()
            .find(|(layer, batch_key, _)| *layer == quad.layer && *batch_key == key);
        let vertices = match slot {
            Some((_, _, vertices)) => vertices,
            None => {
                batches.push((quad.layer, key, Vec::new()));
                &mut batches.last_mut().expect("just pushed a batch").2
            }
        };
        push_quad(
            vertices,
            width,
            height,
            quad.x,
            quad.y,
            quad.width,
            quad.height,
            |x, y, right, bottom| GlyphVertex {
                x,
                y,
                u: if right { u1 } else { u0 },
                v: if bottom { v1 } else { v0 },
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        );
    }
    batches
}

fn create_image_texture(
    device: &ID3D11Device,
    image: &tking_vt_sys::Image,
) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView), GpuError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: image.width,
        Height: image.height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let pitch = image.width * 4;
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: image.rgba.as_ptr().cast(),
        SysMemPitch: pitch,
        SysMemSlicePitch: pitch * image.height,
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
        .map_err(|err| hresult("CreateTexture2D", err))?;
    let texture = texture.ok_or_else(|| GpuError::Windows("no image texture".into()))?;
    let mut view = None;
    unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
        .map_err(|err| hresult("CreateShaderResourceView", err))?;
    let view = view.ok_or_else(|| GpuError::Windows("no image view".into()))?;
    Ok((texture, view))
}

fn create_atlas(
    device: &ID3D11Device,
    atlas: &tking_font::GlyphAtlas,
) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView), GpuError> {
    let size = atlas.width();
    let channels = atlas.channels() as u32;
    let format = match channels {
        4 => DXGI_FORMAT_R8G8B8A8_UNORM,
        _ => DXGI_FORMAT_R8_UNORM,
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size,
        Height: atlas.height(),
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let pitch = size * channels;
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: atlas.pixels().as_ptr().cast(),
        SysMemPitch: pitch,
        SysMemSlicePitch: pitch * atlas.height(),
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
        .map_err(|err| hresult("CreateTexture2D", err))?;
    let texture = texture.ok_or_else(|| GpuError::Windows("no atlas texture".into()))?;
    let mut view = None;
    unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
        .map_err(|err| hresult("CreateShaderResourceView", err))?;
    let view = view.ok_or_else(|| GpuError::Windows("no atlas view".into()))?;
    Ok((texture, view))
}

fn bind_vertex_buffer(context: &ID3D11DeviceContext, buffer: &VertexBuffer, stride: usize) {
    let binding = Some(buffer.buffer.clone());
    let stride = stride as u32;
    let offset = 0u32;
    unsafe {
        context.IASetVertexBuffers(0, 1, Some(&binding), Some(&stride), Some(&offset));
    }
}

fn color(rgb: tking_vt_sys::Rgb) -> [f32; 4] {
    [
        rgb.r as f32 / 255.0,
        rgb.g as f32 / 255.0,
        rgb.b as f32 / 255.0,
        1.0,
    ]
}

#[allow(clippy::too_many_arguments)]
fn push_quad<V>(
    vertices: &mut Vec<V>,
    width: u32,
    height: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    make: impl Fn(f32, f32, bool, bool) -> V,
) {
    let (x0, y0) = ndc(x, y, width, height);
    let (x1, y1) = ndc(x + w, y + h, width, height);
    vertices.push(make(x0, y0, false, false));
    vertices.push(make(x1, y0, true, false));
    vertices.push(make(x1, y1, true, true));
    vertices.push(make(x0, y0, false, false));
    vertices.push(make(x1, y1, true, true));
    vertices.push(make(x0, y1, false, true));
}

fn ndc(x: f32, y: f32, width: u32, height: u32) -> (f32, f32) {
    (x / width as f32 * 2.0 - 1.0, 1.0 - y / height as f32 * 2.0)
}

fn build_solids(quads: &[SolidQuad], width: u32, height: u32, opacity: f32) -> Vec<SolidVertex> {
    let mut vertices = Vec::with_capacity(quads.len() * 6);
    for quad in quads {
        let [r, g, b, a] = color(quad.color);
        let r = r * opacity;
        let g = g * opacity;
        let b = b * opacity;
        let a = a * opacity;
        push_quad(
            &mut vertices,
            width,
            height,
            quad.x,
            quad.y,
            quad.width,
            quad.height,
            |x, y, _, _| SolidVertex { x, y, r, g, b, a },
        );
    }
    vertices
}

fn build_glyphs(quads: &[GlyphQuad], atlas_size: f32, width: u32, height: u32) -> Vec<GlyphVertex> {
    let mut vertices = Vec::with_capacity(quads.len() * 6);
    for quad in quads {
        let [r, g, b, a] = color(quad.color);
        let u0 = quad.u / atlas_size;
        let v0 = quad.v / atlas_size;
        let u1 = (quad.u + quad.width) / atlas_size;
        let v1 = (quad.v + quad.height) / atlas_size;
        push_quad(
            &mut vertices,
            width,
            height,
            quad.x,
            quad.y,
            quad.width,
            quad.height,
            |x, y, right, bottom| GlyphVertex {
                x,
                y,
                u: if right { u1 } else { u0 },
                v: if bottom { v1 } else { v0 },
                r,
                g,
                b,
                a,
            },
        );
    }
    vertices
}

/// The interface the offscreen test uses to allocate a target texture.
pub fn create_target_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<ID3D11Texture2D, GpuError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|err| hresult("CreateTexture2D", err))?;
    texture.ok_or_else(|| GpuError::Windows("no target texture".into()))
}

/// Create a render target view for a texture.
pub fn create_target_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
) -> Result<ID3D11RenderTargetView, GpuError> {
    let mut view = None;
    unsafe { device.CreateRenderTargetView(texture, None, Some(&mut view)) }
        .map_err(|err| hresult("CreateRenderTargetView", err))?;
    view.ok_or_else(|| GpuError::Windows("no render target view".into()))
}

/// Copy a texture into a staging texture and read its pixels back as RGBA8.
pub fn read_pixels(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    texture: &ID3D11Texture2D,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, GpuError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut staging = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging)) }
        .map_err(|err| hresult("CreateTexture2D(staging)", err))?;
    let staging = staging.ok_or_else(|| GpuError::Windows("no staging texture".into()))?;
    unsafe { context.CopyResource(&staging, texture) };

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
        .map_err(|err| hresult("Map(staging)", err))?;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for row in 0..height {
        let source = unsafe {
            std::slice::from_raw_parts(
                mapped
                    .pData
                    .cast::<u8>()
                    .add((row * mapped.RowPitch) as usize),
                (width * 4) as usize,
            )
        };
        let start = (row * width * 4) as usize;
        pixels[start..start + source.len()].copy_from_slice(source);
    }
    unsafe { context.Unmap(&staging, 0) };
    Ok(pixels)
}
