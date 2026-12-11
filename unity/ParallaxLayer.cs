// Fase 2 (PIXELAR-R): Controlador de Capas Parallax para Unity 6 (compatible con Unity 2021.2+).
// Uso:
//   1. Exporta tus capas desde PIXELAR-R (`bg_*_layer0.png`, `layer1.png`, ...).
//   2. Crea un GameObject por capa con su SpriteRenderer (Order in Layer: 0, 1, 2...).
//   3. Agrega este componente a cada capa y ajusta `parallaxFactor`
//      (ej. 0.15 cielo, 0.45 fondo medio, 0.90 primer plano).
//   4. Activa `infiniteHorizontal` si exportaste con Tile X (`*_tile.png`).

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

    [Tooltip("Repite horizontalmente la capa sin cortes cuando la cámara avanza.")]
    public bool infiniteHorizontal = true;

    private Vector3 lastCameraPos;
    private float spriteUnitWidth;

    private void Start()
    {
        if (cameraTransform == null && Camera.main != null)
            cameraTransform = Camera.main.transform;

        if (cameraTransform != null)
            lastCameraPos = cameraTransform.position;

        var sr = GetComponent<SpriteRenderer>();
        if (sr.sprite != null)
            spriteUnitWidth = sr.bounds.size.x;
    }

    private void LateUpdate()
    {
        if (cameraTransform == null)
            return;

        Vector3 delta = cameraTransform.position - lastCameraPos;
        transform.position += new Vector3(delta.x * (1f - parallaxFactorX), delta.y * (1f - parallaxFactorY), 0f);
        lastCameraPos = cameraTransform.position;

        if (infiniteHorizontal && spriteUnitWidth > 0.01f)
        {
            float distFromCam = cameraTransform.position.x - transform.position.x;
            if (Mathf.Abs(distFromCam) >= spriteUnitWidth)
            {
                float offset = distFromCam % spriteUnitWidth;
                transform.position = new Vector3(
                    cameraTransform.position.x - offset,
                    transform.position.y,
                    transform.position.z
                );
            }
        }
    }
}
