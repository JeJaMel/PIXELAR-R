// PIXELAR-R (Fase 2.4): Shader de Palette Swap (Textura Indexada *_idx.png + LUT Kx1 *_lut_*.png)
// Compatible con Godot 4 (CanvasItem / Sprite2D / AnimatedSprite2D).
//
// Uso:
//   1. Asigna la textura `*_idx.png` a tu Sprite2D (Texture Filter = Nearest).
//   2. Crea un ShaderMaterial con este shader y asigna cualquier `*_lut_<variante>.png` a `palette_tex`.
//   3. Usa `flash_amount` (0..1) para hit-flash instantáneo al recibir daño.

shader_type canvas_item;

uniform sampler2D palette_tex : filter_nearest, repeat_disable;
uniform vec4 flash_color : source_color = vec4(1.0, 1.0, 1.0, 1.0);
uniform float flash_amount : hint_range(0.0, 1.0) = 0.0;

void fragment() {
	vec4 idx_sample = texture(TEXTURE, UV);
	if (idx_sample.a <= 0.001) {
		discard;
	}

	int idx = int(floor(idx_sample.r * 255.0 + 0.5));
	int pal_width = max(1, textureSize(palette_tex, 0).x);
	vec4 pal_col = texelFetch(palette_tex, ivec2(clamp(idx, 0, pal_width - 1), 0), 0);

	vec3 final_rgb = mix(pal_col.rgb * COLOR.rgb, flash_color.rgb, flash_amount);
	COLOR = vec4(final_rgb, idx_sample.a * COLOR.a);
}
