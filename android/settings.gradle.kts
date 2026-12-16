// android/settings.gradle.kts
// Configuración raíz del proyecto Gradle para el APK Android de Territorio Austral.

pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "TerritorioAustral"
include(":app")
