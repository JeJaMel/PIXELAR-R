// Fase 1.2 (PIXELAR-R): Controlador de Capas Parallax Pixel-Perfect para Unity 6 (compatible con Unity 2021.2+).
// Uso:
//   1. Exporta tus capas desde PIXELAR-R (`bg_*_layer0.png`, `layer1.png`, ...).
//   2. Crea un GameObject por capa con su SpriteRenderer (Order in Layer: 0, 1, 2...).
//   3. Agrega este componente a cada capa y ajusta `parallaxFactorX` / `parallaxFactorY`
//      (ej. 0.15 cielo, 0.45 fondo medio, 0.90 primer plano).
//   4. Activa `infiniteHorizontal` si exportaste con Tile X (`*_tile.png`).
//   5. Mantén `snapToPixelGrid` activado para eliminar jitter sub-píxel con Pixel Perfect Camera.

using System.Collections.Generic;
using UnityEngine;

[RequireComponent(typeof(SpriteRenderer))]
public class ParallaxLayer : MonoBehaviour
{
    [Tooltip("Cámara a seguir (si está vacío usa Camera.main).")]
    public Transform cameraTransform;

    [Range(0f, 1.5f)]
    [Tooltip("0 = fijo a la cámara (cielo lejano), 1 = se mueve 1:1 con el mundo.")]
    public float parallaxFactorX = 0.5f;

    [Range(0f, 1.5f)]
    public float parallaxFactorY = 0.1f;

    [Tooltip("Repite horizontalmente la capa sin cortes ni huecos en los bordes de la cámara.")]
    public bool infiniteHorizontal = true;

    [Header("Pixel Perfect")]
    [Tooltip("Ajusta la posición renderizada a la grilla de píxeles sin perder precisión acumulada.")]
    public bool snapToPixelGrid = true;

    [Tooltip("PPU usado para el snapping (0 = detectar automáticamente desde el Sprite, fallback 64).")]
    public float pixelsPerUnit = 0f;

    private SpriteRenderer mainRenderer;
    private Vector3 lastCameraPos;
    private Vector3 logicalPosition;
    private float worldTileWidth;
    private float localTileWidth;
    private float effectivePpu = 64f;
    private readonly List<SpriteRenderer> sideTiles = new List<SpriteRenderer>(2);

    private void Start()
    {
        if (cameraTransform == null && Camera.main != null)
            cameraTransform = Camera.main.transform;

        logicalPosition = transform.position;
        if (cameraTransform != null)
            lastCameraPos = cameraTransform.position;

        mainRenderer = GetComponent<SpriteRenderer>();
        InitializeMetrics();

        if (infiniteHorizontal && worldTileWidth > 0.001f)
            BuildSideTiles();

        ApplySnappedPosition();
    }

    private void InitializeMetrics()
    {
        if (mainRenderer == null || mainRenderer.sprite == null)
            return;

        Sprite sprite = mainRenderer.sprite;
        localTileWidth = sprite.bounds.size.x;
        worldTileWidth = localTileWidth * Mathf.Abs(transform.lossyScale.x);

        if (pixelsPerUnit > 0f)
            effectivePpu = pixelsPerUnit;
        else if (sprite.pixelsPerUnit > 0f)
            effectivePpu = sprite.pixelsPerUnit;
        else
            effectivePpu = 64f;
    }

    private void BuildSideTiles()
    {
        ClearSideTiles();

        // Calcular cuántos tiles por lado se necesitan para cubrir cámaras panorámicas (mínimo 1 por lado = 3 en total)
        int tilesPerSide = 1;
        Camera cam = cameraTransform != null ? cameraTransform.GetComponent<Camera>() : Camera.main;
        if (cam != null && cam.orthographic && worldTileWidth > 0.001f)
        {
            float camHalfWidth = cam.orthographicSize * cam.aspect;
            tilesPerSide = Mathf.Max(1, Mathf.CeilToInt((camHalfWidth / worldTileWidth) + 0.5f));
        }

        for (int i = 1; i <= tilesPerSide; i++)
        {
            sideTiles.Add(CreateSideTile(-i * localTileWidth, $"ParallaxTile_L{i}"));
            sideTiles.Add(CreateSideTile(i * localTileWidth, $"ParallaxTile_R{i}"));
        }
    }

    private SpriteRenderer CreateSideTile(float localOffsetX, string tileName)
    {
        var go = new GameObject(tileName);
        go.hideFlags = HideFlags.DontSave;
        go.transform.SetParent(transform, false);
        go.transform.localPosition = new Vector3(localOffsetX, 0f, 0f);
        go.transform.localRotation = Quaternion.identity;
        go.transform.localScale = Vector3.one;

        var sr = go.AddComponent<SpriteRenderer>();
        CopyRendererVisuals(mainRenderer, sr);
        return sr;
    }

    /// <summary>
    /// Sincroniza sprite, color, material y orden de renderizado con los tiles laterales si cambian en tiempo de ejecución.
    /// </summary>
    public void RefreshTileVisuals()
    {
        if (mainRenderer == null)
            return;

        for (int i = 0; i < sideTiles.Count; i++)
        {
            if (sideTiles[i] != null)
                CopyRendererVisuals(mainRenderer, sideTiles[i]);
        }
    }

    private static void CopyRendererVisuals(SpriteRenderer src, SpriteRenderer dst)
    {
        dst.sprite = src.sprite;
        dst.color = src.color;
        dst.flipX = src.flipX;
        dst.flipY = src.flipY;
        dst.sharedMaterial = src.sharedMaterial;
        dst.sortingLayerID = src.sortingLayerID;
        dst.sortingOrder = src.sortingOrder;
        dst.maskInteraction = src.maskInteraction;
        dst.spriteSortPoint = src.spriteSortPoint;
    }

    private void ClearSideTiles()
    {
        for (int i = 0; i < sideTiles.Count; i++)
        {
            if (sideTiles[i] != null)
                Destroy(sideTiles[i].gameObject);
        }
        sideTiles.Clear();
    }

    private void LateUpdate()
    {
        if (cameraTransform == null)
            return;

        Vector3 camPos = cameraTransform.position;
        Vector3 delta = camPos - lastCameraPos;
        lastCameraPos = camPos;

        // Acumular en float exacto para evitar pérdida de movimiento sub-píxel
        logicalPosition.x += delta.x * (1f - parallaxFactorX);
        logicalPosition.y += delta.y * (1f - parallaxFactorY);

        if (infiniteHorizontal && worldTileWidth > 0.001f)
        {
            // Desplazar en múltiplos exactos del ancho del tile manteniendo el centro a <= 0.5 * ancho de la cámara
            float distFromCam = camPos.x - logicalPosition.x;
            if (Mathf.Abs(distFromCam) >= worldTileWidth * 0.5f)
            {
                float wraps = Mathf.Round(distFromCam / worldTileWidth);
                logicalPosition.x += wraps * worldTileWidth;
            }
        }

        ApplySnappedPosition();
    }

    private void ApplySnappedPosition()
    {
        if (snapToPixelGrid && effectivePpu > 0f)
        {
            float unitsPerPixel = 1f / effectivePpu;
            transform.position = new Vector3(
                Mathf.Round(logicalPosition.x / unitsPerPixel) * unitsPerPixel,
                Mathf.Round(logicalPosition.y / unitsPerPixel) * unitsPerPixel,
                logicalPosition.z
            );
        }
        else
        {
            transform.position = logicalPosition;
        }
    }

    private void OnDestroy()
    {
        ClearSideTiles();
    }
}
