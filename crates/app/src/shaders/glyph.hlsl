Texture2D<float> atlas : register(t0);
Texture2D<float4> color_atlas : register(t0);
SamplerState glyph_sampler : register(s0);

struct VsIn {
    float2 pos : POSITION;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
};

struct PsIn {
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
};

float3 srgb_to_linear(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4);
}

PsIn VSMain(VsIn input) {
    PsIn output;
    output.pos = float4(input.pos, 0.0, 1.0);
    output.uv = input.uv;
    output.color = input.color;
    return output;
}

float4 PSMain(PsIn input) : SV_Target {
    float coverage = atlas.Sample(glyph_sampler, input.uv);
    float alpha = input.color.a * coverage;
    return float4(input.color.rgb * alpha, alpha);
}

float4 PSColor(PsIn input) : SV_Target {
    float4 c = color_atlas.Sample(glyph_sampler, input.uv);
    float alpha = c.a * input.color.a;
    return float4(c.rgb * alpha, alpha);
}
