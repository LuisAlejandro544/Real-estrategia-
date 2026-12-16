// android/app/src/main/java/com/territorioaustral/game/MainActivity.kt
// Propósito: Actividad principal Android mínima.
// Prepara la carpeta `mods/`, el gestor asíncrono de diseños (`DesignUpdater` con corrutinas)
// y monta `GameGLSurfaceView` en modo pantalla completa inmersiva.

package com.territorioaustral.game

import android.os.Bundle
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import java.io.File

class MainActivity : AppCompatActivity() {

    private val activityScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var glView: GameGLSurfaceView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val baseDir = getExternalFilesDir(null) ?: filesDir
        val modsDir = File(baseDir, "mods").apply {
            mkdirs()
            File(this, "gui").mkdirs()
            File(this, "common").mkdirs()
            File(this, "lua").mkdirs()
            File(this, "data").mkdirs()
        }

        val designUpdater = DesignUpdater(applicationContext, modsDir, activityScope)
        glView = GameGLSurfaceView(this, assets, modsDir.absolutePath, designUpdater)
        setContentView(glView)

        WindowCompat.setDecorFitsSystemWindows(window, false)
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.hide(WindowInsetsCompat.Type.systemBars())
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    }

    override fun onResume() {
        super.onResume()
        glView.onResume()
    }

    override fun onPause() {
        glView.onPause()
        super.onPause()
    }

    override fun onDestroy() {
        activityScope.cancel()
        glView.releaseNative()
        super.onDestroy()
    }
}
