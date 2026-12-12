struct VsIn {
    float2 pos : POSITION;
    float4 color : COLOR;
};

struct PsIn {
    float4 pos : SV_Position;
    float4 color : COLOR;
};

float3 srgb_to_linear(float3 c) {
    return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4);
}

PsIn VSMain(VsIn input) {
    PsIn output;
    output.pos = float4(input.pos, 0.0, 1.0);
    output.color = float4(srgb_to_linear(input.color.rgb), input.color.a);
    return output;
}

float4 PSMain(PsIn input) : SV_Target {
    return input.color;
}
