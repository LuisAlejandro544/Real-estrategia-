// android/app/src/main/java/com/territorioaustral/game/GameGLSurfaceView.kt
// Propósito: Superficie OpenGL ES 3.0 en Android que enlaza el ciclo de vida de renderizado,
// los gestos táctiles del teléfono y las notificaciones de descarga de diseños hacia Rust.

package com.territorioaustral.game

import android.content.Context
import android.content.res.AssetManager
import android.opengl.GLSurfaceView
import android.util.Log
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

class GameGLSurfaceView(
    context: Context,
    private val assetManager: AssetManager,
    private val modsDirPath: String,
    private val designUpdater: DesignUpdater
) : GLSurfaceView(context) {

    @Volatile
    private var nativeHandle: Long = 0L
    private val scaleDetector: ScaleGestureDetector
    private val gestureDetector: GestureDetector

    init {
        // Exigir contexto OpenGL ES 3.0
        setEGLContextClientVersion(3)
        preserveEGLContextOnPause = true

        setRenderer(object : Renderer {
            override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
                if (nativeHandle != 0L) {
                    NativeBridge.nativeDestroy(nativeHandle)
                    nativeHandle = 0L
                }
                val initialDownloads = designUpdater.isEnabled()
                nativeHandle = try {
                    NativeBridge.nativeInit(assetManager, modsDirPath, initialDownloads).also { handle ->
                        if (handle == 0L) {
                            Log.e("TerritorioAustral", "nativeInit devolvió handle 0")
                        } else if (initialDownloads) {
                            designUpdater.syncInBackground { count, status ->
                                notifyDesignsUpdated(count, status)
                            }
                        }
                    }
                } catch (t: Throwable) {
                    Log.e("TerritorioAustral", "Fallo al inicializar motor nativo Rust", t)
                    0L
                }
            }

            override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
                if (nativeHandle != 0L) {
                    NativeBridge.nativeResize(nativeHandle, width, height)
                }
            }

            override fun onDrawFrame(gl: GL10?) {
                if (nativeHandle != 0L) {
                    NativeBridge.nativeRender(nativeHandle)
                }
            }
        })
        renderMode = RENDERMODE_CONTINUOUSLY

        scaleDetector = ScaleGestureDetector(context, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                val factor = detector.scaleFactor
                queueEvent {
                    if (nativeHandle != 0L) {
                        NativeBridge.nativeOnZoom(nativeHandle, factor)
                    }
                }
                return true
            }
        })

        gestureDetector = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
            override fun onDown(e: MotionEvent): Boolean = true

            override fun onSingleTapUp(e: MotionEvent): Boolean {
                val x = e.x
                val y = e.y
                queueEvent {
                    val handle = nativeHandle
                    if (handle != 0L) {
                        NativeBridge.nativeOnTap(handle, x, y)
                        when (NativeBridge.nativeConsumeDesignAction(handle)) {
                            1 -> {
                                designUpdater.setEnabled(true)
                                designUpdater.syncInBackground { count, status ->
                                    notifyDesignsUpdated(count, status)
                                }
                            }
                            2 -> {
                                designUpdater.setEnabled(false)
                            }
                        }
                    }
                }
                return true
            }

            override fun onScroll(
                e1: MotionEvent?,
                e2: MotionEvent,
                distanceX: Float,
                distanceY: Float
            ): Boolean {
                if (!scaleDetector.isInProgress) {
                    val dx = -distanceX
                    val dy = -distanceY
                    queueEvent {
                        if (nativeHandle != 0L) {
                            NativeBridge.nativeOnDrag(nativeHandle, dx, dy)
                        }
                    }
                }
                return true
            }
        })
    }

    fun notifyDesignsUpdated(updatedCount: Int, statusMessage: String) {
        queueEvent {
            val handle = nativeHandle
            if (handle != 0L) {
                NativeBridge.nativeOnDesignsUpdated(handle, updatedCount, statusMessage)
            }
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        scaleDetector.onTouchEvent(event)
        gestureDetector.onTouchEvent(event)
        return true
    }

    fun releaseNative() {
        val h = nativeHandle
        nativeHandle = 0L
        if (h != 0L) {
            queueEvent { NativeBridge.nativeDestroy(h) }
        }
    }
}
