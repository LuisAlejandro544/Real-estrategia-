// android/app/src/main/java/com/territorioaustral/game/NativeBridge.kt
// Propósito: Declaración JNI directa hacia la librería nativa Rust `libestrategia_core.so`.
// No contiene lógica de juego ni fallbacks en Kotlin: todo el renderizado OpenGL ES 3.0,
// la UI (.txt + Lua 5.5) y la IA residen en Rust y Lua.

package com.territorioaustral.game

import android.content.res.AssetManager
import android.util.Log

object NativeBridge {
    init {
        try {
            System.loadLibrary("estrategia_core")
        } catch (e: UnsatisfiedLinkError) {
            Log.e("TerritorioAustral", "No se pudo cargar libestrategia_core.so", e)
            throw e
        }
    }

    external fun nativeInit(
        assetManager: AssetManager,
        modsDir: String,
        designDownloadsEnabled: Boolean
    ): Long
    external fun nativeResize(handle: Long, width: Int, height: Int)
    external fun nativeRender(handle: Long)
    external fun nativeOnTap(handle: Long, x: Float, y: Float)
    external fun nativeOnDrag(handle: Long, dx: Float, dy: Float)
    external fun nativeOnZoom(handle: Long, scale: Float)
    external fun nativeConsumeDesignAction(handle: Long): Int
    external fun nativeOnDesignsUpdated(handle: Long, updatedCount: Int, statusMessage: String)
    external fun nativeDestroy(handle: Long)
}
