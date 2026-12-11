// Fase 4: Auto-importador Pixel Art para Unity 6 (compatible con Unity 2021.2+ / Unity 6000.x).
// Instalación:
//   1. Copia este archivo en `Assets/Editor/PixelArtImporter.cs` dentro de tu proyecto Unity 2D.
//   2. Asegúrate de tener el paquete `2D Sprite` (com.unity.2d.sprite) instalado (viene incluido en plantillas 2D).
//   3. Coloca tus PNG exportados desde Pixelar dentro de una carpeta llamada `PixelArt` (ej. `Assets/Sprites/PixelArt/`).
//
// Qué hace automáticamente:
//   - Configura Filter Mode = Point, Compression = None, Mipmaps = Off y Pixels Per Unit = 64.
//   - Si el archivo sigue el patrón `*_sheet_<N>x<M>.png` (ej. `spr_knight_walk_sheet_4x1.png`),
//     activa Sprite Mode = Multiple y corta automáticamente la grilla N columnas x M filas
//     con pivote en Bottom-Center (0.5, 0.0) para animaciones sin saltos.

#if UNITY_EDITOR
using System;
using System.Collections.Generic;
using System.IO;
using System.Text.RegularExpressions;
using UnityEditor;
using UnityEngine;
#if UNITY_2021_2_OR_NEWER
using UnityEditor.U2D.Sprites;
#endif

public class PixelArtImporter : AssetPostprocessor
{
    private const float DefaultPixelsPerUnit = 64f;
    private static readonly Regex SheetPattern = new Regex(
        @"_sheet_(\d+)x(\d+)$",
        RegexOptions.IgnoreCase | RegexOptions.Compiled
    );

    private bool IsTargetPixelArtAsset()
    {
        return assetPath.IndexOf("PixelArt", StringComparison.OrdinalIgnoreCase) >= 0;
    }

    private void OnPreprocessTexture()
    {
        if (!IsTargetPixelArtAsset())
            return;

        var importer = (TextureImporter)assetImporter;
        importer.textureType = TextureImporterType.Sprite;
        importer.spritePixelsPerUnit = DefaultPixelsPerUnit;
        importer.filterMode = FilterMode.Point;
        importer.textureCompression = TextureImporterCompression.Uncompressed;
        importer.mipmapEnabled = false;
        importer.alphaIsTransparency = true;
        string fileNameNoExt = Path.GetFileNameWithoutExtension(assetPath);
        bool isTileable = fileNameNoExt.EndsWith("_tile", StringComparison.OrdinalIgnoreCase);
        importer.wrapMode = isTileable ? TextureWrapMode.Repeat : TextureWrapMode.Clamp;

        Match sheetMatch = SheetPattern.Match(fileNameNoExt);

        if (sheetMatch.Success)
        {
            int cols = Mathf.Max(1, int.Parse(sheetMatch.Groups[1].Value));
            int rows = Mathf.Max(1, int.Parse(sheetMatch.Groups[2].Value));
            importer.spriteImportMode = SpriteImportMode.Multiple;
            SliceSpriteSheet(importer, fileNameNoExt, cols, rows);
        }
        else
        {
            importer.spriteImportMode = SpriteImportMode.Single;
            ApplySingleSpritePivot(importer, fileNameNoExt);
        }
    }

    private static void ApplySingleSpritePivot(TextureImporter importer, string fileNameNoExt)
    {
        bool isCenteredItem =
            fileNameNoExt.StartsWith("bg_", StringComparison.OrdinalIgnoreCase) ||
            fileNameNoExt.IndexOf("background", StringComparison.OrdinalIgnoreCase) >= 0 ||
            fileNameNoExt.IndexOf("landscape", StringComparison.OrdinalIgnoreCase) >= 0 ||
            fileNameNoExt.IndexOf("item", StringComparison.OrdinalIgnoreCase) >= 0 ||
            fileNameNoExt.IndexOf("icon", StringComparison.OrdinalIgnoreCase) >= 0 ||
            fileNameNoExt.IndexOf("proj", StringComparison.OrdinalIgnoreCase) >= 0;

        var settings = new TextureImporterSettings();
        importer.ReadTextureSettings(settings);
        settings.spriteAlignment = isCenteredItem
            ? (int)SpriteAlignment.Center
            : (int)SpriteAlignment.BottomCenter;
        settings.spritePivot = isCenteredItem
            ? new Vector2(0.5f, 0.5f)
            : new Vector2(0.5f, 0.0f);
        importer.SetTextureSettings(settings);
    }

    private static void SliceSpriteSheet(
        TextureImporter importer,
        string baseName,
        int cols,
        int rows
    )
    {
#if UNITY_2021_2_OR_NEWER
        importer.GetSourceTextureWidthAndHeight(out int texWidth, out int texHeight);
        if (texWidth <= 0 || texHeight <= 0)
            return;

        float cellWidth = (float)texWidth / cols;
        float cellHeight = (float)texHeight / rows;

        var factories = new SpriteDataProviderFactories();
        factories.Init();
        ISpriteEditorDataProvider dataProvider = factories.GetSpriteEditorDataProviderFromObject(importer);
        if (dataProvider == null)
            return;

        dataProvider.InitSpriteEditorDataProvider();

        var rects = new List<SpriteRect>(cols * rows);
        int index = 0;

        // Ordenar de arriba hacia abajo y de izquierda a derecha (convención de Unity)
        for (int row = 0; row < rows; row++)
        {
            float y = texHeight - (row + 1) * cellHeight;
            for (int col = 0; col < cols; col++)
            {
                float x = col * cellWidth;
                rects.Add(new SpriteRect
                {
                    name = $"{baseName}_{index}",
                    spriteID = GUID.Generate(),
                    rect = new Rect(x, y, cellWidth, cellHeight),
                    alignment = SpriteAlignment.BottomCenter,
                    pivot = new Vector2(0.5f, 0.0f),
                    border = Vector4.zero
                });
                index++;
            }
        }

        dataProvider.SetSpriteRects(rects.ToArray());
        dataProvider.Apply();
#endif
    }
}
#endif
