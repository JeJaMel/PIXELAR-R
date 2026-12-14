// PIXELAR-R (Fase 2.4): Shader de Palette Swap por textura indexada (*_idx.png) + LUT K×1 (*_lut_*.png)
// Compatible con Unity 6 / Unity 2021.2+ Universal Render Pipeline (URP 2D).
//
// Uso rápido:
//   1. Exporta el Pack LUT desde PIXELAR-R dentro de `Assets/Sprites/PixelArt/`.
//      `PixelArtImporter.cs` configura automáticamente `*_idx.png` (Linear / sRGB Off, Point, Sin compresión)
//      y `*_lut_*.png` (NPOT = None, Point, Clamp, Sin compresión).
//   2. Crea un Material usando `Universal Render Pipeline/2D/PIXELAR Palette Swap`.
//   3. Asigna el Sprite `*_idx.png` al `SpriteRenderer` y arrastra cualquier `*_lut_<variante>.png`
//      al slot `Palette LUT` del Material (o cámbialo en runtime vía `MaterialPropertyBlock`).

Shader "Universal Render Pipeline/2D/PIXELAR Palette Swap"
{
    Properties
    {
        [PerRendererData] _MainTex ("Indexed Sprite (_idx)", 2D) = "white" {}
        _PaletteTex ("Palette LUT (Kx1)", 2D) = "white" {}
        _Color ("Tint", Color) = (1, 1, 1, 1)
        _FlashColor ("Hit Flash Color", Color) = (1, 1, 1, 1)
        _FlashAmount ("Hit Flash Amount", Range(0, 1)) = 0
    }

    SubShader
    {
        Tags
        {
            "Queue" = "Transparent"
            "RenderType" = "Transparent"
            "RenderPipeline" = "UniversalPipeline"
            "CanUseSpriteAtlas" = "True"
        }

        Blend SrcAlpha OneMinusSrcAlpha
        Cull Off
        ZWrite Off

        Pass
        {
            Name "Universal2D"
            Tags { "LightMode" = "Universal2D" }

            HLSLPROGRAM
            #pragma vertex vert
            #pragma fragment frag

            #include "Packages/com.unity.render-pipelines.universal/ShaderLibrary/Core.hlsl"

            struct Attributes
            {
                float3 positionOS : POSITION;
                float4 color      : COLOR;
                float2 uv         : TEXCOORD0;
            };

            struct Varyings
            {
                float4 positionCS : SV_POSITION;
                half4  color      : COLOR;
                float2 uv         : TEXCOORD0;
            };

            TEXTURE2D(_MainTex);
            SAMPLER(sampler_MainTex);
            TEXTURE2D(_PaletteTex);
            SAMPLER(sampler_PaletteTex);

            CBUFFER_START(UnityPerMaterial)
                float4 _MainTex_ST;
                float4 _PaletteTex_TexelSize;
                half4  _Color;
                half4  _FlashColor;
                half   _FlashAmount;
            CBUFFER_END

            Varyings vert(Attributes IN)
            {
                Varyings OUT;
                OUT.positionCS = TransformObjectToHClip(IN.positionOS);
                OUT.uv = TRANSFORM_TEX(IN.uv, _MainTex);
                OUT.color = IN.color * _Color;
                return OUT;
            }

            half4 frag(Varyings IN) : SV_Target
            {
                half4 idxSample = SAMPLE_TEXTURE2D(_MainTex, sampler_MainTex, IN.uv);
                clip(idxSample.a - 0.001h);

                // Canal R contiene el índice entero exacto [0..K-1] (textura lineal sRGB=false)
                float idx = floor(idxSample.r * 255.0 + 0.5);
                float lutU = (idx + 0.5) * _PaletteTex_TexelSize.x;
                half4 palColor = SAMPLE_TEXTURE2D(_PaletteTex, sampler_PaletteTex, float2(lutU, 0.5));

                half3 finalRgb = lerp(palColor.rgb * IN.color.rgb, _FlashColor.rgb, _FlashAmount);
                return half4(finalRgb, idxSample.a * IN.color.a);
            }
            ENDHLSL
        }

        Pass
        {
            Name "SpriteUnlitFallback"
            Tags { "LightMode" = "SRPDefaultUnlit" }

            HLSLPROGRAM
            #pragma vertex vert
            #pragma fragment frag

            #include "Packages/com.unity.render-pipelines.universal/ShaderLibrary/Core.hlsl"

            struct Attributes
            {
                float3 positionOS : POSITION;
                float4 color      : COLOR;
                float2 uv         : TEXCOORD0;
            };

            struct Varyings
            {
                float4 positionCS : SV_POSITION;
                half4  color      : COLOR;
                float2 uv         : TEXCOORD0;
            };

            TEXTURE2D(_MainTex);
            SAMPLER(sampler_MainTex);
            TEXTURE2D(_PaletteTex);
            SAMPLER(sampler_PaletteTex);

            CBUFFER_START(UnityPerMaterial)
                float4 _MainTex_ST;
                float4 _PaletteTex_TexelSize;
                half4  _Color;
                half4  _FlashColor;
                half   _FlashAmount;
            CBUFFER_END

            Varyings vert(Attributes IN)
            {
                Varyings OUT;
                OUT.positionCS = TransformObjectToHClip(IN.positionOS);
                OUT.uv = TRANSFORM_TEX(IN.uv, _MainTex);
                OUT.color = IN.color * _Color;
                return OUT;
            }

            half4 frag(Varyings IN) : SV_Target
            {
                half4 idxSample = SAMPLE_TEXTURE2D(_MainTex, sampler_MainTex, IN.uv);
                clip(idxSample.a - 0.001h);

                float idx = floor(idxSample.r * 255.0 + 0.5);
                float lutU = (idx + 0.5) * _PaletteTex_TexelSize.x;
                half4 palColor = SAMPLE_TEXTURE2D(_PaletteTex, sampler_PaletteTex, float2(lutU, 0.5));

                half3 finalRgb = lerp(palColor.rgb * IN.color.rgb, _FlashColor.rgb, _FlashAmount);
                return half4(finalRgb, idxSample.a * IN.color.a);
            }
            ENDHLSL
        }
    }
}
