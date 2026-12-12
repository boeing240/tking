struct VsIn {
    float2 pos : POSITION;
    float4 color : COLOR;
};

struct PsIn {
    float4 pos : SV_Position;
    float4 color : COLOR;
};

PsIn VSMain(VsIn input) {
    PsIn output;
    output.pos = float4(input.pos, 0.0, 1.0);
    output.color = input.color;
    return output;
}

float4 PSMain(PsIn input) : SV_Target {
    return input.color;
}
