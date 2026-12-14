// Fase 4: Auto-importador Pixel Art para Unity 6 (compatible con Unity 2021.2+ / Unity 6000.x).
// Instalación:
//   1. Copia este archivo en `Assets/Editor/PixelArtImporter.cs` dentro de tu proyecto Unity 2D.
//   2. Asegúrate de tener el paquete `2D Sprite` (com.unity.2d.sprite) instalado (viene incluido en plantillas 2D).
//   3. Coloca tus PNG exportados desde Pixelar dentro de una carpeta llamada `PixelArt` (ej. `Assets/Sprites/PixelArt/`).
//
// Qué hace automáticamente:
//   - Configura Filter Mode = Point, Compression = None, Mipmaps = Off y Pixels Per Unit = 64.
//   - Si el archivo sigue el patrón `*_sheet_<N>x<M>.png` (ej. `spr_knight_walk_sheet_4x1.png`),
//     activa Sprite Mode = Multiple, corta la grilla N×M con pivote Bottom-Center (0.5, 0.0)
//     y preserva los `spriteID` existentes al reimportar para no romper AnimationClips ni Prefabs.
//   - Detecta mapas secundarios URP 2D exportados por PIXELAR-R:
//     * `*_n.png` -> importa como NormalMap lineal Point sin compresión y lo enlaza como `_NormalMap`.
//     * `*_e.png` -> importa como máscara sRGB Point sin compresión y lo enlaza como `_MaskTex` y `_EmissionMap`.
//   - Lee sidecars `*.anim.json` junto a Sprite Sheets (grillas `cols×rows`):
//     * Aplica PPU, pivote y `frame_count` exacto (omite celdas vacías al final de grillas 2D).
//     * Crea o actualiza in-place los `AnimationClip` (`.anim`) preservando su GUID en AnimatorControllers.
//   - Configura packs de Palette Swap:
//     * `*_idx.png` -> Sprite lineal (`sRGB = false`) para conservar índices exactos `0..255`.
//     * `*_lut_*.png` -> Textura `K×1` con `NPOT = None`, `Point`, `Clamp` y sin compresión.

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

    [Serializable]
    private class PixelarAnimClipTag
    {
        public string name;
        public int from;
        public int to;
        public int fps;
        public bool loop_time;
    }

    [Serializable]
    private class PixelarSheetMetadata
    {
        public int version;
        public string sheet_filename;
        public int frame_count;
        public int cols;
        public int rows;
        public int frame_width;
        public int frame_height;
        public int pixels_per_unit;
        public float pivot_x;
        public float pivot_y;
        public int fps;
        public bool loop_time;
        public PixelarAnimClipTag[] clips;
    }

    private static PixelarSheetMetadata TryLoadAnimMetadataForSheet(string sheetAssetPath)
    {
        if (string.IsNullOrEmpty(sheetAssetPath))
            return null;

        string metaPath = Path.ChangeExtension(sheetAssetPath, null) + ".anim.json";
        if (!File.Exists(metaPath))
            return null;

        try
        {
            string json = File.ReadAllText(metaPath);
            if (string.IsNullOrWhiteSpace(json))
                return null;
            return JsonUtility.FromJson<PixelarSheetMetadata>(json);
        }
        catch (Exception ex)
        {
            Debug.LogWarning($"[PIXELAR-R] No se pudo leer sidecar '{metaPath}': {ex.Message}");
            return null;
        }
    }

    private static bool IsPixelArtPath(string path)
    {
        return !string.IsNullOrEmpty(path) &&
               path.IndexOf("PixelArt", StringComparison.OrdinalIgnoreCase) >= 0;
    }

    private bool IsTargetPixelArtAsset()
    {
        return IsPixelArtPath(assetPath);
    }

    private static bool IsSecondaryMapStem(string stem, out bool isNormal, out string baseStem)
    {
        isNormal = false;
        baseStem = stem;
        if (string.IsNullOrEmpty(stem) || stem.Length <= 2)
            return false;

        if (stem.EndsWith("_n", StringComparison.OrdinalIgnoreCase))
        {
            isNormal = true;
            baseStem = stem.Substring(0, stem.Length - 2);
            return true;
        }
        if (stem.EndsWith("_e", StringComparison.OrdinalIgnoreCase))
        {
            isNormal = false;
            baseStem = stem.Substring(0, stem.Length - 2);
            return true;
        }
        return false;
    }

    private static bool IsLutPaletteStem(string stem)
    {
        return !string.IsNullOrEmpty(stem) &&
               (stem.IndexOf("_lut_", StringComparison.OrdinalIgnoreCase) >= 0 ||
                stem.EndsWith("_lut", StringComparison.OrdinalIgnoreCase));
    }

    private void OnPreprocessTexture()
    {
        if (!IsTargetPixelArtAsset())
            return;

        var importer = (TextureImporter)assetImporter;
        string fileNameNoExt = Path.GetFileNameWithoutExtension(assetPath);

        // Paletas LUT K×1 para Palette Swap (*_lut_*.png): NPOT = None obligatorio para no escalar a potencia de 2
        if (IsLutPaletteStem(fileNameNoExt))
        {
            importer.textureType = TextureImporterType.Default;
            importer.sRGBTexture = true;
            importer.alphaIsTransparency = false;
            importer.filterMode = FilterMode.Point;
            importer.textureCompression = TextureImporterCompression.Uncompressed;
            importer.mipmapEnabled = false;
            importer.wrapMode = TextureWrapMode.Clamp;
            importer.npotScale = TextureImporterNPOTScale.None;
            return;
        }

        // Mapas secundarios URP 2D (*_n.png = Normal Map, *_e.png = Emission / Light Mask)
        if (IsSecondaryMapStem(fileNameNoExt, out bool isNormalMap, out string baseStem))
        {
            bool baseIsTileable = baseStem.EndsWith("_tile", StringComparison.OrdinalIgnoreCase);
            importer.filterMode = FilterMode.Point;
            importer.textureCompression = TextureImporterCompression.Uncompressed;
            importer.mipmapEnabled = false;
            importer.wrapMode = baseIsTileable ? TextureWrapMode.Repeat : TextureWrapMode.Clamp;

            if (isNormalMap)
            {
                importer.textureType = TextureImporterType.NormalMap;
                importer.convertToNormalmap = false;
                importer.sRGBTexture = false;
            }
            else
            {
                importer.textureType = TextureImporterType.Default;
                importer.sRGBTexture = true;
                importer.alphaIsTransparency = false;
            }
            return;
        }

        // Texturas indexadas (*_idx.png): deben mantenerse lineales (sRGB = false) para índices exactos 0..255
        bool isIndexedSprite = fileNameNoExt.Length > 4 &&
                               fileNameNoExt.EndsWith("_idx", StringComparison.OrdinalIgnoreCase);
        string logicalStem = isIndexedSprite
            ? fileNameNoExt.Substring(0, fileNameNoExt.Length - 4)
            : fileNameNoExt;

        importer.textureType = TextureImporterType.Sprite;
        importer.spritePixelsPerUnit = DefaultPixelsPerUnit;
        importer.sRGBTexture = !isIndexedSprite;
        importer.filterMode = FilterMode.Point;
        importer.textureCompression = TextureImporterCompression.Uncompressed;
        importer.mipmapEnabled = false;
        importer.alphaIsTransparency = true;
        importer.npotScale = TextureImporterNPOTScale.None;
        bool isTileable = logicalStem.EndsWith("_tile", StringComparison.OrdinalIgnoreCase);
        importer.wrapMode = isTileable ? TextureWrapMode.Repeat : TextureWrapMode.Clamp;

        Match sheetMatch = SheetPattern.Match(logicalStem);

        if (sheetMatch.Success)
        {
            int cols = Mathf.Max(1, int.Parse(sheetMatch.Groups[1].Value));
            int rows = Mathf.Max(1, int.Parse(sheetMatch.Groups[2].Value));
            string metaLookupPath = isIndexedSprite
                ? (Path.GetDirectoryName(assetPath)?.Replace('\\', '/') is string d && !string.IsNullOrEmpty(d)
                    ? $"{d}/{logicalStem}.png"
                    : $"{logicalStem}.png")
                : assetPath;
            PixelarSheetMetadata animMeta = TryLoadAnimMetadataForSheet(metaLookupPath);
            if (animMeta != null && animMeta.pixels_per_unit > 0)
            {
                importer.spritePixelsPerUnit = animMeta.pixels_per_unit;
            }
            importer.spriteImportMode = SpriteImportMode.Multiple;
            SliceSpriteSheet(importer, fileNameNoExt, cols, rows, animMeta);
        }
        else
        {
            importer.spriteImportMode = SpriteImportMode.Single;
            ApplySingleSpritePivot(importer, logicalStem);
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
        int rows,
        PixelarSheetMetadata animMeta = null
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

        // Preservar spriteID (GUID) y border previos para no romper AnimationClips, SpriteRenderers ni Prefabs al reimportar.
        SpriteRect[] existingRects = dataProvider.GetSpriteRects() ?? Array.Empty<SpriteRect>();
        var existingByName = new Dictionary<string, SpriteRect>(existingRects.Length, StringComparer.Ordinal);
        foreach (SpriteRect existing in existingRects)
        {
            if (existing != null && !string.IsNullOrEmpty(existing.name) && !existingByName.ContainsKey(existing.name))
            {
                existingByName[existing.name] = existing;
            }
        }

        int gridCapacity = cols * rows;
        int totalFrames = (animMeta != null && animMeta.frame_count > 0)
            ? Mathf.Min(gridCapacity, animMeta.frame_count)
            : gridCapacity;

        Vector2 framePivot = animMeta != null
            ? new Vector2(animMeta.pivot_x, animMeta.pivot_y)
            : new Vector2(0.5f, 0.0f);
        SpriteAlignment frameAlignment = ResolveSpriteAlignment(framePivot);

        var reservedByExactName = new HashSet<GUID>();
        for (int i = 0; i < totalFrames; i++)
        {
            if (existingByName.TryGetValue($"{baseName}_{i}", out SpriteRect exact) && !exact.spriteID.Empty())
            {
                reservedByExactName.Add(exact.spriteID);
            }
        }

        var usedIds = new HashSet<GUID>();
        var rects = new List<SpriteRect>(totalFrames);
        var nameFileIdPairs = new List<SpriteNameFileIdPair>(totalFrames);
        int index = 0;

        // Ordenar de arriba hacia abajo y de izquierda a derecha (convención de Unity)
        for (int row = 0; row < rows && index < totalFrames; row++)
        {
            float y = texHeight - (row + 1) * cellHeight;
            for (int col = 0; col < cols && index < totalFrames; col++)
            {
                float x = col * cellWidth;
                string spriteName = $"{baseName}_{index}";

                SpriteRect matched = null;
                if (existingByName.TryGetValue(spriteName, out SpriteRect byName) && !byName.spriteID.Empty() && usedIds.Add(byName.spriteID))
                {
                    matched = byName;
                }
                else if (index < existingRects.Length)
                {
                    // Fallback posicional si el archivo fue renombrado, sin robar IDs reservados por nombre exacto
                    SpriteRect byIndex = existingRects[index];
                    if (byIndex != null && !byIndex.spriteID.Empty() && !reservedByExactName.Contains(byIndex.spriteID) && usedIds.Add(byIndex.spriteID))
                    {
                        matched = byIndex;
                    }
                }

                GUID spriteId = matched != null ? matched.spriteID : GUID.Generate();
                Vector4 border = matched != null ? matched.border : Vector4.zero;

                rects.Add(new SpriteRect
                {
                    name = spriteName,
                    spriteID = spriteId,
                    rect = new Rect(x, y, cellWidth, cellHeight),
                    alignment = frameAlignment,
                    pivot = framePivot,
                    border = border
                });
                nameFileIdPairs.Add(new SpriteNameFileIdPair(spriteName, spriteId));
                index++;
            }
        }

        dataProvider.SetSpriteRects(rects.ToArray());

        ISpriteNameFileIdDataProvider nameFileIdProvider = dataProvider.GetDataProvider<ISpriteNameFileIdDataProvider>();
        if (nameFileIdProvider != null)
        {
            nameFileIdProvider.SetNameFileIdPairs(nameFileIdPairs);
        }

        dataProvider.Apply();
#endif
    }

    private static SpriteAlignment ResolveSpriteAlignment(Vector2 pivot)
    {
        if (Mathf.Approximately(pivot.x, 0.5f) && Mathf.Approximately(pivot.y, 0.5f))
            return SpriteAlignment.Center;
        if (Mathf.Approximately(pivot.x, 0.5f) && Mathf.Approximately(pivot.y, 0.0f))
            return SpriteAlignment.BottomCenter;
        return SpriteAlignment.Custom;
    }

    private static void OnPostprocessAllAssets(
        string[] importedAssets,
        string[] deletedAssets,
        string[] movedAssets,
        string[] movedFromAssetPaths
    )
    {
#if UNITY_2021_2_OR_NEWER
        var baseSpritesToSync = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var animSheetsToSync = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        CollectAssetsToSync(importedAssets, baseSpritesToSync, animSheetsToSync);
        CollectAssetsToSync(deletedAssets, baseSpritesToSync, animSheetsToSync);
        CollectAssetsToSync(movedAssets, baseSpritesToSync, animSheetsToSync);

        if (baseSpritesToSync.Count > 0)
        {
            var factories = new SpriteDataProviderFactories();
            factories.Init();

            foreach (string basePath in baseSpritesToSync)
            {
                SyncSecondaryTexturesForSprite(factories, basePath);
            }
        }

        bool anyAnimChanged = false;
        foreach (string sheetPath in animSheetsToSync)
        {
            if (SyncAnimationClipsForSheet(sheetPath))
                anyAnimChanged = true;
        }

        if (anyAnimChanged)
        {
            AssetDatabase.SaveAssets();
        }
#endif
    }

#if UNITY_2021_2_OR_NEWER
    private static void CollectAssetsToSync(
        string[] paths,
        HashSet<string> baseSprites,
        HashSet<string> animSheets
    )
    {
        if (paths == null)
            return;

        foreach (string rawPath in paths)
        {
            if (!IsPixelArtPath(rawPath))
                continue;

            string norm = rawPath.Replace('\\', '/');

            if (norm.EndsWith(".anim.json", StringComparison.OrdinalIgnoreCase))
            {
                string candidatePng = norm.Substring(0, norm.Length - ".anim.json".Length) + ".png";
                if (File.Exists(candidatePng))
                    animSheets.Add(candidatePng);
                continue;
            }

            if (!norm.EndsWith(".png", StringComparison.OrdinalIgnoreCase))
                continue;

            string dir = Path.GetDirectoryName(norm)?.Replace('\\', '/') ?? string.Empty;
            string stem = Path.GetFileNameWithoutExtension(norm);

            if (IsLutPaletteStem(stem))
                continue;

            if (IsSecondaryMapStem(stem, out _, out string baseStem))
            {
                string candidateBase = string.IsNullOrEmpty(dir) ? $"{baseStem}.png" : $"{dir}/{baseStem}.png";
                if (File.Exists(candidateBase))
                    baseSprites.Add(candidateBase);
            }
            else if (File.Exists(norm))
            {
                baseSprites.Add(norm);
                if (SheetPattern.IsMatch(stem))
                {
                    string metaPath = Path.ChangeExtension(norm, null) + ".anim.json";
                    if (File.Exists(metaPath))
                        animSheets.Add(norm);
                }
            }
        }
    }

    private static void SyncSecondaryTexturesForSprite(SpriteDataProviderFactories factories, string basePath)
    {
        var baseImporter = AssetImporter.GetAtPath(basePath) as TextureImporter;
        if (baseImporter == null || baseImporter.textureType != TextureImporterType.Sprite)
            return;

        string dir = Path.GetDirectoryName(basePath)?.Replace('\\', '/') ?? string.Empty;
        string stem = Path.GetFileNameWithoutExtension(basePath);
        string prefix = string.IsNullOrEmpty(dir) ? stem : $"{dir}/{stem}";

        Texture2D normalTex = AssetDatabase.LoadAssetAtPath<Texture2D>($"{prefix}_n.png");
        Texture2D emissionTex = AssetDatabase.LoadAssetAtPath<Texture2D>($"{prefix}_e.png");

        ISpriteEditorDataProvider dataProvider = factories.GetSpriteEditorDataProviderFromObject(baseImporter);
        ISecondaryTextureDataProvider secProvider = dataProvider != null
            ? dataProvider.GetDataProvider<ISecondaryTextureDataProvider>()
            : null;

        if (dataProvider != null)
            dataProvider.InitSpriteEditorDataProvider();

        SecondarySpriteTexture[] current = (secProvider != null ? secProvider.textures : baseImporter.secondarySpriteTextures)
            ?? Array.Empty<SecondarySpriteTexture>();

        // Preservar cualquier Secondary Texture personalizada ajena a PIXELAR-R
        var desired = new List<SecondarySpriteTexture>(current.Length + 3);
        foreach (SecondarySpriteTexture entry in current)
        {
            if (entry.texture == null || string.IsNullOrEmpty(entry.name))
                continue;
            if (string.Equals(entry.name, "_NormalMap", StringComparison.Ordinal) ||
                string.Equals(entry.name, "_MaskTex", StringComparison.Ordinal) ||
                string.Equals(entry.name, "_EmissionMap", StringComparison.Ordinal))
            {
                continue;
            }
            desired.Add(entry);
        }

        if (normalTex != null)
        {
            desired.Add(new SecondarySpriteTexture { name = "_NormalMap", texture = normalTex });
        }
        if (emissionTex != null)
        {
            // _MaskTex funciona directo con URP 2D Sprite-Lit-Default; _EmissionMap con Shader Graphs 2D Lit
            desired.Add(new SecondarySpriteTexture { name = "_MaskTex", texture = emissionTex });
            desired.Add(new SecondarySpriteTexture { name = "_EmissionMap", texture = emissionTex });
        }

        SecondarySpriteTexture[] desiredArr = desired.ToArray();
        if (AreSecondaryTexturesEqual(current, desiredArr))
            return;

        if (secProvider != null)
        {
            secProvider.textures = desiredArr;
            dataProvider.Apply();
        }
        else
        {
            baseImporter.secondarySpriteTextures = desiredArr;
        }

        baseImporter.SaveAndReimport();
    }

    private static bool AreSecondaryTexturesEqual(SecondarySpriteTexture[] a, SecondarySpriteTexture[] b)
    {
        if (a.Length != b.Length)
            return false;

        for (int i = 0; i < a.Length; i++)
        {
            if (!string.Equals(a[i].name, b[i].name, StringComparison.Ordinal) || a[i].texture != b[i].texture)
                return false;
        }
        return true;
    }

    private static bool SyncAnimationClipsForSheet(string sheetAssetPath)
    {
        PixelarSheetMetadata meta = TryLoadAnimMetadataForSheet(sheetAssetPath);
        if (meta == null)
            return false;

        UnityEngine.Object[] subAssets = AssetDatabase.LoadAllAssetsAtPath(sheetAssetPath);
        if (subAssets == null || subAssets.Length == 0)
            return false;

        string sheetStem = Path.GetFileNameWithoutExtension(sheetAssetPath);
        var spritesByIndex = new Dictionary<int, Sprite>();
        string prefix = sheetStem + "_";

        foreach (UnityEngine.Object obj in subAssets)
        {
            if (obj is Sprite sp)
            {
                if (sp.name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                {
                    string idxStr = sp.name.Substring(prefix.Length);
                    if (int.TryParse(idxStr, out int idx) && idx >= 0)
                        spritesByIndex[idx] = sp;
                }
            }
        }

        if (spritesByIndex.Count == 0)
            return false;

        int maxAvailable = meta.frame_count > 0 ? meta.frame_count : spritesByIndex.Count;
        string dir = Path.GetDirectoryName(sheetAssetPath)?.Replace('\\', '/') ?? string.Empty;
        string animBaseName = SheetPattern.Replace(sheetStem, string.Empty);
        if (string.IsNullOrEmpty(animBaseName))
            animBaseName = sheetStem;

        int defaultFps = Mathf.Clamp(meta.fps > 0 ? meta.fps : 8, 1, 60);
        bool anyChanged = false;

        if (meta.clips != null && meta.clips.Length > 0)
        {
            foreach (PixelarAnimClipTag tag in meta.clips)
            {
                if (tag == null || string.IsNullOrWhiteSpace(tag.name))
                    continue;

                string safeTag = SanitizeFileToken(tag.name);
                if (string.IsNullOrEmpty(safeTag))
                    continue;

                int from = Mathf.Clamp(tag.from, 0, Mathf.Max(0, maxAvailable - 1));
                int to = Mathf.Clamp(tag.to, from, Mathf.Max(0, maxAvailable - 1));
                int clipFps = Mathf.Clamp(tag.fps > 0 ? tag.fps : defaultFps, 1, 60);
                List<Sprite> frames = CollectSpriteRange(spritesByIndex, from, to);
                if (frames.Count == 0)
                    continue;

                string clipPath = string.IsNullOrEmpty(dir)
                    ? $"{animBaseName}_{safeTag}.anim"
                    : $"{dir}/{animBaseName}_{safeTag}.anim";
                if (CreateOrUpdateAnimationClip(clipPath, frames, clipFps, tag.loop_time))
                    anyChanged = true;
            }
        }
        else
        {
            List<Sprite> frames = CollectSpriteRange(spritesByIndex, 0, Mathf.Max(0, maxAvailable - 1));
            if (frames.Count > 0)
            {
                string clipPath = string.IsNullOrEmpty(dir)
                    ? $"{animBaseName}.anim"
                    : $"{dir}/{animBaseName}.anim";
                if (CreateOrUpdateAnimationClip(clipPath, frames, defaultFps, meta.loop_time))
                    anyChanged = true;
            }
        }

        return anyChanged;
    }

    private static List<Sprite> CollectSpriteRange(Dictionary<int, Sprite> map, int from, int to)
    {
        var list = new List<Sprite>(Mathf.Max(1, to - from + 1));
        for (int i = from; i <= to; i++)
        {
            if (map.TryGetValue(i, out Sprite sp) && sp != null)
                list.Add(sp);
        }
        return list;
    }

    private static string SanitizeFileToken(string raw)
    {
        var chars = new List<char>(raw.Length);
        bool lastUnderscore = true;
        foreach (char c in raw.Trim().ToLowerInvariant())
        {
            if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9'))
            {
                chars.Add(c);
                lastUnderscore = false;
            }
            else if (!lastUnderscore)
            {
                chars.Add('_');
                lastUnderscore = true;
            }
        }
        return new string(chars.ToArray()).Trim('_');
    }

    private static bool CreateOrUpdateAnimationClip(
        string clipAssetPath,
        List<Sprite> frames,
        int fps,
        bool loopTime
    )
    {
        var spriteBinding = EditorCurveBinding.PPtrCurve(string.Empty, typeof(SpriteRenderer), "m_Sprite");
        ObjectReferenceKeyframe[] desiredKeys = BuildSpriteKeyframes(frames, fps, loopTime);

        AnimationClip clip = AssetDatabase.LoadAssetAtPath<AnimationClip>(clipAssetPath);
        bool isNew = clip == null;
        if (isNew)
        {
            clip = new AnimationClip { name = Path.GetFileNameWithoutExtension(clipAssetPath) };
        }
        else
        {
            ObjectReferenceKeyframe[] existingKeys = AnimationUtility.GetObjectReferenceCurve(clip, spriteBinding);
            AnimationClipSettings existingSettings = AnimationUtility.GetAnimationClipSettings(clip);
            if (Mathf.Approximately(clip.frameRate, fps) &&
                existingSettings.loopTime == loopTime &&
                AreKeyframesEqual(existingKeys, desiredKeys))
            {
                return false;
            }
        }

        clip.frameRate = fps;
        AnimationUtility.SetObjectReferenceCurve(clip, spriteBinding, desiredKeys);

        AnimationClipSettings settings = AnimationUtility.GetAnimationClipSettings(clip);
        settings.loopTime = loopTime;
        AnimationUtility.SetAnimationClipSettings(clip, settings);

        if (isNew)
            AssetDatabase.CreateAsset(clip, clipAssetPath);
        else
            EditorUtility.SetDirty(clip);

        return true;
    }

    private static ObjectReferenceKeyframe[] BuildSpriteKeyframes(List<Sprite> frames, int fps, bool loopTime)
    {
        int count = frames.Count;
        if (count <= 1)
        {
            return new[]
            {
                new ObjectReferenceKeyframe { time = 0f, value = frames[0] }
            };
        }

        // Añadir keyframe de cierre en t = count / fps para que el último frame dure exactamente 1/fps
        // (en bucle cierra con frame 0; en one-shot mantiene el último frame sin parpadear).
        float step = 1f / fps;
        var keys = new ObjectReferenceKeyframe[count + 1];
        for (int i = 0; i < count; i++)
        {
            keys[i] = new ObjectReferenceKeyframe { time = i * step, value = frames[i] };
        }
        keys[count] = new ObjectReferenceKeyframe
        {
            time = count * step,
            value = loopTime ? frames[0] : frames[count - 1]
        };
        return keys;
    }

    private static bool AreKeyframesEqual(ObjectReferenceKeyframe[] a, ObjectReferenceKeyframe[] b)
    {
        if (a == null || b == null || a.Length != b.Length)
            return false;

        for (int i = 0; i < a.Length; i++)
        {
            if (!Mathf.Approximately(a[i].time, b[i].time) || a[i].value != b[i].value)
                return false;
        }
        return true;
    }
#endif
}
#endif
